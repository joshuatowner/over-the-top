# PROGRESS — Over-the-Top v2 Config Parity & Redraw Optimization

Append-only handoff log between `local-subagent loop` iterations.

- **O1 done (report-only, 2026-12-21): `REDRAW_AUDIT.md` written** — per-widget µs breakdown in
  both regimes. Key structural finding: the **Processes panel is hidden by the layout engine at
  the default 1280×800 window** (F1's pre-fix "process-list floor" was UI-thread sampling, since
  removed by F7) — there **memory is 60–70% of the frame**; at ≥1440×900 **processes is 52–60%**
  (866–903 µs for 490 unvirtualized rows; a 20-row slice costs 40–51 µs ⇒ ~94% off-screen work).
- Measured facts for O2: batching the memory matrix into 2 `epaint::Mesh`es is a **10–18× win**
  (246–258 → 24–25 µs @1440; `C6` prototype verified identical geometry); dot_grid batching is
  only **1.1×** (not worth standalone); tessellation is 44–78% of the frame; wgpu submit/present
  floor ≈ 145 µs/frame (not reducible in app code); **glow backend is broken on this host** —
  NVIDIA GLX `swap_buffers` blocks ~1 s/swap in the driver (gdb backtrace in audit §3.5) → 1 Hz,
  0% CPU; glow migration rejected. Fresh live baseline at current HEAD: **3.9% CPU @ 21.0–22.0 Hz,
  RSS 224 MB** (confirms F7's 3.6%; derived ~1.8 ms/frame).
- **Ranked O2 plan (audit §6):** 1) virtualize `processes.rs` visible rows (−700 to −860 µs at
  ≥1440×900), 2) batch `memory.rs` into 2 meshes (−190 to −410 µs, both regimes), 3) cache static
  CPU-dial layers (−30 to −50 µs). Harnesses + repro commands: `/tmp/opencode/ott-redraw-audit/`,
  `/tmp/opencode/ott-cmp/`, audit §7. Caveat for O2 benchmarking: individual-rect memory emission
  is bimodal (~215 vs ~380–430 µs @1280, random per run — not frequency; compare back-to-back).
- **O2 done (2026-12-21): processes virtualized + memory cells batched; gates and zero-visual-
  regression verified.** `processes.rs` splits into `processes/{mod,tests}.rs`; only
  `ScrollArea`-visible rows are measured/ellipsized/painted (`visible_row_window()` +
  `skip_ahead_auto_ids`, full-height reserve kept): widget frame @1440 **868–903 → 52.7 µs**
  (490 rows; per-row marginal 1.8 → 0.03 µs; shapes 2951 → 95). `memory.rs` cells batch into two
  `epaint::Mesh`es via a pixel-identical public-`Path` replication of the tessellator's rect
  pipeline (unit-proven vs `Context::tessellate` at ppp 1.0/1.5): C6 **135.0 → 20.4 µs** @1280,
  **159.8 → 23.1** @1440; FULL **584–732 → 320.6 µs** @1280 and **1702–1776 → 604.5 µs** @1440 —
  both beat the audit §6 projection. Live (forced-stable 1440×900, processes visible):
  **5.1% → 3.4% @ ~22 Hz** (≈ −0.8 ms/frame); demo 20/30 Hz flat within noise *by construction*
  (mock list = 6 groups ⇒ virtualization inert there). Before/After tables: `REDRAW_AUDIT.md` §8.
- **Method warning for future loops:** this host's WM reshapes windows ~2 s after map (a requested
  1440×900 settles at 508–1276×1397), so unforced live runs — incl. O1's 3.9% headline — sit at
  WM-chosen sizes. Force geometry post-map (`i3-msg '[title=…] floating enable, border none,
  resize set 2160 1350, …'`) and verify via an in-app viewport log; scripts:
  `/tmp/opencode/ott-prof/o2_before2.sh` / `o2_after.sh`.
- All six snapshot PNGs byte-identical to the pre-O2 md5s + VLM-checked (standard/ultrawide);
  gate green (269 tests, ott-ui lib 145→148). Audit §6 item 3 (CPU-dial static cache) **deferred**:
  Medium certainty/effort, −30 to −50 µs second-order, cache-invalidation risk vs the
  zero-regression gate.
