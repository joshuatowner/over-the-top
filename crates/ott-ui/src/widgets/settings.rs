//! S2: the v4 Settings page — the editable form state, the 150px category
//! rail and the shell dispatch over the v4 blueprint grammar.
//!
//! Rendered inside the shared [`crate::widgets::detail_shell`] content rect
//! (modal and full-viewport surfaces alike). S1/P0: the form is a view of
//! the **live loaded config**, not of defaults — [`SettingsState::new`]
//! seeds the working [`draft`](SettingsState::draft) over `Config::default()`
//! and [`sync_from_config`](SettingsState::sync_from_config) re-seeds it
//! (plus the save [`base`](SettingsState::base)) every time the shell opens,
//! so [`save`](SettingsState::save) clones the loaded base and applies ONLY
//! the exposed fields — unexposed keys like `cpu_temp_interval_ms`,
//! `ui_scale` or `alerts_bar_enabled` round-trip instead of being reset.
//!
//! Draft edits never touch the live config until SAVE writes `config.toml`
//! with zero errors; intervals and probe targets then apply on restart,
//! while display mode applies live (the app consumes
//! [`SettingsState::applied`]). The GPU strip has no toggle — visibility
//! follows the runtime provider probe (v1 `gpuPresent()`); only its poll
//! cadence is editable.
//!
//! Split for the file-size gate: [`fields`] owns the numeric field grammar
//! (ranges + typed buffers), [`layout`] the pure geometry, [`render`] the
//! shell + rail + ledger, [`rows`] the row painters, [`controls`] the
//! control grammar, [`popup`] the interface dropdown and [`rules`] the rule
//! editor.

use std::path::PathBuf;

use ott_core::{Config, DetailWindowMode};

mod controls;
mod fields;
mod layout;
mod popup;
mod render;
mod rows;
mod rules;

pub use fields::{buffer_error, field_error, field_value, Field, NumericDrafts};
pub use layout::{
    find_row, layout, rules_rect, DropdownPanel, LedgerRects, RowKind, RowRects, SectionRects,
};
pub use render::{render_settings, MODE_LABELS, STEP_DEPTH, STEP_MS, STEP_SAMPLES};
pub use rules::{render_rules_editor, RuleAction};

/// QW8b/M2: the Settings modal panel size — content-fitted (520 seats the
/// blueprint's view-1 ledger above the pinned footer; FILE scrolls below the
/// fold). Shared with the snapshot test so clicks never drift from the paint.
pub const MODAL_PANEL: (f32, f32) = (1160.0, 520.0);

/// Save feedback (status line, dim ink — the footer stays error-only).
const SAVED_MSG: &str = "saved — display mode live; intervals & probes on restart";

/// S2: the 150px left-rail categories (v4 blueprint) — the four form
/// sections plus the Alert Rules view. The rail replaces the old
/// `[GENERAL │ ALERT RULES]` header toggle; [`SettingsState::rules_mode`]
/// keeps the old boolean contract as a compatibility helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsCategory {
    /// The polling cadences (the default landing section).
    #[default]
    Polling,
    /// The interface + probe targets.
    Network,
    /// The chrome display modes.
    Display,
    /// The alert rule editor view.
    AlertRules,
    /// The config path, GeoIP database and File Usage depths.
    File,
}

impl SettingsCategory {
    /// The rail order (top to bottom).
    pub const ALL: [SettingsCategory; 5] = [
        SettingsCategory::Polling,
        SettingsCategory::Network,
        SettingsCategory::Display,
        SettingsCategory::AlertRules,
        SettingsCategory::File,
    ];

    /// The rail label (ALL-CAPS micro-caps).
    pub fn label(self) -> &'static str {
        match self {
            SettingsCategory::Polling => "POLLING",
            SettingsCategory::Network => "NETWORK",
            SettingsCategory::Display => "DISPLAY",
            SettingsCategory::AlertRules => "ALERT RULES",
            SettingsCategory::File => "FILE",
        }
    }
}

