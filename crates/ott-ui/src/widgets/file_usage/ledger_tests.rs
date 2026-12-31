//! DF8 contract tests: the ledger's share-of-parent bar (the row's size
//! over the current directory — the percent's own denominator, never the
//! old max-child normalisation) and the unified right-hand value run
//! (bold white `52.3 GB` + quiet dim `40.9%`, ONE column).

use eframe::egui::{self, Color32, Pos2, Rect};

use ott_core::{FileNode, NodeFlags};

use crate::{
    theme,
    widgets::{
        file_usage::{
            chrome,
            ledger::{self, ROW_PAD_X},
            FileUsageState, SortCol,
        },
        processes,
        testutil::{click_at, cursor_icon_at},
    },
};

/// One arena fixture node (the DF8 helpers only read `size_bytes` + the
/// boundary flag).
fn node(size_bytes: u64, boundary: bool) -> FileNode {
    FileNode {
        parent: 0,
        name: "fixture".to_owned(),
        size_bytes,
        self_bytes: size_bytes,
        file_count: 0,
        dir_count: 1,
        skipped: 0,
        flags: if boundary {
            NodeFlags::MOUNT_BOUNDARY
        } else {
            NodeFlags::empty()
        },
        direct_files: Vec::new(),
        other_files_bytes: 0,
        other_files_count: 0,
    }
}

/// DF8: the bar reads the row's share of the current directory — the
/// percent's own denominator — never the max-child normalisation (the old
/// lane pinned the largest child at 100% and shrank every sibling).
#[test]
fn bar_fill_frac_reads_the_share_of_the_parent() {
    let gb = ott_core::MOCK_GB;
    let parent = 1280 * gb;
    let projects = node(523 * gb, false);
    // The mock's largest child is a 40.9% share, not a full lane.
    let frac = ledger::bar_fill_frac(&projects, parent);
    assert!((frac - 523.0 / 1280.0).abs() < 1e-6, "share-of-parent fill");
    // A child that IS the parent fills the lane exactly.
    assert_eq!(ledger::bar_fill_frac(&node(parent, false), parent), 1.0);
    // An over-parent reading (arena inconsistency) clamps, never overflows.
    assert_eq!(ledger::bar_fill_frac(&node(parent + 1, false), parent), 1.0);
    // The boundary stub and the zero-total parent fill nothing.
    assert_eq!(ledger::bar_fill_frac(&node(parent, true), parent), 0.0);
    assert_eq!(ledger::bar_fill_frac(&projects, 0), 0.0);
}

/// DF8: the bold size string — the decimal GB + `GB` unit (the
/// feature-wide grammar), the scanning walk's `∼` prefix (E14 §3) and the
/// boundary stub's bare `—` (no size was ever read).
#[test]
fn row_size_text_spells_the_unit_and_the_scan_prefix() {
    let gb = ott_core::MOCK_GB;
    let done = node(523 * gb, false);
    assert_eq!(ledger::row_size_text(&done, false), "523.0 GB");
    assert_eq!(ledger::row_size_text(&done, true), "∼523.0 GB");
    assert_eq!(ledger::row_size_text(&node(0, false), false), "0.0 GB");
    let stub = node(523 * gb, true);
    assert_eq!(ledger::row_size_text(&stub, false), "—");
    assert_eq!(ledger::row_size_text(&stub, true), "—");
}

/// DF8: the dim percent string — the share of the current directory at
/// one decimal; the boundary stub and the zero-total parent degrade to `—`
/// (never a fake share).
#[test]
fn row_pct_text_degrades_honestly() {
    let gb = ott_core::MOCK_GB;
    let parent = 1280 * gb;
    assert_eq!(
        ledger::row_pct_text(&node(523 * gb, false), parent),
        "40.9%"
    );
    assert_eq!(
        ledger::row_pct_text(&node(640 * gb, false), parent),
        "50.0%"
    );
    assert_eq!(ledger::row_pct_text(&node(11 * gb, false), parent), "0.9%");
    assert_eq!(ledger::row_pct_text(&node(parent, true), parent), "—");
    assert_eq!(ledger::row_pct_text(&node(1, false), 0), "—");
}

