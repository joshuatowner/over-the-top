//! FU2: streaming file-usage scanner — "where did the space go?" (E12).
//!
//! Contract per `05_file_usage/FEASIBILITY.md` §5 and the FU1 audit
//! (`impl_refs/FILE_USAGE_OSS.md` §3):
//!
//! - **Zero shell, zero new crates:** hand-rolled `std::fs` walk over a
//!   `std::thread::scope` worker pool with a bounded `sync_channel`
//!   (cap 4096) and `Arc<AtomicBool>` cancellation (E12 §5.4: granularity
//!   = one directory, RAII cancel on job drop). `jwalk` is archived and
//!   `walkdir` drags `same-file` — FU1 §3 rejects both; `workers: 1` is
//!   the serial/HDD path through the same code.
//! - **One stat per entry** is the whole cost (E12 §3): `DirEntry`
//!   `d_type` filters fifos/sockets/devices without a stat; symlinks are
//!   lstat-sized leaves and are never followed (no symlink loops).
//! - **Flat arena, not a nested tree** (E12 §5.1): [`FileNode`] records
//!   are streamed as [`ScanEvent::DirFinished`] over the channel; the UI
//!   accumulates them (at most one arena pass per repaint, 30 Hz).
//!   Files are never nodes — only the bounded top-K heap
//!   ([`ScanSummary::top_files`], E12 §5.7) and each dir's bounded
//!   largest-loose-file ledger ([`FileNode::direct_files`], FI2)
//!   materialize files.
//! - **Mount boundary:** a child dir whose `st_dev` differs from the
//!   parent's is flagged [`NodeFlags::MOUNT_BOUNDARY`] and not descended
//!   (E12 §5.2). Dedup is opt-in via a hand-rolled `(dev, ino)` HashSet
//!   (E12 §5.5 — the `same-file` crate is pairwise/path-shaped, wrong
//!   for streaming; du-style count-per-path stays the default).
//! - **Errors are never fatal:** a failed `read_dir`/stat counts as
//!   `skipped` on the owning dir and cascades to ancestors; the scan
//!   always reaches a terminal event (Baobab/QDirStat behavior).
//! - **Caps:** `max_nodes` truncates the deepest level with a
//!   [`NodeFlags::PARTIAL`] flag instead of OOM-killing the dashboard
//!   (E12 §5.9); `recommended_workers` auto-degrades rotational roots
//!   to serial via the DD1 `queue/rotational` parse (E12 §3).
//! - **Deterministic mock** ([`MockFileUsage`], [`mock_file_usage_tree`]):
//!   the E12 §9 128.0 GB contract tree (incl. `1-SKIPPED` `.cache/secret`
//!   and the `/mnt/nas` [`NodeFlags::MOUNT_BOUNDARY`] stub) replayed
//!   through the same event channel — FU4 visuals never wait on a real
//!   scan. `ott-core` stays UI-free: no egui, no `String` paths beyond
//!   component names and the bounded top-K ledger.

mod job;
pub mod layout;
mod mock;
mod probe;
mod scanner;
mod state;

pub use job::ScanJob;
pub use layout::{
    nested_treemap, squarified_treemap, sunburst_ring_radii, sunburst_rings, sunburst_spans,
    NestedGroup, NestedOpts, NestedTile, Rect, SunburstArc, SunburstRing,
};
pub use mock::{mock_file_usage_tree, MockFileUsage, MockFileUsageTree, MOCK_GB};
pub use probe::recommended_workers;
pub use scanner::PoolWalker;

/// Parent-index sentinel for the arena root (E12 §5.1: `u32::MAX`).
pub const ARENA_ROOT: u32 = u32::MAX;

/// Bounded event-channel capacity (E12 §5.3): `DirFinished` is lossless
/// (the scanner parks on `send` when full), `Progress` is lossy
/// (`try_send`, dropped when full).
pub const CHANNEL_CAP: usize = 4096;

/// Per-directory loose-file ledger cap (FI2): the largest `K` direct
/// files each [`FileNode`] tracks by name + size; every other loose file
/// rolls into the `other_files_*` tail. Bounded memory by construction:
/// `≤ K` entries per arena node, zero-size files never enter the ledger
/// (same rule as the global top-K heap).
pub const DIRECT_FILES_K: usize = 8;

