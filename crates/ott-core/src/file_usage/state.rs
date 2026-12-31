//! FU2 scanner state: the shared job map, per-pass accumulators, the
//! bounded top-K heap, and the summary/progress half of [`ScanShared`].
//! Split out of `scanner.rs` for the 500-line budget (house rule) —
//! the walk logic itself lives in `scanner.rs`.

#[cfg(unix)]
use std::collections::HashSet;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{DirectFile, Progress, ScanEvent, ScanOptions, ScanSummary, TopFile, DIRECT_FILES_K};

/// Progress throttle: ≤8 ticks/s (E12 §5.3) → ≥125 ms apart.
pub(super) const PROGRESS_MIN_GAP: Duration = Duration::from_millis(125);
/// Moving-average window for `dirs_per_sec` (E12 §5.6).
pub(super) const RATE_WINDOW: Duration = Duration::from_secs(2);

/// One directory job: shared state behind the job map. `pending` counts
/// spawned-but-unfinished children; the `children_*` totals are absorbed
/// by finishing children; the self-side fields are merged by the reading
/// worker at the end of its entry loop.
pub(super) struct DirJob {
    pub path: PathBuf,
    pub parent_idx: u32,
    /// Spawned children not yet finished (the finalize trigger).
    pub pending: usize,
    /// Set while a worker is enumerating entries — the cascade must not
    /// take over a parent that is still reading (invariant 2).
    pub reading: bool,
    /// Σ inclusive bytes of finished children.
    pub children_bytes: u64,
    /// Σ `file_count` of finished children.
    pub children_files: u64,
    /// Σ `dir_count` of finished children (self-inclusive per node).
    pub children_dirs: u64,
    /// Σ `skipped` of finished children.
    pub children_skipped: u32,
    /// Bytes of files counted directly in this dir.
    pub self_bytes: u64,
    /// Files counted directly in this dir.
    pub own_files: u64,
    /// Own `read_dir`/stat errors (the `1-SKIPPED` seed).
    pub own_skipped: u32,
    /// Children truncated by `max_nodes` (→ `NodeFlags::PARTIAL`).
    pub capped_children: u32,
    /// A hardlink duplicate was zeroed here (→ `NodeFlags::LINKED`).
    pub linked: bool,
    /// Bounded top-`DIRECT_FILES_K` loose files (FI2), size-descending
    /// with a name tie-break; the read pass merges its accumulator in.
    pub direct_files: Vec<DirectFile>,
}

impl DirJob {
    pub fn new(path: PathBuf, parent_idx: u32) -> Self {
        Self {
            path,
            parent_idx,
            pending: 0,
            reading: false,
            children_bytes: 0,
            children_files: 0,
            children_dirs: 0,
            children_skipped: 0,
            self_bytes: 0,
            own_files: 0,
            own_skipped: 0,
            capped_children: 0,
            linked: false,
            direct_files: Vec::new(),
        }
    }
}

/// Per-directory read context: the job idx, its `st_dev` (the
/// mount-boundary baseline for children), and its path. Bundled so
/// `classify` stays under the workspace 5-argument lint.
pub(super) struct ReadCtx<'a> {
    pub idx: u32,
    pub parent_dev: Option<u64>,
    pub path: &'a Path,
}

/// Self-side accumulators for one read pass (merged under one lock at
/// the end — the hot entry loop never touches the job map).
#[derive(Default)]
pub(super) struct ReadAcc {
    pub self_bytes: u64,
    pub own_files: u64,
    pub own_skipped: u32,
    pub capped_children: u32,
    pub linked: bool,
    /// MOUNT_BOUNDARY stubs emitted (→ parent `dir_count` at merge).
    pub boundaries: u64,
    /// Loose files of this read pass (FI2), bounded top-`DIRECT_FILES_K`
    /// and size-descending; merged into the job at the end of the pass.
    pub direct_files: Vec<DirectFile>,
}

/// Push one loose file into a bounded ledger, keeping it size-descending
/// with a name tie-break and at most `DIRECT_FILES_K` entries (FI2 —
/// bounded memory per arena node; the sort only runs past the cap, and
/// `K = 8` keeps it nanoseconds per file).
pub(super) fn push_direct_file(list: &mut Vec<DirectFile>, name: String, size: u64) {
    list.push(DirectFile {
        name,
        size_bytes: size,
    });
    if list.len() > DIRECT_FILES_K {
        list.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.name.cmp(&b.name))
        });
        list.truncate(DIRECT_FILES_K);
    }
}

/// Fold a read pass's accumulator into a job's ledger (FI2). Each job is
/// read exactly once, so this is a move in practice; the merge keeps the
/// helper honest for any future re-read path.
pub(super) fn merge_direct_files(
    mut kept: Vec<DirectFile>,
    more: Vec<DirectFile>,
) -> Vec<DirectFile> {
    for file in more {
        push_direct_file(&mut kept, file.name, file.size_bytes);
    }
    kept
}

