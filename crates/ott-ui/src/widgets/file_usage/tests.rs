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
        ledger::row_meta,
        partition::partition_pct,
        rank_color, FileUsageState, ScanState, SortCol, VizMode, TITLE,
    },
    testutil::{click_at, cursor_icon_at},
};

/// Render seam pinned to the contract depths (FU3/FU4) — the chrome tests
/// pin the surface grammar, not the ring/nest counts.
fn render_at_depth(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState) {
    let depths = crate::widgets::file_usage::viz::VizDepths {
        sunburst: ott_core::DEFAULT_SUNBURST_DEPTH,
        treemap: ott_core::DEFAULT_TREEMAP_DEPTH,
    };
    crate::widgets::file_usage::render(ui, rect, state, depths)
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

/// The honesty rule, DF9-scoped: a scanning strip without the statvfs
/// denominator carries no SCAN `%` at all (the honest `~%` approximation
/// fires only with a known denominator — `scan_hero_tests`), and FUP2's
/// chip set: `Completed` is chip-free while the abnormal states keep pills.
#[test]
fn scanning_band_is_indeterminate_never_percent() {
    let state = FileUsageState::new("~");
    let Some((chip, _, _)) = stats_chip(&state) else {
        panic!("scanning carries the SCANNING chip");
    };
    let hero = format!("{} GB SCANNED", gb1(0));
    let band = format!("{hero} / — {} {chip}", scanning_counters(state.progress()));
    assert!(!band.contains('%'), "no fake percentage while scanning");
    assert_eq!(chip, "SCANNING");
    // FUP2: the healthy terminal state is chip-free (the strip's used/total
    // readout is the story); only the abnormal states announce themselves.
    let done = FileUsageState::mock_completed();
    assert_eq!(stats_chip(&done), None);
    for (st, label) in [
        (ScanState::Cancelled, "CANCELLED"),
        (ScanState::Partial, "PARTIAL — NODE CAP"),
    ] {
        let s = FileUsageState::from_arena("~", vec![], vec![], None, st);
        assert_eq!(stats_chip(&s).map(|c| c.0).as_deref(), Some(label));
    }
    let failed = FileUsageState::from_arena(
        "~",
        vec![],
        vec![],
        None,
        ScanState::Failed("root unreadable".to_owned()),
    );
    assert!(stats_chip(&failed)
        .map(|c| c.0)
        .is_some_and(|c| c.starts_with("ERROR ·")));
    let s = done.summary().unwrap();
    assert_eq!(
        completed_counters(s),
        "61,433 DIRS · 1,284,902 FILES · 2.4 S SCAN"
    );
}

/// FUP2: the unified strip's scanning path — with no partition stats the
/// strip falls back to the live scanned-GB hero (the old two-band stack's
/// doubled disk usage is gone), and the right zone keeps the sweep +
/// `CANCEL` alive: a click on the chip's right edge raises the one-shot
/// cancel request.
#[test]
fn scanning_strip_falls_back_and_keeps_cancel_alive() {
    let rect = content();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1120.0, 720.0));
    let mut state = FileUsageState::new("~");
    state.set_volume("512 GB");
    state.apply(&ScanEvent::Progress(ott_core::Progress {
        dirs_done: 312,
        files_done: 41_982,
        bytes_seen: 21_400_000_000,
        dirs_per_sec: 132,
    }));
    // The strip centerline sits at STATS_H/2 - 1; the CANCEL chip is
    // right-anchored on the content edge.
    let cancel_y = rect.min.y + chrome::STATS_H / 2.0 - 1.0;
    click_at(screen, Pos2::new(rect.max.x - 5.0, cancel_y), |ui| {
        render_at_depth(ui, rect, &mut state)
    });
    assert!(
        state.take_cancel_request(),
        "CANCEL fires on the scanning strip"
    );
}

/// The row-count meta grammar (FUP3: `files`/`dirs` spelled out, `—`
/// degrade, boundary stub).
#[test]
fn row_meta_spells_out_files_and_dirs() {
    let state = FileUsageState::mock_completed();
    let meta = |idx: u32| row_meta(state.node(idx).unwrap());
    assert_eq!(meta(IDX_PROJECTS), "4,812 files · 311 dirs");
    assert_eq!(meta(5), "142 files"); // Videos (§9 pre-order: idx 5)
    assert_eq!(meta(IDX_MUSIC), "—"); // file-less dir
    assert_eq!(meta(IDX_NAS), "NOT SCANNED");
    assert!(state
        .node(IDX_NAS)
        .unwrap()
        .flags
        .contains(NodeFlags::MOUNT_BOUNDARY));
}