/// The editable Settings form: draft config + the loaded save base + the
/// typed numeric buffers + selector choices + file/status feedback. Draft
/// edits never touch the live config until [`save`](Self::save).
pub struct SettingsState {
    /// Working copy edited by the form (the last-good-value buffer).
    pub draft: Config,
    /// S1/P0: the loaded base config — [`save`](Self::save) clones it and
    /// applies only the exposed fields, so unexposed keys round-trip.
    base: Config,
    /// S1: the string-backed typed-edit buffers (the plain text boxes).
    pub numeric: NumericDrafts,
    /// S2: the active left-rail category (the view the shell paints).
    pub category: SettingsCategory,
    /// Interface selector choices (detected names + `"default"` first).
    pub interfaces: Vec<String>,
    /// DF10: the interface dropdown's open state (the app's Esc-priority
    /// check reads it through [`popup_esc_priority`]).
    pub interface_popup_open: bool,
    /// S2/DF10: the dropdown's row-stack scroll (the wheel over the open
    /// panel owns the rows while the frozen ledger scrolls nothing).
    pub popup_scroll: f32,
    /// S2: the pending rail scroll request — [`pick_category`](Self::pick_category)
    /// records it and [`take_scroll_target`](Self::take_scroll_target) turns
    /// it into the ledger offset on the next frame.
    scroll_request: Option<SettingsCategory>,
    /// Startup file diagnostic surfaced by the footer until a save clears it.
    pub file_error: Option<String>,
    /// Dim status line (save / reset feedback).
    pub status: Option<String>,
    /// Config produced by the last successful save, consumed by the app for
    /// live apply (display mode) and then cleared.
    pub applied: Option<Config>,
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
    /// The app re-seeds it from the live loaded config on every open
    /// ([`sync_from_config`](Self::sync_from_config)).
    pub fn new(path: Option<PathBuf>, file_error: Option<String>) -> Self {
        let mut interfaces = ott_core::list_interface_names();
        if !interfaces.iter().any(|i| i == "default") {
            interfaces.insert(0, "default".to_owned());
        }
        let draft = Config::default();
        Self {
            numeric: NumericDrafts::from_config(&draft),
            draft,
            base: Config::default(),
            category: SettingsCategory::default(),
            interfaces,
            interface_popup_open: false,
            popup_scroll: 0.0,
            scroll_request: None,
            file_error,
            status: None,
            applied: None,
            rule_status: None,
            rules_editor: rules::RulesEditorState::new(),
            path,
        }
    }

    /// S1/P0: seed the form from the live loaded config — called on every
    /// Settings open edge. Both the draft and the save base mirror the
    /// loaded values (the form is a view of the current config, not of
    /// defaults) and the typed buffers re-sync from the draft.
    pub fn sync_from_config(&mut self, config: &Config) {
        self.base = config.clone();
        self.draft = config.clone();
        self.numeric = NumericDrafts::from_config(config);
        self.interface_popup_open = false;
        self.popup_scroll = 0.0;
        self.scroll_request = None;
        self.status = None;
    }

    /// AL4: the chrome-gate mirror — the app flips `alerts_bar_enabled`
    /// live (Alt+A / corner chip / tuck) outside the form; keep both the
    /// draft and the save base in sync so a later SAVE round-trips it.
    pub fn sync_alerts_bar_gate(&mut self, enabled: bool) {
        self.draft.alerts_bar_enabled = enabled;
        self.base.alerts_bar_enabled = enabled;
    }

    /// S2 compatibility helper: the legacy `[GENERAL │ ALERT RULES]`
    /// boolean over the rail category (the drawer's footer link and the
    /// rule-editor tests keep reading/writing it through these).
    pub fn rules_mode(&self) -> bool {
        self.category == SettingsCategory::AlertRules
    }

    /// S2 compatibility helper: flips the legacy boolean over the category.
    pub fn set_rules_mode(&mut self, on: bool) {
        self.category = if on {
            SettingsCategory::AlertRules
        } else {
            SettingsCategory::Polling
        };
    }

    /// S2: a left-rail click — switches the view and (for the four form
    /// categories) records the scroll request the ledger honors on the next
    /// frame ([`take_scroll_target`](Self::take_scroll_target)). The open
    /// dropdown never survives a category switch.
    pub fn pick_category(&mut self, cat: SettingsCategory) {
        self.category = cat;
        self.interface_popup_open = false;
        self.popup_scroll = 0.0;
        self.scroll_request = Some(cat);
    }

