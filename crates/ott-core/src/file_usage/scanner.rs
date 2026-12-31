//! FU2 scanner: hand-rolled zero-dep directory pool (FU1 §3).
//!
//! Jobs are directories over a `Mutex<VecDeque>` queue plus a shared
//! `Mutex<HashMap<u32, DirJob>>` job map (each job is one `read_dir`,
//! ~ms-scale, so contention is negligible — no work-stealing needed at
//! this granularity). `std::thread::scope` joins every worker at scope
//! exit; the [`ScanJob`](super::ScanJob) handle's `Drop` sets the
//! `AtomicBool` so closing the detail view can never leak a worker
//! (E12 §5.4). State structs live in [`state`](super::state), the
//! device/sysfs probes in [`probe`](super::probe).
//!
//! Completion is bottom-up: a dir finishes when its last child finishes,
//! cascading iteratively (no recursion — 100k-deep trees are a stated
//! budget, E12 §5.1). Two invariants keep the cascade race-free:
//!
//! 1. **A job is registered in the map before it is queued**, and its
//!    parent's `pending` counter is incremented under the same lock —
//!    so a finishing child always finds its parent's accumulator, even
//!    if the parent is still mid-`read_dir`.
//! 2. **The cascade only takes over a parent that is not `reading`**;
//!    a parent still enumerating entries finalizes itself at merge time
//!    (whichever side sees `pending == 0` first wins, exactly once —
//!    the job map lock serializes both paths).
//!
//! Entries are name-sorted per directory so child arena indices — and
//! hardlink "first path" ownership under dedup — are deterministic even
//! though completion order is not (FU1 §3: aggregation is commutative,
//! arrival order is unobservable). The read pass also folds each dir's
//! bounded top-`DIRECT_FILES_K` loose-file ledger (FI2) into the job
//! under the same merge lock — size-descending with a name tie-break, so
//! the ledger is deterministic too.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::Instant;

use super::probe::{boundary_hit, collect_sorted, unix_dev, unix_dev_of};
use super::state::{
    merge_direct_files, push_direct_file, DirJob, ReadAcc, ReadCtx, ScanShared, TopHeap,
};
use super::{DirFinished, FileNode, NodeFlags, ScanEvent, ScanOptions, ScanWalker, ARENA_ROOT};

/// The default zero-dep pool walker ([`ScanWalker`]).
#[derive(Debug, Default, Clone, Copy)]
pub struct PoolWalker;

impl ScanWalker for PoolWalker {
    fn walk(
        &self,
        root: &Path,
        options: &ScanOptions,
        tx: &SyncSender<ScanEvent>,
        cancel: &AtomicBool,
    ) {
        let started = Instant::now();
        // Root unreadable → the one unrecoverable terminal (E12 §5.3);
        // every per-entry error degrades to `skipped` instead.
        if !fs::metadata(root).is_ok_and(|md| md.is_dir()) {
            let _ = tx.send(ScanEvent::Failed {
                reason: format!("cannot read scan root {}", root.display()),
            });
            return;
        }
        let shared = ScanShared {
            queue: Default::default(),
            jobs: Default::default(),
            // Root owns idx 0; the first child must get 1.
            next_idx: std::sync::atomic::AtomicU32::new(1),
            cancel,
            opts: options,
            tx,
            #[cfg(unix)]
            seen: Default::default(),
            dirs_done: Default::default(),
            files_done: Default::default(),
            bytes_seen: Default::default(),
            skipped_total: Default::default(),
            capped: Default::default(),
            // `Instant::default()` is the epoch — the throttle window
            // must start *now* or the first tick fires immediately.
            last_progress: std::sync::Mutex::new(Instant::now()),
            rate_window: Default::default(),
            top: std::sync::Mutex::new(TopHeap::new()),
        };
        shared
            .jobs
            .lock()
            .expect("jobs")
            .insert(0, DirJob::new(root.to_path_buf(), ARENA_ROOT));
        shared.queue.lock().expect("queue").push_back(0);
        let workers = options.workers.clamp(1, 64);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| worker_loop(&shared));
            }
        });
        let mut summary = shared.build_summary(root, started);
        let event = if cancel.load(Ordering::SeqCst) {
            summary.cancelled = true;
            summary.complete = false;
            ScanEvent::Cancelled(summary)
        } else {
            ScanEvent::Done(summary)
        };
        let _ = tx.send(event);
    }
}

