//! S4: the light Settings page (D3 `settings_alt1` grammar, kept light).
//!
//! Rendered inside the shared [`crate::widgets::detail_shell`] content rect —
//! it works on both the modal and the full-viewport surface: a two-column
//! monochrome form over the S4 option set (polling cadences, network targets,
//! detail window mode) plus the config-path readout, a `#c40606` validation
//! banner and the SAVE / RESET DEFAULTS button band.
//!
//! Split for the file-size gate: [`layout`] holds the pure geometry,
//! [`render_settings`] the painter-drawn D3 control grammar, and this module
//! the editable [`SettingsState`] (draft config + last-good-value
//! validation). Draft edits never touch the live config until SAVE writes
//! `config.toml` with zero errors; intervals and probe targets then apply on
//! restart, while display mode applies live (the app consumes
//! [`SettingsState::applied`]). The GPU strip has no toggle — visibility
//! follows the runtime provider probe (v1 `gpuPresent()`); only its poll
//! cadence is editable.

use std::path::PathBuf;

use ott_core::{
    Config, DetailWindowMode, MAX_SUNBURST_DEPTH, MAX_TREEMAP_DEPTH, MIN_POLL_INTERVAL_MS,
    MIN_SUNBURST_DEPTH, MIN_TREEMAP_DEPTH,
};

mod layout;
mod popup;
mod render;
mod rules;

pub use layout::{layout, FieldRects, RowRects};
pub use render::{render_settings, MODE_LABELS, STEP_DEPTH, STEP_MS, STEP_SAMPLES};
pub use rules::{paint_section_toggle, render_rules_editor, RuleAction};

/// QW8b/M2: the Settings modal panel size — content-fitted to the two-column
/// form (banner row + sections + button band), so the shell carries no dead
/// charcoal band under the shorter column. The app and the snapshot test
/// share this const so click coordinates can never drift from the paint.
pub const MODAL_PANEL: (f32, f32) = (1160.0, 470.0);

/// Upper bound for every interval field (60s — a calm ceiling).
const MAX_INTERVAL_MS: u64 = 60_000;
/// History-ring sample bounds (the ring is a fixed allocation).
const HISTORY_MIN: u64 = 10;
const HISTORY_MAX: u64 = 1_000;
/// Save feedback (status line, dim ink — the banner stays error-only).
const SAVED_MSG: &str = "saved — display mode live; intervals & probes on restart";

/// The seven stepper-editable numeric fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// `poll_interval_ms` (floor [`MIN_POLL_INTERVAL_MS`]).
    Poll,
    /// `history_samples`.
    History,
    /// `memory_poll_interval_ms`.
    Memory,
    /// `process_poll_interval_ms`.
    Process,
    /// `gpu_poll_interval_ms` — always editable (the strip's visibility is
    /// probe-driven, the cadence stays configurable).
    GpuPoll,
    /// FU1: `sunburst_depth` — the File Usage sunburst ring depth
    /// (`1..=8`, the FILE section's viz control).
    SunburstDepth,
    /// FU1: `treemap_depth` — the File Usage treemap nesting depth
    /// (`1..=6`, under the sunburst row).
    TreemapDepth,
}

/// The editable Settings form: draft config + selector choices + file/status
/// feedback. Draft edits never touch the live config until [`save`](Self::save).
pub struct SettingsState {
    /// Working copy edited by the form (the last-good-value buffer).
    pub draft: Config,
    /// Interface selector choices (detected names + `"default"` first).
    pub interfaces: Vec<String>,
    /// DF10: the interface dropdown's open state (widget-owned presentation
    /// — the app's Esc-priority check reads it through
    /// [`popup_esc_priority`]).
    pub interface_popup_open: bool,
    /// Startup file diagnostic surfaced by the banner until a save clears it.
    pub file_error: Option<String>,
    /// Dim status line (save / reset feedback).
    pub status: Option<String>,
    /// Config produced by the last successful save, consumed by the app for
    /// live apply (display mode) and then cleared.
    pub applied: Option<Config>,
    /// AL5: the `[GENERAL │ ALERT RULES]` section — `true` paints the rule
    /// editor table instead of the general form (widget-owned presentation
    /// state; the drawer's footer link opens it through the app).
    pub rules_mode: bool,
    /// AL5: the rule editor's dim feedback line (save/test/reload results —
    /// the app writes it after applying a [`RuleAction`]).
    pub rule_status: Option<String>,
    /// AL5: the rule editor's selection/draft state (widget-owned).
    pub rules_editor: rules::RulesEditorState,
    path: Option<PathBuf>,
}

