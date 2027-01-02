//! Typed configuration with sensible defaults and an optional TOML loader.
//!
//! O3: the full v1 `config/default.ts` surface — every subsystem interval
//! and target — with `#[serde(default)]` backwards compatibility: existing
//! partial TOML files keep loading, missing fields fall back to the v1
//! defaults below.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Sanity floor for the CPU telemetry poll interval (ms): T1 restores the
/// v1-snappy 256ms feel, so the floor drops to 200ms — still comfortably
/// above the `/proc/stat` read cost, so a hand-edited file can never turn
/// the poll thread into a busy loop.
pub const MIN_POLL_INTERVAL_MS: u64 = 200;

/// CPU telemetry poll interval in milliseconds (v1 `cpu.timing.updateInterval`
/// was 600ms; T1 restores the snappy 256ms cadence that keeps the dial's
/// 250ms ease motion continuously armed — the tick itself is a cheap
/// `/proc/stat` usage read, frequency and temp ride calmer cadences).
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 256;

/// T1: CPU frequency refresh interval in milliseconds — the 256ms CPU tick
/// only reads cheap `/proc/stat` usage; per-core frequency + rated max ride
/// this calmer 500ms cadence, cached between fires (same pattern as temp).
pub const DEFAULT_CPU_SPEED_INTERVAL_MS: u64 = 500;

/// Samples retained in the dial history ring (v1 `historyNumSegments: 100`;
/// 100 × 256ms ≈ 25.6s of history at the T1 snappy cadence).
pub const DEFAULT_HISTORY_SAMPLES: usize = 100;

/// CPU package-temperature poll interval in milliseconds (v1
/// `cpu.timing.tempInterval`: 1000).
pub const DEFAULT_CPU_TEMP_INTERVAL_MS: u64 = 1_000;

/// Milliseconds between memory-grid refreshes. The memory block-matrix keeps
/// its own calm cadence (v1 polls memory separately from the CPU stream)
/// instead of churning on every telemetry poll (T19).
pub const DEFAULT_MEMORY_POLL_INTERVAL_MS: u64 = 5_000;

/// Network interface to sample (v1 `network.interface`); `"default"` picks
/// the interface carrying the default route.
pub const DEFAULT_NETWORK_INTERFACE: &str = "default";

/// Network throughput poll interval in milliseconds (v1
/// `network.timing.bandwidthUpdateInterval`: 2000).
pub const DEFAULT_NETWORK_BANDWIDTH_INTERVAL_MS: u64 = 2_000;

/// Ping probe target (v1 `network.pingIp`).
pub const DEFAULT_PING_TARGET: &str = "8.8.8.8";

/// Ping probe interval in milliseconds (v1 `network.timing.pingUpdateInterval`).
pub const DEFAULT_PING_INTERVAL_MS: u64 = 2_500;

/// Web probe target URL (v1 `network.webUrl`).
pub const DEFAULT_WEB_TARGET: &str = "https://www.google.com/";

/// Web probe interval in milliseconds (v1 `network.timing.webUpdateInterval`).
pub const DEFAULT_WEB_INTERVAL_MS: u64 = 10_000;

/// Process-list refresh interval in milliseconds (v1
/// `process.timing.updateInterval`: 3000).
pub const DEFAULT_PROCESS_POLL_INTERVAL_MS: u64 = 3_000;

/// Milliseconds between GPU/VRAM polls (v1 `gpu.timing.updateInterval`: 4000).
pub const DEFAULT_GPU_POLL_INTERVAL_MS: u64 = 4_000;

/// FU1: default File Usage sunburst ring depth — the concentric rings drawn
/// from the mount root outward (clamped to
/// `MIN_SUNBURST_DEPTH..=MAX_SUNBURST_DEPTH` at load and use).
pub const DEFAULT_SUNBURST_DEPTH: usize = 5;

/// FU1: default File Usage treemap nesting depth — the container header
/// strips rendered before the leaf cells (clamped to
/// `MIN_TREEMAP_DEPTH..=MAX_TREEMAP_DEPTH` at load and use).
pub const DEFAULT_TREEMAP_DEPTH: usize = 2;

/// FU1: sunburst ring-depth bounds (inclusive).
pub const MIN_SUNBURST_DEPTH: usize = 1;
pub const MAX_SUNBURST_DEPTH: usize = 8;

