//! FU2 fixture-tree integration tests (FS contracts): real `std::fs`
//! trees under a unique temp root pin the E12 §5 behaviour the unit
//! tests can't reach — aggregation totals, hardlink dedup ownership,
//! symlink lstat leaves, never-fatal skipped dirs, the `max_nodes`
//! PARTIAL cap, the top-K heap, and `workers: 1` == parallel. Fixture
//! helpers live in `testutil`; cancellation/lifecycle through the
//! `ScanWalker` seam lives in `walker_tests`.

// `fs` is used only by the unix-gated fixture tests below (PK4).
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use super::testutil::{drain, node_named, root_node, scan, FixtureRoot};
use super::{NodeFlags, ScanJob, ScanOptions};

/// The shared basic fixture: `a.txt` + `sub1/b.txt` + `sub2/{c,d}.txt`.
fn basic_fixture() -> FixtureRoot {
    let fx = FixtureRoot::new("basic");
    fx.file("a.txt", 1000);
    fx.dir("sub1");
    fx.file("sub1/b.txt", 2000);
    fx.dir("sub2");
    fx.file("sub2/c.txt", 3000);
    fx.file("sub2/d.txt", 500);
    fx
}

#[test]
fn basic_scan_summary_contract() {
    let fx = basic_fixture();
    let (dirs, summary) = scan(fx.root(), &ScanOptions::default());
    assert_eq!(summary.total_bytes, 6500);
    assert_eq!(summary.total_files, 4);
    assert_eq!(summary.total_dirs, 3);
    assert!(summary.complete);
    assert!(!summary.cancelled);
    assert!(!summary.capped);
    assert_eq!(summary.root, fx.root().to_path_buf());
    assert_eq!(summary.skipped_dirs, 0);
    assert_eq!(summary.top_files.len(), 4, "top_k 64 > file count");
    // Root: self = direct files, inclusive = everything.
    let root = root_node(&dirs);
    assert_eq!(root.self_bytes, 1000);
    assert_eq!(root.size_bytes, 6500);
    assert_eq!(root.file_count, 4);
    assert_eq!(root.dir_count, 3);
}

#[test]
fn basic_scan_children_tile_and_sort_by_name() {
    let fx = basic_fixture();
    let (dirs, _) = scan(fx.root(), &ScanOptions::default());
    // sub2 tiles c+d.
    let sub2 = node_named(&dirs, "sub2");
    assert_eq!(sub2.size_bytes, 3500);
    assert_eq!(sub2.self_bytes, 3500);
    assert_eq!(sub2.file_count, 2);
    assert_eq!(node_named(&dirs, "sub1").size_bytes, 2000);
    // Children get name-sorted arena indices (sub1=1, sub2=2).
    let idx_of = |name: &str| dirs.iter().find(|d| d.node.name == name).expect("node").idx;
    assert_eq!(idx_of("sub1"), 1);
    assert_eq!(idx_of("sub2"), 2);
}

