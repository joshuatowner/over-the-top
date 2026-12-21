# Over-the-Top v2 — Fixes & Profiling Task Queue

Complete **exactly ONE unchecked task per fresh-context iteration**, strictly in order. Every task is sized to stay lean inside a single context window. Run all verification gates, verify outputs, append 2–4 concise bullets to `refactor/loops/v2-fixes-and-profiling/PROGRESS.md`, and mark `- [x]` here before exiting.

---

- [x] **F1: Deep Resource Profiling Baseline (`PROFILE_REPORT.md`)**
  * Do **NOT** modify production logic in this task (report only).
  * Build release binary (`cargo build --release -p ott-ui` inside `refactor/poc/`).
  * Profile **where** CPU, GPU, and RAM are actually going by inspecting the code (`ott-ui/src/app/`, `ott-ui/src/widgets/`, `ott-core/src/sysinfo_provider.rs`) AND running short timed measurements on this host (e.g., `ott-ui --demo` and live `ott-ui` with `/usr/bin/time -v`, `pidstat`/`ps -o pcpu,rss,nlwp`, `strace -c` if useful, or headless frame-count timing) under both active and idle/occluded conditions.
  * Specifically check: continuous `request_repaint()` / `request_repaint_after(33ms)` burn, `eframe`/`wgpu` vs `glow` idle GPU/CPU cost, `sysinfo` process/disk/network refresh frequency, Voronoi recomputation, font/mesh/text tessellation per frame, and `LinearInterpolator`/`FadeOut` keeping `animating()` permanently true.
  * Write `refactor/loops/v2-fixes-and-profiling/PROFILE_REPORT.md` with measured numbers (RSS, CPU%, thread count, repaint Hz), comparison against Electron v1 baseline if measurable/documented, and a **prioritized list of top 3–5 concrete fixes** for F7.
  * **Self-Verification Gate:** Confirm `PROFILE_REPORT.md` exists and contains measured numbers (not guesses).

- [x] **F2: Keep Refresh Running While Unfocused / Minimized / On Another Screen**
  * Inspect `refactor/poc/crates/ott-ui/src/app/{mod,poller,probes,cadence}.rs`.
  * Today, history pushes / `CpuAnims::on_push` / `NetworkState` pushes / `Process`/`Disk`/`GPU` updates must NOT stall just because `eframe::App::update()` is throttled or skipped by the compositor (different virtual desktop, occluded, minimized, or unfocused screen).
  * Decouple background telemetry sampling & ring-buffer/history updates from UI frame rendering so the background thread (or a clean catch-up drain on wake) keeps collecting real timestamped history even when no frames are painted.
  * Add a unit test proving that even after multiple poll intervals pass with **zero** `update()` calls, draining/resuming preserves the elapsed samples in order with no lost history or huge burst stall.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **F3: CPU Refresh Rate Audit & Refresh-Tied Linear Interpolation**
  * Compare **v1** (`src/ts/data/` and `src/ts/ui/cpu/`) refresh intervals and `LinearInterpolatedObservable` behavior against **v2** (`ott-core/src/config.rs`, `ott-ui/src/app/`, `ott-ui/src/widgets/cpu/`, `ott-ui/src/anim.rs`).
  * Document every CPU refresh-rate difference in `PROGRESS.md` (history, per-core, speed arc, temp, center readout): state whether each difference is intentional or a bug, and align any unintentional mismatch with v1's feel.
  * Ensure linear movements (especially the CPU speed arc and any other interpolated CPU gauges) are **tied directly to the active refresh interval** (`poll_interval_ms`), smoothly interpolating from the previous value to the new value across the interval and seamlessly transitioning to the next value when the next poll arrives (no premature snap/stop or lag mismatch).
  * Add/update unit tests verifying interpolation spans the exact configured `poll_interval_ms` (e.g., 500ms, 1000ms, 2000ms) and transitions smoothly across consecutive updates.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + **VLM check** of `artifacts/dashboard_standard.png` vs `reference/cpu_dial.png`.

