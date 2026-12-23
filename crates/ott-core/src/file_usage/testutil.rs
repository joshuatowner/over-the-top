//! FU2 test utilities (shared by `scanner_tests` and `walker_tests`):
//! the unique-temp-root fixture builder and the drain/lookup helpers.
//! Mirrors the `disk_deep`/`battery` fixture convention (pid + counter,
//! removed on drop).

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{DirFinished, FileNode, ScanEvent, ScanJob, ScanOptions, ScanSummary, ARENA_ROOT};

/// Unique temp fixture root per test; removed on drop (permissions
/// restored first — the skipped-dir test chmods a subtree to 000).
pub(super) struct FixtureRoot {
    base: PathBuf,
}

impl FixtureRoot {
    pub fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut base = std::env::temp_dir();
        base.push(format!(
            "ott_fileusage_fixture_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&base).expect("create fixture root");
        Self { base }
    }

    pub fn root(&self) -> &Path {
        &self.base
    }

    pub fn dir(&self, rel: &str) -> PathBuf {
        let path = self.base.join(rel);
        fs::create_dir_all(&path).expect("create fixture dir");
        path
    }

    pub fn file(&self, rel: &str, bytes: usize) -> PathBuf {
        let path = self.base.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create file parent");
        }
        fs::write(&path, vec![0u8; bytes]).expect("write fixture file");
        path
    }

    /// Symlink fixture entry — POSIX-only (Windows symlink creation
    /// needs privileges; the scanner's lstat-leaf contract is a POSIX
    /// concept, so the fixture and its test are unix-gated — PK4).
    #[cfg(unix)]
    pub fn symlink(&self, target_rel: &str, link_rel: &str) {
        std::os::unix::fs::symlink(self.base.join(target_rel), self.base.join(link_rel))
            .expect("symlink fixture entry");
    }

    pub fn hardlink(&self, src_rel: &str, dst_rel: &str) {
        fs::hard_link(self.base.join(src_rel), self.base.join(dst_rel))
            .expect("hardlink fixture entry");
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        restore_dirs(&self.base);
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// Chmod every directory back to 0755 so `remove_dir_all` can unwind a
/// fixture whose subtree was locked to 000 (unix permission bits; the
/// skipped-dir test that needs it is unix-gated — PK4).
#[cfg(unix)]
fn restore_dirs(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
            restore_dirs(&path);
        }
    }
}

/// Non-unix platforms: no permission-bit lock-up to unwind (PK4).
#[cfg(not(unix))]
fn restore_dirs(_root: &Path) {}

/// Drain a job to its terminal event (spin with a generous deadline —
/// fixture scans finish in milliseconds; the cap turns a hang into a
/// readable failure).
pub(super) fn drain(job: &ScanJob) -> (Vec<DirFinished>, Vec<super::Progress>, ScanSummary) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut dirs = Vec::new();
    let mut progress = Vec::new();
    let mut summary = None;
    while summary.is_none() {
        match job.try_recv() {
            Some(ScanEvent::DirFinished(d)) => dirs.push(d),
            Some(ScanEvent::Progress(p)) => progress.push(p),
            Some(ScanEvent::Done(s)) | Some(ScanEvent::Cancelled(s)) => summary = Some(s),
            Some(ScanEvent::Failed { reason }) => panic!("scan failed: {reason}"),
            None => {
                assert!(
                    Instant::now() < deadline,
                    "scan never reached a terminal event"
                );
                std::thread::yield_now();
            }
        }
    }
    (dirs, progress, summary.expect("terminal event"))
}

/// Scan + drain in one call (summary-focused tests).
pub(super) fn scan(root: &Path, options: &ScanOptions) -> (Vec<DirFinished>, ScanSummary) {
    let (dirs, _, summary) = drain(&ScanJob::start(root, options.clone()));
    (dirs, summary)
}

/// The arena root node (parent == [`ARENA_ROOT`]).
pub(super) fn root_node(dirs: &[DirFinished]) -> &FileNode {
    &dirs
        .iter()
        .find(|d| d.node.parent == ARENA_ROOT)
        .expect("root node emitted")
        .node
}

/// Lookup by component name (panics with the name when missing).
pub(super) fn node_named<'a>(dirs: &'a [DirFinished], name: &str) -> &'a FileNode {
    &dirs
        .iter()
        .find(|d| d.node.name == name)
        .unwrap_or_else(|| panic!("node {name:?} missing"))
        .node
}