- **O3 done (2026-12-21): full v1 config surface restored and wired end-to-end.**
  `ott_core::Config` now carries every v1 `config/default.ts` default (poll 600ms with a
  500ms `MIN_POLL_INTERVAL_MS` floor clamped in `load()` + `effective_poll_interval_ms()`,
  `history_samples = 100`, temp 1s, memory 5s, network iface/bandwidth-2s/ping-2.5s/
  web-10s + targets, process 3s, GPU off/4s), `#[serde(default)]` keeps partial TOML files
  loading. Wired through: `TelemetryPoller::spawn` (new `PollCadences{cpu,net}`),
  `ProbeSource::direct(&config)`/`spawn_live(ctx, &config)` (config targets + intervals),
  `NetStatusState::with_intervals`, `SysinfoProvider::with_config` (process/temp cadences +
  interface preference with graceful fallback), `CpuHistory`/`CpuAnims::with_capacity`
  (fade offset n/4, keep n−n/4; `history_bars` derives segment count from the fade array),
  app `assemble` (ring + CPU `SampleLog` sized by `history_samples`), mock `preseeded()` =
  100 samples. Badge subtitles stay v1-hardcoded ("8.8.8.8"/"google.com"); `web_target`
  drives only the probe URL. SPEC §5.1/§6.2/§6.3 updated 60→100.
- **Test-seam notes for O4:** `net_status_error_fill_pixel_probe` now steps to exactly 60
  frames — at 100 frames the final ping fire (#13) lands on an Ok script row, so no red
  error fill remains (ping fires every 8 headless frames: 2500ms ÷ 334ms). The temp-orbit
  headless test pushes 108 lap-aligned samples because 100 % 12 ≠ 0 drifts the orbit fade
  phase vs its fixed `newest_slot`. Structure: hwmon sysfs code split into
  `sysinfo_provider/hwmon.rs`, CPU dial tests into `cpu/tests.rs` + `cpu/testutil.rs`
  (500-line gate); `widgets::network::POLL_INTERVAL_MS` removed (config-driven now).
- **Gates + VLM:** fmt ✅, clippy `-D warnings` ✅, `./scripts/check_file_len.sh` ✅,
  `cargo test --workspace` ✅ (103 ott-core + 151 ott-ui + 21 snapshot = 275 passed; new:
  full-defaults, partial-TOML, 500ms-floor clamp, ring capacity/config sizing), ott-core
  UI-free (`cargo tree` grep → 0) ✅, zero shell-spawning ✅. VLM: standard + ultrawide
  regenerated and inspected vs `reference/cpu_dial.png` — the 100-segment history ring now
  matches v1's dense bar ring with the oldest-quarter fade tail, temp orbit / speed arc /
  readout / memory matrix / lanes / badges / lists all intact, monochrome + spec'd red only.
- **O4 done (2026-12-21): visual-delta dirty gating for the 600ms cadence + final live
  re-profile.** Two gates in the `CpuAnims` scheduling path (`widgets/cpu/mod.rs`): the 33ms
  ease tier arms only while `|to − from| ≥ 0.01` (1% of usage → ≤ ~0.45px wedge motion, inside
  the anti-aliased edge), the 66ms walk tier only while `|Δ GHz| / max ≥ 1/75` (the arc's
  76-tick quantization; unknown max → conservative/F7). 66ms walk FPS cap, 250ms fade tier,
  event snapping and every calm cadence (temp 1s / mem 5s / proc 3s / disk 5s / GPU 4s) kept;
  `anim.rs` split to impl 295 + `anim/tests.rs` 222 (500-line gate). Render at any `now_ms`
  stays a pure function of state — gates change only *when* live frames are requested → zero
  visual regression by construction; all six artifact PNGs byte-identical + VLM-checked.
- **Frame budget unit-pinned** (`app/f7_tests.rs::simulate_repaint_frames` walks the live
  re-arm chain): stable 600ms cadence = **37 frames/6s (~6.2 Hz)** vs moving = **139 (~23.2
  Hz)** — a 3.8× cut when nothing visibly moves; the moving case matches the live under-load
  measurement, so the sim is faithful. New tests: stable-cores skip the ease tier, sub-tick
  walk gated, unknown-max conservative; F7 tier test updated (constant cores no longer arm the
  ease tier). Suite: 275 → **279** (ott-ui lib 151 → 155).
- **Final live re-profile (release, default 600ms/100, forced 1440×900 per the O2 protocol,
  2 runs, `/tmp/opencode/ott-prof/o4_live.sh`):** L1 **3.7%** (2–6) @ 24.9–26.6 Hz, RSS
  223.5 MB; L2 **3.8%** (2–5) @ 23.3–26.2 Hz, RSS 226.8 MB; main+telemetry split and 14
  threads hold. Inside the historical 3.6–3.9% band despite 60% faster polling — this host's
  llama-server churn keeps deltas above the visual floor (the regime where skipping would be
  wrong); the calm-host payoff is the unit pin. `--demo` unchanged by design. Audit §9.
- **Gates + handoff:** check_file_len / fmt / clippy `-D warnings` / test / release build all
  green; ott-core UI-free (grep → 0); zero shell-spawning. All four queue tasks (O1–O4) done.