/// Per-directory flags (E12 §5.1/§5.2/§5.9). Hand-rolled bitflags —
/// no `bitflags` crate (zero-new-crake bias).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NodeFlags(u32);

impl NodeFlags {
    /// Child lives on a different filesystem — recorded, not descended.
    pub const MOUNT_BOUNDARY: Self = Self(1);
    /// A hardlink duplicate was zeroed by dedup (E12 §5.5, opt-in).
    pub const LINKED: Self = Self(2);
    /// `max_nodes` truncated children below this node (E12 §5.9).
    pub const PARTIAL: Self = Self(4);

    /// No flags set.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Whether every flag in `other` is set in `self`.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Set every flag in `other`.
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Raw bits (stable for snapshots/tests).
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// One directory record of the scan arena (E12 §5.1).
///
/// Streaming contract: exactly one [`ScanEvent::DirFinished`] per node,
/// emitted once the node's whole subtree has finished; the UI appends
/// nodes to its arena by [`DirFinished::idx`]. `dir_count`/`file_count`
/// are **subtree totals inclusive of this node's own direct contents**
/// (`dir_count` counts this node itself); `self_bytes` is the only
/// direct measure (files directly inside). `size_bytes` is inclusive of
/// descendants; `size_bytes == self_bytes + Σ child size_bytes`.
///
/// `Default` is the all-zero record (used by UI test fixtures and the
/// out-of-order-arena placeholder); the scanner always fills every field
/// explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileNode {
    /// Parent arena index; [`ARENA_ROOT`] for the root.
    pub parent: u32,
    /// Component name only (paths are reconstructed on demand).
    pub name: String,
    /// Inclusive subtree size in bytes (apparent size, du-style).
    pub size_bytes: u64,
    /// Bytes of files directly inside this directory.
    pub self_bytes: u64,
    /// Files in the subtree (inclusive; files are never arena nodes).
    pub file_count: u64,
    /// Directories in the subtree, this node included.
    pub dir_count: u64,
    /// Permission/other errors inside this subtree (the node's own
    /// unreadable entries plus every descendant's) — the `1-SKIPPED`
    /// chip source (E12 §9).
    pub skipped: u32,
    /// [`NodeFlags::MOUNT_BOUNDARY`] / `LINKED` / `PARTIAL`.
    pub flags: NodeFlags,
    /// Bounded top-[`DIRECT_FILES_K`] largest files directly inside this
    /// directory (FI2), size-descending with a name tie-break — the
    /// loose-file story that tiles alongside the subdirectories. Zero-size
    /// files never enter the ledger (same rule as the global top-K heap).
    pub direct_files: Vec<DirectFile>,
    /// Bytes of the direct files that did not make the ledger
    /// (`self_bytes` minus the ledger sum): the `<N> other files` tail's
    /// area (FI2/FI3). Invariant: `Σ direct_files + other_files_bytes ==
    /// self_bytes`.
    pub other_files_bytes: u64,
    /// Direct files beyond the ledger cap (own file count minus
    /// `direct_files.len()`) — the tail's `<N>` (FI2/FI3). Zero-size files
    /// count here even though they never enter the ledger.
    pub other_files_count: u64,
}

/// One entry of a directory's bounded largest-loose-file ledger (FI2):
/// the per-dir counterpart of [`TopFile`]. Component name only (paths are
/// reconstructed on demand, the [`FileNode::name`] rule); the size is the
/// same lstat measure the scanner accounts (`md.len()`, symlinks
/// included as leaves).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectFile {
    /// Component name of the file.
    pub name: String,
    /// Apparent size in bytes.
    pub size_bytes: u64,
}

/// Lossless per-directory completion event (E12 §5.2/§5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirFinished {
    /// Arena index (0 = root; children get indices in sorted-name
    /// order, independent of completion order).
    pub idx: u32,
    /// The finished node (subtree-complete: `size_bytes` includes all
    /// descendants).
    pub node: FileNode,
}

/// Lossy throttled progress tick (E12 §5.3/§5.6): `try_send`, ≤8/s.
/// `dirs_per_sec` is a 2 s moving average (0 = too early to know).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Directories fully finished so far.
    pub dirs_done: u64,
    /// Files counted so far.
    pub files_done: u64,
    /// File bytes counted so far.
    pub bytes_seen: u64,
    /// Moving-average completion rate (dirs/s, 0 = unknown).
    pub dirs_per_sec: u64,
}

