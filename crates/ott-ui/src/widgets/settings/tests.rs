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

/// W1a: a headless click on the CLOCK FORMAT box flips the draft (the
/// same two-pass click harness the geo trigger pins use).
#[test]
fn clock_format_click_flips_draft_headless() {
    use crate::widgets::testutil;
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut geo_action = None;
    let mut st = state();
    testutil::click_at(content, geo.clock_format.center(), |ui| {
        render_settings(ui, content, &mut st, &geo_view, &mut geo_action);
    });
    assert!(st.draft.clock_24h, "the click flipped the draft");
}

/// The pure layout keeps every control inside the content rect and ordered
/// (minus left of value left of plus; banner above the button band).
#[test]
fn layout_keeps_controls_inside_content() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    for rect in [
        geo.poll.minus,
        geo.poll.value,
        geo.poll.plus,
        geo.gpu_poll.minus,
        geo.interface,
        geo.ping,
        geo.web,
        geo.mode,
        geo.clock_format,
        geo.config_path,
        geo.geoip,
        geo.sunburst.minus,
        geo.sunburst.value,
        geo.sunburst.plus,
        geo.treemap.minus,
        geo.treemap.value,
        geo.treemap.plus,
        geo.reset,
        geo.save,
        geo.banner,
    ] {
        assert!(
            content.contains_rect(rect),
            "control outside content: {rect:?}"
        );
    }
    // PA10: the geo row + its footnote stay inside the content too.
    assert!(content.contains_rect(geo.geoip));
    assert!(geo.geoip_note.y <= content.max.y);
    // FU1: the depth steppers ride under the geo footnote, above the band.
    assert!(geo.sunburst.value.min.y > geo.geoip_note.y);
    assert!(geo.treemap.value.min.y > geo.sunburst.value.min.y);
    assert!(geo.treemap.plus.max.y <= geo.reset.min.y);
    // W1a: the CLOCK FORMAT toggle rides under the window-mode selector.
    assert!(geo.clock_format.min.y > geo.mode.max.y);
    assert_eq!(geo.clock_format.width(), geo.mode.width());
    // Left-to-right order inside a row: value box, `[-]`, `[+]`.
    assert!(geo.poll.value.max.x <= geo.poll.minus.min.x);
    assert!(geo.poll.minus.max.x <= geo.poll.plus.min.x);
    assert!(geo.banner.max.y <= geo.reset.min.y);
}

/// Q5 hover-cursor probe: one frame with the pointer parked at `at` over
/// the settings form painted from `content`, returning the frame's cursor
/// icon (shared headless helper, no wgpu).
fn icon_at(content: Rect, at: egui::Pos2, state: &mut SettingsState) -> egui::CursorIcon {
    use crate::widgets::testutil::cursor_icon_at;
    let geo_view = crate::widgets::geo_install::GeoDbView::default();
    let mut geo_action = None;
    cursor_icon_at(content, at, |ui| {
        render_settings(ui, content, state, &geo_view, &mut geo_action);
    })
}

/// Q5: every enabled settings control reports the pointing-hand cursor on
/// hover — steppers (including the GPU poll interval, always editable now
/// that the strip's visibility is probe-driven), both selector boxes and the
/// SAVE / RESET band — while disabled controls (SAVE with an invalid draft)
/// keep the default cursor and the real `TextEdit` field reports the text
/// cursor (egui built-in).
#[test]
fn controls_report_expected_cursor_icons() {
    let content = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 611.0));
    let geo = layout(content);
    let hand = egui::CursorIcon::PointingHand;

    let mut st = state();
    for (name, at) in [
        ("poll [-]", geo.poll.minus.center()),
        ("poll [+]", geo.poll.plus.center()),
        ("GPU poll [-]", geo.gpu_poll.minus.center()),
        ("GPU poll [+]", geo.gpu_poll.plus.center()),
        ("sunburst depth [-]", geo.sunburst.minus.center()),
        ("treemap depth [+]", geo.treemap.plus.center()),
        ("interface selector", geo.interface.center()),
        ("window-mode selector", geo.mode.center()),
        ("clock-format toggle", geo.clock_format.center()),
        ("RESET DEFAULTS", geo.reset.center()),
        ("SAVE (valid)", geo.save.center()),
    ] {
        assert_eq!(
            icon_at(content, at, &mut st),
            hand,
            "{name} lost the pointing-hand cursor"
        );
    }
    // The TextEdit target field reports egui's built-in text cursor.
    assert_eq!(
        icon_at(content, geo.ping.center(), &mut st),
        egui::CursorIcon::Text,
        "the ping TextEdit must report the text cursor"
    );

    // Invalid draft: SAVE disables (default cursor), the enabled controls
    // around it keep the hand.
    let mut st = state();
    st.draft.poll_interval_ms = 0;
    assert_eq!(
        icon_at(content, geo.save.center(), &mut st),
        egui::CursorIcon::Default,
        "SAVE with errors must stay on the default cursor"
    );
    assert_eq!(
        icon_at(content, geo.reset.center(), &mut st),
        hand,
        "RESET DEFAULTS stays enabled while a field is invalid"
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
    let at = Pos2::new(
        geo.geoip.max.x - super::render::GEO_BTN_W / 2.0,
        geo.geoip.center().y,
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
