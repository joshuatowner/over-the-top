use super::*;

/// O3: every v1 `config/default.ts` default is exposed and wired.
#[test]
fn defaults_are_applied() {
    let cfg = Config::default();
    // T1: snappy 256ms poll → 100 × 256ms ≈ 25.6s on the dial ring.
    assert_eq!(cfg.poll_interval_ms, 256);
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
    // T34: the GPU strip has no config toggle (runtime probe drives it) on
    // v1's 4s cadence.
    assert_eq!(cfg.gpu_poll_interval_ms, 4_000);
    // C3 §2: detail surfaces open in the size-aware auto mode.
    // (The FU1 depth defaults ride their dedicated
    // `depths_default_backfill_and_clamp` test — this function sits at the
    // workspace cognitive-complexity ceiling.)
    assert_eq!(cfg.detail_window_mode, DetailWindowMode::Auto);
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
    assert_eq!(cfg.gpu_poll_interval_ms, DEFAULT_GPU_POLL_INTERVAL_MS);
    // C3 §2: pre-C3 TOML keeps loading — the new field falls back. (The FU1
    // depth back-fill rides `depths_default_backfill_and_clamp` — this
    // function sits at the workspace cognitive-complexity ceiling.)
    assert_eq!(cfg.detail_window_mode, DetailWindowMode::Auto);
}