/// One painted text: its content, left/right edges, centre y, ink + font.
struct Inked {
    text: String,
    left: f32,
    right: f32,
    cy: f32,
    color: Color32,
    size: f32,
    family: String,
}

/// Every text the frame painted (content, anchor-resolved edges, ink,
/// font size + family).
fn inked_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<Inked> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => {
                let fmt = &t.galley.job.sections[0].format;
                Some(Inked {
                    text: t.galley.text().to_owned(),
                    left: t.pos.x,
                    right: t.pos.x + t.galley.rect.right(),
                    cy: t.pos.y + t.galley.rect.height() / 2.0,
                    color: t.fallback_color,
                    size: fmt.font_id.size,
                    family: match &fmt.font_id.family {
                        egui::FontFamily::Name(n) => n.to_string(),
                        _ => String::new(),
                    },
                })
            }
            _ => None,
        })
        .collect()
}

/// Every filled rect carrying `ink` (the bar fills / track lanes).
fn rects_with(shapes: &[egui::epaint::ClippedShape], ink: Color32) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == ink => Some(r.rect),
            _ => None,
        })
        .collect()
}

/// The headless ledger paint over the §9 mock + the painter's own
/// frame-derived anchors, re-derived for the assertions.
struct LedgerProbe {
    inked: Vec<Inked>,
    /// The INK_SUB bar fills.
    fills: Vec<egui::Rect>,
    /// The GUIDE_SECONDARY bar tracks.
    tracks: Vec<egui::Rect>,
    /// The INK_DIM loose-file dot markers (FI3a).
    dots: Vec<egui::epaint::CircleShape>,
    /// The unified run's right edge (the panel content edge).
    run_right: f32,
    /// The bold size's right anchor (the reserved percent slot).
    size_right: f32,
    /// The clamped bar lane's x.
    bar_x: f32,
    rows_top: f32,
    pitch: f32,
}

impl LedgerProbe {
    /// The centre y of ledger row `r`.
    fn row_cy(&self, r: usize) -> f32 {
        self.rows_top + r as f32 * self.pitch + self.pitch / 2.0
    }

    /// The texts painted on row `r`'s centre line.
    fn row_texts(&self, r: usize) -> Vec<&Inked> {
        let cy = self.row_cy(r);
        self.inked
            .iter()
            .filter(|t| (t.cy - cy).abs() < 1.0)
            .collect()
    }

    /// Row `r`'s bar fill (panics when the row paints none).
    fn fill_of(&self, r: usize) -> egui::Rect {
        *self
            .fills
            .iter()
            .find(|f| (f.center().y - self.row_cy(r)).abs() < 1.0)
            .unwrap_or_else(|| panic!("row {r} carries a bar fill"))
    }
}

/// The headless ledger paint over the §9 mock root (the DF7 `run_ui`
/// discipline).
fn paint_mock_ledger() -> LedgerProbe {
    paint_ledger_state(&mut FileUsageState::mock_completed())
}

