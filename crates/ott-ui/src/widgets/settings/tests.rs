//! S4 unit tests: validation ranges, stepper saturation, save/reset/file
//! semantics and the headless render guard (no wgpu needed).

use super::*;

fn state() -> SettingsState {
    SettingsState::new(None, None)
}

/// Defaults validate clean; a sub-floor poll interval (the mock's `0 ms`
/// invalid edit) flags exactly the poll key with the range message.
#[test]
fn defaults_validate_clean_and_sub_floor_poll_flags() {
    let st = state();
    assert!(
        st.errors().is_empty(),
        "defaults must validate: {:?}",
        st.errors()
    );

    let mut st = state();
    st.draft.poll_interval_ms = 100;
    let errs = st.errors();
    assert_eq!(errs.len(), 1);
    assert!(
        errs[0].starts_with("poll_interval_ms = 100 must be 200-60000 ms"),
        "got: {}",
        errs[0]
    );
    assert_eq!(
        st.banner(),
        Some((errs[0].clone(), true)),
        "the field error is the banner"
    );
}

/// Upper bounds and empty targets also flag (history > 1000, empty ping).
#[test]
fn upper_bounds_and_empty_targets_flag() {
    let mut st = state();
    st.draft.history_samples = 5_000;
    st.draft.ping_target = "  ".to_owned();
    let errs = st.errors();
    assert!(errs.iter().any(|e| e.starts_with("history_samples")));
    assert!(errs.iter().any(|e| e == "ping_target must not be empty"));
}

/// Steppers nudge and saturate at zero without panicking; the `+` side
/// climbs back into the valid range.
#[test]
fn steppers_nudge_and_saturate() {
    let mut st = state();
    for _ in 0..10 {
        st.step(Field::Poll, -STEP_MS);
    }
    assert_eq!(st.draft.poll_interval_ms, 0, "saturates, never wraps");
    assert!(st
        .errors()
        .iter()
        .any(|e| e.starts_with("poll_interval_ms")));
    for _ in 0..6 {
        st.step(Field::Poll, STEP_MS);
    }
    assert_eq!(st.draft.poll_interval_ms, 600);
    assert!(st.errors().is_empty());
    // History steps by 10 and saturates.
    let mut st = state();
    for _ in 0..20 {
        st.step(Field::History, -STEP_SAMPLES);
    }
    assert_eq!(st.draft.history_samples, 0);
    st.step(Field::History, STEP_SAMPLES);
    assert_eq!(st.draft.history_samples, 10);
}

/// FU1: the depth steppers nudge by 1 and validate against their bands —
/// stepping the sunburst below 1 flags `sunburst_depth = 0 must be 1-8`
/// (the banner trigger), and the stepper climbing past the ceiling is
/// caught by the same range check.
#[test]
fn depth_steppers_nudge_and_validate() {
    let mut st = state();
    assert_eq!(st.draft.sunburst_depth, 5);
    assert_eq!(st.draft.treemap_depth, 2);
    assert_eq!(field_value(Field::SunburstDepth, &st.draft), "5");
    assert_eq!(field_value(Field::TreemapDepth, &st.draft), "2");

    // Below the floor: saturating nudge + the range check.
    for _ in 0..6 {
        st.step(Field::SunburstDepth, -STEP_DEPTH);
    }
    assert_eq!(st.draft.sunburst_depth, 0, "saturates, never wraps");
    let errs = st.errors();
    assert!(
        errs.iter().any(|e| e == "sunburst_depth = 0 must be 1-8"),
        "got: {errs:?}"
    );
    st.step(Field::SunburstDepth, STEP_DEPTH);
    assert!(st.errors().is_empty(), "1 is the floor, valid again");

    // Past the ceiling the same check catches it (the treemap tops at 6).
    for _ in 0..5 {
        st.step(Field::TreemapDepth, STEP_DEPTH);
    }
    assert_eq!(st.draft.treemap_depth, 7);
    assert!(st
        .errors()
        .iter()
        .any(|e| e == "treemap_depth = 7 must be 1-6"));
}