/// T34 retirement: the `gpu_enabled` toggle is gone (visibility follows the
/// runtime provider probe), but v1-era TOML files still carrying the key
/// load cleanly with zero diagnostics — serde drops the unknown key.
#[test]
fn retired_gpu_enabled_key_loads_cleanly() {
    let dir = std::env::temp_dir().join("ott-config-gpu-retired-test");
    std::fs::create_dir_all(&dir).unwrap();
    for value in ["true", "false"] {
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            format!(
                "poll_interval_ms = 500\ngpu_enabled = {value}\ngpu_poll_interval_ms = 3_000\n"
            ),
        )
        .unwrap();
        let (cfg, diag) = Config::load_with_diagnostics(&path);
        assert_eq!(
            diag, None,
            "gpu_enabled = {value} must not raise a diagnostic"
        );
        assert_eq!(cfg.poll_interval_ms, 500);
        assert_eq!(cfg.gpu_poll_interval_ms, 3_000);
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// T1: the new `cpu_speed_interval_ms` field defaults to 500ms and
/// back-fills from `Default` in partial (v1-era) TOML files.
#[test]
fn cpu_speed_interval_defaults_and_backfills() {
    assert_eq!(
        Config::default().cpu_speed_interval_ms,
        DEFAULT_CPU_SPEED_INTERVAL_MS
    );
    let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
    assert_eq!(cfg.cpu_speed_interval_ms, DEFAULT_CPU_SPEED_INTERVAL_MS);
}

/// O3/T1: a hand-edited file with a sub-floor poll interval clamps up to
/// 200ms on load; `effective_poll_interval_ms` covers code-built configs.
#[test]
fn poll_interval_floor_clamps_to_200ms() {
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

/// B5: the 250ms-feel contract — the CPU usage poll is the **only** snappy
/// cadence in the app (it feeds the 250ms per-core ease); every other
/// subsystem keeps its calmer v1 interval. Also pins the Q0/sysinfo
/// invariant: the poll floor and the default cadence both clear sysinfo's
/// shared `MINIMUM_CPU_UPDATE_INTERVAL` stamp gate (200ms on Linux), so a
/// snappy usage refresh can never be silently skipped behind a
/// frequency-only refresh that consumed the stamp first.
#[test]
fn cpu_poll_is_the_only_snappy_cadence_and_clears_the_sysinfo_gate() {
    let cfg = Config::default();
    // The snappy CPU usage cadence (T1): the sole sub-500ms stream.
    assert_eq!(cfg.poll_interval_ms, DEFAULT_POLL_INTERVAL_MS);
    // Every other subsystem keeps its calmer v1 interval — pinned exactly.
    assert_eq!(
        (
            cfg.cpu_speed_interval_ms,
            cfg.cpu_temp_interval_ms,
            cfg.memory_poll_interval_ms,
            cfg.process_poll_interval_ms,
            cfg.network_bandwidth_interval_ms,
            cfg.ping_interval_ms,
            cfg.web_interval_ms,
            cfg.gpu_poll_interval_ms
        ),
        (500, 1_000, 5_000, 3_000, 2_000, 2_500, 10_000, 4_000),
        "only the CPU poll may run snappy; the rest keep their v1 cadences"
    );
    for &interval in &[
        cfg.cpu_speed_interval_ms,
        cfg.cpu_temp_interval_ms,
        cfg.memory_poll_interval_ms,
        cfg.process_poll_interval_ms,
        cfg.network_bandwidth_interval_ms,
        cfg.ping_interval_ms,
        cfg.web_interval_ms,
        cfg.gpu_poll_interval_ms,
    ] {
        assert!(
            interval > cfg.poll_interval_ms,
            "{interval}ms is not calmer than the {}ms CPU poll",
            cfg.poll_interval_ms
        );
    }
    // Q0 gate invariant: sysinfo gates every CPU refresh behind one shared
    // stamp — the floor never drops below it, and the default cadence
    // clears it strictly (sysinfo's check is `elapsed > interval`).
    let gate = sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.as_millis() as u64;
    assert!(
        MIN_POLL_INTERVAL_MS >= gate,
        "poll floor {MIN_POLL_INTERVAL_MS}ms must not drop below sysinfo's {gate}ms gate"
    );
    assert!(
        DEFAULT_POLL_INTERVAL_MS > gate,
        "the default {DEFAULT_POLL_INTERVAL_MS}ms cadence must clear sysinfo's {gate}ms gate strictly"
    );
}

#[test]
fn round_trips_through_toml() {
    let cfg = Config {
        poll_interval_ms: 800,
        history_samples: 120,
        cpu_temp_interval_ms: 1_500,
        cpu_speed_interval_ms: 750,
        memory_poll_interval_ms: 7_500,
        network_interface: "wlan0".to_string(),
        network_bandwidth_interval_ms: 3_000,
        ping_target: "1.1.1.1".to_string(),
        ping_interval_ms: 5_000,
        web_target: "https://example.org/".to_string(),
        web_interval_ms: 20_000,
        process_poll_interval_ms: 10_000,
        gpu_poll_interval_ms: 2_000,
        detail_window_mode: DetailWindowMode::InlineFull,
        ui_scale: 1.5,
        alerts_bar_enabled: true,
        clock_24h: true,
        sunburst_depth: 6,
        treemap_depth: 3,
    };
    let text = cfg.to_toml().unwrap();
    let parsed: Config = toml::from_str(&text).unwrap();
    assert_eq!(parsed, cfg);
}

/// AL4: the alerts bar gate defaults to `false` (existing dashboard
/// snapshots stay untouched) and back-fills from `Default` in partial
/// (v1-era) TOML files; an explicit `true` round-trips above.
#[test]
fn alerts_bar_enabled_defaults_off_and_backfills() {
    assert!(!Config::default().alerts_bar_enabled);
    let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
    assert!(!cfg.alerts_bar_enabled);
    let cfg: Config = toml::from_str("alerts_bar_enabled = true").unwrap();
    assert!(cfg.alerts_bar_enabled);
}

/// W1a: `clock_24h` defaults to `false` (12-hour local time) and
/// back-fills from `Default` in partial (v1-era) TOML files; an explicit
/// `true` round-trips through `to_toml` + `save`/`load`.
#[test]
fn clock_24h_defaults_off_and_round_trips() {
    assert!(!Config::default().clock_24h);
    let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
    assert!(
        !cfg.clock_24h,
        "partial TOML back-fills the 12-hour default"
    );
    let cfg: Config = toml::from_str("clock_24h = true").unwrap();
    assert!(cfg.clock_24h);
    let text = cfg.to_toml().unwrap();
    assert!(
        text.contains("clock_24h = true"),
        "expected key in:\n{text}"
    );
    let parsed: Config = toml::from_str(&text).unwrap();
    assert_eq!(parsed, cfg);
    // The persisted file reads the flag back verbatim.
    let dir = std::env::temp_dir().join("ott-config-clock-24h-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    cfg.save(&path).expect("save config");
    let (loaded, diag) = Config::load_with_diagnostics(&path);
    assert_eq!(diag, None);
    assert!(loaded.clock_24h);
    std::fs::remove_dir_all(&dir).ok();
}

/// W3: `ui_scale` defaults to `0.0` (auto) and back-fills from `Default`
/// in partial (v1-era) TOML files; an explicit value round-trips above.
#[test]
fn ui_scale_defaults_and_backfills() {
    assert_eq!(Config::default().ui_scale, DEFAULT_UI_SCALE);
    let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
    assert_eq!(cfg.ui_scale, DEFAULT_UI_SCALE);
}

/// FU1: the File Usage depth fields default (sunburst 5, treemap 2),
/// back-fill from `Default` in partial TOML files, clamp out-of-band values
/// into their bands on load, and the effective accessors cover code-built
/// configs.
#[test]
fn depths_default_backfill_and_clamp() {
    assert_eq!(Config::default().sunburst_depth, DEFAULT_SUNBURST_DEPTH);
    assert_eq!(Config::default().treemap_depth, DEFAULT_TREEMAP_DEPTH);
    let cfg: Config = toml::from_str("poll_interval_ms = 500").unwrap();
    assert_eq!(cfg.sunburst_depth, DEFAULT_SUNBURST_DEPTH);
    assert_eq!(cfg.treemap_depth, DEFAULT_TREEMAP_DEPTH);

    // Out-of-band values clamp into their bands on load.
    let dir = std::env::temp_dir().join("ott-config-depth-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "sunburst_depth = 99\ntreemap_depth = 0\n").unwrap();
    let cfg = Config::load(&path);
    assert_eq!(cfg.sunburst_depth, MAX_SUNBURST_DEPTH);
    assert_eq!(cfg.treemap_depth, MIN_TREEMAP_DEPTH);
    std::fs::remove_dir_all(&dir).ok();

    // Code-built configs clamp at use time instead.
    let wild = Config {
        sunburst_depth: 0,
        treemap_depth: 100,
        ..Config::default()
    };
    assert_eq!(wild.effective_sunburst_depth(), MIN_SUNBURST_DEPTH);
    assert_eq!(wild.effective_treemap_depth(), MAX_TREEMAP_DEPTH);
    assert_eq!(
        Config::default().effective_sunburst_depth(),
        DEFAULT_SUNBURST_DEPTH
    );
    assert_eq!(
        Config::default().effective_treemap_depth(),
        DEFAULT_TREEMAP_DEPTH
    );
}

/// C3 §2: `detail_window_mode` serializes as lowercase snake_case and
/// every variant round-trips through TOML.
#[test]
fn detail_window_mode_round_trips_snake_case() {
    let cases = [
        (DetailWindowMode::Auto, "auto"),
        (DetailWindowMode::InlineModal, "inline_modal"),
        (DetailWindowMode::InlineFull, "inline_full"),
        (DetailWindowMode::NativeWindow, "native_window"),
    ];
    for (mode, expected) in cases {
        let cfg = Config {
            detail_window_mode: mode,
            ..Config::default()
        };
        let text = cfg.to_toml().unwrap();
        assert!(
            text.contains(&format!("detail_window_mode = \"{expected}\"")),
            "expected {expected} in:\n{text}"
        );
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.detail_window_mode, mode);
    }
    // A bare string deserializes to the matching variant (via a table,
    // since TOML has no top-level scalars).
    #[derive(Deserialize)]
    struct Wrapper {
        mode: DetailWindowMode,
    }
    let w: Wrapper = toml::from_str("mode = \"inline_modal\"").unwrap();
    assert_eq!(w.mode, DetailWindowMode::InlineModal);
}

/// C3 §2: an unknown mode string fails to parse (surfaces as a diagnostic
/// via `load_with_diagnostics`), and the default is `Auto`.
#[test]
fn detail_window_mode_default_and_unknown() {
    assert_eq!(DetailWindowMode::default(), DetailWindowMode::Auto);
    assert!(toml::from_str::<Config>("detail_window_mode = \"sideways\"").is_err());
}

/// S1: `load_with_diagnostics` reports valid / missing / malformed
/// distinctly instead of silently dropping problems.
#[test]
fn load_with_diagnostics_valid_missing_malformed() {
    let dir = std::env::temp_dir().join("ott-config-diag-test");
    std::fs::create_dir_all(&dir).unwrap();

    // Valid file: config + no diagnostic, floor still clamped.
    let valid = dir.join("valid.toml");
    std::fs::write(
        &valid,
        "poll_interval_ms = 100\ndetail_window_mode = \"inline_full\"\n",
    )
    .unwrap();
    let (cfg, diag) = Config::load_with_diagnostics(&valid);
    assert_eq!(diag, None);
    assert_eq!(cfg.poll_interval_ms, MIN_POLL_INTERVAL_MS);
    assert_eq!(cfg.detail_window_mode, DetailWindowMode::InlineFull);

    // Missing file: defaults, no diagnostic (first run is normal).
    let (cfg, diag) = Config::load_with_diagnostics(&dir.join("absent.toml"));
    assert_eq!(cfg, Config::default());
    assert_eq!(diag, None);

    // Malformed TOML: defaults + a human-readable warning.
    let broken = dir.join("broken.toml");
    std::fs::write(&broken, "poll_interval_ms = \"fast\"\n").unwrap();
    let (cfg, diag) = Config::load_with_diagnostics(&broken);
    assert_eq!(cfg, Config::default());
    let diag = diag.expect("malformed TOML must raise a diagnostic");
    assert!(diag.contains("malformed"), "got: {diag}");

    std::fs::remove_dir_all(&dir).ok();
}

/// S1/S4: `save` writes TOML (creating parent directories) that
/// `load_with_diagnostics` reads back verbatim.
#[test]
fn save_round_trips_through_load() {
    let dir = std::env::temp_dir().join("ott-config-save-test");
    let path = dir.join("nested").join("config.toml");
    let cfg = Config {
        detail_window_mode: DetailWindowMode::NativeWindow,
        ..Config::default()
    };
    cfg.save(&path).expect("save config");
    let (loaded, diag) = Config::load_with_diagnostics(&path);
    assert_eq!(diag, None);
    assert_eq!(loaded, cfg);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn load_missing_file_returns_defaults() {
    let cfg = Config::load(Path::new("/nonexistent/ott/config.toml"));
    assert_eq!(cfg, Config::default());
}

/// S4: the default-path loader returns the same `(config, diagnostic)`
/// shape as the explicit-path loader on every host (the config file may
/// or may not exist there, so only the shape is asserted).
#[test]
fn load_default_with_diagnostics_shape() {
    let (cfg, diag) = Config::load_default_with_diagnostics();
    assert!(
        cfg.poll_interval_ms >= MIN_POLL_INTERVAL_MS || diag.is_some(),
        "loaded config must respect the poll floor or explain itself"
    );
    if let Some(msg) = diag {
        assert!(
            msg.contains("config"),
            "diagnostic must name the file: {msg}"
        );
    }
}
