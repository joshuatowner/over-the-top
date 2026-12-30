//! T35 unit tests: modal geometry, v1 label formatting, selection toggle,
//! and the no-op kill contract.

use super::*;

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))
}

/// v1 stack at 1440×900: centered 720×520 panel, header rule at +48, table
/// head [+69,+104), and the banner slot above the buttons.
#[test]
fn geometry_centers_panel_and_stacks_v1_bands() {
    let geo = modal_geometry(screen(), false, false);
    assert_eq!(
        (geo.panel.min, geo.panel.max),
        (Pos2::new(360.0, 190.0), Pos2::new(1080.0, 710.0))
    );
    assert_eq!(geo.header_rule_y, 190.0 + 48.0);
    assert_eq!(geo.table_head.min.y, 190.0 + 69.0);
    assert_eq!(geo.table_head.height(), ROW_H);
    assert_eq!(geo.table_body.min.y, geo.table_head.max.y);
    // No banner: the body runs to 10px above the buttons; the banner band
    // still sits in its (unused) slot above them.
    assert_eq!(geo.table_body.max.y, geo.buttons[0].min.y - GAP);
    assert_eq!(geo.banner.max.y, geo.buttons[0].min.y - GAP);
    assert_eq!(geo.banner.height(), BANNER_H);
}

/// Button band: equal halves of the content width with a 10px gap, 10px
/// above the panel bottom; close: 24px square flush top-right, centered on
/// the header text band.
#[test]
fn geometry_places_buttons_and_close() {
    let geo = modal_geometry(screen(), false, false);
    let content_w = geo.table_body.width();
    let btn_w = (content_w - GAP) / 2.0;
    assert_eq!(geo.buttons[0].width(), btn_w);
    assert_eq!(geo.buttons[1].min.x, geo.buttons[0].max.x + GAP);
    assert_eq!(geo.buttons[0].height(), BTN_H);
    assert_eq!(geo.buttons[0].min.y, geo.panel.max.y - 10.0 - BTN_H);

    // NC10: the close button rides the shared ✕/⛶ grammar — the 24×24 hit
    // rect derives from the one `detail_shell::BTN_HIT` constant.
    assert_eq!(CLOSE, detail_shell::BTN_HIT);
    assert_eq!(geo.close.width(), CLOSE);
    assert_eq!(geo.close.max.x, geo.panel.max.x - PAD);
    assert_eq!(geo.close.center().y, geo.panel.min.y + PAD + TEXT_H / 2.0);
}

/// Showing the banner shrinks the table body by exactly the banner band;
/// the banner sits directly above the buttons in both cases.
#[test]
fn banner_shown_shrinks_table_body_by_its_band() {
    let off = modal_geometry(screen(), false, false);
    let on = modal_geometry(screen(), true, false);
    assert_eq!(on.panel, off.panel);
    assert_eq!(on.buttons, off.buttons);
    assert_eq!(
        on.table_body.max.y - off.table_body.max.y,
        -BANNER_H,
        "body gives up exactly the banner band (the 10px margin lives in the band slot)"
    );
    assert_eq!(on.banner.max.y, on.buttons[0].min.y - GAP);
    assert_eq!(on.banner.height(), BANNER_H);
    assert_eq!(on.table_body.max.y, on.banner.min.y);
}

/// Small screens clamp the panel to `screen - 2·margin` while staying centered.
#[test]
fn panel_clamps_to_small_screens() {
    let small = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 400.0));
    let geo = modal_geometry(small, false, false);
    assert_eq!(geo.panel.width(), 500.0 - 2.0 * SCREEN_MARGIN);
    assert_eq!(geo.panel.height(), 400.0 - 2.0 * SCREEN_MARGIN);
    assert_eq!(geo.panel.center(), small.center());
    // Degenerate sizes must not invert the body rect.
    let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(120.0, 120.0));
    let geo = modal_geometry(tiny, true, false);
    assert!(geo.table_body.height() >= 0.0);
}

/// PID rows tile the table body top-down at the 35px pitch (scroll offset 0).
#[test]
fn pid_rows_tile_the_table_body() {
    let geo = modal_geometry(screen(), false, false);
    let r0 = pid_row_rect(&geo, 0);
    let r1 = pid_row_rect(&geo, 1);
    assert_eq!(r0.min, geo.table_body.min);
    assert_eq!(r1.min.y - r0.min.y, ROW_H);
    assert_eq!(r0.width(), geo.table_body.width());
    // Columns span exactly the body width (fractions sum to 1).
    let last = column_left(&geo, 4) + COLUMNS[4] * geo.table_body.width();
    assert!((last - geo.table_body.max.x).abs() < 1e-3);
}