    /// S2: consumes the pending rail scroll request and turns it into the
    /// ledger offset that seats the requested section at the viewport top
    /// (`None` while no category was clicked, and for the rules view — the
    /// editor carries its own geometry).
    pub fn take_scroll_target(&mut self, geo: &layout::LedgerRects) -> Option<f32> {
        let cat = self.scroll_request.take()?;
        let idx = match cat {
            SettingsCategory::Polling => 0,
            SettingsCategory::Network => 1,
            SettingsCategory::Display => 2,
            SettingsCategory::File => 3,
            SettingsCategory::AlertRules => return None,
        };
        Some(geo.sections[idx].top)
    }

    /// S2: the WINDOW MODE segmented toggle — `AUTO | INLINE | WINDOW`. The
    /// middle cell carries both inline variants: clicking it while one is
    /// active toggles between them, otherwise it lands on [`DetailWindowMode::InlineModal`].
    pub fn pick_mode_segment(&mut self, index: usize) {
        self.draft.detail_window_mode = match index {
            0 => DetailWindowMode::Auto,
            1 => match self.draft.detail_window_mode {
                DetailWindowMode::InlineModal => DetailWindowMode::InlineFull,
                DetailWindowMode::InlineFull => DetailWindowMode::InlineModal,
                _ => DetailWindowMode::InlineModal,
            },
            _ => DetailWindowMode::NativeWindow,
        };
        self.status = None;
    }

    /// S2: the CLOCK FORMAT segmented toggle — `12H` (`false`) | `24H`
    /// (`true`).
    pub fn set_clock_24h(&mut self, on: bool) {
        self.draft.clock_24h = on;
        self.status = None;
    }

    /// The config path as a display string (the FILE section's readout).
    pub fn path_display(&self) -> Option<String> {
        self.path.as_ref().map(|p| p.display().to_string())
    }

    /// S2: the loaded save base — the row-dirty probe compares every draft
    /// value against it (the footer's `N UNSAVED CHANGES` counts the same
    /// diffs).
    pub fn base(&self) -> &Config {
        &self.base
    }

