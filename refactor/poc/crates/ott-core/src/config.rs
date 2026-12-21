//! Typed configuration with sensible defaults and an optional TOML loader.
//!
//! O3: the full v1 `config/default.ts` surface — every subsystem interval
//! and target — with `#[serde(default)]` backwards compatibility: existing
//! partial TOML files keep loading, missing fields fall back to the v1
//! defaults below.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Sanity floor for the CPU telemetry poll interval (ms): polling faster
/// than this burns CPU for no visible gain, so configured values clamp up
/// to it (v1's default is 600ms).
pub const MIN_POLL_INTERVAL_MS: u64 = 500;

/// CPU telemetry poll interval in milliseconds (v1 `cpu.timing.updateInterval`).
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 600;

/// Samples retained in the dial history ring (v1 `historyNumSegments: 100`;
/// 100 × 600ms = 60s of history).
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
            history_samples: DEFAULT_HISTORY_SAMPLES,
            cpu_temp_interval_ms: DEFAULT_CPU_TEMP_INTERVAL_MS,
            memory_poll_interval_ms: DEFAULT_MEMORY_POLL_INTERVAL_MS,
            network_interface: DEFAULT_NETWORK_INTERFACE.to_string(),
            network_bandwidth_interval_ms: DEFAULT_NETWORK_BANDWIDTH_INTERVAL_MS,
            ping_target: DEFAULT_PING_TARGET.to_string(),
            ping_interval_ms: DEFAULT_PING_INTERVAL_MS,
            web_target: DEFAULT_WEB_TARGET.to_string(),
            web_interval_ms: DEFAULT_WEB_INTERVAL_MS,
            process_poll_interval_ms: DEFAULT_PROCESS_POLL_INTERVAL_MS,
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
    ///
    /// O3: the loaded `poll_interval_ms` is clamped up to
    /// [`MIN_POLL_INTERVAL_MS`] — a hand-edited file can never turn the CPU
    /// poll thread into a sub-500ms busy loop.
    pub fn load(path: &Path) -> Self {
        let mut config = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str::<Config>(&text).ok())
            .unwrap_or_default();
        config.poll_interval_ms = config.poll_interval_ms.max(MIN_POLL_INTERVAL_MS);
        config
    }

    /// The CPU poll interval to actually run at: the configured value
    /// clamped to the [`MIN_POLL_INTERVAL_MS`] floor (covers configs built
    /// in code, which [`Self::load`] already normalizes).
    pub fn effective_poll_interval_ms(&self) -> u64 {
        self.poll_interval_ms.max(MIN_POLL_INTERVAL_MS)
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

    /// O3: every v1 `config/default.ts` default is exposed and wired.
    #[test]
    fn defaults_are_applied() {
        let cfg = Config::default();
        // CPU: v1 600ms poll → 100 × 600ms = 60s on the dial ring.
        assert_eq!(cfg.poll_interval_ms, 600);
        assert_eq!(cfg.history_samples, 100);
        assert_eq!(cfg.cpu_temp_interval_ms, 1_000);
        // T19: the memory grid keeps its own calm 5s cadence.
        assert_eq!(cfg.memory_poll_interval_ms, 5_000);
        // Network: v1 targets + cadences.
        assert_eq!(cfg.network_interface, "default");
        assert_eq!(cfg.network_bandwidth_interval_ms, 2_000);
        assert_eq!(cfg.ping_target, "8.8.8.8");
        assert_eq!(cfg.ping_interval_ms, 2_500);
        assert_eq!(cfg.web_target, "https://www.google.com/");
        assert_eq!(cfg.web_interval_ms, 10_000);
        // Process: v1 3s refresh-all cadence.
        assert_eq!(cfg.process_poll_interval_ms, 3_000);
        // T34: the GPU strip is off by default on v1's 4s cadence.
        assert!(!cfg.gpu_enabled);
        assert_eq!(cfg.gpu_poll_interval_ms, 4_000);
    }

    /// O3 backwards compatibility: a partial (or v1-era) TOML keeps loading,
    /// every missing field falls back to its default.
    #[test]
    fn partial_toml_fills_in_defaults() {
        let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
        assert_eq!(cfg.poll_interval_ms, 500);
        let defaults = Config::default();
        assert_eq!(cfg.history_samples, defaults.history_samples);
        assert_eq!(cfg.cpu_temp_interval_ms, defaults.cpu_temp_interval_ms);
        assert_eq!(cfg.memory_poll_interval_ms, DEFAULT_MEMORY_POLL_INTERVAL_MS);
        assert_eq!(cfg.network_interface, defaults.network_interface);
        assert_eq!(
            cfg.network_bandwidth_interval_ms,
            defaults.network_bandwidth_interval_ms
        );
        assert_eq!(cfg.ping_target, defaults.ping_target);
        assert_eq!(cfg.ping_interval_ms, defaults.ping_interval_ms);
        assert_eq!(cfg.web_target, defaults.web_target);
        assert_eq!(cfg.web_interval_ms, defaults.web_interval_ms);
        assert_eq!(
            cfg.process_poll_interval_ms,
            defaults.process_poll_interval_ms
        );
        assert!(!cfg.gpu_enabled);
        assert_eq!(cfg.gpu_poll_interval_ms, DEFAULT_GPU_POLL_INTERVAL_MS);
    }

    /// O3: a hand-edited file with a sub-floor poll interval clamps up to
    /// 500ms on load; `effective_poll_interval_ms` covers code-built configs.
    #[test]
    fn poll_interval_floor_clamps_to_500ms() {
        let dir = std::env::temp_dir().join("ott-config-floor-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "poll_interval_ms = 100\n").unwrap();
        let cfg = Config::load(&path);
        assert_eq!(cfg.poll_interval_ms, MIN_POLL_INTERVAL_MS);
        std::fs::remove_dir_all(&dir).ok();

        // Code-built configs clamp at use time instead.
        let zero = Config {
            poll_interval_ms: 0,
            ..Config::default()
        };
        assert_eq!(zero.effective_poll_interval_ms(), MIN_POLL_INTERVAL_MS);
        assert_eq!(
            Config::default().effective_poll_interval_ms(),
            DEFAULT_POLL_INTERVAL_MS
        );
    }

    #[test]
    fn round_trips_through_toml() {
        let cfg = Config {
            poll_interval_ms: 800,
            history_samples: 120,
            cpu_temp_interval_ms: 1_500,
            memory_poll_interval_ms: 7_500,
            network_interface: "wlan0".to_string(),
            network_bandwidth_interval_ms: 3_000,
            ping_target: "1.1.1.1".to_string(),
            ping_interval_ms: 5_000,
            web_target: "https://example.org/".to_string(),
            web_interval_ms: 20_000,
            process_poll_interval_ms: 10_000,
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
