//! FU2 unit tests: flag/option contracts, the deterministic E12 §9 mock
//! tree (sum-check, derivation consistency, replay through the real
//! event channel), the mount-boundary predicate, and worker defaults.
//! Fixture-tree scanner integration lives in `scanner_tests.rs`.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::sync_channel;

use super::probe::boundary_hit;
use super::{
    mock_file_usage_tree, recommended_workers, DirFinished, FileNode, MockFileUsage, NodeFlags,
    ScanEvent, ScanOptions, ScanWalker, ARENA_ROOT, CHANNEL_CAP, DIRECT_FILES_K, MOCK_GB,
};

/// Decimal-GB helper mirroring the mock's contract unit.
const fn gb(tenths: u64) -> u64 {
    tenths * 100_000_000
}

#[test]
fn node_flags_are_hand_rolled_bitflags() {
    let empty = NodeFlags::empty();
    assert_eq!(empty.bits(), 0);
    assert_eq!(NodeFlags::default(), empty);
    assert!(!empty.contains(NodeFlags::MOUNT_BOUNDARY));
    let mut flags = NodeFlags::empty();
    flags.insert(NodeFlags::MOUNT_BOUNDARY);
    flags.insert(NodeFlags::LINKED);
    assert!(flags.contains(NodeFlags::MOUNT_BOUNDARY));
    assert!(flags.contains(NodeFlags::LINKED));
    assert!(!flags.contains(NodeFlags::PARTIAL));
    assert_eq!(flags.bits(), 3);
    flags.insert(NodeFlags::PARTIAL);
    assert!(flags.contains(NodeFlags::PARTIAL));
    assert_eq!(flags.bits(), 7);
}

#[test]
fn scan_options_default_is_du_style() {
    let opts = ScanOptions::default();
    assert!(!opts.dedup_hardlinks, "du-style count-per-path default");
    assert_eq!(opts.max_nodes, 2_000_000, "E12 §5.9 node cap");
    assert_eq!(opts.top_k, 64, "E12 §5.7 largest-files heap");
    assert!((1..=64).contains(&opts.workers));
}

#[test]
fn boundary_predicate_only_fires_on_known_differing_devices() {
    assert!(!boundary_hit(None, None));
    assert!(!boundary_hit(Some(8), None), "unknown child → keep walking");
    assert!(
        !boundary_hit(None, Some(8)),
        "unknown parent → keep walking"
    );
    assert!(!boundary_hit(Some(8), Some(8)), "same device → descend");
    assert!(boundary_hit(Some(8), Some(9)), "cross-device → boundary");
}

#[test]
fn mock_tree_sum_check_and_derivation_consistency() {
    let tree = mock_file_usage_tree();
    let root = &tree.nodes[0];
    assert_eq!(root.parent, ARENA_ROOT);
    assert_eq!(root.name, "~");
    // §9 sum check: 52.3+31.0+18.4+11.4+9.6+4.2+1.1 = 128.0 GB.
    assert_eq!(root.size_bytes, gb(1280));
    let top_children: Vec<&FileNode> = tree.nodes.iter().filter(|n| n.parent == 0).collect();
    assert_eq!(top_children.len(), 8, "7 sized entries + /mnt/nas stub");
    let sum: u64 = top_children.iter().map(|n| n.size_bytes).sum();
    assert_eq!(sum, root.size_bytes, "children tile the root exactly");
    // Projects tiles into models/datasets/over-the-top.
    let projects = &tree.nodes[1];
    assert_eq!(projects.name, "Projects");
    let psum: u64 = tree
        .nodes
        .iter()
        .filter(|n| n.parent == 1)
        .map(|n| n.size_bytes)
        .sum();
    assert_eq!(psum, projects.size_bytes);
    // Every non-root node: size = self + Σ children (derivation
    // consistency — counts are the scripted contract, sizes are not).
    for (idx, node) in tree.nodes.iter().enumerate().skip(1) {
        let kids: u64 = tree
            .nodes
            .iter()
            .filter(|n| n.parent == idx as u32)
            .map(|n| n.size_bytes)
            .sum();
        assert_eq!(
            node.size_bytes,
            node.self_bytes.saturating_add(kids),
            "{} tiling broken",
            node.name
        );
        // Pre-order arena: parents always precede children.
        assert!((node.parent as usize) < idx);
    }
}