/// Bounded min-heap of the K largest files (E12 §5.7): O(log K) per
/// file, ~K paths total; ties break by path for determinism.
pub(super) struct TopHeap(BinaryHeap<std::cmp::Reverse<(u64, String)>>);

impl TopHeap {
    pub fn new() -> Self {
        Self(BinaryHeap::new())
    }

    pub fn push(&mut self, size: u64, path: String, cap: usize) {
        if cap == 0 {
            return;
        }
        let candidate = std::cmp::Reverse((size, path));
        if self.0.len() < cap {
            self.0.push(candidate);
        } else if let Some(top) = self.0.peek() {
            // `Reverse` flips the order: the heap top is the smallest;
            // a candidate smaller-as-Reverse is larger than the min.
            if candidate < *top {
                self.0.pop();
                self.0.push(candidate);
            }
        }
    }

    pub fn drain_sorted(self) -> Vec<TopFile> {
        let mut items: Vec<TopFile> = self
            .0
            .into_iter()
            .map(|std::cmp::Reverse((size, path))| TopFile {
                path,
                size_bytes: size,
            })
            .collect();
        items.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then(a.path.cmp(&b.path)));
        items
    }
}

/// Shared scanner state (all `Sync` by construction; workers hold `&`).
/// The walk-side methods (`run`/`process`/`classify`/… live in
/// `scanner.rs`); this file owns the summary/progress half.
pub(super) struct ScanShared<'a> {
    /// Dir indices awaiting their read pass.
    pub queue: Mutex<VecDeque<u32>>,
    /// Every created dir job, keyed by arena idx (invariant 1).
    pub jobs: Mutex<HashMap<u32, DirJob>>,
    pub next_idx: AtomicU32,
    pub cancel: &'a AtomicBool,
    pub opts: &'a ScanOptions,
    pub tx: &'a SyncSender<ScanEvent>,
    /// `(dev, ino)` dedup keys (E12 §5.5; unix-only — no std
    /// file-index on Windows, so dedup silently stays off there).
    #[cfg(unix)]
    pub seen: Mutex<HashSet<(u64, u64)>>,
    pub dirs_done: AtomicU64,
    pub files_done: AtomicU64,
    pub bytes_seen: AtomicU64,
    /// Every own-error counted (== the root's `skipped` at the end).
    pub skipped_total: AtomicU32,
    /// `max_nodes` truncation happened anywhere (E12 §5.9).
    pub capped: AtomicBool,
    pub last_progress: Mutex<Instant>,
    pub rate_window: Mutex<VecDeque<(Instant, u64)>>,
    pub top: Mutex<TopHeap>,
}

impl ScanShared<'_> {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Lossy throttled `Progress` (≤8/s) with the 2 s dirs/s average
    /// (E12 §5.3/§5.6). Dropped silently when the channel is full.
    pub fn tick_progress(&self) {
        {
            let mut last = self.last_progress.lock().expect("prog");
            if last.elapsed() < PROGRESS_MIN_GAP {
                return;
            }
            *last = Instant::now();
        }
        let now = Instant::now();
        let dirs = self.dirs_done.load(Ordering::Relaxed);
        let dirs_per_sec = {
            let mut window = self.rate_window.lock().expect("window");
            window.push_back((now, dirs));
            while window
                .front()
                .is_some_and(|&(ts, _)| now.duration_since(ts) > RATE_WINDOW)
            {
                window.pop_front();
            }
            if window.len() >= 2 {
                let (first_ts, first_dirs) = window.front().copied().unwrap_or((now, dirs));
                let span = now.duration_since(first_ts).as_secs_f64();
                if span >= 0.5 {
                    ((dirs - first_dirs) as f64 / span) as u64
                } else {
                    0
                }
            } else {
                0
            }
        };
        let _ = self.tx.try_send(ScanEvent::Progress(Progress {
            dirs_done: dirs,
            files_done: self.files_done.load(Ordering::Relaxed),
            bytes_seen: self.bytes_seen.load(Ordering::Relaxed),
            dirs_per_sec,
        }));
    }

    pub fn build_summary(&self, root: &std::path::Path, started: Instant) -> ScanSummary {
        let capped = self.capped.load(Ordering::Relaxed);
        let top = {
            let mut guard = self.top.lock().expect("top");
            std::mem::replace(&mut *guard, TopHeap::new())
        };
        ScanSummary {
            root: root.to_path_buf(),
            total_bytes: self.bytes_seen.load(Ordering::Relaxed),
            total_files: self.files_done.load(Ordering::Relaxed),
            total_dirs: self.dirs_done.load(Ordering::Relaxed),
            skipped_dirs: self.skipped_total.load(Ordering::Relaxed),
            elapsed: started.elapsed(),
            cancelled: false,
            capped,
            complete: !capped,
            top_files: top.drain_sorted(),
        }
    }
}