/// v1 `processActionButtons` target formatting.
#[test]
fn stop_labels_follow_v1_selection_format() {
    assert_eq!(stop_label(false, None), "STOP ALL");
    assert_eq!(stop_label(true, None), "FORCE STOP ALL");
    assert_eq!(stop_label(false, Some(1002)), "STOP PID 1002");
    assert_eq!(stop_label(true, Some(1002)), "FORCE STOP PID 1002");
}

/// T35 contract: the kill path never branches — every argument combination
/// returns the POC banner (no signal-sending code path exists to take).
#[test]
fn no_op_kill_always_returns_the_poc_banner() {
    for group in ["chrome", ""] {
        for pid in [None, Some(1), Some(u32::MAX)] {
            for force in [false, true] {
                assert_eq!(no_op_kill(group, pid, force), KILL_DISABLED_BANNER);
            }
        }
    }
}

/// Opening resets selection/banner; row clicks toggle the selection (v1
/// `handlePidSelect` deselects on re-click).
#[test]
fn state_opens_fresh_and_selection_toggles() {
    let mut state = ProcessDetailState::open("chrome");
    assert_eq!(state.group_name, "chrome");
    assert_eq!(state.selected_pid, None);
    assert_eq!(state.banner, None);

    state.toggle_selection(1002);
    assert_eq!(state.selected_pid, Some(1002));
    state.toggle_selection(1003);
    assert_eq!(state.selected_pid, Some(1003), "switching rows re-selects");
    state.toggle_selection(1003);
    assert_eq!(state.selected_pid, None, "re-click deselects");
    // A full toggle cycle returns to the freshly-opened state.
    assert_eq!(ProcessDetailState::open("chrome"), state);
}

/// Q5: the modal's clickable chrome — STOP / FORCE STOP, a PID row and the
/// ✕ close — report the pointing-hand cursor on hover, while the
/// click-absorbing backdrop outside the panel keeps the default cursor.
#[test]
fn clickable_modal_chrome_reports_pointing_hand() {
    use crate::widgets::testutil::cursor_icon_at;
    use ott_core::ProcessInstance;

    let group = ProcessGroup {
        name: "chrome".to_owned(),
        cpu: 28.5,
        mem: 1031 * 1024 * 1024,
        processes: vec![ProcessInstance {
            pid: 1002,
            name: "chrome".to_owned(),
            command: "/opt/chrome/chrome".to_owned(),
            cpu: 12.0,
            mem: 512 * 1024 * 1024,
        }],
    };
    let geo = modal_geometry(screen(), false, false);
    // Fresh modal state per frame: nothing is clicked here, only hovered.
    let render = |ui: &mut egui::Ui| {
        let mut state = ProcessDetailState::open("chrome");
        assert!(!paint(ui, screen(), &mut state, &group));
    };

    for (name, at) in [
        ("STOP", geo.buttons[0].center()),
        ("FORCE STOP", geo.buttons[1].center()),
        ("close ✕", geo.close.center()),
        ("PID row", pid_row_rect(&geo, 0).center()),
    ] {
        assert_eq!(
            cursor_icon_at(screen(), at, &render),
            egui::CursorIcon::PointingHand,
            "{name} lost the pointing-hand cursor"
        );
    }

    // The backdrop absorbs clicks but is not a control: top-left corner,
    // outside the panel — default cursor.
    let corner = screen().min + Vec2::splat(10.0);
    assert_eq!(
        cursor_icon_at(screen(), corner, &render),
        egui::CursorIcon::Default,
        "the click-absorbing backdrop must not claim the hand cursor"
    );
}

