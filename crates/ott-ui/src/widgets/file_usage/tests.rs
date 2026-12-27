//! FU4 unit tests: the state machine (drill/pop/jump, event settlement),
//! the r2 string contracts (chips, count meta, sum/linked footnotes,
//! indeterminate scanning), the format helpers and the interactive chrome
//! (mode toggle, row drill, row actions) through the two-pass click harness.

use eframe::egui::{self, Pos2, Rect};

use ott_core::{NodeFlags, ScanEvent};

use crate::widgets::{
    detail_shell::{header_band_above, header_slots},
    file_usage::{
        chrome,
        chrome::{
            completed_counters, header_meta, scanning_counters, stats_chip, ACTIONS_W, TOGGLE_W,
        },
        comma, elapsed_s, gb1, ledger,
        ledger::{linked_note, row_meta, sum_line},
        rank_color, FileUsageState, RevealOpener, ScanState, VizMode, COPY_PATH_FRESH_S, TITLE,
    },
    testutil::{click_at, cursor_icon_at},
};

/// Recording opener: pins that `Reveal` routes through the injected seam.
#[derive(Default)]
struct RecordingReveal(std::sync::Mutex<Vec<String>>);

impl RevealOpener for RecordingReveal {
    fn reveal(&self, path: &str) {
        self.0.lock().unwrap().push(path.to_owned());
    }
}

/// The mock contract's arena indices (E12 §9 pre-order).
const IDX_PROJECTS: u32 = 1;
const IDX_CACHE: u32 = 6;
const IDX_MUSIC: u32 = 11;
const IDX_NAS: u32 = 12;

/// The 1120×720 sheet's content rect (the shell's PAD inset at full bleed).
fn content() -> Rect {
    Rect::from_min_size(Pos2::new(20.0, 69.0), egui::vec2(1080.0, 651.0))
}

/// The r2 ledger order: size-descending with the boundary stub last.
#[test]
fn mock_children_sorted_size_desc() {
    let state = FileUsageState::mock_completed();
    let kids: Vec<&str> = state
        .children()
        .iter()
        .map(|&i| state.node(i).unwrap().name.as_str())
        .collect();
    assert_eq!(
        kids,
        vec![
            "Projects",
            "Videos",
            ".cache",
            "misc",
            "Downloads",
            "Pictures",
            "Music",
            "/mnt/nas"
        ]
    );
    assert_eq!(state.children().len(), 8);
}

/// Drill/pop/jump: the breadcrumb stack tracks the ledger drill state.
#[test]
fn drill_pop_jump_track_the_stack() {
    let mut state = FileUsageState::mock_completed();
    assert!(!state.can_pop());
    state.pop(); // root: inert
    assert!(state.drill().is_empty());
    state.drill_into(IDX_PROJECTS);
    assert_eq!(state.current(), IDX_PROJECTS);
    assert_eq!(state.path(IDX_PROJECTS), "~/Projects");
    let kids: Vec<&str> = state
        .children()
        .iter()
        .map(|&i| state.node(i).unwrap().name.as_str())
        .collect();
    assert_eq!(kids, vec!["models", "datasets", "over-the-top"]);
    state.jump(0);
    assert!(state.drill().is_empty());
    state.drill_into(IDX_CACHE);
    assert!(state.can_pop());
    state.pop();
    assert!(!state.can_pop());
    // Non-children are refused (only real breadcrumb/ledger targets):
    // `models` is a grandchild and the root is its own parent-less node.
    state.drill_into(3);
    state.drill_into(0);
    assert!(state.drill().is_empty());
}