impl SettingsState {
    /// Fresh state over `Config::default()` with the platform config path and
    /// any startup [`ott_core::Config::load_with_diagnostics`] diagnostic.
    pub fn new(path: Option<PathBuf>, file_error: Option<String>) -> Self {
        let mut interfaces = ott_core::list_interface_names();
        if !interfaces.iter().any(|i| i == "default") {
            interfaces.insert(0, "default".to_owned());
        }
        Self {
            draft: Config::default(),
            interfaces,
            interface_popup_open: false,
            file_error,
            status: None,
            applied: None,
            rules_mode: false,
            rule_status: None,
            rules_editor: rules::RulesEditorState::new(),
            path,
        }
    }

    /// Per-field validation errors in display order (empty = savable).
    pub fn errors(&self) -> Vec<String> {
        let mut errs = vec![];
        for field in [
            Field::Poll,
            Field::History,
            Field::Memory,
            Field::Process,
            Field::GpuPoll,
        ] {
            if let Some(err) = field_error(field, &self.draft) {
                errs.push(err);
            }
        }
        for (name, value) in [
            ("network_interface", &self.draft.network_interface),
            ("ping_target", &self.draft.ping_target),
            ("web_target", &self.draft.web_target),
        ] {
            if value.trim().is_empty() {
                errs.push(format!("{name} must not be empty"));
            }
        }
        // FU1: the FILE section's depth steppers validate last — their rows
        // paint after the NETWORK text targets.
        for field in [Field::SunburstDepth, Field::TreemapDepth] {
            if let Some(err) = field_error(field, &self.draft) {
                errs.push(err);
            }
        }
        errs
    }

    /// Banner text + whether it is an error (red) or a dim status line:
    /// field errors first, then the startup file diagnostic, then status.
    pub fn banner(&self) -> Option<(String, bool)> {
        if let Some(err) = self.errors().first() {
            return Some((err.clone(), true));
        }
        if let Some(err) = &self.file_error {
            return Some((err.clone(), true));
        }
        self.status.clone().map(|text| (text, false))
    }

    /// One stepper click: `delta` in steps (negative = `[-]`).
    pub fn step(&mut self, field: Field, delta: i64) {
        match field {
            Field::Poll => nudge_u64(&mut self.draft.poll_interval_ms, delta),
            Field::Memory => nudge_u64(&mut self.draft.memory_poll_interval_ms, delta),
            Field::Process => nudge_u64(&mut self.draft.process_poll_interval_ms, delta),
            Field::GpuPoll => nudge_u64(&mut self.draft.gpu_poll_interval_ms, delta),
            Field::History => nudge_usize(&mut self.draft.history_samples, delta),
            Field::SunburstDepth => nudge_usize(&mut self.draft.sunburst_depth, delta),
            Field::TreemapDepth => nudge_usize(&mut self.draft.treemap_depth, delta),
        }
        self.status = None;
    }

    /// DF10: a dropdown row click — select the interface and close the
    /// popup (the selector box itself only toggles the popup open/closed).
    pub fn select_interface(&mut self, name: &str) {
        self.draft.network_interface = name.to_owned();
        self.interface_popup_open = false;
        self.status = None;
    }

    /// Click on the window-mode selector: cycle the four display modes.
    pub fn cycle_mode(&mut self) {
        let next = (self.draft.detail_window_mode as usize + 1) % MODE_LABELS_LEN;
        self.draft.detail_window_mode = match next {
            1 => DetailWindowMode::InlineModal,
            2 => DetailWindowMode::InlineFull,
            3 => DetailWindowMode::NativeWindow,
            _ => DetailWindowMode::Auto,
        };
        self.status = None;
    }

    /// W1a: the `CLOCK FORMAT` toggle — flips the draft between 12-hour
    /// (`false`, `5:15 PM`) and 24-hour (`true`, `17:15`) wall clock.
    pub fn cycle_clock_format(&mut self) {
        self.draft.clock_24h = !self.draft.clock_24h;
        self.status = None;
    }

    /// RESET DEFAULTS: restore the draft (the on-disk file stays until SAVE).
    pub fn reset_defaults(&mut self) {
        self.draft = Config::default();
        self.status = Some("defaults restored — SAVE to write config.toml".to_owned());
    }

    /// SAVE: write `config.toml` when the draft is fully valid; on success
    /// publish [`applied`](Self::applied) and clear the file diagnostic.
    pub fn save(&mut self) {
        if let Some(err) = self.errors().first() {
            self.file_error = Some(err.clone());
            self.status = None;
            return;
        }
        let Some(path) = self.path.as_ref() else {
            self.status = Some("no config path on this platform".to_owned());
            return;
        };
        match self.draft.save(path) {
            Ok(()) => {
                self.file_error = None;
                self.applied = Some(self.draft.clone());
                self.status = Some(SAVED_MSG.to_owned());
            }
            Err(err) => {
                self.file_error = Some(err);
                self.status = None;
            }
        }
    }
}