/// FU2: the top partition band is fed by real volume stats — hidden when
/// unknown, rounded percent off the used/total pair (the ≥90% tier arms the
/// red ink downstream); the r2 sum-check / hardlink footnotes are gone.
#[test]
fn partition_band_is_real_stats_or_hidden() {
    let done = FileUsageState::mock_completed();
    let info = done.partition().expect("mock carries the volume stats");
    assert_eq!(info.total_bytes, 512 * ott_core::MOCK_GB);
    assert_eq!(partition_pct(&info), Some(25));
    let mut hidden = FileUsageState::new("~");
    assert!(hidden.partition().is_none());
    hidden.set_partition(91, 100);
    assert_eq!(partition_pct(&hidden.partition().unwrap()), Some(91));
    hidden.set_partition(1, 0);
    assert_eq!(partition_pct(&hidden.partition().unwrap()), None);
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

/// The header meta degrades honestly without a volume label (FU2: the
/// `· READ-ONLY` cruft is stripped).
#[test]
fn header_meta_degrades_without_volume() {
    let done = FileUsageState::mock_completed();
    assert_eq!(header_meta(&done), "/ ~ · 512 GB VOLUME");
    let scanning = FileUsageState::new("~");
    assert_eq!(header_meta(&scanning), "/ ~");
    assert_eq!(TITLE, "FILE USAGE");
}

/// The one-shot cancel request (FU5: the copy-feedback footnote retired
/// with the row actions).
#[test]
fn cancel_request_is_one_shot() {
    let mut state = FileUsageState::mock_completed();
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
    state.select_mode(Some(0));
    assert_eq!(state.mode(), VizMode::Sunburst);
    state.select_mode(Some(7));
    assert_eq!(state.mode(), VizMode::Sunburst);
    state.select_mode(None);
    assert_eq!(state.mode(), VizMode::Sunburst);
}

/// Painted chrome: the header-band toggle cell click flips the mode, the
/// ledger row click drills in and row hover shows the pointing hand (FU5:
/// the rows live in the scroll list — the click rides the row rect at the
/// scroll content origin).
#[test]
fn painted_chrome_interacts() {
    let rect = content();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1120.0, 720.0));
    // Derived chrome geometry: the toggle is right-anchored in the actions
    // slot; ledger rows start below the unified strip + breadcrumb + caption
    // (FUP2: a 6px clean gap under the breadcrumb, +1px caption hairline).
    let slots = header_slots(header_band_above(rect), ACTIONS_W);
    let toggle_x = slots.actions.max.x - TOGGLE_W;
    let rows_top =
        rect.min.y + chrome::STATS_H + chrome::BREAD_H + chrome::BODY_GAP + chrome::CAP_H + 1.0;
    let split = (rect.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    // Toggle cell 1 (TREEMAP) flips the mode.
    let mut state = FileUsageState::mock_completed();
    click_at(
        screen,
        Pos2::new(toggle_x + TOGGLE_W * 0.75, slots.cy),
        |ui| render_at_depth(ui, rect, &mut state),
    );
    assert_eq!(state.mode(), VizMode::Treemap);
    // Ledger row 0 (Projects) click drills in.
    let mut state = FileUsageState::mock_completed();
    click_at(
        screen,
        Pos2::new(rect.min.x + split + 24.0, rows_top + 16.0),
        |ui| render_at_depth(ui, rect, &mut state),
    );
    assert_eq!(state.current(), IDX_PROJECTS);
    // Row hover: the pointing-hand cursor claims the pointer.
    let cursor = cursor_icon_at(
        screen,
        Pos2::new(rect.min.x + split + 24.0, rows_top + 16.0),
        |ui| {
            let mut state = FileUsageState::mock_completed();
            render_at_depth(ui, rect, &mut state)
        },
    );
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
}

