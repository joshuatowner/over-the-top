//! GN1: the own-user `/proc/<pid>/fd` inode→PID walk (E15 §2.1/§4).
//!
//! The kernel only lets an unprivileged caller open its **own**
//! processes' fd dirs (the `lsof` constraint); `hidepid=2` mounts hide
//! other processes entirely. Unresolved sockets therefore surface as
//! `pid: None` rows → [`OwnerCoverage::Partial`](super::OwnerCoverage::Partial),
//! never as "no connections" (E15 §4: no elevation prompt in v1).
//!
//! Linux-only by construction (it is `/proc`); the module is
//! `cfg(target_os = "linux")`-gated in `mod.rs` like the rest of the
//! real-path entries.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;

/// inode → owning pid for every socket our user owns.
///
/// One `/proc` pass: numeric pid dirs, an owner-uid filter via the
/// `/proc/<pid>` directory stat (host-verified: the dir is owned by the
/// process owner; the bare `/proc/self` path is a stat quirk — hence
/// [`own_uid`] reads `/proc/self/status` instead), then `readlink` of
/// each fd matching `socket:[<inode>]`. Races (process exit mid-walk)
/// and unreadable dirs skip silently — a missing entry just means
/// `pid: None` on the join. Shared listeners (`SO_REUSEPORT`, systemd
/// socket activation: one socket inode in several processes' fds)
/// attribute to the **lowest** pid — deterministic regardless of
/// readdir order.
pub(super) fn inode_owners() -> HashMap<u64, u32> {
    let mut owners = HashMap::new();
    let Some(uid) = own_uid() else {
        return owners; // /proc unreadable → nothing resolves, coverage degrades
    };
    let Ok(entries) = fs::read_dir("/proc") else {
        return owners;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(pid) = parse_pid(name) else { continue };
        // Own-user filter: stat the pid dir, compare owners.
        let Ok(meta) = fs::metadata(format!("/proc/{pid}")) else {
            continue;
        };
        if meta.uid() != uid {
            continue;
        }
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(link) = fs::read_link(fd.path()) else {
                continue;
            };
            let Some(inode) = parse_socket_link(&link.to_string_lossy()) else {
                continue;
            };
            let slot = owners.entry(inode).or_insert(pid);
            *slot = (*slot).min(pid);
        }
    }
    owners
}

/// `/proc/<pid>/comm` (first line, trimmed; the kernel truncates to 15
/// chars — honest, never guessed). `None` when the process is gone.
pub(super) fn process_name(pid: u32) -> Option<String> {
    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let name = comm.lines().next()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Our real uid from `/proc/self/status` (the `Uid:` line, first
/// field). `None` when unreadable → the walk yields nothing and every
/// row stays `pid: None` (the [`OwnerCoverage`](super::OwnerCoverage)
/// degrades honestly).
fn own_uid() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

/// All-ASCII-digit pid dir name → pid (the rest of `/proc` — `net`,
/// `fs`, symlinks — skips).
pub(super) fn parse_pid(name: &str) -> Option<u32> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse().ok()
}

/// `socket:[<inode>]` fd link target → inode; anything else (pipes,
/// files, anon inodes) → `None`.
pub(super) fn parse_socket_link(target: &str) -> Option<u64> {
    let inner = target.strip_prefix("socket:[")?.strip_suffix(']')?;
    inner.parse().ok()
}