/// The streaming contract: DirFinished grows the arena, Progress feeds the
/// indeterminate counters, and the terminal events settle the phase.
#[test]
fn apply_settles_phases_from_the_event_stream() {
    let mut state = FileUsageState::new("~");
    assert!(matches!(state.state(), ScanState::Scanning));
    let tree = ott_core::mock_file_usage_tree();
    for (idx, node) in tree.nodes.iter().enumerate() {
        state.apply(&ScanEvent::DirFinished(ott_core::DirFinished {
            idx: idx as u32,
            node: node.clone(),
        }));
    }
    assert_eq!(state.arena().len(), tree.nodes.len());
    state.apply(&ScanEvent::Progress(ott_core::Progress {
        dirs_done: 312,
        files_done: 41_982,
        bytes_seen: 21_400_000_000,
        dirs_per_sec: 132,
    }));
    assert_eq!(state.progress().map(|p| p.dirs_done), Some(312));
    let mut capped = tree.summary.clone();
    capped.capped = true;
    capped.complete = false;
    state.apply(&ScanEvent::Done(capped));
    assert!(matches!(state.state(), ScanState::Partial));
    let mut state2 = FileUsageState::new("~");
    state2.apply(&ScanEvent::Cancelled(tree.summary.clone()));
    assert!(matches!(state2.state(), ScanState::Cancelled));
    let mut state3 = FileUsageState::new("~");
    state3.apply(&ScanEvent::Failed {
        reason: "root unreadable".to_owned(),
    });
    assert!(matches!(state3.state(), ScanState::Failed(_)));
}

/// The honesty rule: nothing in the scanning stats band carries a `%` (the
/// denominator does not exist until the walk ends — E14 §3).
#[test]
fn scanning_band_is_indeterminate_never_percent() {
    let state = FileUsageState::new("~");
    let (chip, _, _) = stats_chip(&state);
    let hero = format!("{} GB", gb1(0));
    let band = format!("{hero} / — {} {chip}", scanning_counters(state.progress()));
    assert!(!band.contains('%'), "no fake percentage while scanning");
    assert_eq!(chip, "SCANNING");
    // Terminal states settle into the determinate chip set.
    let done = FileUsageState::mock_completed();
    assert_eq!(stats_chip(&done).0, "COMPLETED");
    let s = done.summary().unwrap();
    assert_eq!(
        completed_counters(s),
        "61,433 DIRS · 1,284,902 FILES · 2.4 S SCAN"
    );
}

/// The r2 row-count meta grammar (`F`/`D` suffixes, `—` degrade, boundary).
#[test]
fn row_meta_follows_the_r2_grammar() {
    let state = FileUsageState::mock_completed();
    let meta = |idx: u32| row_meta(state.node(idx).unwrap());
    assert_eq!(meta(IDX_PROJECTS), "4,812 F · 311 D");
    assert_eq!(meta(5), "142 F"); // Videos (§9 pre-order: idx 5)
    assert_eq!(meta(IDX_MUSIC), "—"); // file-less dir
    assert_eq!(meta(IDX_NAS), "NOT SCANNED");
    assert!(state
        .node(IDX_NAS)
        .unwrap()
        .flags
        .contains(NodeFlags::MOUNT_BOUNDARY));
}

/// The r2 footnote contracts: the sum-check line and the hardlink twin
/// story, both derived from the mock arena/ledger (never hardcoded).
#[test]
fn footnotes_match_the_r2_strings() {
    let state = FileUsageState::mock_completed();
    assert_eq!(
        sum_line(&state),
        "SUM · 52.3+31.0+18.4+11.4+9.6+4.2+1.1 = 128.0 GB"
    );
    assert_eq!(
        linked_note(&state).as_deref(),
        Some("LINKED · UBUNTU.ISO 4.7 GB IN DOWNLOADS + VIDEOS · DEDUP OFF")
    );
    let mut solo = FileUsageState::mock_completed();
    // No twin pair left → no LINKED footnote.
    solo.top_files.truncate(1);
    assert!(linked_note(&solo).is_none());
}

/// PA5 FU-1: while the walk is in flight every ledger GB figure carries the
/// `~` indeterminate mark, so the frame never shows two conflicting truths.
#[test]
fn scanning_sum_line_is_indeterminate() {
    let mut state = FileUsageState::new("~");
    let tree = ott_core::mock_file_usage_tree();
    for (idx, node) in tree.nodes.iter().enumerate().take(3) {
        state.apply(&ScanEvent::DirFinished(ott_core::DirFinished {
            idx: idx as u32,
            node: node.clone(),
        }));
    }
    let line = sum_line(&state);
    assert!(line.starts_with("SUM · ~"), "terms marked: {line}");
    assert!(line.ends_with("~128.0 GB"), "total marked: {line}");
    // The settled state drops the mark again.
    assert!(!sum_line(&FileUsageState::mock_completed()).contains('~'));
}