/// FU1: treemap nesting-depth bounds (inclusive).
pub const MIN_TREEMAP_DEPTH: usize = 1;
pub const MAX_TREEMAP_DEPTH: usize = 6;

/// W3: default logical UI zoom — `0.0` means **auto**: windowed runs keep
/// var_c's ~1920pt sweet-spot proportions on huge raw-pixel displays (a 4K
/// panel zooms to 2.0), while explicit values (`> 0.0`) pin the scale.
pub const DEFAULT_UI_SCALE: f32 = 0.0;

/// How the System Info / Settings detail surfaces are presented (C3 §2).
///
/// Serializes as lowercase snake_case TOML strings (`"auto"`,
/// `"inline_modal"`, `"inline_full"`, `"native_window"`). `Auto` picks
/// between the inline modal and the full-viewport HUD from the root
/// viewport size (resolved in `ott-ui`'s `detail_shell`); the other
/// variants pin the surface. `NativeWindow` is an opt-in power-user
/// feature with the caveats documented in
/// `refactor/research/creative_explorations/swap_windowing/ARCHITECTURE.md`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetailWindowMode {
    /// Size-aware: inline modal on large viewports, inline full otherwise.
    #[default]
    Auto,
    /// Centered inline modal overlay on the root viewport.
    InlineModal,
    /// Full-viewport HUD content switch.
    InlineFull,
    /// Real OS window per detail surface (best-effort; see ARCHITECTURE.md).
    NativeWindow,
}

