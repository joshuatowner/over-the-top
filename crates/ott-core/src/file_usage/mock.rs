//! FU2 deterministic mock: the E12 §9 128.0 GB contract tree, replayed
//! through the real event channel so FU4 visuals never wait on a real
//! scan (E12 §6.3 loop convention, same as E06→E07 and E09→E10).
//!
//! Contract (verified against `05_file_usage_r2` renders): root `~`,
//! 512 GB volume, **128.0 GB used** (decimal GB — §9's sum-check
//! arithmetic only works in `1e9` units: 52.3+31.0+18.4+11.4+9.6+4.2+
//! 1.1 = 128.0), 61,433 dirs / 1,284,902 files header totals, the
//! `1-SKIPPED` story (`.cache/secret` EACCES → `.cache.skipped == 1`),
//! the `/mnt/nas` [`NodeFlags::MOUNT_BOUNDARY`] stub (zero size, never
//! descended — the ledger's dashed `— NOT SCANNED` row), and the
//! hardlink twin pair (`ubuntu.iso` 4.7 GB counted twice, dedup off
//! du-style).
//!
//! **Contract-vs-sketch note (honest, per §9 itself):** the header
//! totals (61,433 dirs / 1,284,902 files) are the contract numbers the
//! r2 sheet renders; the per-row child counts (4,812 F / 311 D on
//! `Projects`, …) are the §9 row numbers. They do not sum — §9's own
//! sketch is representative, not exhaustive — so node counts are the
//! scripted contract values, not derived. Sizes and `skipped` *are*
//! derivation-consistent (`size = self + Σ children`, cascade), and
//! tests pin that. The `/mnt/nas` node name is the verbatim absolute
//! path §9/r2 display (a documented contract exception to the
//! component-only naming rule; real scans always yield components).
//!
//! **FI2 ledgers:** `Downloads` and `Videos` carry realistic bounded
//! top-`DIRECT_FILES_K` loose-file ledgers (their `ubuntu.iso` entries
//! match the top-files ledger pair); every other row's ledger is empty
//! and its loose bytes ride the `other_files_*` tail. Rows §9 gives no
//! file count for (models/datasets/…) keep `other_files_count == 0` —
//! the same scripted-counts-not-derived rule as the row counts above.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

use super::{
    DirFinished, DirectFile, FileNode, NodeFlags, ScanEvent, ScanOptions, ScanSummary, ScanWalker,
    TopFile,
};

/// Decimal GB (1e9 bytes) — the §9 contract's unit arithmetic.
pub const MOCK_GB: u64 = 1_000_000_000;

/// Decimal GB in tenths (0.1 GB steps keep the §9 literals exact).
const fn dgb(tenths: u64) -> u64 {
    tenths * 100_000_000
}

/// One scripted FI2 ledger entry: component name + decimal-GB tenths
/// (the row sizes' unit arithmetic).
fn df(name: &str, tenths: u64) -> DirectFile {
    DirectFile {
        name: name.to_owned(),
        size_bytes: dgb(tenths),
    }
}

/// The full deterministic contract replay: arena (pre-order, root at
/// index 0, siblings size-descending with the boundary stub last), the
/// bounded top-files ledger, and the terminal summary.
#[derive(Debug, Clone, PartialEq)]
pub struct MockFileUsageTree {
    /// Flat arena: `nodes[idx]` with `parent` indices already wired
    /// (parents always precede children — replay order is safe for a
    /// streaming UI accumulator).
    pub nodes: Vec<FileNode>,
    /// The §9 hardlink-twin ledger pair (dedup off: both count 4.7 GB).
    pub top_files: Vec<TopFile>,
    /// The `Done` terminal payload (r2 header: `COMPLETED`, 2.4 s scan).
    pub summary: ScanSummary,
}

/// One scripted arena row (see the module doc for the contract rules).
struct Row {
    name: &'static str,
    parent: Option<usize>,
    size_bytes: u64,
    self_bytes: u64,
    file_count: u64,
    dir_count: u64,
    skipped: u32,
    flags: NodeFlags,
    /// FI2 bounded loose-file ledger, size-descending with a name
    /// tie-break; empty = no scripted ledger (loose bytes ride the
    /// `other_files_*` tail, derived at build time).
    direct_files: Vec<DirectFile>,
}