/// Run the headless ledger paint over `state` (the DF7 `run_ui` discipline)
/// and harvest the shapes + the painter's own frame-derived anchors,
/// re-derived for the assertions (FI3a: over the merged rows, so a drilled
/// file-ledger view anchors identically).
fn paint_ledger_state(state: &mut FileUsageState) -> LedgerProbe {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(420.0, 320.0));
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("ledger_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            ledger::paint_ledger(&mut child, rect, state);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the debug-asserted contract) before `output` drops.
    output.textures_delta.clear();

    let rows = ledger::ledger_rows(state);
    let run_right = rect.max.x - ROW_PAD_X;
    let pct_w = processes::measure(&ctx, theme::exo(theme::MICRO_SIZE), "100.0%");
    let size_right = run_right - pct_w - ledger::RUN_GAP;
    let size_w = rows
        .iter()
        .map(|r| {
            let font = theme::exo_bold(theme::LABEL_SIZE);
            processes::measure(&ctx, font, &ledger::row_size_text(&r.node, false))
        })
        .fold(0.0, f32::max);
    // The row rects anchor at the scroll viewport origin (a 1px inset
    // inside the panel edge) — the lane's NAME_LANE anchor rides it.
    let bar_x = (rect.min.x + 1.0 + ledger::NAME_LANE)
        .min(size_right - size_w - ledger::BAR_W - ledger::RUN_CLEAR);
    let rows_top = rect.min.y + chrome::CAP_H + 1.0;
    let pitch = ledger::ledger_pitch(rect.max.y - ledger::VIEW_BOT_INSET - rows_top, rows.len());
    let inked = inked_texts(&output.shapes);
    let fills = rects_with(&output.shapes, theme::INK_SUB);
    let tracks = rects_with(&output.shapes, theme::GUIDE_SECONDARY);
    // The FI3a loose-file dot markers (the only INK_DIM circles painted).
    let dots: Vec<egui::epaint::CircleShape> = output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Circle(c) if c.fill == theme::INK_DIM => Some(*c),
            _ => None,
        })
        .collect();
    LedgerProbe {
        inked,
        fills,
        tracks,
        dots,
        run_right,
        size_right,
        bar_x,
        rows_top,
        pitch,
    }
}

/// DF8: the headless ledger paint unifies the value run at the panel
/// edge — the bold white size sits on the reserved-slot anchor, the quiet
/// dim percent flush right of it (ONE column, never the old two-anchor
/// spread), and the sort headers ride the ledger's edges.
#[test]
fn ledger_paint_unifies_the_value_run_at_the_panel_edge() {
    let probe = paint_mock_ledger();
    // Row 0 — Projects: the run's two inks and weights.
    let row0 = probe.row_texts(0);
    assert_eq!(row0.len(), 3, "name + size + percent, no stray column");
    let size = row0
        .iter()
        .find(|t| t.text == "52.3 GB")
        .expect("Projects size run");
    assert!(
        (size.right - probe.size_right).abs() < 0.05,
        "size right edge on the reserved-slot anchor"
    );
    assert_eq!(size.color, theme::PRIMARY, "bold white");
    assert_eq!(size.size, theme::LABEL_SIZE);
    assert_eq!(size.family, "Exo-Bold");
    let pct = row0
        .iter()
        .find(|t| t.text == "40.9%")
        .expect("Projects percent");
    assert!(
        (pct.right - probe.run_right).abs() < 0.05,
        "percent flush at the panel edge"
    );
    assert_eq!(pct.color, theme::INK_DIM, "quiet dim");
    assert_eq!(pct.size, theme::MICRO_SIZE);
    assert_eq!(pct.family, "Exo");
    assert!(
        pct.left - size.right >= ledger::RUN_GAP - 0.05,
        "size and percent share one right-hand run"
    );
    // The sort headers: NAME on the lane inset, SIZE over the run's edge.
    let name_h = probe.inked.iter().find(|t| t.text == "NAME").expect("NAME");
    assert!((name_h.left - ROW_PAD_X).abs() < 0.05, "NAME lane inset");
    let size_h = probe.inked.iter().find(|t| t.text == "SIZE").expect("SIZE");
    assert!(
        (size_h.right - probe.run_right).abs() < 0.05,
        "the SIZE header rides the unified column"
    );
}