/// The luminance ladder: rank 0 white → rank n−1 `#383838`, monotone.
#[test]
fn rank_ladder_runs_white_to_dark() {
    let white = rank_color(0, 7);
    assert_eq!((white.r(), white.g(), white.b()), (255, 255, 255));
    let dark = rank_color(6, 7);
    assert_eq!((dark.r(), dark.g(), dark.b()), (0x38, 0x38, 0x38));
    let mut prev = u32::MAX;
    for rank in 0..7 {
        let c = rank_color(rank, 7);
        let v = c.r() as u32;
        assert!(v <= prev, "monotone descent");
        assert_eq!((c.r(), c.g(), c.b()), (c.r(), c.r(), c.r()), "monochrome");
        prev = v;
    }
    assert_eq!(rank_color(0, 1), white);
}

/// The decimal-GB / comma / elapsed formatters (the §9 contract units).
#[test]
fn formatters_match_the_contract_units() {
    assert_eq!(gb1(128_000_000_000), "128.0");
    assert_eq!(gb1(52_300_000_000), "52.3");
    assert_eq!(gb1(1_100_000_000), "1.1");
    assert_eq!(comma(61_433), "61,433");
    assert_eq!(comma(1_284_902), "1,284,902");
    assert_eq!(comma(0), "0");
    assert_eq!(comma(999), "999");
    assert_eq!(elapsed_s(std::time::Duration::from_millis(2_400)), "2.4 S");
}

/// The header meta degrades honestly without a volume label.
#[test]
fn header_meta_degrades_without_volume() {
    let done = FileUsageState::mock_completed();
    assert_eq!(header_meta(&done), "/ ~ · 512 GB VOLUME · READ-ONLY");
    let scanning = FileUsageState::new("~");
    assert_eq!(header_meta(&scanning), "/ ~ · READ-ONLY");
    assert_eq!(TITLE, "FILE USAGE");
}

/// Copy feedback freshness window + one-shot cancel request.
#[test]
fn copy_note_and_cancel_are_one_shot() {
    let mut state = FileUsageState::mock_completed();
    state.note_copy("~/Videos/ubuntu.iso", 0.0);
    assert_eq!(state.copy_fresh(1.9), Some("~/Videos/ubuntu.iso"));
    assert_eq!(state.copy_fresh(COPY_PATH_FRESH_S + 0.1), None);
    assert!(!state.take_cancel_request());
    state.request_cancel();
    assert!(state.take_cancel_request());
    assert!(!state.take_cancel_request());
}

/// The mode toggle maps clicks onto [`VizMode`] (out-of-range is a no-op).
#[test]
fn mode_toggle_maps_cells() {
    let mut state = FileUsageState::mock_completed();
    assert_eq!(state.mode(), VizMode::Sunburst);
    state.select_mode(Some(1));
    assert_eq!(state.mode(), VizMode::Treemap);
    assert_eq!(
        state.mode().caption(),
        "TREEMAP — SQUARIFIED · AREA = GB · 2 PX GAPS"
    );
    state.select_mode(Some(0));
    assert_eq!(state.mode(), VizMode::Sunburst);
    state.select_mode(Some(7));
    assert_eq!(state.mode(), VizMode::Sunburst);
    state.select_mode(None);
    assert_eq!(state.mode(), VizMode::Sunburst);
}