/// Top-level Over-the-Top configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// CPU telemetry poll interval in milliseconds.
    pub poll_interval_ms: u64,
    /// Number of samples kept per rolling history ring (dial segments).
    pub history_samples: usize,
    /// CPU temperature poll interval in milliseconds (v1 1s cadence).
    pub cpu_temp_interval_ms: u64,
    /// T1: CPU frequency refresh interval in milliseconds — the 256ms CPU
    /// tick stays a cheap `/proc/stat` usage read; per-core frequency +
    /// rated max refresh on this calmer cadence, cached between fires.
    pub cpu_speed_interval_ms: u64,
    /// Memory block-matrix refresh interval in milliseconds (T19: the memory
    /// widget updates on its own calmer 5s cadence, not every telemetry poll).
    pub memory_poll_interval_ms: u64,
    /// Network interface to sample; `"default"` auto-resolves the egress
    /// interface (v1 `networkInterfaceDefault()`).
    pub network_interface: String,
    /// Network throughput poll interval in milliseconds (v1 2s cadence).
    pub network_bandwidth_interval_ms: u64,
    /// Ping probe target (v1 `network.pingIp`).
    pub ping_target: String,
    /// Ping probe interval in milliseconds (v1 2.5s cadence).
    pub ping_interval_ms: u64,
    /// Web probe target URL (v1 `network.webUrl`).
    pub web_target: String,
    /// Web probe interval in milliseconds (v1 10s cadence).
    pub web_interval_ms: u64,
    /// Process-list refresh interval in milliseconds (v1 3s cadence).
    pub process_poll_interval_ms: u64,
    /// T34: GPU/VRAM poll interval in milliseconds (v1 4s cadence). The strip
    /// itself has **no config toggle** — visibility follows the runtime
    /// provider probe (v1 `gpuPresent()`), so old TOML files carrying a
    /// retired `gpu_enabled` key keep loading cleanly (serde drops unknown
    /// keys).
    pub gpu_poll_interval_ms: u64,
    /// C3 §2: how the System Info / Settings detail surfaces are presented.
    /// `#[serde(default)]` keeps partial v1-era TOML files loading with
    /// `auto` (the [`DetailWindowMode::default`]).
    #[serde(default)]
    pub detail_window_mode: DetailWindowMode,
    /// W3: logical UI zoom in pixels-per-point. `0.0` (default) = auto —
    /// windowed runs keep var_c's ~1920pt sweet spot on huge raw-pixel
    /// displays (a 3840×2160 panel zooms to 2.0 instead of shrinking into
    /// voids); `> 0.0` pins an explicit scale. Headless snapshot runs ignore
    /// it (deterministic `ppp = 1.0`). `#[serde(default)]` keeps partial
    /// v1-era TOML files loading with auto.
    #[serde(default)]
    pub ui_scale: f32,
    /// T9/AL4: the unified title-bar chrome gate — the 30px top band the
    /// rail (wordmark + session strip + alerts chip + shell cluster) and
    /// its dropdown drawer occupy. Default `false` so existing dashboard
    /// snapshots stay untouched (the P0.2 `TopBarReservation` reserves
    /// exactly 0px while off); `Alt+A` / the `×` / corner chip flips it and
    /// persists it here. The field keeps its AL4 name for config
    /// compatibility; `#[serde(default)]` keeps partial v1-era TOML files
    /// loading with the chrome off.
    #[serde(default)]
    pub alerts_bar_enabled: bool,
    /// W1a: the wall clock's hour format — `false` (default) reads 12-hour
    /// local time (`5:15 PM`), `true` reads 24-hour (`17:15`). The local
    /// timezone resolves through [`crate::clock`] (zero-dep); the Settings
    /// modal's `CLOCK FORMAT` toggle flips it and applies live on SAVE.
    /// `#[serde(default)]` keeps partial v1-era TOML files loading with
    /// the 12-hour default.
    #[serde(default)]
    pub clock_24h: bool,
    /// FU1: File Usage sunburst ring depth (default 5, clamped `1..=8`).
    /// The sunburst layout reads this through
    /// [`effective_sunburst_depth`](Self::effective_sunburst_depth). No
    /// field-level `#[serde(default)]` here on purpose: the container-level
    /// attribute back-fills missing fields from `Config::default()` (a
    /// field-level one would fall back to `usize::default()` = 0).
    pub sunburst_depth: usize,
    /// FU1: File Usage treemap nesting depth (default 2, clamped `1..=6`).
    /// The treemap layout reads this through
    /// [`effective_treemap_depth`](Self::effective_treemap_depth); the
    /// container-level `#[serde(default)]` back-fills it like the other
    /// interval fields.
    pub treemap_depth: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            history_samples: DEFAULT_HISTORY_SAMPLES,
            cpu_temp_interval_ms: DEFAULT_CPU_TEMP_INTERVAL_MS,
            cpu_speed_interval_ms: DEFAULT_CPU_SPEED_INTERVAL_MS,
            memory_poll_interval_ms: DEFAULT_MEMORY_POLL_INTERVAL_MS,
            network_interface: DEFAULT_NETWORK_INTERFACE.to_string(),
            network_bandwidth_interval_ms: DEFAULT_NETWORK_BANDWIDTH_INTERVAL_MS,
            ping_target: DEFAULT_PING_TARGET.to_string(),
            ping_interval_ms: DEFAULT_PING_INTERVAL_MS,
            web_target: DEFAULT_WEB_TARGET.to_string(),
            web_interval_ms: DEFAULT_WEB_INTERVAL_MS,
            process_poll_interval_ms: DEFAULT_PROCESS_POLL_INTERVAL_MS,
            gpu_poll_interval_ms: DEFAULT_GPU_POLL_INTERVAL_MS,
            detail_window_mode: DetailWindowMode::Auto,
            ui_scale: DEFAULT_UI_SCALE,
            // T9/AL4: the title-bar chrome starts hidden — the dashboard's
            // default layout stays bar-free until the user opts in (Alt+A /
            // corner chip), and existing snapshots remain untouched.
            alerts_bar_enabled: false,
            // W1a: the wall clock defaults to 12-hour local time (5:15 PM).
            clock_24h: false,
            // FU1: the File Usage viz depths — the sunburst keeps five rings,
            // the treemap two nesting levels until the user edits them.
            sunburst_depth: DEFAULT_SUNBURST_DEPTH,
            treemap_depth: DEFAULT_TREEMAP_DEPTH,
        }
    }
}

impl Config {
    /// Platform config path for Over-the-Top, e.g. `~/.config/over-the-top/config.toml`.
    ///
    /// Returns `None` when the platform cannot determine a home directory.
    pub fn default_config_path() -> Option<std::path::PathBuf> {
        let dirs = directories::ProjectDirs::from("", "", "over-the-top")?;
        Some(dirs.config_dir().join("config.toml"))
    }

