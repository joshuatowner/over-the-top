//! S1/P0 unit tests: the save-base fidelity contract (unexposed config
//! keys round-trip through SAVE), the open-edge sync from the live loaded
//! config, the typed numeric buffers (parse/range/mirror semantics) and
//! the honest dirty count behind the footer's `N UNSAVED CHANGES`.

use super::*;

fn state() -> SettingsState {
    SettingsState::new(None, None)
}

/// A config carrying custom values in the UNEXPOSED keys (no Settings UI
/// exists for them — the P0 bug reset every one of them to defaults).
fn loaded_config() -> Config {
    Config {
        poll_interval_ms: 1_000,
        cpu_temp_interval_ms: 777,
        cpu_speed_interval_ms: 666,
        network_bandwidth_interval_ms: 3_333,
        ping_interval_ms: 9_999,
        web_interval_ms: 8_888,
        ui_scale: 1.5,
        alerts_bar_enabled: true,
        ..Config::default()
    }
}

/// P0 core: SAVE clones the loaded base and applies only the exposed
/// fields — every unexposed key round-trips instead of being reset to
/// `Config::default()`.
#[test]
fn save_preserves_unexposed_keys() {
    let dir = std::env::temp_dir().join("ott-settings-p0-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");

    let mut st = SettingsState::new(Some(path.clone()), None);
    st.sync_from_config(&loaded_config());
    // One exposed edit: poll 1000 → 300 through the typed buffer.
    st.numeric.poll = "300".to_owned();
    st.commit_numeric(Field::Poll);
    assert_eq!(st.draft.poll_interval_ms, 300);
    assert_eq!(st.unsaved_count(), 1, "only the poll field is dirty");

    st.save();
    let (loaded, diag) = Config::load_with_diagnostics(&path);
    assert_eq!(diag, None);
    // The exposed edit landed…
    assert_eq!(loaded.poll_interval_ms, 300);
    // …and every unexposed key survived the write.
    assert_eq!(loaded.cpu_temp_interval_ms, 777);
    assert_eq!(loaded.cpu_speed_interval_ms, 666);
    assert_eq!(loaded.network_bandwidth_interval_ms, 3_333);
    assert_eq!(loaded.ping_interval_ms, 9_999);
    assert_eq!(loaded.web_interval_ms, 8_888);
    assert_eq!(loaded.ui_scale, 1.5);
    assert!(loaded.alerts_bar_enabled, "the chrome gate round-trips");
    // The base refreshed: the dirty count drops to zero after the save.
    assert_eq!(st.unsaved_count(), 0);
    assert_eq!(st.applied, Some(loaded));

    std::fs::remove_dir_all(&dir).ok();
}

/// The open-edge sync: the draft, the save base and the typed buffers all
/// mirror the live loaded config (the form is a view of the current
/// config, not of defaults).
#[test]
fn open_sync_seeds_draft_base_and_buffers() {
    let mut st = state();
    let config = loaded_config();
    st.sync_from_config(&config);
    assert_eq!(st.draft, config, "the draft mirrors the loaded config");
    assert_eq!(st.base, config, "the save base mirrors it too");
    assert_eq!(st.numeric.poll, "1000", "the buffers re-sync");
    assert_eq!(st.unsaved_count(), 0);
    assert_eq!(st.status, None, "a fresh open carries no stale status");
}

