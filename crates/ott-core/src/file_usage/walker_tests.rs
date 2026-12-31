//! FU2 walker-seam & lifecycle tests: cancellation through the
//! `ScanWalker` trait (deterministic `GateWalker` — no racing a real
//! walk), the RAII drop-cancel contract (E12 §5.4), and the iterative
//! finalize cascade on a deep chain (E12 §5.1).

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::testutil::{scan, FixtureRoot};
use super::{
    DirFinished, FileNode, NodeFlags, Progress, ScanEvent, ScanJob, ScanOptions, ScanSummary,
    ScanWalker, ARENA_ROOT,
};

/// Deterministic cancel-seam walker: emits one `Progress` + one
/// `DirFinished`, then holds the "scan" open until cancellation — the
/// E12 §5.4 bounded-latency contract, testable without racing a real
/// walk. `observed` records that the walker saw the cancel flag (the
/// RAII drop test).
struct GateWalker {
    observed: Arc<AtomicBool>,
}

impl ScanWalker for GateWalker {
    fn walk(
        &self,
        _root: &Path,
        _options: &ScanOptions,
        tx: &SyncSender<ScanEvent>,
        cancel: &AtomicBool,
    ) {
        let _ = tx.send(ScanEvent::Progress(Progress {
            dirs_done: 1,
            files_done: 1,
            bytes_seen: 42,
            dirs_per_sec: 0,
        }));
        let _ = tx.send(ScanEvent::DirFinished(DirFinished {
            idx: 0,
            node: FileNode {
                parent: ARENA_ROOT,
                name: "gate".to_owned(),
                size_bytes: 42,
                self_bytes: 42,
                file_count: 1,
                dir_count: 1,
                skipped: 0,
                flags: NodeFlags::empty(),
                direct_files: vec![super::DirectFile {
                    name: "gate.txt".to_owned(),
                    size_bytes: 42,
                }],
                other_files_bytes: 0,
                other_files_count: 0,
            },
        }));
        while !cancel.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        self.observed.store(true, Ordering::SeqCst);
        let mut summary = ScanSummary {
            root: "~".into(),
            total_bytes: 42,
            total_files: 1,
            total_dirs: 1,
            skipped_dirs: 0,
            elapsed: Duration::ZERO,
            cancelled: false,
            capped: false,
            complete: true,
            top_files: vec![],
        };
        summary.cancelled = true;
        summary.complete = false;
        let _ = tx.send(ScanEvent::Cancelled(summary));
    }
}

#[test]
fn cancel_stops_the_walk_with_a_partial_summary() {
    let fx = FixtureRoot::new("gate");
    let job = ScanJob::start_with(
        GateWalker {
            observed: Arc::new(AtomicBool::new(false)),
        },
        fx.root(),
        ScanOptions::default(),
    );
    // Wait for the scripted events (Progress proves the lossy channel
    // half works), then cancel mid-"scan".
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut saw_dir = false;
    let mut saw_progress = false;
    while !(saw_dir && saw_progress) {
        match job.try_recv() {
            Some(ScanEvent::DirFinished(_)) => saw_dir = true,
            Some(ScanEvent::Progress(_)) => saw_progress = true,
            _ => {
                assert!(Instant::now() < deadline, "gate walker emitted nothing");
                std::thread::yield_now();
            }
        }
    }
    job.cancel();
    let summary = job.wait().expect("cancelled scan yields a summary");
    assert!(summary.cancelled && !summary.complete);
}

#[test]
fn dropping_the_job_cancels_the_walker() {
    let fx = FixtureRoot::new("drop");
    let observed = Arc::new(AtomicBool::new(false));
    let job = ScanJob::start_with(
        GateWalker {
            observed: Arc::clone(&observed),
        },
        fx.root(),
        ScanOptions::default(),
    );
    drop(job); // RAII cancel (E12 §5.4): no thread killing, no leaks.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !observed.load(Ordering::SeqCst) {
        assert!(
            Instant::now() < deadline,
            "dropped job did not cancel the walker"
        );
        std::thread::yield_now();
    }
}

#[test]
fn deep_chain_finalizes_iteratively() {
    // PATH_MAX-bounded single-child chain: the finalize cascade is
    // iterative (E12 §5.1 arena rationale) and totals must tile exactly.
    // The depth adapts to the platform PATH_MAX budget (Linux 4096 →
    // ~800, macOS 1024 → ~180): every level appends a worst-case
    // `d799`-style segment (4 chars + `/` separator = 5 bytes), and the
    // fixture-root length + a safety margin come off the top.
    #[cfg(target_os = "macos")]
    const PATH_MAX: usize = 1024;
    #[cfg(not(target_os = "macos"))]
    const PATH_MAX: usize = 4096;

    let fx = FixtureRoot::new("deep");
    const SEGMENT_MAX: usize = 5; // worst case `d799` + `/`
    let root_len = fx.root().as_os_str().len();
    let depth = (PATH_MAX.saturating_sub(root_len + 16) / SEGMENT_MAX).clamp(64, 800);

    let mut path = fx.root().to_path_buf();
    for i in 0..depth {
        path = path.join(format!("d{i}"));
        fs::create_dir(&path).expect("mkdir chain");
    }
    fs::write(path.join("leaf.txt"), [0u8; 7]).expect("write leaf");
    let (_, summary) = scan(fx.root(), &ScanOptions::default());
    assert_eq!(summary.total_dirs, depth as u64 + 1);
    assert_eq!(summary.total_files, 1);
    assert_eq!(summary.total_bytes, 7);
    assert!(summary.complete);
}