/// RESET DEFAULTS restores the draft and reports a dim status line; the
/// banner is no longer an error.
#[test]
fn reset_restores_defaults() {
    let mut st = state();
    st.draft.poll_interval_ms = 0;
    st.draft.gpu_poll_interval_ms = 9_000;
    st.reset_defaults();
    assert_eq!(st.draft, Config::default());
    assert_eq!(
        st.banner(),
        Some((
            "defaults restored — SAVE to write config.toml".to_owned(),
            false
        ))
    );
}

/// SAVE with errors never writes and lifts the file diagnostic into the
/// banner; a valid save writes the TOML (round-tripping through
/// `Config::load`) and publishes `applied` for the app's live apply.
#[test]
fn save_respects_validation_and_round_trips() {
    let dir = std::env::temp_dir().join("ott-settings-save-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");

    let mut st = SettingsState::new(Some(path.clone()), None);
    st.draft.poll_interval_ms = 0;
    st.save();
    assert!(!path.exists(), "invalid drafts must never be written");
    assert!(st.applied.is_none());
    assert!(st.banner().is_some_and(|(_, err)| err));

    let mut st = SettingsState::new(Some(path.clone()), None);
    st.draft.gpu_poll_interval_ms = 3_000;
    st.draft.detail_window_mode = DetailWindowMode::InlineFull;
    st.save();
    let applied = st.applied.clone().expect("valid save publishes applied");
    assert_eq!(applied, st.draft);
    let (loaded, diag) = Config::load_with_diagnostics(&path);
    assert_eq!(diag, None);
    assert_eq!(loaded, st.draft);
    assert!(
        st.banner().is_some_and(|(_, err)| !err),
        "status, not error"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// A startup file diagnostic shows in the banner (red) until a successful
/// save clears it.
#[test]
fn startup_file_error_surfaces_until_save() {
    let dir = std::env::temp_dir().join("ott-settings-file-err-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    let mut st = SettingsState::new(
        Some(path.clone()),
        Some("ignoring malformed config x".into()),
    );
    assert_eq!(
        st.banner(),
        Some(("ignoring malformed config x".to_owned(), true))
    );
    st.save();
    assert!(!path.exists() || st.banner().is_some_and(|(_, err)| !err));
    std::fs::remove_dir_all(&dir).ok();
}

/// The window-mode selector cycles through the four display modes. DF10
/// retired the interface selector's cycle — the dropdown picks directly
/// (pinned by `interface_dropdown_opens_selects_and_closes`).
#[test]
fn mode_selector_cycles_and_wraps() {
    let modes = [
        DetailWindowMode::Auto,
        DetailWindowMode::InlineModal,
        DetailWindowMode::InlineFull,
        DetailWindowMode::NativeWindow,
    ];
    let mut st = state();
    for want in modes.iter().cycle().take(9).skip(1) {
        st.cycle_mode();
        assert_eq!(st.draft.detail_window_mode, *want);
    }
}

/// W1a: the CLOCK FORMAT toggle flips the draft between 12H and 24H and
/// clears any stale status line (the same feedback contract as the other
/// draft edits).
#[test]
fn clock_format_toggle_flips_draft() {
    let mut st = state();
    assert!(!st.draft.clock_24h, "12-hour is the default");
    st.status = Some("stale".to_owned());
    st.cycle_clock_format();
    assert!(st.draft.clock_24h);
    assert_eq!(st.status, None, "the edit clears stale feedback");
    st.cycle_clock_format();
    assert!(!st.draft.clock_24h);
}

/// W1a/S2: a headless click on the CLOCK FORMAT segmented toggle flips the
/// draft (the same two-pass click harness the geo trigger pins use — the
/// toggle's middle-boundary click resolves to the `24H` cell).
#[test]
fn clock_format_click_flips_draft_headless() {
    use crate::widgets::testutil;
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let clock = find_row(&geo, RowKind::Clock).expect("the clock row");
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut geo_action = None;
    let mut st = state();
    testutil::click_at(content, clock.control.center(), |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut geo_action);
    });
    assert!(st.draft.clock_24h, "the click flipped the draft");
}