/// The §9 tree as a flat row table (pre-order). Split across three
/// builders for the workspace 80-line function lint; concatenation
/// order *is* the arena order.
fn rows() -> Vec<Row> {
    let mut rows = rows_root_and_projects();
    rows.extend(rows_mid());
    rows.extend(rows_tail());
    rows
}

/// Root and the Projects branch (arena indices 0–4).
fn rows_root_and_projects() -> Vec<Row> {
    vec![
        Row {
            name: "~",
            parent: None,
            size_bytes: dgb(1280),
            self_bytes: 0,
            file_count: 1_284_902, // §9 header contract
            dir_count: 61_433,     // §9 header contract (self-inclusive)
            skipped: 1,            // cascaded from `.cache/secret`
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "Projects",
            parent: Some(0),
            size_bytes: dgb(523),
            self_bytes: 0, // all inside models/datasets/over-the-top
            file_count: 4_812,
            dir_count: 311,
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "models",
            parent: Some(1),
            size_bytes: dgb(317),
            self_bytes: dgb(317),
            file_count: 0, // §9 gives no row counts for the Projects
            dir_count: 1,  // children — sizes only (r2 ring-2 grammar)
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "datasets",
            parent: Some(1),
            size_bytes: dgb(185),
            self_bytes: dgb(185),
            file_count: 0,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "over-the-top",
            parent: Some(1),
            size_bytes: dgb(21),
            self_bytes: dgb(21),
            file_count: 0,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
    ]
}

/// Videos, `.cache`, and the `.cache/secret` skip story (arena indices
/// 5–7 — the r2 `1 SKIPPED` chip seed).
fn rows_mid() -> Vec<Row> {
    vec![
        Row {
            name: "Videos",
            parent: Some(0),
            size_bytes: dgb(310),
            self_bytes: dgb(310),
            file_count: 142,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            // FI2: 8 loose files = the full ledger cap; Σ 27.7 GB, so the
            // 3.3 GB / 134-file remainder rides the tail. The `ubuntu.iso`
            // entry matches the top-files ledger pair (dedup off).
            direct_files: vec![
                df("keynote-4k.mov", 62),
                df("footage-broll.mkv", 58),
                df("interview-master.mov", 49),
                df("ubuntu.iso", 47),
                df("outtakes.mp4", 23),
                df("screenrec-2026-11.mp4", 18),
                df("timelapse-harbor.mkv", 11),
                df("wedding-cut.mp4", 9),
            ],
        },
        Row {
            name: ".cache",
            parent: Some(0),
            size_bytes: dgb(184),
            self_bytes: dgb(184),
            file_count: 210_331,
            dir_count: 2, // self + secret
            skipped: 1,   // the r2 `1 SKIPPED` chip
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "secret",
            parent: Some(6),
            size_bytes: 0, // EACCES — never read
            self_bytes: 0,
            file_count: 0,
            dir_count: 1,
            skipped: 1, // the seed error
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
    ]
}

/// The remaining root children (arena indices 8–12): the misc bucket,
/// Downloads, Pictures, Music, and the `/mnt/nas` boundary stub.
fn rows_tail() -> Vec<Row> {
    vec![
        Row {
            name: "misc",
            parent: Some(0),
            size_bytes: dgb(114),
            self_bytes: dgb(114),
            file_count: 0, // r2 renders `—` (no row count in §9)
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "Downloads",
            parent: Some(0),
            size_bytes: dgb(96),
            self_bytes: dgb(96),
            file_count: 1_204,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            // FI2: 5 loose files (under the cap); Σ 9.5 GB, so the 0.1 GB
            // / 1,199-file remainder rides the tail. The `ubuntu.iso`
            // entry matches the top-files ledger pair (dedup off).
            direct_files: vec![
                df("ubuntu.iso", 47),
                df("fedora-workstation-live.iso", 22),
                df("archlinux-live.iso", 13),
                df("davinci-resolve.deb", 9),
                df("godot-4.3-stable.zip", 4),
            ],
        },
        Row {
            name: "Pictures",
            parent: Some(0),
            size_bytes: dgb(42),
            self_bytes: dgb(42),
            file_count: 8_913,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "Music",
            parent: Some(0),
            size_bytes: dgb(11),
            self_bytes: dgb(11),
            file_count: 0, // r2 renders `—`
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::empty(),
            direct_files: Vec::new(),
        },
        Row {
            name: "/mnt/nas",
            parent: Some(0),
            size_bytes: 0, // MOUNT_BOUNDARY — not descended (§9)
            self_bytes: 0,
            file_count: 0,
            dir_count: 1,
            skipped: 0,
            flags: NodeFlags::MOUNT_BOUNDARY,
            direct_files: Vec::new(),
        },
    ]
}

/// Build the deterministic §9 contract tree (pure; no filesystem).
pub fn mock_file_usage_tree() -> MockFileUsageTree {
    let rows = rows();
    let nodes: Vec<FileNode> = rows
        .iter()
        .map(|row| {
            // FI2 tail derivation: the ledger tiles `self_bytes`, the
            // remainder is the other-files tail. Rows with no loose bytes
            // (or no §9 file count) keep the tail count at 0 — the
            // scripted-counts rule from the module doc.
            let ledger_bytes: u64 = row.direct_files.iter().map(|f| f.size_bytes).sum();
            let other_files_count = if row.self_bytes == 0 {
                0
            } else {
                row.file_count.saturating_sub(row.direct_files.len() as u64)
            };
            FileNode {
                parent: row.parent.map_or(u32::MAX, |p| p as u32),
                name: row.name.to_owned(),
                size_bytes: row.size_bytes,
                self_bytes: row.self_bytes,
                file_count: row.file_count,
                dir_count: row.dir_count,
                skipped: row.skipped,
                flags: row.flags,
                direct_files: row.direct_files.clone(),
                other_files_bytes: row.self_bytes.saturating_sub(ledger_bytes),
                other_files_count,
            }
        })
        .collect();
    let top_files = vec![
        TopFile {
            path: "~/Downloads/ubuntu.iso".to_owned(),
            size_bytes: dgb(47),
        },
        TopFile {
            path: "~/Videos/ubuntu.iso".to_owned(),
            size_bytes: dgb(47),
        },
    ];
    MockFileUsageTree {
        nodes,
        summary: ScanSummary {
            root: PathBuf::from("~"),
            total_bytes: dgb(1280),
            total_files: 1_284_902,
            total_dirs: 61_433,
            skipped_dirs: 1,
            elapsed: Duration::from_millis(2_400), // r2: `2.4 S SCAN`
            cancelled: false,
            capped: false,
            complete: true,
            top_files: top_files.clone(),
        },
        top_files,
    }
}

/// The deterministic mock as a [`ScanWalker`]: replays the §9 arena in
/// pre-order over the real event channel (parents before children, so a
/// streaming accumulator never buffers), then `Done`. Cancelling before
/// or during the replay yields `Cancelled` with the partial arena — the
/// FU4 banner/`SCANNING`-state test seam.
#[derive(Debug, Default, Clone, Copy)]
pub struct MockFileUsage;

impl ScanWalker for MockFileUsage {
    fn walk(
        &self,
        _root: &std::path::Path,
        _options: &ScanOptions,
        tx: &SyncSender<ScanEvent>,
        cancel: &AtomicBool,
    ) {
        let tree = mock_file_usage_tree();
        for (idx, node) in tree.nodes.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                let mut summary = tree.summary.clone();
                summary.cancelled = true;
                summary.complete = false;
                let _ = tx.send(ScanEvent::Cancelled(summary));
                return;
            }
            let _ = tx.send(ScanEvent::DirFinished(DirFinished {
                idx: idx as u32,
                node: node.clone(),
            }));
        }
        let _ = tx.send(ScanEvent::Done(tree.summary));
    }
}