#[test]
fn serial_workers_one_matches_parallel() {
    let fx = FixtureRoot::new("serial");
    for d in 0..8 {
        fx.dir(&format!("d{d}"));
        for f in 0..8 {
            fx.file(&format!("d{d}/f{f}.txt"), 100 + f as usize * d);
        }
    }
    let serial_opts = ScanOptions {
        workers: 1,
        ..Default::default()
    };
    let parallel_opts = ScanOptions {
        workers: 8,
        ..Default::default()
    };
    let (serial_dirs, serial) = scan(fx.root(), &serial_opts);
    let (par_dirs, par) = scan(fx.root(), &parallel_opts);
    assert_eq!(serial.total_bytes, par.total_bytes);
    assert_eq!(serial.total_files, par.total_files);
    assert_eq!(serial.total_dirs, par.total_dirs);
    // Name-sorted indices make the whole arena deterministic.
    let triples = |ds: &[super::DirFinished]| {
        let mut v: Vec<(u32, String, u64, u32)> = ds
            .iter()
            .map(|d| {
                (
                    d.idx,
                    d.node.name.clone(),
                    d.node.size_bytes,
                    d.node.skipped,
                )
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(triples(&serial_dirs), triples(&par_dirs));
    // Σ_d Σ_f (100 + f·d) = 8·800 + 28·28 = 7184.
    assert_eq!(serial.total_bytes, 7184);
}

#[test]
fn hardlinks_dedup_off_count_per_path() {
    let fx = FixtureRoot::new("hl_off");
    fx.file("original.iso", 5000);
    fx.hardlink("original.iso", "twin.iso");
    let (dirs, summary) = scan(fx.root(), &ScanOptions::default());
    assert_eq!(summary.total_bytes, 10_000, "du-style: both paths count");
    assert_eq!(summary.total_files, 2);
    assert!(
        dirs.iter()
            .all(|d| !d.node.flags.contains(NodeFlags::LINKED)),
        "no LINKED flag with dedup off"
    );
}

/// Dedup ON: the first path owns, the twin zeroes — the `(dev, ino)`
/// dedup is a unix-only feature (no std file-index on Windows; it
/// honestly stays off there, `state.rs`), so this contract is unix-gated
/// to match the implementation (PK4).
#[cfg(unix)]
#[test]
fn hardlinks_dedup_on_first_path_owns() {
    let fx = FixtureRoot::new("hl_on");
    fx.file("original.iso", 5000);
    fx.hardlink("original.iso", "twin.iso");
    let opts = ScanOptions {
        dedup_hardlinks: true,
        ..Default::default()
    };
    let (dirs, summary) = scan(fx.root(), &opts);
    assert_eq!(summary.total_bytes, 5000, "twin zeroed");
    assert_eq!(summary.total_files, 1);
    // Name order: `original.iso` owns, the twin flags the owner LINKED.
    assert!(root_node(&dirs).flags.contains(NodeFlags::LINKED));
    // Top-K never sees the zeroed twin.
    assert_eq!(summary.top_files.len(), 1);
    assert!(summary.top_files[0].path.ends_with("original.iso"));
}

/// Symlink leaves are lstat-only, never followed — POSIX-only fixture
/// (symlink creation on Windows needs privileges; PK4).
#[cfg(unix)]
#[test]
fn symlinks_are_lstat_leaves_never_followed() {
    let fx = FixtureRoot::new("symlink");
    fx.dir("target");
    fx.file("target/inner.txt", 999);
    fx.file("plain.txt", 111);
    fx.symlink("target", "link_dir");
    fx.symlink("plain.txt", "link_file");
    let (dirs, summary) = scan(fx.root(), &ScanOptions::default());
    // inner.txt + plain.txt + both symlink leaves = 4 files; a
    // symlinked dir is NOT descended (root + target only).
    assert_eq!(summary.total_files, 4);
    assert_eq!(summary.total_dirs, 2, "root + target only");
    assert_eq!(node_named(&dirs, "target").size_bytes, 999);
    // Symlink leaves are files (never arena nodes): their lstat sizes
    // (the target-string length, POSIX) land in the root's self_bytes.
    let lstat_dir = fs::symlink_metadata(fx.root().join("link_dir")).expect("lstat link_dir");
    let lstat_file = fs::symlink_metadata(fx.root().join("link_file")).expect("lstat link_file");
    assert_eq!(
        root_node(&dirs).self_bytes,
        111 + lstat_dir.len() + lstat_file.len()
    );
    assert!(dirs.iter().all(|d| d.node.name != "link_dir"));
    assert!(summary
        .top_files
        .iter()
        .any(|t| t.path.ends_with("link_dir")));
}

/// Unix permission-bit concept (chmod 000 lock-up); the Windows port has
/// no equivalent ACL fixture yet — PK4.
#[cfg(unix)]
#[test]
fn unreadable_dir_is_skipped_never_fatal() {
    let fx = FixtureRoot::new("skipped");
    fx.file("a.txt", 100);
    let locked = fx.dir("locked");
    fx.file("locked/b.txt", 200);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o0)).expect("chmod 000");
    // Self-guard: root ignores permission bits — the fixture would not
    // exercise the error path, so pin nothing in that case.
    if fs::read_dir(&locked).is_ok() {
        return;
    }
    let (dirs, _, summary) = drain(&ScanJob::start(fx.root(), ScanOptions::default()));
    assert_eq!(summary.skipped_dirs, 1, "Done, not Failed (E12 §5.2)");
    assert!(summary.complete);
    let locked_node = node_named(&dirs, "locked");
    assert_eq!(locked_node.skipped, 1);
    assert_eq!(locked_node.size_bytes, 0);
    // The error cascades to the owner (the r2 `1 SKIPPED` chip story).
    assert_eq!(root_node(&dirs).skipped, 1);
    assert_eq!(root_node(&dirs).size_bytes, 100);
    assert_eq!(summary.total_files, 1);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("restore");
}

#[test]
fn max_nodes_truncates_with_partial_flag() {
    let fx = FixtureRoot::new("cap");
    for i in 0..5 {
        fx.file(&format!("sub{i}/f.txt"), 10);
    }
    // Root + two children fit; the rest truncate.
    let opts = ScanOptions {
        max_nodes: 3,
        ..Default::default()
    };
    let (dirs, _, summary) = drain(&ScanJob::start(fx.root(), opts));
    assert!(
        summary.capped && !summary.complete,
        "E12 §5.9 partial story"
    );
    assert!(!summary.cancelled);
    // Name-sorted: sub0/sub1 spawn, sub2..sub4 truncate.
    assert_eq!(summary.total_dirs, 3);
    assert_eq!(
        summary.total_files, 2,
        "files inside spawned children count"
    );
    assert_eq!(summary.total_bytes, 20);
    assert!(
        root_node(&dirs).flags.contains(NodeFlags::PARTIAL),
        "the truncating owner is flagged"
    );
    assert_eq!(node_named(&dirs, "sub0").size_bytes, 10);
    assert!(dirs.iter().all(|d| d.idx < 3), "cap truncates at idx 3");
    assert!(dirs.iter().find(|d| d.node.name == "sub2").is_none());
}

#[test]
fn top_k_heap_keeps_the_largest_files() {
    let fx = FixtureRoot::new("topk");
    fx.file("tiny.txt", 50);
    fx.file("small.txt", 100);
    fx.file("mid.txt", 300);
    fx.file("big.txt", 500);
    let opts = ScanOptions {
        top_k: 2,
        ..Default::default()
    };
    let (_, summary) = scan(fx.root(), &opts);
    assert_eq!(summary.top_files.len(), 2);
    assert_eq!(summary.top_files[0].size_bytes, 500);
    assert_eq!(summary.top_files[1].size_bytes, 300);
    assert!(summary.top_files[0].path.ends_with("big.txt"));
    assert!(summary.top_files[1].path.ends_with("mid.txt"));
    // Zero cap → no ledger at all.
    let opts = ScanOptions {
        top_k: 0,
        ..Default::default()
    };
    let (_, summary) = scan(fx.root(), &opts);
    assert!(summary.top_files.is_empty());
}

/// FI2: the per-directory loose-file ledger is the bounded top-K by
/// size (name tie-break), the tail stays area- and count-honest (the
/// zero-byte file counts in the tail, never in the ledger), and the
/// whole ledger is worker-order deterministic.
#[test]
fn direct_file_ledger_is_bounded_top_k_with_an_honest_tail() {
    let fx = FixtureRoot::new("direct");
    // 11 distinct-size loose files + one zero-byte file at the root,
    // plus one file inside a subdir (root own ≠ subtree count).
    let sizes = [
        9000, 8000, 7000, 6000, 5000, 4000, 3000, 2000, 1000, 900, 800,
    ];
    for (i, size) in sizes.iter().enumerate() {
        fx.file(&format!("f{i:02}.txt"), *size);
    }
    fx.file("zero.txt", 0);
    fx.dir("sub");
    fx.file("sub/inner.bin", 4000);
    let (dirs, _) = scan(fx.root(), &ScanOptions::default());
    let root = root_node(&dirs);
    // Ledger: the top 8 by size, size-descending.
    assert_eq!(root.direct_files.len(), super::DIRECT_FILES_K);
    let ledger_sizes: Vec<u64> = root.direct_files.iter().map(|f| f.size_bytes).collect();
    assert_eq!(
        ledger_sizes,
        vec![9000, 8000, 7000, 6000, 5000, 4000, 3000, 2000]
    );
    assert_eq!(root.direct_files[0].name, "f00.txt");
    // Tail: the 3 smaller files + the zero-byte one; area- and
    // count-honest (12 own files − 8 ledgered = 4).
    assert_eq!(root.other_files_bytes, 2700);
    assert_eq!(root.other_files_count, 4);
    let ledger: u64 = root.direct_files.iter().map(|f| f.size_bytes).sum();
    assert_eq!(ledger + root.other_files_bytes, root.self_bytes);
    assert_eq!(root.self_bytes, 46_700);
    // Subdir: a single loose file fills the whole ledger, tail stays zero.
    let sub = node_named(&dirs, "sub");
    assert_eq!(sub.direct_files.len(), 1);
    assert_eq!(sub.direct_files[0].name, "inner.bin");
    assert_eq!(sub.other_files_bytes, 0);
    assert_eq!(sub.other_files_count, 0);
    // Worker-order determinism: serial == parallel ledgers.
    let serial_opts = ScanOptions {
        workers: 1,
        ..Default::default()
    };
    let (serial_dirs, _) = scan(fx.root(), &serial_opts);
    let ledger_dump = |ds: &[super::DirFinished]| {
        let mut v: Vec<String> = ds
            .iter()
            .map(|d| {
                let files: Vec<String> = d
                    .node
                    .direct_files
                    .iter()
                    .map(|f| format!("{}={}", f.name, f.size_bytes))
                    .collect();
                format!(
                    "{} [{}] +{}B/{}other",
                    d.node.name,
                    files.join(","),
                    d.node.other_files_bytes,
                    d.node.other_files_count
                )
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(ledger_dump(&serial_dirs), ledger_dump(&dirs));
}

#[test]
fn unreadable_root_is_the_only_fatal_terminal() {
    let fx = FixtureRoot::new("badroot");
    let missing = fx.root().join("nope");
    let err = ScanJob::start(missing.as_path(), ScanOptions::default())
        .wait()
        .expect_err("missing root fails");
    assert!(err.contains("cannot read scan root"), "{err}");
    let plain = fx.file("plain.txt", 10);
    let err = ScanJob::start(plain.as_path(), ScanOptions::default())
        .wait()
        .expect_err("file root fails");
    assert!(err.contains("cannot read scan root"), "{err}");
}