/// DF10: the Esc-priority seam — while the interface dropdown is open,
/// `Esc` closes the popup only; the shell's own `Esc` handling (which
/// `show_detail_shell` runs before the content) stays untouched for every
/// other frame. Returns `true` when the popup consumed the key.
pub fn popup_esc_priority(state: &mut SettingsState, ui: &eframe::egui::Ui) -> bool {
    if state.interface_popup_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.interface_popup_open = false;
        true
    } else {
        false
    }
}

/// Number of [`MODE_LABELS`] entries (kept in lockstep with the render side).
const MODE_LABELS_LEN: usize = 4;

/// Saturating nudge of a u64 config slot by `delta` steps of 1.
fn nudge_u64(slot: &mut u64, delta: i64) {
    if delta < 0 {
        *slot = slot.saturating_sub((-delta) as u64);
    } else {
        *slot = slot.saturating_add(delta as u64);
    }
}

/// Saturating nudge of the `usize` sample ring size.
fn nudge_usize(slot: &mut usize, delta: i64) {
    if delta < 0 {
        *slot = (*slot).saturating_sub((-delta) as usize);
    } else {
        *slot = (*slot).saturating_add(delta as usize);
    }
}

/// Per-field range check: `Some(message)` when the draft value is out of
/// range (the red-border / banner trigger).
pub fn field_error(field: Field, c: &Config) -> Option<String> {
    let (key, value, min, max, unit) = match field {
        Field::Poll => (
            "poll_interval_ms",
            c.poll_interval_ms,
            MIN_POLL_INTERVAL_MS,
            MAX_INTERVAL_MS,
            " ms",
        ),
        Field::History => (
            "history_samples",
            c.history_samples as u64,
            HISTORY_MIN,
            HISTORY_MAX,
            "",
        ),
        Field::Memory => (
            "memory_poll_interval_ms",
            c.memory_poll_interval_ms,
            100,
            MAX_INTERVAL_MS,
            " ms",
        ),
        Field::Process => (
            "process_poll_interval_ms",
            c.process_poll_interval_ms,
            100,
            MAX_INTERVAL_MS,
            " ms",
        ),
        Field::GpuPoll => (
            "gpu_poll_interval_ms",
            c.gpu_poll_interval_ms,
            100,
            MAX_INTERVAL_MS,
            " ms",
        ),
        // FU1: the File Usage viz depths — dimensionless ring/level counts.
        Field::SunburstDepth => (
            "sunburst_depth",
            c.sunburst_depth as u64,
            MIN_SUNBURST_DEPTH as u64,
            MAX_SUNBURST_DEPTH as u64,
            "",
        ),
        Field::TreemapDepth => (
            "treemap_depth",
            c.treemap_depth as u64,
            MIN_TREEMAP_DEPTH as u64,
            MAX_TREEMAP_DEPTH as u64,
            "",
        ),
    };
    if value < min || value > max {
        Some(format!("{key} = {value} must be {min}-{max}{unit}"))
    } else {
        None
    }
}

/// The stepper's value text for one field (`600 ms`, `100`).
pub fn field_value(field: Field, c: &Config) -> String {
    let value = match field {
        Field::Poll => c.poll_interval_ms,
        Field::History => c.history_samples as u64,
        Field::Memory => c.memory_poll_interval_ms,
        Field::Process => c.process_poll_interval_ms,
        Field::GpuPoll => c.gpu_poll_interval_ms,
        Field::SunburstDepth => c.sunburst_depth as u64,
        Field::TreemapDepth => c.treemap_depth as u64,
    };
    match field {
        Field::History | Field::SunburstDepth | Field::TreemapDepth => value.to_string(),
        _ => format!("{value} ms"),
    }
}

/// AL5: the Settings shell content — the `[GENERAL │ ALERT RULES]` section
/// toggle in the header band (P0.1 `header_slots` grammar), then either the
/// general form or the rule editor table. The app feeds the live rule views
/// and collects the editor's [`RuleAction`]s (the widget stays IO-free).
/// PA10: the general form additionally takes the GeoIP install view
/// (`geo_view`) and reports its DOWNLOAD/UPDATE trigger through
/// `geo_action`.
#[allow(clippy::too_many_arguments)]
pub fn render_settings_shell(
    ui: &mut eframe::egui::Ui,
    rect: eframe::egui::Rect,
    state: &mut SettingsState,
    views: &[ott_core::alerts::RuleView],
    action: &mut Option<RuleAction>,
    geo_view: &crate::widgets::geo_install::GeoDbView,
    geo_action: &mut Option<crate::widgets::geo_install::GeoAction>,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    paint_section_toggle(ui, rect, state);
    if state.rules_mode {
        render_rules_editor(ui, rect, state, views, action);
    } else {
        render_settings(ui, rect, state, geo_view, geo_action);
    }
}

#[cfg(test)]
use eframe::egui::{self, Pos2, Rect, Vec2};

#[cfg(test)]
mod popup_tests;

#[cfg(test)]
mod rules_tests;

#[cfg(test)]
mod tests;