/// S2: the pure layout keeps the rail and every row inside the content
/// rect and ordered — the rail left of the ledger, the uniform 220px
/// controls right-aligned to the ledger edge and the sections stacking
/// top-down at the 32px row pitch.
#[test]
fn layout_keeps_rail_and_rows_inside_content() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    // The five rail items ride the content's left edge; the ledger rides
    // right of the rail.
    for rect in geo.rail_items {
        assert!(
            content.contains_rect(rect),
            "rail item outside content: {rect:?}"
        );
    }
    assert!(geo.ledger_x > geo.rail_items[0].max.x);
    // Every row's label + control + dirty square stays inside the content,
    // the control keeps the uniform width and right-aligns to the ledger,
    // and the rows ride the 32px pitch.
    for section in &geo.sections {
        for row in &section.rows {
            assert!(content.contains_rect(row.label), "label escapes: {row:?}");
            assert!(
                content.contains_rect(row.control),
                "control escapes: {row:?}"
            );
            assert!(
                content.contains_rect(row.dirty),
                "dirty square escapes: {row:?}"
            );
            assert_eq!(row.control.width(), layout::CTRL_W);
            assert_eq!(row.control.max.x, geo.ledger_right);
        }
        for pair in section.rows.windows(2) {
            assert_eq!(pair[1].cy - pair[0].cy, layout::ROW_PITCH);
        }
    }
    for pair in geo.sections.windows(2) {
        assert!(pair[1].top >= pair[0].bottom, "sections overlap: {pair:?}");
    }
}

/// S2: the pinned footer band sits below the scroll body at the content
/// bottom — hairline, RESET/SAVE buttons and the scroll viewport all inside
/// the content rect and ordered.
#[test]
fn layout_pins_footer_band_inside_content() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    assert_eq!(geo.footer.max.y, content.max.y);
    assert!(
        content.contains_rect(geo.reset_btn),
        "RESET escapes: {:?}",
        geo.reset_btn
    );
    assert!(
        content.contains_rect(geo.save_btn),
        "SAVE escapes: {:?}",
        geo.save_btn
    );
    assert!(geo.footer_line_y < geo.reset_btn.min.y);
    assert!(
        geo.reset_btn.max.x <= geo.save_btn.min.x,
        "footer buttons overlap"
    );
    // The scroll body ends at the footer hairline.
    assert_eq!(geo.body.max.y, geo.footer_line_y);
}

/// Q5 hover-cursor probe: one frame with the pointer parked at `at` over
/// the settings form painted from `content`, returning the frame's cursor
/// icon (shared headless helper, no wgpu). The rail categories live in
/// [`super::render_settings_shell`] (the rail rides both views), so the
/// probe rides the shell with an empty rule list.
fn icon_at(content: Rect, at: egui::Pos2, state: &mut SettingsState) -> egui::CursorIcon {
    use crate::widgets::testutil::cursor_icon_at;
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut geo_action = None;
    cursor_icon_at(content, at, |ui| {
        super::render_settings_shell(
            ui,
            content,
            state,
            &[],
            &mut None,
            &geo_view,
            &mut geo_action,
        );
    })
}