/// DF8: every non-boundary row's bar fill tracks its share of the mock's
/// 128.0 GB directory (the old max-child lane would paint row 0 full),
/// the lane clamps clear of the widest size string, and the boundary stub
/// fills nothing.
#[test]
fn ledger_paint_bars_track_the_share_of_the_parent() {
    let probe = paint_mock_ledger();
    // The §9 contract tree's root children (the mock's `dgb` rows are
    // tenths of a GB: `dgb(523)` = 52.3 GB of the 128.0 GB root).
    let shares = [
        (0usize, 52.3f32),
        (1, 31.0),
        (2, 18.4),
        (3, 11.4),
        (4, 9.6),
        (5, 4.2),
        (6, 1.1),
    ];
    assert_eq!(probe.fills.len(), shares.len(), "one fill per scanned row");
    for (r, gb) in shares {
        let fill = probe.fill_of(r);
        assert!(
            (fill.width() - ledger::BAR_W * gb / 128.0).abs() < 0.5,
            "row {r} fill = {}% of the directory",
            gb / 128.0 * 100.0
        );
        assert!((fill.height() - ledger::BAR_H).abs() < 0.01);
    }
    // The bar lane clamps clear of this frame's widest size string.
    let track = probe
        .tracks
        .iter()
        .find(|t| (t.center().y - probe.row_cy(0)).abs() < 1.0)
        .expect("row 0 track");
    assert!((track.min.x - probe.bar_x).abs() < 0.05, "bar lane clamp");
    let row0 = probe.row_texts(0);
    let size = row0.iter().find(|t| t.text == "52.3 GB").expect("size run");
    assert!(
        size.left - track.max.x >= ledger::RUN_CLEAR - 0.05,
        "the lane never collides with the size string"
    );
    // The boundary stub (row 7) fills nothing.
    let cy7 = probe.row_cy(7);
    assert!(
        probe.fills.iter().all(|f| (f.center().y - cy7).abs() > 1.0),
        "the boundary stub fills nothing"
    );
}

/// DF8: the boundary stub inks a single honest `—` — no percent beside
/// it (the unscanned row carries neither size nor share).
#[test]
fn ledger_paint_leaves_the_boundary_stub_a_single_dash() {
    let probe = paint_mock_ledger();
    let texts: Vec<&str> = probe.row_texts(7).iter().map(|t| t.text.as_str()).collect();
    assert!(
        texts.contains(&"/mnt/nas") && texts.contains(&"—"),
        "the stub inks its name + a single dash"
    );
    assert_eq!(texts.len(), 2, "no percent beside the dash");
}

/// FI3a: the merged row list — the bounded ledger sorts into the children
/// list, the `<N> other files` tail appends last (even mid-pack by size),
/// the Name column sorts A→Z, an empty ledger renders the plain children.
#[test]
fn ledger_rows_merge_the_direct_file_ledger() {
    let names = |s: &FileUsageState| -> Vec<String> {
        let rows = ledger::ledger_rows(s);
        rows.iter().map(|r| r.node.name.clone()).collect()
    };
    // The root's ledger is empty — the plain children list, all drillable.
    let root = FileUsageState::mock_completed();
    let rows = ledger::ledger_rows(&root);
    assert_eq!(rows.len(), 8, "the root's 8 child dirs, no file rows");
    assert!(
        rows.iter().all(|r| r.idx.is_some()),
        "root rows all drillable"
    );
    // Downloads: 5 ledger files size-descending + the tail, none drillable.
    let mut dl = FileUsageState::mock_completed();
    dl.drill_into(9);
    assert_eq!(
        names(&dl),
        vec![
            "ubuntu.iso",
            "fedora-workstation-live.iso",
            "archlinux-live.iso",
            "davinci-resolve.deb",
            "godot-4.3-stable.zip",
            "1,199 other files",
        ]
    );
    let dl_rows = ledger::ledger_rows(&dl);
    assert!(
        dl_rows.iter().all(|r| r.idx.is_none()),
        "file rows never drill"
    );
    assert_eq!(dl_rows[5].node.size_bytes, 100_000_000, "the 0.1 GB tail");
    // Videos: the 3.3 GB tail appends last even mid-pack by size.
    let mut vid = FileUsageState::mock_completed();
    vid.drill_into(5);
    let vrows = ledger::ledger_rows(&vid);
    assert_eq!(vrows.len(), 9, "8 ledger files + the tail");
    assert_eq!(vrows[8].node.name, "134 other files");
    assert_eq!(vrows[8].node.size_bytes, 3_300_000_000);
    // The Name column sorts the files A→Z with the tail still last.
    dl.toggle_sort(SortCol::Name);
    assert_eq!(
        names(&dl),
        vec![
            "archlinux-live.iso",
            "davinci-resolve.deb",
            "fedora-workstation-live.iso",
            "godot-4.3-stable.zip",
            "ubuntu.iso",
            "1,199 other files",
        ]
    );
}

