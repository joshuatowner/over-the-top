# Over-the-Top v2 — Config Parity & Redraw Optimization Queue

Complete **exactly ONE unchecked task per fresh-context iteration**, strictly in order. Run all verification gates, verify outputs, append 2–4 concise bullets to `refactor/loops/config-and-redraw-opt/PROGRESS.md`, and mark `- [x]` here before exiting.

---

- [x] **O1: Per-Frame Redraw Cost Audit (`REDRAW_AUDIT.md`)**
  * Report-only (no production code changes). Read `refactor/loops/v2-fixes-and-profiling/PROFILE_REPORT.md` first so you don't repeat F1's work.
  * Answer the core question with concrete profiling data (e.g. microbenchmarks / per-widget `Instant::now()` instrumentation in a scratch test or `perf`/`flamegraph`/timing harness): **why did ~30 Hz of simple 2D HUD redraws take ~11% of 1 core (and ~3.6% at ~20 Hz) on a Ryzen 9 7950X3D?**
  * Break down the exact per-frame CPU budget across:
    1. `widgets/processes.rs` (unvirtualized 490 rows + per-char ellipsis `measure()` every frame).
    2. `widgets/memory.rs` (emitting ~1,000+ individual `Shape::Rect` items vs. a single batched `epaint::Mesh`).
    3. `widgets/dot_grid.rs` (emitting hundreds of individual `Shape::Circle` items vs. cached/batched mesh).
    4. `widgets/cpu/` (tessellating 72 + 76 + 100 ticks/sectors + curved text every frame vs. caching static guides/compass).
    5. `egui_wgpu` / Vulkan / `eframe` fixed per-frame submit/present overhead vs. `glow`.
  * Write `refactor/loops/config-and-redraw-opt/REDRAW_AUDIT.md` with exact microsecond breakdowns per widget/stage and a ranked optimization plan for O2.

- [x] **O2: High-Impact Per-Frame Redraw Optimizations**
  * Read `refactor/loops/config-and-redraw-opt/REDRAW_AUDIT.md` and implement the top 2–4 highest-impact per-frame CPU optimizations (zero visual regressions!):
    * Virtualize `widgets/processes.rs` so only visible rows in the `ScrollArea` viewport are measured, ellipsized, and painted (eliminating off-screen work across hundreds of rows).
    * Batch/cache high-primitive-count static or slow-changing layers identified in O1 (e.g., `dot_grid` mesh cache keyed on viewport size, `memory` single `epaint::Mesh` / cached rects, static CPU dial guide cache).
  * Re-measure live focused CPU% at both 20 Hz and 30 Hz and append Before/After numbers to `REDRAW_AUDIT.md`.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + VLM check of `artifacts/dashboard_standard.png` and `artifacts/dashboard_ultrawide.png`.

- [x] **O3: Restore Full v1 Config Defaults (`ott-core::Config`) & Wire Through `ott-ui`**
  * Expand `refactor/poc/crates/ott-core/src/config.rs` (keeping `#[serde(default)]` backwards compatibility with existing TOML files) to expose all subsystem intervals & targets:
    * CPU: `poll_interval_ms = 600` (enforcing a sensible `>= 500ms` floor when clamped/configured), `history_samples = 100` (100 × 600ms = **60s** of history, matching v1's 100-segment dial ring!), `cpu_temp_interval_ms = 1000`.
    * Memory: `memory_poll_interval_ms = 5000`.
    * Network: `network_interface = "default"`, `network_bandwidth_interval_ms = 2000`, `ping_target = "8.8.8.8"`, `ping_interval_ms = 2500`, `web_target = "https://www.google.com/"`, `web_interval_ms = 10000`.
    * Process: `process_poll_interval_ms = 3000`.
    * GPU: `gpu_enabled = false`, `gpu_poll_interval_ms = 4000`.
  * Wire every config field through `ott-core` / `ott-ui` (replacing hardcoded constants in `poller.rs`, `probes.rs`, `net_status.rs`, `sysinfo_provider`, `widgets/cpu/`). Update `HISTORY_SAMPLES` / dial history ring to support 100 segments cleanly (`SPEC.md` / snapshot tests updated where needed; keep `ott-core` UI-free).
  * Add unit tests for defaults, partial-TOML backward compatibility, 500ms floor clamping, and 100-segment history ring.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + VLM check of `artifacts/dashboard_standard.png` vs `reference/cpu_dial.png`.

- [x] **O4: Smart Frequent-Update Animation Scheduling & Final Live Re-Profile**
  * Design and implement intelligent animation/repaint scheduling for the new `600ms` (or `500ms` floor) CPU cadence so frequent updates feel buttery-smooth **without** pushing live CPU back up:
    * Keep `250ms` ease + `600ms` speed interpolation smooth, using O2's cheap per-frame paint and smart tiering/dirty-gating (e.g., skipping redundant frames when delta < visual threshold, capping walk FPS intelligently, and ensuring temp/memory/process/disk stay on their calm configured intervals).
  * Re-run the live profiling harness on the release build (`cargo build --release --workspace`) with the new `600ms` / `100`-segment defaults and record final CPU%, RSS, and Hz in `REDRAW_AUDIT.md`.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --release --workspace` + VLM check of `artifacts/dashboard_standard.png` and `artifacts/dashboard_ultrawide.png`.