#[test]
fn mock_tree_carries_the_skipped_and_boundary_stories() {
    let tree = mock_file_usage_tree();
    // `.cache/secret` EACCES → the r2 `1 SKIPPED` chip on `.cache`.
    let cache = tree.nodes.iter().find(|n| n.name == ".cache").unwrap();
    assert_eq!(cache.skipped, 1);
    let secret = tree.nodes.iter().find(|n| n.name == "secret").unwrap();
    assert_eq!(secret.skipped, 1);
    assert_eq!(secret.size_bytes, 0);
    assert_eq!(
        secret.parent,
        tree.nodes.iter().position(|n| n.name == ".cache").unwrap() as u32
    );
    // Root cascade: exactly one skipped error in the whole tree.
    assert_eq!(tree.nodes[0].skipped, 1);
    // `/mnt/nas`: zero-size MOUNT_BOUNDARY stub, never descended.
    let nas = tree.nodes.iter().find(|n| n.name == "/mnt/nas").unwrap();
    assert!(nas.flags.contains(NodeFlags::MOUNT_BOUNDARY));
    assert_eq!(nas.size_bytes, 0);
    assert_eq!(nas.file_count, 0);
    // Sizes use decimal GB (the §9 arithmetic unit).
    assert_eq!(MOCK_GB, 1_000_000_000);
    let videos = tree.nodes.iter().find(|n| n.name == "Videos").unwrap();
    assert_eq!(videos.size_bytes, gb(310));
}

#[test]
fn mock_summary_is_the_r2_header_contract() {
    let tree = mock_file_usage_tree();
    let s = &tree.summary;
    assert_eq!(s.root.to_string_lossy(), "~");
    assert_eq!(s.total_bytes, gb(1280));
    assert_eq!(s.total_files, 1_284_902);
    assert_eq!(s.total_dirs, 61_433);
    assert_eq!(s.skipped_dirs, 1);
    assert!(s.complete && !s.cancelled && !s.capped);
    assert_eq!(s.elapsed, std::time::Duration::from_millis(2_400));
    // The §9 hardlink-twin pair, dedup off: both count 4.7 GB,
    // size-descending with the path tie-break.
    assert_eq!(tree.top_files.len(), 2);
    assert_eq!(tree.summary.top_files, tree.top_files);
    assert!(tree.top_files[0].size_bytes >= tree.top_files[1].size_bytes);
    assert_eq!(tree.top_files[0].size_bytes, gb(47));
    assert_eq!(tree.top_files[1].size_bytes, gb(47));
}

/// FI2: every mock node's bounded ledger stays within the cap, is
/// size-descending with a name tie-break, and tiles `self_bytes`
/// together with the other-files tail (the `<N> other files` contract).
#[test]
fn mock_direct_files_are_bounded_and_tile_self_bytes() {
    let tree = mock_file_usage_tree();
    for node in &tree.nodes {
        assert!(
            node.direct_files.len() <= DIRECT_FILES_K,
            "{} ledger exceeds the cap",
            node.name
        );
        for pair in node.direct_files.windows(2) {
            let ordered = pair[0].size_bytes > pair[1].size_bytes
                || (pair[0].size_bytes == pair[1].size_bytes && pair[0].name < pair[1].name);
            assert!(ordered, "{} ledger not size-descending", node.name);
        }
        let ledger: u64 = node.direct_files.iter().map(|f| f.size_bytes).sum();
        assert_eq!(
            ledger.saturating_add(node.other_files_bytes),
            node.self_bytes,
            "{} ledger + tail must tile self_bytes",
            node.name
        );
    }
    // Rows with no loose bytes keep empty ledgers and zero tails.
    for name in ["~", "Projects", "/mnt/nas"] {
        let node = tree.nodes.iter().find(|n| n.name == name).unwrap();
        assert!(node.direct_files.is_empty(), "{name} should have no ledger");
        assert_eq!(node.other_files_bytes, 0);
        assert_eq!(node.other_files_count, 0);
    }
}