/// F1: the expanded modal ignores the v1 size cap and fills the display
/// area with the tiny outer margin (centered); the standard modal keeps
/// the 720×520 cap. The expand hit area is the unframed square (FUP4:
/// matched to the ✕) directly left of the ✕ on the header line, in both
/// states.
#[test]
fn expanded_geometry_fills_display_and_keeps_the_expand_button() {
    let s = screen();
    let std = modal_geometry(s, false, false);
    let exp = modal_geometry(s, false, true);
    assert_eq!(std.panel.width(), PANEL_W);
    assert_eq!(std.panel.height(), PANEL_H);
    assert_eq!(
        exp.panel.width(),
        s.width() - 2.0 * detail_shell::EXPANDED_MARGIN
    );
    assert_eq!(
        exp.panel.height(),
        s.height() - 2.0 * detail_shell::EXPANDED_MARGIN
    );
    assert_eq!(exp.panel.center(), s.center());
    assert!(exp.panel.width() > std.panel.width());
    for geo in [&std, &exp] {
        assert_eq!(geo.expand.width(), detail_shell::EXPAND);
        assert_eq!(geo.expand.height(), detail_shell::EXPAND);
        assert_eq!(geo.expand.max.x, geo.close.min.x - CLOSE_GAP);
        assert_eq!(geo.expand.center().y, geo.close.center().y);
    }
}

/// F1: the expand button reports the pointing-hand cursor on hover and a
/// click flips `state.expanded` (expand → restore on the second click,
/// resolved against each state's own button rect).
#[test]
fn expand_button_click_toggles_the_state() {
    use crate::widgets::testutil::{click_at, cursor_icon_at};

    let group = ProcessGroup {
        name: "chrome".to_owned(),
        cpu: 28.5,
        mem: 1031 * 1024 * 1024,
        processes: vec![],
    };
    let std_geo = modal_geometry(screen(), false, false);
    let exp_geo = modal_geometry(screen(), false, true);
    let mut state = ProcessDetailState::open("chrome");

    assert_eq!(
        cursor_icon_at(
            screen(),
            std_geo.expand.center(),
            &mut |ui: &mut egui::Ui| {
                paint(ui, screen(), &mut state, &group);
            }
        ),
        egui::CursorIcon::PointingHand,
        "the expand button lost the pointing-hand cursor"
    );
    click_at(
        screen(),
        std_geo.expand.center(),
        &mut |ui: &mut egui::Ui| {
            paint(ui, screen(), &mut state, &group);
        },
    );
    assert!(state.expanded, "the expand click flips the state");
    click_at(
        screen(),
        exp_geo.expand.center(),
        &mut |ui: &mut egui::Ui| {
            paint(ui, screen(), &mut state, &group);
        },
    );
    assert!(!state.expanded, "a second click restores");
}

/// NC8: every PID-table cell strict-fits its column span — a u32-max pid,
/// an 80-char name, a 305-char command and wide cpu/mem readouts all
/// ellipsize inside their own columns instead of bleeding into the
/// neighbouring column (the small screen squeezes every column below its
/// verbatim width, forcing all five overruns).
#[test]
fn pid_row_cells_ellipsis_fit_their_columns() {
    use ott_core::ProcessInstance;

    let group = ProcessGroup {
        name: "victim".to_owned(),
        cpu: 0.0,
        mem: 0,
        processes: vec![ProcessInstance {
            pid: u32::MAX,
            name: "n".repeat(80),
            command: format!("/opt/{}", "c".repeat(300)),
            cpu: 350.0,
            mem: u64::MAX,
        }],
    };
    let inst = &group.processes[0];
    // Small screen: the 400×300 panel squeezes every column below its
    // verbatim width.
    let small = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 400.0));
    let geo = modal_geometry(small, false, false);
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(small),
            ..Default::default()
        },
        |ui| {
            let mut state = ProcessDetailState::open("victim");
            paint(ui, small, &mut state, &group);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the testutil contract) before `output` drops.
    output.textures_delta.clear();
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    let font = theme::exo(FONT_SIZE);
    // The column's text budget: its fraction of the body width minus the
    // symmetric 8px cell pads (the v1 grammar every cell rides).
    let cell_w = |i: usize| COLUMNS[i] * geo.table_body.width() - 2.0 * CELL_PAD;
    let sources = [
        inst.pid.to_string(),
        inst.name.clone(),
        inst.command.clone(),
        format!("{:.2}%", inst.cpu),
        format::format_binary_bytes(inst.mem),
    ];
    for (i, src) in sources.iter().enumerate() {
        assert!(
            !texts.iter().any(|t| t == src),
            "the verbatim cell {i} ({src:?}) must not bleed"
        );
        assert!(
            texts.iter().any(|t| {
                t.ends_with('…')
                    && src.starts_with(&t[..t.len() - '…'.len_utf8()])
                    && processes::measure(&ctx, font.clone(), t) <= cell_w(i) + 0.5
            }),
            "cell {i} never ellipsized into its {:?}px column: {texts:?}",
            cell_w(i)
        );
    }
}