    /// Load a config from a TOML file, falling back to defaults when the
    /// file is missing or malformed.
    ///
    /// O3: the loaded `poll_interval_ms` is clamped up to
    /// [`MIN_POLL_INTERVAL_MS`] — a hand-edited file can never turn the CPU
    /// poll thread into a sub-200ms busy loop.
    ///
    /// S1: delegates to [`Self::load_with_diagnostics`], discarding the
    /// diagnostic for backward compatibility; new callers that want to
    /// surface parse/IO problems (e.g. the Settings banner) use that.
    pub fn load(path: &Path) -> Self {
        Self::load_with_diagnostics(path).0
    }

    /// Load a config from `path`, returning a human-readable diagnostic
    /// instead of silently dropping a problem (S1/C3).
    ///
    /// * a valid file yields `(config, None)` with the [`MIN_POLL_INTERVAL_MS`]
    ///   floor clamped,
    /// * a **missing** file yields `(defaults, None)` — first run is normal,
    /// * an unreadable or malformed file yields `(defaults, Some(warning))`
    ///   describing what went wrong.
    pub fn load_with_diagnostics(path: &Path) -> (Self, Option<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            // First run (or a deleted config): defaults, not an error.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), None);
            }
            Err(err) => {
                return (
                    Self::default(),
                    Some(format!("cannot read config {}: {err}", path.display())),
                );
            }
        };
        match toml::from_str::<Self>(&text) {
            Ok(mut config) => {
                config.poll_interval_ms = config.poll_interval_ms.max(MIN_POLL_INTERVAL_MS);
                // FU1: the depth fields clamp into their sane bands — a
                // hand-edited file can never ask for a zero-ring sunburst or
                // an absurdly deep treemap.
                config.sunburst_depth = config
                    .sunburst_depth
                    .clamp(MIN_SUNBURST_DEPTH, MAX_SUNBURST_DEPTH);
                config.treemap_depth = config
                    .treemap_depth
                    .clamp(MIN_TREEMAP_DEPTH, MAX_TREEMAP_DEPTH);
                (config, None)
            }
            Err(err) => (
                Self::default(),
                Some(format!(
                    "ignoring malformed config {}: {err}",
                    path.display()
                )),
            ),
        }
    }

    /// Write this config as pretty TOML to `path`, creating parent
    /// directories as needed (S4: the Settings "Save" button). Errors are
    /// flat strings so the Settings banner can surface them directly.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self
            .to_toml()
            .map_err(|err| format!("cannot serialize config: {err}"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|err| format!("cannot write {}: {err}", path.display()))
    }

    /// The CPU poll interval to actually run at: the configured value
    /// clamped to the [`MIN_POLL_INTERVAL_MS`] floor (covers configs built
    /// in code, which [`Self::load`] already normalizes).
    pub fn effective_poll_interval_ms(&self) -> u64 {
        self.poll_interval_ms.max(MIN_POLL_INTERVAL_MS)
    }

    /// FU1: the sunburst ring depth actually applied: the configured value
    /// clamped to `MIN_SUNBURST_DEPTH..=MAX_SUNBURST_DEPTH` (covers configs
    /// built in code, which [`Self::load`] already normalizes).
    pub fn effective_sunburst_depth(&self) -> usize {
        self.sunburst_depth
            .clamp(MIN_SUNBURST_DEPTH, MAX_SUNBURST_DEPTH)
    }

    /// FU1: the treemap nesting depth actually applied: the configured value
    /// clamped to `MIN_TREEMAP_DEPTH..=MAX_TREEMAP_DEPTH`.
    pub fn effective_treemap_depth(&self) -> usize {
        self.treemap_depth
            .clamp(MIN_TREEMAP_DEPTH, MAX_TREEMAP_DEPTH)
    }

    /// Load from the platform default config path, or defaults if absent.
    pub fn load_default() -> Self {
        Self::default_config_path()
            .map(|p| Self::load(&p))
            .unwrap_or_default()
    }

    /// S4: like [`Self::load_default`], but also returns the startup
    /// diagnostic so the Settings banner can surface a malformed
    /// `config.toml` instead of silently falling back to defaults.
    pub fn load_default_with_diagnostics() -> (Self, Option<String>) {
        match Self::default_config_path() {
            Some(path) => Self::load_with_diagnostics(&path),
            None => (Self::default(), None),
        }
    }

    /// Serialize this config to a TOML string.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests;