- [x] **F4: Network Dotflow — Layering Behind Guardrails, Left Clip & Doubling/Tripling Fix**
  * Inspect `refactor/poc/crates/ott-ui/src/widgets/network/` and compare against v1 (`src/ts/ui/network/usage/v2/dotflow/`).
  * Fix all three reported bugs:
    1. **Z-order:** draw network dots **behind** the guardrails/guide ticks (paint dots first, guardrails/edge lines after).
    2. **Left clip:** clip the dotflow lane strictly inside the guardrail inner bounds so **zero** dots appear to the left of the left guardrail (or outside the right/top/bottom bounds).
    3. **Doubling / tripling up:** diagnose why multiple columns appear doubled/tripled at the same x-position or show identical/stacked dots (check column spacing vs dot diameter, `LinearInterpolator` emission vs push cadence, duplicate pushes per poll, or rounding collisions). Fix the root cause cleanly.
  * Add unit tests asserting: (a) dot shapes precede guardrail shapes in painter order, (b) every dot center/edge is strictly inside `[left_guardrail, right_guardrail]`, and (c) consecutive columns have strictly distinct non-overlapping x positions with no duplicate-push bursts.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + **VLM check** of `artifacts/dashboard_standard.png` vs `reference/network_dotflow.png`.

- [x] **F5: Network Hexagon Fade Tied to Refresh Interval**
  * Inspect `refactor/poc/crates/ott-ui/src/widgets/net_status.rs` and `refactor/poc/crates/ott-ui/src/app/probes.rs` (compare against v1 `src/ts/ui/network/`).
  * Currently the hexagon fade-out uses a fixed 5s fade after a short delay, regardless of the actual ping/web refresh interval.
  * Tie each badge's fade-out duration directly to its **own refresh interval** (ping interval vs. web interval) so the hexagon stays bright/legible across the interval and fades to nearly transparent **right when the next refresh is expected**, resetting cleanly on refresh.
  * Add unit tests for both ping and web intervals verifying alpha at `t=0`, `t=0.5*interval`, `t=0.9*interval`, `t=1.0*interval`, and reset on new sample.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + **VLM check** of `artifacts/dashboard_standard.png` vs `reference/net_hexagons.png`.

- [x] **F6: Process CPU % Normalized to Total System Capacity**
  * Inspect `refactor/poc/crates/ott-core/src/process.rs`, `refactor/poc/crates/ott-ui/src/widgets/processes.rs`, and `refactor/poc/crates/ott-ui/src/widgets/process_detail/`.
  * Today `sysinfo` reports per-core CPU % (so a multi-threaded process displays e.g. `233%` instead of a fraction of total CPU).
  * Normalize displayed (and tinted/sorted) process CPU % by logical CPU core count so values represent **% of total system CPU** (`0.0–100.0%`), matching Task Manager / Activity Monitor / intuitive reading. Ensure both the main Processes list and the Process Detail modal (plus row tint calculation) use the exact same normalized scale.
  * Update unit tests and `tests/ui_snapshots.rs` assertions for the normalized values (and verify `1` core vs `8` core normalization math).
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` + **VLM check** of `artifacts/dashboard_standard.png` and `artifacts/process_detail_modal.png`.

- [x] **F7: Apply Top Resource-Usage Fixes from `PROFILE_REPORT.md` & Re-Measure**
  * Read `refactor/loops/v2-fixes-and-profiling/PROFILE_REPORT.md` from F1.
  * Implement the **top 1–3 highest-impact fixes** (keeping all existing features and visual fidelity intact; do NOT remove animations or telemetry — make them cheap, e.g., smart repaint scheduling, avoiding redundant refreshes/allocations/tessellation, caching static painter layers/text, reducing idle wakeups).
  * Re-run the exact same profiling measurements from F1 on the new release build and append a **Before vs. After** comparison table to `PROFILE_REPORT.md`.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --release --workspace` + **VLM check** of `artifacts/dashboard_standard.png` and `artifacts/dashboard_ultrawide.png` confirming zero visual regressions.