/// Painted chrome: the header-band toggle cell click flips the mode, the
/// ledger row click drills in, row hover shows the pointing hand, and the
/// hover action icons route Reveal/Copy non-destructively.
#[test]
fn painted_chrome_interacts() {
    let rect = content();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1120.0, 720.0));
    // Derived chrome geometry: the toggle is right-anchored in the actions
    // slot; ledger rows start below stats + breadcrumb + caption.
    let slots = header_slots(header_band_above(rect), ACTIONS_W);
    let toggle_x = slots.actions.max.x - TOGGLE_W;
    let rows_top = rect.min.y + chrome::STATS_H + chrome::BREAD_H + 1.0 + chrome::CAP_H;
    let split = (rect.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let right_max = rect.max.x;
    let copy_cx = right_max - ledger::ROW_PAD_X - ledger::ICON / 2.0;
    let reveal_cx = copy_cx - ledger::ICON - ledger::ICON_GAP;
    // Toggle cell 1 (TREEMAP) flips the mode.
    let mut state = FileUsageState::mock_completed();
    click_at(
        screen,
        Pos2::new(toggle_x + TOGGLE_W * 0.75, slots.cy),
        |ui| {
            let opener = RecordingReveal::default();
            crate::widgets::file_usage::render(ui, rect, &mut state, &opener)
        },
    );
    assert_eq!(state.mode(), VizMode::Treemap);
    // Ledger row 0 (Projects) click drills in.
    let mut state = FileUsageState::mock_completed();
    click_at(
        screen,
        Pos2::new(rect.min.x + split + 24.0, rows_top + 16.0),
        |ui| {
            let opener = RecordingReveal::default();
            crate::widgets::file_usage::render(ui, rect, &mut state, &opener)
        },
    );
    assert_eq!(state.current(), IDX_PROJECTS);
    // Row hover: the pointing-hand cursor claims the pointer.
    let cursor = cursor_icon_at(
        screen,
        Pos2::new(rect.min.x + split + 24.0, rows_top + 16.0),
        |ui| {
            let mut state = FileUsageState::mock_completed();
            let opener = RecordingReveal::default();
            crate::widgets::file_usage::render(ui, rect, &mut state, &opener)
        },
    );
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
    // COPY path: clipboard feedback on the row (headless clock = 0).
    let mut state = FileUsageState::mock_completed();
    click_at(screen, Pos2::new(copy_cx, rows_top + 18.0), |ui| {
        let opener = RecordingReveal::default();
        crate::widgets::file_usage::render(ui, rect, &mut state, &opener)
    });
    assert_eq!(state.copy_fresh(0.5), Some("~/Projects"));
    // REVEAL: routed through the injected opener, zero destructive paths.
    let mut state = FileUsageState::mock_completed();
    let opener = RecordingReveal::default();
    click_at(screen, Pos2::new(reveal_cx, rows_top + 18.0), |ui| {
        crate::widgets::file_usage::render(ui, rect, &mut state, &opener)
    });
    assert_eq!(*opener.0.lock().unwrap(), vec!["~/Projects".to_owned()]);
    // The drilled state did not survive the copy frame (no drill side effect).
    assert!(state.drill().is_empty());
}

/// QW8b/N7: the ledger row pitch stretches (capped at [`ledger::ROW_PITCH_SLACK`])
/// to absorb the column's slack so a short child list fills the framed panel
/// down to its footnotes; an exact fit or an overflowing list keeps the
/// natural rhythm.
#[test]
fn row_pitch_stretches_within_the_cap() {
    // 7 rows in 468px: natural 378, slack 90 → +12.86 capped at +12.
    assert_eq!(
        crate::widgets::file_usage::ledger::row_pitch(0.0, 468.0, 7),
        crate::widgets::file_usage::ledger::ROW_PITCH
            + crate::widgets::file_usage::ledger::ROW_PITCH_SLACK
    );
    // A partial slack stretches proportionally.
    let partial = crate::widgets::file_usage::ledger::row_pitch(0.0, 420.0, 7);
    assert!(
        partial > crate::widgets::file_usage::ledger::ROW_PITCH
            && partial
                < crate::widgets::file_usage::ledger::ROW_PITCH
                    + crate::widgets::file_usage::ledger::ROW_PITCH_SLACK,
        "partial slack stretches under the cap"
    );
    // Exact fit and overflow keep the natural rhythm.
    assert_eq!(
        crate::widgets::file_usage::ledger::row_pitch(0.0, 378.0, 7),
        crate::widgets::file_usage::ledger::ROW_PITCH
    );
    assert_eq!(
        crate::widgets::file_usage::ledger::row_pitch(0.0, 200.0, 7),
        crate::widgets::file_usage::ledger::ROW_PITCH
    );
    // No rows: nothing to distribute.
    assert_eq!(
        crate::widgets::file_usage::ledger::row_pitch(0.0, 468.0, 0),
        crate::widgets::file_usage::ledger::ROW_PITCH
    );
}