/// FI2: the scripted Downloads/Videos ledgers are realistic — both carry
/// the `ubuntu.iso` twins (matching the global top-files ledger pair,
/// dedup off), Videos exercises the full cap while Downloads stays under
/// it, and each tail carries the exact remainder.
#[test]
fn mock_downloads_and_videos_carry_realistic_ledgers() {
    let tree = mock_file_usage_tree();
    let downloads = tree.nodes.iter().find(|n| n.name == "Downloads").unwrap();
    assert_eq!(downloads.direct_files.len(), 5, "under the cap");
    assert_eq!(downloads.direct_files[0].name, "ubuntu.iso");
    assert_eq!(downloads.direct_files[0].size_bytes, gb(47));
    assert_eq!(downloads.other_files_count, 1_199, "1,204 − 5 ledgered");
    assert_eq!(downloads.other_files_bytes, gb(1), "9.6 − 9.5 GB");
    let videos = tree.nodes.iter().find(|n| n.name == "Videos").unwrap();
    assert_eq!(videos.direct_files.len(), DIRECT_FILES_K, "full cap");
    assert_eq!(videos.direct_files[3].name, "ubuntu.iso");
    assert_eq!(videos.direct_files[3].size_bytes, gb(47), "the twin's size");
    assert_eq!(videos.other_files_count, 134, "142 − 8 ledgered");
    assert_eq!(videos.other_files_bytes, gb(33), "31.0 − 27.7 GB");
}

/// Drive a walker over the real bounded channel and collect events.
fn replay(walker: &impl ScanWalker, cancel: &AtomicBool) -> Vec<ScanEvent> {
    let (tx, rx) = sync_channel::<ScanEvent>(CHANNEL_CAP);
    walker.walk(
        std::path::Path::new("~"),
        &ScanOptions::default(),
        &tx,
        cancel,
    );
    drop(tx);
    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    events
}

#[test]
fn mock_walker_replays_the_tree_then_done() {
    let tree = mock_file_usage_tree();
    let cancel = AtomicBool::new(false);
    let events = replay(&MockFileUsage, &cancel);
    let finished: Vec<&DirFinished> = events
        .iter()
        .filter_map(|e| match e {
            ScanEvent::DirFinished(d) => Some(d),
            _ => None,
        })
        .collect();
    assert_eq!(finished.len(), tree.nodes.len());
    for (i, d) in finished.iter().enumerate() {
        assert_eq!(d.idx, i as u32, "pre-order replay indices");
        assert_eq!(&d.node, &tree.nodes[i]);
    }
    match events.last().unwrap() {
        ScanEvent::Done(s) => assert_eq!(s, &tree.summary),
        other => panic!("expected Done terminal, got {other:?}"),
    }
}

#[test]
fn mock_walker_cancel_before_start_yields_cancelled() {
    let cancel = AtomicBool::new(true);
    let events = replay(&MockFileUsage, &cancel);
    assert_eq!(events.len(), 1, "no DirFinished before the cancel");
    match &events[0] {
        ScanEvent::Cancelled(s) => {
            assert!(s.cancelled && !s.complete);
            assert_eq!(s.total_bytes, gb(1280), "contract totals stay honest");
        }
        other => panic!("expected Cancelled terminal, got {other:?}"),
    }
}

#[test]
fn recommended_workers_is_always_sane() {
    // Live probe: any value in the clamp band, rotational or not.
    let n = recommended_workers(std::path::Path::new("/"));
    assert!((1..=64).contains(&n));
}