/// Terminal scan payloads (E12 §5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanSummary {
    /// Scan root as given.
    pub root: std::path::PathBuf,
    /// Total bytes (root inclusive size; dedup-zeroed links excluded).
    pub total_bytes: u64,
    /// Total files counted (root `file_count`).
    pub total_files: u64,
    /// Total directory nodes, root included.
    pub total_dirs: u64,
    /// Errors inside the whole tree (root `skipped`).
    pub skipped_dirs: u32,
    /// Wall time from `ScanJob::start` to the terminal event.
    pub elapsed: std::time::Duration,
    /// Whether [`ScanEvent::Cancelled`] fired (user cancel / job drop).
    pub cancelled: bool,
    /// Whether `max_nodes` truncated the walk (E12 §5.9 — the
    /// "summary says partial" contract; `complete` is then `false`).
    pub capped: bool,
    /// `!cancelled && !capped` — a complete, uncapped walk.
    pub complete: bool,
    /// Bounded top-K largest files, size-descending (E12 §5.7; `K` =
    /// [`ScanOptions::top_k`], never more per-file nodes than this).
    pub top_files: Vec<TopFile>,
}

/// One entry of the bounded largest-files ledger (E12 §5.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopFile {
    /// Full path of the file.
    pub path: String,
    /// Apparent size in bytes.
    pub size_bytes: u64,
}

/// Streaming scan event (E12 §5.3). The UI drains with `try_recv` per
/// frame; exactly one terminal event
/// ([`ScanEvent::Done`] / [`ScanEvent::Cancelled`] / [`ScanEvent::Failed`])
/// closes every scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanEvent {
    /// A directory subtree finished (lossless, `send`).
    DirFinished(DirFinished),
    /// Throttled progress tick (lossy, `try_send`).
    Progress(Progress),
    /// Walk finished; `summary.complete` tells complete vs capped.
    Done(ScanSummary),
    /// Cancelled (user `cancel()` or job drop); partial arena.
    Cancelled(ScanSummary),
    /// Unrecoverable (e.g. the root is unreadable); per-entry errors
    /// are *never* fatal — they degrade to `skipped` instead.
    Failed {
        /// Human-readable reason.
        reason: String,
    },
}

/// Scanner knobs (E12 §5.5/§5.7/§5.9). [`ScanOptions::default`] is the
/// du-style contract: parallel, dedup off, 2 M node cap, top-64 heap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOptions {
    /// Worker threads; `1` is the serial/HDD path (same code).
    /// Default: `available_parallelism` (fallback 4).
    pub workers: usize,
    /// Opt-in `(dev, ino)` hardlink dedup (E12 §5.5): first path (name
    /// order) owns the size, later twins are zeroed and flag their
    /// owning dir [`NodeFlags::LINKED`]. Default `false` (du-style
    /// count-per-path). Unix-only — no std file-index elsewhere.
    pub dedup_hardlinks: bool,
    /// Directory-node cap; exceeding it truncates the deepest level and
    /// flags affected dirs [`NodeFlags::PARTIAL`] (E12 §5.9).
    /// Default 2_000_000.
    pub max_nodes: usize,
    /// Largest-files heap capacity (E12 §5.7). Default 64.
    pub top_k: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        let workers = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(4)
            .clamp(1, 64);
        Self {
            workers,
            dedup_hardlinks: false,
            max_nodes: 2_000_000,
            top_k: 64,
        }
    }
}

/// The walker seam (FU1 §3): the pool scanner is one implementation;
/// `dua-core` (the jwalk successor) or the deterministic mock can slot
/// in without touching the job handle or the UI contract.
pub trait ScanWalker: Send {
    /// Walk `root`, streaming events into `tx` and honoring `cancel`
    /// (checked per directory, E12 §5.4). Must send exactly one
    /// terminal event ([`ScanEvent::Done`]/`Cancelled`/`Failed`) before
    /// returning; blocking `send` for `DirFinished`, `try_send` for
    /// `Progress` (the `SyncSender` half of the bounded std channel).
    fn walk(
        &self,
        root: &std::path::Path,
        options: &ScanOptions,
        tx: &std::sync::mpsc::SyncSender<ScanEvent>,
        cancel: &std::sync::atomic::AtomicBool,
    );
}

#[cfg(test)]
mod scanner_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod testutil;
#[cfg(test)]
mod walker_tests;