/// FI3a: the headless paint over Downloads — file rows + tail render the
/// three-column grid (bar = share of the directory) with one dim dot per
/// non-drillable row; the root's empty ledger paints no dots.
#[test]
fn ledger_paint_renders_direct_files_and_the_tail() {
    let mut dl = FileUsageState::mock_completed();
    dl.drill_into(9);
    let probe = paint_ledger_state(&mut dl);
    let texts =
        |r: usize| -> Vec<&str> { probe.row_texts(r).iter().map(|t| t.text.as_str()).collect() };
    assert_eq!(
        texts(0),
        ["ubuntu.iso", "4.7 GB", "49.0%"],
        "the file row's run"
    );
    assert_eq!(
        texts(5),
        ["1,199 other files", "0.1 GB", "1.0%"],
        "the tail's run"
    );
    assert_eq!(probe.dots.len(), 6, "one dim dot per file/tail row");
    let fill_w = probe.fill_of(0).width();
    let want = ledger::BAR_W * 47.0 / 96.0;
    assert!((fill_w - want).abs() < 0.5, "file bar reads its share");
    // The root's empty ledger paints no dots — the children list is unchanged.
    let root = paint_mock_ledger();
    assert!(root.dots.is_empty(), "no dots without a loose-file ledger");
}

/// The ledger paint closure over `state` for the click/cursor harnesses.
fn ledger_paint<'s>(state: &'s mut FileUsageState, rect: Rect) -> impl FnMut(&mut egui::Ui) + 's {
    move |ui: &mut egui::Ui| {
        let mut child = egui::Ui::new(
            ui.ctx().clone(),
            egui::Id::unique("ledger_file_probe"),
            egui::UiBuilder::new().max_rect(rect),
        );
        ledger::paint_ledger(&mut child, rect, state);
    }
}

/// FI3a: a file row's click is a no-op (the drill stack stays put) and the
/// pointer keeps the default cursor — the root's dir row at the same point
/// still claims the pointing hand (the contrast proves the ledger painted).
#[test]
fn ledger_file_rows_never_drill() {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(420.0, 320.0));
    let pitch = ledger::ledger_pitch(rect.max.y - ledger::VIEW_BOT_INSET - chrome::CAP_H - 1.0, 6);
    let pos = egui::pos2(100.0, chrome::CAP_H + 1.0 + pitch / 2.0);
    let mut state = FileUsageState::mock_completed();
    state.drill_into(9); // Downloads: every row is a file/tail row
    click_at(rect, pos, ledger_paint(&mut state, rect));
    assert_eq!(state.drill(), &[9][..], "clicking a file row never drills");
    assert_eq!(
        cursor_icon_at(rect, pos, ledger_paint(&mut state, rect)),
        egui::CursorIcon::Default,
        "file rows claim no pointing hand"
    );
    // The contrast: the root's dir row at the same point claims the hand.
    let mut root = FileUsageState::mock_completed();
    assert_eq!(
        cursor_icon_at(rect, pos, ledger_paint(&mut root, rect)),
        egui::CursorIcon::PointingHand,
        "dir rows still claim the hand"
    );
}