    /// Per-field validation errors in display order (empty = savable): the
    /// typed buffers validate first (the direct-typing trigger), then the
    /// draft slots (values mutated outside the buffers), then the text
    /// targets, then the FILE depths.
    pub fn errors(&self) -> Vec<String> {
        let mut errs = vec![];
        for field in Field::ORDER {
            if let Some(err) = buffer_error(field, &self.numeric) {
                errs.push(err);
            } else if let Some(err) = field_error(field, &self.draft) {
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
        errs
    }

    /// Footer/banner text + whether it is an error (red) or a dim status
    /// line: field errors first, then the startup file diagnostic, then
    /// the status.
    pub fn banner(&self) -> Option<(String, bool)> {
        if let Some(err) = self.errors().first() {
            return Some((err.clone(), true));
        }
        if let Some(err) = &self.file_error {
            return Some((err.clone(), true));
        }
        self.status.clone().map(|text| (text, false))
    }

    /// S1: the honest dirty count — the exposed fields whose draft value
    /// differs from the loaded base (the footer's `N UNSAVED CHANGES`).
    pub fn unsaved_count(&self) -> usize {
        let (d, b) = (&self.draft, &self.base);
        [
            d.poll_interval_ms != b.poll_interval_ms,
            d.history_samples != b.history_samples,
            d.memory_poll_interval_ms != b.memory_poll_interval_ms,
            d.process_poll_interval_ms != b.process_poll_interval_ms,
            d.gpu_poll_interval_ms != b.gpu_poll_interval_ms,
            d.network_interface != b.network_interface,
            d.ping_target != b.ping_target,
            d.web_target != b.web_target,
            d.detail_window_mode != b.detail_window_mode,
            d.clock_24h != b.clock_24h,
            d.sunburst_depth != b.sunburst_depth,
            d.treemap_depth != b.treemap_depth,
        ]
        .iter()
        .filter(|dirty| **dirty)
        .count()
    }

    /// One stepper click: `delta` in steps (negative = `[-]`). The typed
    /// buffer re-syncs from the nudged slot so the two stay consistent.
    pub fn step(&mut self, field: Field, delta: i64) {
        let value = field.get(&self.draft);
        let nudged = if delta < 0 {
            value.saturating_sub((-delta) as u64)
        } else {
            value.saturating_add(delta as u64)
        };
        field.set(&mut self.draft, nudged);
        *self.numeric.get_mut(field) = nudged.to_string();
        self.status = None;
    }

    /// S1: commits one typed buffer — a value that parses inside the
    /// field's range mirrors into the draft slot immediately; a bad
    /// buffer leaves the last-good draft value untouched and
    /// [`errors`](Self::errors) surfaces the inline message.
    pub fn commit_numeric(&mut self, field: Field) {
        if let fields::BufferParse::Ok(value) = fields::parse_buffer(field, self.numeric.get(field))
        {
            field.set(&mut self.draft, value);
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

    /// RESET DEFAULTS: restore the draft (the on-disk file stays until
    /// SAVE) and re-sync the typed buffers from the restored slots.
    pub fn reset_defaults(&mut self) {
        self.draft = Config::default();
        self.numeric = NumericDrafts::from_config(&self.draft);
        self.status = Some("defaults restored — SAVE to write config.toml".to_owned());
    }

    /// SAVE: write `config.toml` when the draft is fully valid. P0: the
    /// written config clones the loaded [`base`](Self::base) and applies
    /// ONLY the exposed fields — unexposed keys (cadences, probe
    /// intervals, `ui_scale`, the chrome gate) round-trip untouched. On
    /// success publish [`applied`](Self::applied), refresh the base and
    /// clear the file diagnostic.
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
        let mut out = self.base.clone();
        apply_exposed(&mut out, &self.draft);
        match out.save(path) {
            Ok(()) => {
                self.file_error = None;
                self.base = out.clone();
                self.applied = Some(out.clone());
                self.status = Some(SAVED_MSG.to_owned());
            }
            Err(err) => {
                self.file_error = Some(err);
                self.status = None;
            }
        }
    }
}

/// P0: the exposed-field copy — `save()` applies ONLY these fields from
/// the draft onto the loaded base. Everything else (`cpu_temp_interval_ms`,
/// `cpu_speed_interval_ms`, `network_bandwidth_interval_ms`,
/// `ping_interval_ms`, `web_interval_ms`, `ui_scale`,
/// `alerts_bar_enabled`) round-trips from the base untouched.
fn apply_exposed(out: &mut Config, draft: &Config) {
    out.poll_interval_ms = draft.poll_interval_ms;
    out.history_samples = draft.history_samples;
    out.memory_poll_interval_ms = draft.memory_poll_interval_ms;
    out.process_poll_interval_ms = draft.process_poll_interval_ms;
    out.gpu_poll_interval_ms = draft.gpu_poll_interval_ms;
    out.network_interface = draft.network_interface.clone();
    out.ping_target = draft.ping_target.clone();
    out.web_target = draft.web_target.clone();
    out.detail_window_mode = draft.detail_window_mode;
    out.clock_24h = draft.clock_24h;
    out.sunburst_depth = draft.sunburst_depth;
    out.treemap_depth = draft.treemap_depth;
}

/// DF10/S3: the Esc-priority seam — while a dropdown is open (the
/// interface selector or the rule editor's metric selector), `Esc` closes
/// it only; the shell's own `Esc` handling stays untouched otherwise.
/// Returns `true` when a popup consumed the key.
pub fn popup_esc_priority(state: &mut SettingsState, ui: &eframe::egui::Ui) -> bool {
    if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return false;
    }
    let open = state.interface_popup_open || state.rules_editor.metric_popup_open;
    state.interface_popup_open = false;
    state.rules_editor.metric_popup_open = false;
    open
}

/// Number of [`MODE_LABELS`] entries (kept in lockstep with the render side).
const MODE_LABELS_LEN: usize = 4;

/// AL5/S2: the Settings shell content — the 150px category rail rides both
/// views (the v4 blueprint replaces the old `[GENERAL │ ALERT RULES]` header
/// toggle): the rail's `ALERT RULES` category hands the content rect to the
/// rule editor (right of the rail, via [`layout::rules_rect`]); every other
/// category paints the single-column scrollable ledger + pinned footer. The
/// app feeds the live rule views and collects the editor's [`RuleAction`]s
/// (the widget stays IO-free). PA10: the general form additionally takes the
/// GeoIP install view (`geo_view`) and reports its DOWNLOAD/UPDATE trigger
/// through `geo_action`.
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
    let geo = layout::layout(rect);
    render::paint_rail(ui, &geo, state);
    if state.rules_mode() {
        render_rules_editor(ui, layout::rules_rect(&geo), state, views, action);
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
mod state_tests;

#[cfg(test)]
mod tests;