/// Q5/S2: every enabled settings control reports the pointing-hand cursor
/// on hover — the rail categories, the interface selector, both segmented
/// toggles and the SAVE / RESET band — while disabled controls (SAVE with
/// an invalid draft) keep the default cursor and the real `TextEdit` fields
/// report the text cursor (egui built-in). The v4 form carries no steppers.
#[test]
fn controls_report_expected_cursor_icons() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let hand = egui::CursorIcon::PointingHand;
    let interface = find_row(&geo, RowKind::Interface).expect("the interface row");
    let mode = find_row(&geo, RowKind::Mode).expect("the mode row");
    let clock = find_row(&geo, RowKind::Clock).expect("the clock row");
    let ping = find_row(&geo, RowKind::Ping).expect("the ping row");

    let mut st = state();
    for (name, at) in [
        ("rail POLLING", geo.rail_items[0].center()),
        ("rail ALERT RULES", geo.rail_items[3].center()),
        ("interface selector", interface.control.center()),
        ("window-mode toggle", mode.control.center()),
        ("clock-format toggle", clock.control.center()),
        ("RESET", geo.reset_btn.center()),
        ("SAVE (valid)", geo.save_btn.center()),
    ] {
        assert_eq!(
            icon_at(content, at, &mut st),
            hand,
            "{name} lost the pointing-hand cursor"
        );
    }
    // The TextEdit target field reports egui's built-in text cursor.
    assert_eq!(
        icon_at(content, ping.control.center(), &mut st),
        egui::CursorIcon::Text,
        "the ping TextEdit must report the text cursor"
    );

    // Invalid draft: SAVE disables (default cursor), the enabled controls
    // around it keep the hand.
    let mut st = state();
    st.draft.poll_interval_ms = 0;
    assert_eq!(
        icon_at(content, geo.save_btn.center(), &mut st),
        egui::CursorIcon::Default,
        "SAVE with errors must stay on the default cursor"
    );
    assert_eq!(
        icon_at(content, geo.reset_btn.center(), &mut st),
        hand,
        "RESET stays enabled while a field is invalid"
    );
}

/// PA10: the geo trigger contract — an enabled trigger routes
/// [`GeoAction::Download`](crate::widgets::geo_install::GeoAction::Download)
/// and reports the pointing-hand cursor; a busy (downloading) trigger
/// allocates no click area, routes nothing and keeps the default cursor.
#[test]
fn geo_trigger_click_and_cursor_contract() {
    use crate::widgets::{
        geo_install::{GeoAction, GeoDbView},
        testutil,
    };
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let geoip = find_row(&geo, RowKind::GeoIp).expect("the geo row");
    let at = Pos2::new(
        geoip.control.max.x - super::rows::GEO_BTN_W / 2.0,
        geoip.control.center().y,
    );
    let idle = GeoDbView::default();
    let busy = GeoDbView {
        installed: None,
        status: ott_core::DownloadStatus::Downloading {
            bytes: 1,
            total: Some(4),
        },
    };

    // Enabled: the click routes the download action.
    let mut action = None;
    testutil::click_at(content, at, |ui| {
        render_settings(ui, content, &mut state(), &idle, &mut action);
    });
    assert_eq!(action, Some(GeoAction::Download), "the trigger fires");
    let hand = testutil::cursor_icon_at(content, at, |ui| {
        let mut none = None;
        render_settings(ui, content, &mut state(), &idle, &mut none);
    });
    assert_eq!(hand, egui::CursorIcon::PointingHand);

    // Busy: no click area → no action, default cursor.
    let mut action = None;
    testutil::click_at(content, at, |ui| {
        render_settings(ui, content, &mut state(), &busy, &mut action);
    });
    assert_eq!(action, None, "a busy trigger never routes");
    let icon = testutil::cursor_icon_at(content, at, |ui| {
        let mut none = None;
        render_settings(ui, content, &mut state(), &busy, &mut none);
    });
    assert_eq!(icon, egui::CursorIcon::Default);
}

/// Headless render guard: modal, full-viewport and degenerate rects paint
/// without panicking on a bare egui context (invalid draft included).
#[test]
fn render_settings_is_panic_free_headless() {
    let ctx = egui::Context::default();
    let mut st = state();
    st.draft.poll_interval_ms = 0;
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut geo_action = None;
    for rect in [
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::new(860.0, 531.0)),
        Rect::from_min_size(Pos2::ZERO, Vec2::ZERO),
    ] {
        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("settings_render"),
            egui::UiBuilder::new().max_rect(rect),
        );
        render_settings(&mut ui, rect, &mut st, &geo_view, &mut geo_action);
    }
}