impl ScanShared<'_> {
    /// Pop-and-process until the queue drains or cancellation lands.
    fn run(&self) {
        loop {
            if self.cancelled() {
                return;
            }
            let idx = self.queue.lock().expect("queue").pop_front();
            let Some(idx) = idx else { return };
            self.process(idx);
        }
    }

    /// One read pass over a directory: classify entries, spawn child
    /// jobs, merge self-side totals, then finalize (or park for the
    /// cascade — invariant 2).
    fn process(&self, idx: u32) {
        if self.cancelled() {
            return;
        }
        self.jobs
            .lock()
            .expect("jobs")
            .get_mut(&idx)
            .expect("job in map")
            .reading = true;
        let path = self
            .jobs
            .lock()
            .expect("jobs")
            .get(&idx)
            .expect("job in map")
            .path
            .clone();
        // Errors are never fatal (E12 §5.2): an unreadable dir becomes
        // a `skipped = 1` leaf and the walk moves on.
        let (entries, read_failed) = match fs::read_dir(&path) {
            Ok(entries) => (collect_sorted(entries), false),
            Err(_) => (Vec::new(), true),
        };
        let mut acc = ReadAcc {
            own_skipped: u32::from(read_failed),
            ..ReadAcc::default()
        };
        if read_failed {
            self.skipped_total.fetch_add(1, Ordering::Relaxed);
        }
        let ctx = ReadCtx {
            idx,
            parent_dev: unix_dev(&path),
            path: &path,
        };
        for entry in entries {
            if self.cancelled() {
                return; // job parked mid-read; the Cancelled terminal covers it
            }
            self.classify(&ctx, &mut acc, entry);
        }
        // One lock: merge self-side totals, then decide finalize vs park.
        let finalize_now = {
            let mut jobs = self.jobs.lock().expect("jobs");
            let job = jobs.get_mut(&idx).expect("job in map");
            job.reading = false;
            job.self_bytes = job.self_bytes.saturating_add(acc.self_bytes);
            job.own_files = job.own_files.saturating_add(acc.own_files);
            job.own_skipped = job.own_skipped.saturating_add(acc.own_skipped);
            job.capped_children = job.capped_children.saturating_add(acc.capped_children);
            job.linked |= acc.linked;
            job.children_dirs = job.children_dirs.saturating_add(acc.boundaries);
            // FI2: fold the pass's bounded loose-file ledger in (the job
            // is read exactly once, so this is effectively a move).
            job.direct_files =
                merge_direct_files(std::mem::take(&mut job.direct_files), acc.direct_files);
            job.pending == 0
        };
        if finalize_now {
            self.finalize(idx);
        }
        // Else: the job stays in the map, parked for the last child's
        // cascade to take over.
    }

    /// One directory entry: file/symlink accounting, child job spawn,
    /// or the mount-boundary stub (E12 §5.2).
    fn classify(&self, ctx: &ReadCtx<'_>, acc: &mut ReadAcc, entry: fs::DirEntry) {
        let name = entry.file_name().to_string_lossy().into_owned();
        // `DirEntry::metadata` is lstat semantics: symlinks stay leaves,
        // never followed (no symlink loops), and their own size counts.
        let Ok(md) = entry.metadata() else {
            acc.own_skipped += 1;
            self.skipped_total.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let file_type = md.file_type();
        if file_type.is_dir() {
            // Mount boundary: different `st_dev` → record a zero-size
            // stub, never descend (unix; other platforms lack the dev
            // compare and simply walk on).
            if boundary_hit(ctx.parent_dev, unix_dev_of(&md)) {
                self.emit_boundary(ctx.idx, &name, acc);
                return;
            }
            self.spawn_child(ctx.idx, entry.path(), acc);
        } else if file_type.is_file() || file_type.is_symlink() {
            // Fifos/sockets/devices fall through every branch: skipped
            // without ever being opened (E12 §5.2).
            self.count_file(ctx.path, &name, &md, acc);
        }
    }

    /// Spawn a child dir job unless `max_nodes` truncates it (E12
    /// §5.9: flag the owner [`NodeFlags::PARTIAL`], keep walking files).
    /// Registered in the job map + `pending` bumped under one lock
    /// before the queue push (invariant 1).
    fn spawn_child(&self, parent_idx: u32, path: PathBuf, acc: &mut ReadAcc) {
        let idx = self.next_idx.fetch_add(1, Ordering::Relaxed);
        if usize::try_from(idx).is_err() || idx as usize >= self.opts.max_nodes {
            acc.capped_children += 1;
            self.capped.store(true, Ordering::Relaxed);
            return;
        }
        let mut jobs = self.jobs.lock().expect("jobs");
        jobs.insert(idx, DirJob::new(path, parent_idx));
        jobs.get_mut(&parent_idx).expect("parent job").pending += 1;
        self.queue.lock().expect("queue").push_back(idx);
    }

    /// File/symlink accounting: dedup (opt-in), top-K heap, counters.
    fn count_file(&self, dir: &Path, name: &str, md: &fs::Metadata, acc: &mut ReadAcc) {
        let size = md.len();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // Dedup keys come from the stat we already paid for — the
            // `same-file` crate is pairwise/path-shaped, wrong here
            // (E12 §5.5). Symlinks keep their own inode and are never
            // deduped (du counts every link path).
            if self.opts.dedup_hardlinks && !md.file_type().is_symlink() {
                let duplicate = !self
                    .seen
                    .lock()
                    .expect("dedup")
                    .insert((md.dev(), md.ino()));
                if duplicate {
                    acc.linked = true;
                    return; // first path (name order) owns the size
                }
            }
        }
        if size > 0 {
            let path = dir.join(name).to_string_lossy().into_owned();
            self.top
                .lock()
                .expect("top")
                .push(size, path, self.opts.top_k);
            // FI2: the per-directory bounded loose-file ledger (same
            // zero-size exclusion as the global heap; zero-byte files
            // still count in `own_files` → the `other files` tail).
            push_direct_file(&mut acc.direct_files, name.to_owned(), size);
        }
        acc.self_bytes = acc.self_bytes.saturating_add(size);
        acc.own_files += 1;
        self.files_done.fetch_add(1, Ordering::Relaxed);
        self.bytes_seen.fetch_add(size, Ordering::Relaxed);
    }

    /// MOUNT_BOUNDARY stub: a zero-size leaf node emitted now and
    /// counted in the parent's `dir_count` at merge time (E12 §9's
    /// `/mnt/nas` row). Never queued, never descended.
    fn emit_boundary(&self, parent_idx: u32, name: &str, acc: &mut ReadAcc) {
        let idx = self.next_idx.fetch_add(1, Ordering::Relaxed);
        if usize::try_from(idx).is_err() || idx as usize >= self.opts.max_nodes {
            acc.capped_children += 1;
            self.capped.store(true, Ordering::Relaxed);
            return;
        }
        acc.boundaries += 1;
        self.dirs_done.fetch_add(1, Ordering::Relaxed);
        let node = FileNode {
            parent: parent_idx,
            name: name.to_owned(),
            size_bytes: 0,
            self_bytes: 0,
            file_count: 0,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::MOUNT_BOUNDARY,
            direct_files: Vec::new(),
            other_files_bytes: 0,
            other_files_count: 0,
        };
        let _ = self
            .tx
            .send(ScanEvent::DirFinished(DirFinished { idx, node }));
    }

    /// Fold a finished job into its [`FileNode`], emit `DirFinished`,
    /// then cascade: absorb into the parent and — when the parent's last
    /// child has landed and the parent is not still reading — continue
    /// the loop with the parent (iterative; deep trees must not
    /// recurse, E12 §5.1).
    fn finalize(&self, start_idx: u32) {
        let mut idx = start_idx;
        loop {
            let job = self.jobs.lock().expect("jobs").remove(&idx);
            let Some(job) = job else { return }; // cancelled mid-cascade
            let mut flags = NodeFlags::empty();
            if job.linked {
                flags.insert(NodeFlags::LINKED);
            }
            if job.capped_children > 0 {
                flags.insert(NodeFlags::PARTIAL);
            }
            // FI2 tail derivation: the ledger tiles `self_bytes` with the
            // other-files remainder; the tail count is the own file count
            // beyond the ledger cap (zero-size files included there).
            let ledger_bytes: u64 = job.direct_files.iter().map(|f| f.size_bytes).sum();
            let other_files_count = job.own_files.saturating_sub(job.direct_files.len() as u64);
            let node = FileNode {
                parent: job.parent_idx,
                name: job
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| job.path.to_string_lossy().into_owned()),
                size_bytes: job.self_bytes.saturating_add(job.children_bytes),
                self_bytes: job.self_bytes,
                file_count: job.own_files.saturating_add(job.children_files),
                dir_count: 1 + job.children_dirs,
                skipped: job.own_skipped.saturating_add(job.children_skipped),
                flags,
                direct_files: job.direct_files,
                other_files_bytes: job.self_bytes.saturating_sub(ledger_bytes),
                other_files_count,
            };
            self.dirs_done.fetch_add(1, Ordering::Relaxed);
            self.tick_progress();
            // Copy the cascade-relevant totals out before the node moves
            // into the event.
            let totals = (
                node.size_bytes,
                node.file_count,
                node.dir_count,
                node.skipped,
            );
            let _ = self
                .tx
                .send(ScanEvent::DirFinished(DirFinished { idx, node }));
            if job.parent_idx == ARENA_ROOT {
                return;
            }
            let parent_idx = job.parent_idx;
            let mut jobs = self.jobs.lock().expect("jobs");
            let Some(parent) = jobs.get_mut(&parent_idx) else {
                return; // cancelled mid-cascade
            };
            parent.children_bytes = parent.children_bytes.saturating_add(totals.0);
            parent.children_files = parent.children_files.saturating_add(totals.1);
            parent.children_dirs = parent.children_dirs.saturating_add(totals.2);
            parent.children_skipped = parent.children_skipped.saturating_add(totals.3);
            parent.pending = parent.pending.saturating_sub(1);
            let take_over = parent.pending == 0 && !parent.reading;
            drop(jobs);
            if !take_over {
                return; // the parent finalizes itself at merge time
            }
            idx = parent_idx;
        }
    }
}

/// One worker: drain the shared queue until empty or cancelled.
fn worker_loop(shared: &ScanShared<'_>) {
    shared.run();
}
