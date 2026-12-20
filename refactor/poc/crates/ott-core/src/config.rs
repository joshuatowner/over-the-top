//! Typed configuration with sensible defaults and an optional TOML loader.
//!
//! Config is intentionally tiny for the Phase 1 scaffold; it grows in later
//! tasks (poll interval, widget toggles, etc.).

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Milliseconds between telemetry polls.
const DEFAULT_POLL_INTERVAL_MS: u64 = 1_000;

/// Milliseconds between memory-grid refreshes. The memory block-matrix keeps
/// its own calm cadence (v1 polls memory separately from the CPU stream)
/// instead of churning on every 1s telemetry poll (T19).
const DEFAULT_MEMORY_POLL_INTERVAL_MS: u64 = 5_000;

/// Samples retained in each rolling history ring buffer.
const DEFAULT_HISTORY_SAMPLES: usize = 60;

/// Milliseconds between GPU/VRAM polls (v1 `gpu.timing.updateInterval`: 4000).
const DEFAULT_GPU_POLL_INTERVAL_MS: u64 = 4_000;

/// Top-level Over-the-Top configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Telemetry poll interval in milliseconds.
    pub poll_interval_ms: u64,
    /// Memory block-matrix refresh interval in milliseconds (T19: the memory
    /// widget updates on its own calmer 5s cadence, not every telemetry poll).
    pub memory_poll_interval_ms: u64,
    /// Number of samples kept per rolling history ring.
    pub history_samples: usize,
    /// T34: GPU/VRAM strip toggle — off by default (v1 `config.gpu.enabled`
    /// defaults false; the strip additionally requires a present NVML GPU).
    pub gpu_enabled: bool,
    /// T34: GPU/VRAM poll interval in milliseconds (v1 4s cadence).
    pub gpu_poll_interval_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            memory_poll_interval_ms: DEFAULT_MEMORY_POLL_INTERVAL_MS,
            history_samples: DEFAULT_HISTORY_SAMPLES,
            gpu_enabled: false,
            gpu_poll_interval_ms: DEFAULT_GPU_POLL_INTERVAL_MS,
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
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str::<Config>(&text).ok())
            .unwrap_or_default()
    }

    /// Load from the platform default config path, or defaults if absent.
    pub fn load_default() -> Self {
        Self::default_config_path()
            .map(|p| Self::load(&p))
            .unwrap_or_default()
    }

    /// Serialize this config to a TOML string.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_applied() {
        let cfg = Config::default();
        assert_eq!(cfg.poll_interval_ms, 1_000);
        // T19: the memory grid keeps its own calm 5s cadence.
        assert_eq!(cfg.memory_poll_interval_ms, 5_000);
        assert_eq!(cfg.history_samples, 60);
        // T34: the GPU strip is off by default on v1's 4s cadence.
        assert!(!cfg.gpu_enabled);
        assert_eq!(cfg.gpu_poll_interval_ms, 4_000);
    }

    #[test]
    fn partial_toml_fills_in_defaults() {
        let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
        assert_eq!(cfg.poll_interval_ms, 500);
        assert_eq!(cfg.memory_poll_interval_ms, DEFAULT_MEMORY_POLL_INTERVAL_MS);
        assert_eq!(cfg.history_samples, DEFAULT_HISTORY_SAMPLES);
        assert!(!cfg.gpu_enabled);
        assert_eq!(cfg.gpu_poll_interval_ms, DEFAULT_GPU_POLL_INTERVAL_MS);
    }

    #[test]
    fn round_trips_through_toml() {
        let cfg = Config {
            poll_interval_ms: 250,
            memory_poll_interval_ms: 7_500,
            history_samples: 120,
            gpu_enabled: true,
            gpu_poll_interval_ms: 2_000,
        };
        let text = cfg.to_toml().unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let cfg = Config::load(Path::new("/nonexistent/ott/config.toml"));
        assert_eq!(cfg, Config::default());
    }
}