/// FUP3: the sort headers are live chrome — the `NAME` click activates
/// the name sort (pointing hand on hover) and the `SIZE` click switches
/// back to size-descending.
#[test]
fn sort_headers_click_and_hover() {
    let rect = content();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1120.0, 720.0));
    let split = (rect.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let panel_x = rect.min.x + split + chrome::COL_GAP;
    let cap_cy =
        rect.min.y + chrome::STATS_H + chrome::BREAD_H + chrome::BODY_GAP + chrome::CAP_H / 2.0;
    let run_right = rect.max.x - ledger::ROW_PAD_X;
    let mut state = FileUsageState::mock_completed();
    click_at(screen, Pos2::new(panel_x + 20.0, cap_cy), |ui| {
        render_at_depth(ui, rect, &mut state)
    });
    assert_eq!(state.sort_col, SortCol::Name);
    assert!(state.sort_asc);
    click_at(screen, Pos2::new(run_right - 10.0, cap_cy), |ui| {
        render_at_depth(ui, rect, &mut state)
    });
    assert_eq!(state.sort_col, SortCol::Size);
    assert!(!state.sort_asc);
    let cursor = cursor_icon_at(screen, Pos2::new(panel_x + 20.0, cap_cy), |ui| {
        let mut st = FileUsageState::mock_completed();
        render_at_depth(ui, rect, &mut st)
    });
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
}

/// FU5/FUP3: the ledger's compact even-pitch grammar — fixed 30px rows
/// stretched (capped at 34px) to fill a short pane without a dead band; an
/// overflowing list keeps the floor pitch and reaches its tail rows by
/// scrolling.
#[test]
fn ledger_pitch_stretches_within_the_cap() {
    // 12 rows in 360px: exactly the natural 30px rhythm.
    assert_eq!(ledger::ledger_pitch(360.0, 12), ledger::ROW_PITCH_MIN);
    // 12 rows in 744px: the stretched cap fills the expanded pane.
    assert_eq!(ledger::ledger_pitch(744.0, 12), ledger::ROW_PITCH_MAX);
    // Partial slack stretches proportionally, under the cap.
    let partial = ledger::ledger_pitch(384.0, 12);
    assert!(
        partial > ledger::ROW_PITCH_MIN && partial < ledger::ROW_PITCH_MAX,
        "partial slack stretches under the cap"
    );
    // An overflowing list keeps the floor (the scroll list carries the tail).
    assert_eq!(ledger::ledger_pitch(200.0, 12), ledger::ROW_PITCH_MIN);
    // No rows / degenerate viewport: nothing to distribute.
    assert_eq!(ledger::ledger_pitch(468.0, 0), ledger::ROW_PITCH_MIN);
    assert_eq!(ledger::ledger_pitch(0.0, 12), ledger::ROW_PITCH_MIN);
}

/// FUP3: the sort grammar — `toggle_sort` flips the active column
/// asc/desc and activates the other in its natural direction (Size desc,
/// the historic ledger order; Name asc); `sorted_children` orders the
/// ledger while `children()` stays size-descending for viz stability.
#[test]
fn toggle_sort_orders_the_ledger_both_ways() {
    let mut state = FileUsageState::mock_completed();
    let names = |s: &FileUsageState| {
        s.sorted_children()
            .iter()
            .map(|&i| s.node(i).unwrap().name.clone())
            .collect::<Vec<String>>()
    };
    // Default: Size desc — identical to the viz's `children()` order.
    assert_eq!(state.sort_col, SortCol::Size);
    assert!(!state.sort_asc);
    assert_eq!(names(&state)[0], "Projects");
    // Clicking the active column flips it: Size asc puts the zero-size
    // boundary stub first.
    state.toggle_sort(SortCol::Size);
    assert!(state.sort_asc);
    assert_eq!(names(&state).first().map(String::as_str), Some("/mnt/nas"));
    state.toggle_sort(SortCol::Size);
    assert!(!state.sort_asc);
    assert_eq!(names(&state)[0], "Projects");
    // The other column activates in its natural direction: Name asc
    // (byte order: `.` < `/` < upper-case < lower-case).
    state.toggle_sort(SortCol::Name);
    assert_eq!(state.sort_col, SortCol::Name);
    assert!(state.sort_asc);
    assert_eq!(
        names(&state),
        vec![
            ".cache",
            "/mnt/nas",
            "Downloads",
            "Music",
            "Pictures",
            "Projects",
            "Videos",
            "misc"
        ]
    );
    // …and flips on the next click.
    state.toggle_sort(SortCol::Name);
    assert!(!state.sort_asc);
    assert_eq!(names(&state).first().map(String::as_str), Some("misc"));
    // Viz stability: `children()` never follows the ledger sort.
    let viz_order: Vec<&str> = state
        .children()
        .iter()
        .map(|&i| state.node(i).unwrap().name.as_str())
        .collect();
    assert_eq!(viz_order.first().copied(), Some("Projects"));
}
