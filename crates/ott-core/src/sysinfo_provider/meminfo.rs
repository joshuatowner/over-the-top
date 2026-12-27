//! SA4 line-budget split: the `/proc/meminfo` detail fill (formerly
//! inline in `mod.rs`). Parses `Active(anon)` + `Active(file)` for
//! active and `Buffers` + `Cached` for buff/cache — direct file I/O,
//! no shell commands.

use crate::telemetry::MemorySnapshot;

/// Fill `active` and `buffcache` from `/proc/meminfo` on Linux.
#[cfg(target_os = "linux")]
pub(super) fn fill_meminfo_detail(mem: &mut MemorySnapshot) {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return;
    };

    for line in text.lines() {
        if let Some((key, rest)) = line.split_once(':') {
            let key = key.trim();
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            match key {
                "Active(anon)" | "Active(file)" => mem.active += kb * 1024,
                "Buffers" | "Cached" => mem.buffcache += kb * 1024,
                _ => {}
            }
        }
    }
}

/// Non-Linux platforms: no `/proc/meminfo` — `active`/`buffcache` stay 0
/// (the documented runtime degradation; the `&mut` reborrow at the call
/// site keeps the binding's mutability honest on every OS — PK4).
#[cfg(not(target_os = "linux"))]
pub(super) fn fill_meminfo_detail(_mem: &mut MemorySnapshot) {}