/// The typed buffers: a valid value mirrors into the draft slot; a bad
/// buffer leaves the last-good draft value untouched and raises the
/// inline message through `errors()`.
#[test]
fn typed_buffers_validate_and_mirror() {
    let mut st = state();
    st.numeric.poll = "300".to_owned();
    st.commit_numeric(Field::Poll);
    assert_eq!(st.draft.poll_interval_ms, 300);
    assert!(st.errors().is_empty());

    // Text: the draft keeps 300, the error names the whole-number rule.
    st.numeric.poll = "abc".to_owned();
    st.commit_numeric(Field::Poll);
    assert_eq!(st.draft.poll_interval_ms, 300, "the last-good value stands");
    assert!(
        st.errors()
            .contains(&"poll_interval_ms must be a whole number 200-60000 ms".to_owned()),
        "got: {:?}",
        st.errors()
    );

    // Out of range: same grammar as the draft-value error.
    st.numeric.poll = "100".to_owned();
    st.commit_numeric(Field::Poll);
    assert_eq!(st.draft.poll_interval_ms, 300);
    assert!(st
        .errors()
        .contains(&"poll_interval_ms = 100 must be 200-60000 ms".to_owned()));

    // Back into range: the slot mirrors again, the errors clear.
    st.numeric.poll = "200".to_owned();
    st.commit_numeric(Field::Poll);
    assert_eq!(st.draft.poll_interval_ms, 200);
    assert!(st.errors().is_empty());

    // The history floor validates through the same path.
    st.numeric.history = "0".to_owned();
    st.commit_numeric(Field::History);
    assert!(st
        .errors()
        .iter()
        .any(|e| e == "history_samples = 0 must be 10-1000"));
}

/// An invalid draft (typed or direct) blocks the write — the file stays
/// untouched and the error lifts into the footer/banner.
#[test]
fn invalid_buffer_blocks_save() {
    let dir = std::env::temp_dir().join("ott-settings-invalid-save-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    let mut st = SettingsState::new(Some(path.clone()), None);
    st.numeric.poll = "50".to_owned();
    st.commit_numeric(Field::Poll);
    st.save();
    assert!(!path.exists(), "an invalid buffer must never be written");
    assert!(st.applied.is_none());
    assert!(st.banner().is_some_and(|(_, err)| err));
    std::fs::remove_dir_all(&dir).ok();
}

/// RESET DEFAULTS restores the draft and re-syncs the typed buffers from
/// the restored slots (the foot gun of a stale buffer is gone).
#[test]
fn reset_re_syncs_buffers() {
    let mut st = state();
    st.numeric.poll = "abc".to_owned();
    st.commit_numeric(Field::Poll);
    st.numeric.history = "  ".to_owned();
    st.reset_defaults();
    assert_eq!(st.draft, Config::default());
    assert_eq!(st.numeric.poll, "256");
    assert_eq!(st.numeric.history, "100");
    assert!(st.errors().is_empty());
    assert_eq!(
        st.banner(),
        Some((
            "defaults restored — SAVE to write config.toml".to_owned(),
            false
        ))
    );
}

/// The footer's dirty count is honest: every exposed edit counts once,
/// the unexposed chrome gate never counts, and a stepper nudge counts
/// (its buffer re-syncs with the slot).
#[test]
fn unsaved_count_is_honest() {
    let mut st = state();
    assert_eq!(st.unsaved_count(), 0);

    st.numeric.poll = "300".to_owned();
    st.commit_numeric(Field::Poll);
    assert_eq!(st.unsaved_count(), 1);

    st.cycle_clock_format();
    st.cycle_mode();
    assert_eq!(st.unsaved_count(), 3);

    // The chrome gate is unexposed — it never lands in the count.
    st.sync_alerts_bar_gate(true);
    assert_eq!(st.unsaved_count(), 3);
    assert!(st.draft.alerts_bar_enabled && st.base.alerts_bar_enabled);

    // A stepper nudge moves the slot AND the buffer together.
    st.step(Field::Poll, STEP_MS);
    assert_eq!(st.draft.poll_interval_ms, 400);
    assert_eq!(st.numeric.poll, "400");
    assert_eq!(st.unsaved_count(), 3);
}

/// S2 compatibility: the legacy boolean reads/writes the rail category.
#[test]
fn rules_mode_helper_maps_the_category() {
    let mut st = state();
    assert!(!st.rules_mode());
    st.set_rules_mode(true);
    assert_eq!(st.category, SettingsCategory::AlertRules);
    assert!(st.rules_mode());
    st.set_rules_mode(false);
    assert_eq!(st.category, SettingsCategory::Polling);
    assert!(!st.rules_mode());
    // The rail labels are the v4 blueprint's ALL-CAPS micro-caps.
    let labels: Vec<&str> = SettingsCategory::ALL.iter().map(|c| c.label()).collect();
    assert_eq!(
        labels,
        ["POLLING", "NETWORK", "DISPLAY", "ALERT RULES", "FILE"]
    );
}
