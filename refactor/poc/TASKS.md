# Over-the-Top v2 — Phase 1 Task Queue

Complete **exactly ONE unchecked task per fresh-context iteration**, strictly in order. Run all verification gates, verify outputs, append 2–4 bullets to `PROGRESS.md`, and mark `- [x]` here before exiting.

---

- [x] **T1: Cargo Workspace Scaffold & CI Gate**
  * Create Cargo workspace in `refactor/poc/` with two crates: `crates/ott-core` (lib, zero UI deps) and `crates/ott-ui` (bin, `eframe`/`egui` + dev-deps `egui_kittest`, `image`).
  * Add `refactor/poc/.gitignore` ignoring `target/` and `artifacts/`.
  * Implement minimal `ott-ui` (`src/main.rs`, `src/app.rs`, `src/theme.rs`) opening a dark `#242424` window titled `"Over-the-Top"` and minimal `ott-core/src/config.rs` with typed defaults + unit test.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check`
    * `cargo clippy --workspace --all-targets -- -D warnings`
    * `cargo test --workspace`
    * Confirm `cargo tree -p ott-core` contains no `egui`/`eframe`/`wgpu`/`winit` dependencies.

- [x] **T2: `ott-core` Telemetry Engine, `RingBuffer`, `SysinfoProvider` & `MockProvider`**
  * Implement `RingBuffer<T>` (default cap 60) with unit tests covering empty, partial, exact-capacity, wrap-around, and chronological iteration order.
  * Define `TelemetryProvider` trait, `SystemSnapshot`, `CpuSnapshot` (overall `0.0..=1.0`, `per_core: Vec<f32>`, `avg_freq_ghz: Option<f32>`, `temp: TempReading`), `MemorySnapshot` (total, used, available, active, buffcache, swap_total, swap_used), and `TempReading::{Celsius(f32), Unavailable}`.
  * Implement `SysinfoProvider` using `sysinfo` (selective `RefreshKind` updates, zero shell commands) and Linux `hwmon` temperature reading gated by `#[cfg(target_os = "linux")]` (gracefully returning `TempReading::Unavailable` if absent or on non-Linux).
  * Implement `MockTelemetryProvider` with deterministic, step-able snapshots (so consecutive calls produce distinct realistic history frames for tests and `--demo`).
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
    * Real smoke test: `SysinfoProvider::sample()` returns `per_core.len() > 0`, `total_memory > 0`, and `overall` in `0.0..=1.0` without panicking.

- [x] **T3: Dot-Grid Background, Responsive Layout & Headless `egui_kittest` Snapshot Harness**
  * Implement pure layout calculator in `crates/ott-ui/src/layout.rs`: standard 2D layout (`width <= height * 3`) vs. ultra-wide single-row layout (`width > height * 3`), with unit tests for `1440x900`, `1024x768`, and `2400x600` asserting non-overlapping, in-bounds widget rects.
  * Implement `widgets/dot_grid.rs` (`#242424` bg + `#444444` dot lattice) and `widgets/frame.rs` (dark widget container with `#999999` top/bottom borders and centered title).
  * Wire `crates/ott-ui/tests/ui_snapshots.rs` using `egui_kittest::Harness` to render `OverTheTopApp` with `MockTelemetryProvider` at `1440x900` and `2400x600`, exporting `refactor/poc/artifacts/dashboard_standard.png` and `refactor/poc/artifacts/dashboard_ultrawide.png`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
    * Integration test asserts both PNGs exist, match exact dimensions (`1440x900` and `2400x600`), contain `#242424` background pixels, and have >2 distinct RGB colors (proving non-blank rendering).

- [x] **T4: CPU Annulus Widget (`egui::Painter`) + Self-Verifying Visual Tests**
  * Implement `crates/ott-ui/src/format.rs` (bytes, GHz, %, °C/`—`) with unit tests.
  * Implement `crates/ott-ui/src/widgets/cpu.rs` preserving v1's concentric annulus design via `egui::Painter` / `epaint::Shape`:
    * Outer rolling 60-sample CPU history ring (`#699CC2`, high-alert `#FF2424` when >90%).
    * Speed arc + inner per-core radial arc segments.
    * Inner temperature ring (or subtle disabled/muted state when `TempReading::Unavailable`).
    * Center readout: overall `%`, avg `GHz`, and `°C` (or `—`).
  * Update `tests/ui_snapshots.rs` to verify:
    * Semantic/text presence of CPU readout (`"CPU"`, `%`, `GHz`) via `egui_kittest`.
    * Programmatic pixel check that CPU accent color (`#699CC2` within small tolerance) is visibly painted in `dashboard_standard.png`.
    * Stepping `MockTelemetryProvider` produces a non-zero pixel diff in the rendered frame.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T5: Memory & Swap Widget + Live Polling Loop & `--demo` Mode**
  * Implement `crates/ott-ui/src/widgets/memory.rs`:
    * Segmented RAM (`#9E69C2`) and Swap (`#C269B9`) usage bars + 60-sample rolling history bars.
    * Clear numeric readouts: `Used / Total GiB` and `%` for both RAM and Swap (graceful `No Swap` / `0%` when `swap_total == 0`).
  * Wire live background polling thread (`std::thread` + `std::sync::mpsc` channel, calling `ctx.request_repaint()` on new snapshots) in `app.rs` using `SysinfoProvider`, plus `--demo` CLI flag in `main.rs` to run with `MockTelemetryProvider`.
  * Update `tests/ui_snapshots.rs` to verify:
    * Semantic/text presence of Memory & Swap readouts (`"MEMORY"`, `GiB`).
    * Programmatic pixel check that both CPU (`#699CC2`) and Memory (`#9E69C2`) accents appear in `dashboard_standard.png` and `dashboard_ultrawide.png`.
    * Clean `dashboard_standard.png` (`1440x900`) and `dashboard_ultrawide.png` (`2400x600`) generated and verified.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
    * `cargo build --workspace` succeeds cleanly.

---

## Phase 1.5 — v1 Monochrome HUD Alignment, Non-UI Fixes & VLM Verification

- [x] **T6: Non-UI Core & App Wiring Fixes (No Visual Changes Yet)**
  * Fix `TelemetryPoller` / `app.rs` so `cpu_history` and `mem_history` ONLY push when a **new** telemetry snapshot arrives (not on every UI redraw). Add a unit/behavioral test proving 10 consecutive UI frames with no new poll do NOT push duplicate history entries.
  * Wire `ott_core::Config::load()` on startup (remove `let _ = &self.config;`) so `poll_interval_ms` actually drives the poller interval.
  * Fix `--demo` mode so it animates smoothly on a timer (`ctx.request_repaint_after(interval)`), while headless tests keep explicit deterministic stepping.
  * Eliminate startup UI-thread `Mutex` contention in `app.rs::snapshot()` (initialize with a clean initial snapshot or non-blocking fallback instead of locking the poller's `Mutex` on the UI thread).
  * In `ott-core`: guard `RingBuffer::with_capacity(0)` against divide-by-zero panic (add unit test), and update Linux `read_cpu_temp()` to prefer `temp*_label` matching `Tctl`, `Package`, or `Tdie` before falling back to the first `temp*_input`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
    * Confirm `cargo tree -p ott-core` has zero UI deps.

- [x] **T7: Monochrome Theme, Exo Font Bundling & Exact v1 Dot-Lattice Layout**
  * Update `crates/ott-ui/src/theme.rs` to exact `SPEC.md` §3.1 monochrome HUD palette (`#242424` bg, `#FFFFFF` primary, `#808080`, `#4D4D4D`, `#333333`, `#2B2B2B`, `rgb(50,50,50)` free cell, `#FF0000` hot temp) and remove the old pastel accent colors (`#699CC2`, `#9E69C2`, `#C269B9`).
  * Embed the static Exo `.ttf` fonts from `../../../../resources/fonts/exo/static/` (`Exo-Light.ttf`, `Exo-Regular.ttf`, `Exo-Medium.ttf`, `Exo-Bold.ttf`) into `ott-ui` via `egui::FontDefinitions` (`theme::install`) with clean named families/styles so Light/Regular/Bold match `SPEC.md` §3.2.
  * Rewrite `crates/ott-ui/src/layout.rs` to implement the exact v1 50px dot-lattice grid math (`SPEC.md` §4.1–§4.3): `1800×1000`, `1440×900` (standard: `CPU` 6×6 left + `MEMORY` remaining top row, 1-cell 50px gutter, NO empty placeholder boxes below), and `2400×600` (ultra-wide `>3:1`).
  * Update `widgets/dot_grid.rs` (50px spacing, 25px min padding, centered margin, 2px dots) and remove opaque widget frames/borders per `SPEC.md` §3.3 (borderless floating widgets directly on the dot-lattice canvas).
  * Add strict layout unit tests asserting exact §4.2/§4.3 pixel rects (±0px), pairwise non-overlap (`≥40px`), and in-bounds (`≥15px`).
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T8: Pre-Seeded 60-Sample Mock Provider (`ott-core`)**
  * Finish/verify `MockTelemetryProvider::preseeded_60()` (and `max_freq_ghz: Option<f32>` if needed) in `crates/ott-core/src/mock_provider.rs` producing 60 deterministic realistic samples (CPU 20–70% with a spike, non-uniform cores, mid-range GHz vs max, temp ≥80°C on at least one sample, realistic active + buffcache RAM).
  * Wire `tests/ui_snapshots.rs` to use `preseeded_60()` for snapshot generation so all subsequent UI tasks render a full 60-sample dashboard immediately.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T9: CPU Dial — Outer History Ring (`0.8r→r`)**
  * In `crates/ott-ui/src/widgets/cpu.rs`, implement the outer history ring per `SPEC.md` §5.1: 60 radial bars (`#FFFFFF`, older samples faded) + 72-tick compass backdrop (`GUIDE_PRIMARY`/`GUIDE_SECONDARY`) + concentric guide circles. (Leave other CPU ring functions minimal/unchanged for T10–T14.)
  * Add a unit test verifying 60 history sectors, 72 compass ticks, and exact `0.8r→r` radii.
  * **Visual Self-Check:** Run `cargo test` to regenerate `dashboard_standard.png`, then open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file` (do NOT run Python/PIL crops). Confirm the outer history ring and compass ticks look sharp, monochrome, and unclipped.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T10: CPU Dial — Speed Arc (`0.65r→0.75r`)**
  * In `crates/ott-ui/src/widgets/cpu.rs`, implement the 270° speed arc (`0.75π→2.25π`) with 76 radial tick lines (`#FFFFFF` active, `GUIDE_PRIMARY` inactive) per `SPEC.md` §5.1.
  * Add a unit test verifying 76 tick lines, `0.65r→0.75r` radii, and exact 270° sweep.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`. Confirm the speed arc opening angle, tick spacing, and monochrome contrast match v1 with zero overlap against the outer history ring.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T11: CPU Dial — Per-Core Annulus (`0.4r→0.6r`)**
  * In `crates/ott-ui/src/widgets/cpu.rs`, implement the N per-core scaled pie wedges (`#FFFFFF`) separated by 4px `#242424` negative-space strokes + inner/outer guide circles per `SPEC.md` §5.1.
  * Add a unit test verifying wedge count equals `per_core.len()`, angles partition `2π`, and radii lie within `0.4r→0.6r`.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`. Confirm per-core wedges have crisp negative-space separators and never touch the speed arc.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T12: CPU Dial — Temperature Orbit (`0.3r`)**
  * In `crates/ott-ui/src/widgets/cpu.rs`, implement the 12-dot temperature orbit (`r=2px` at radius `0.3r`), white→`#FF0000` gradient over 80–100°C, cleanly omitted when `TempReading::Unavailable`.
  * Add unit tests verifying 12 dot slots at `0.3r`, white at ≤80°C, red at ≥100°C, and zero dots emitted for `TempReading::Unavailable`.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`. Confirm the 12-dot orbit sits cleanly inside the per-core ring with zero clipping/overlap.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T13: CPU Dial — Center Readout**
  * In `crates/ott-ui/src/widgets/cpu.rs`, implement the center readout per `SPEC.md` §5.1: 30px Exo Light integer overall usage (no `%` glyph) + 12px Exo Bold `CPU` beneath, with `accesskit::Role::Label` nodes.
  * Add/update `tests/ui_snapshots.rs` semantic assertions checking the integer CPU readout and `"CPU"` label exist.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`. Confirm typography weight, centering, and breathing room inside the temperature orbit match v1.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T14: CPU Dial — Curved Bottom `GHz` Label**
  * In `crates/ott-ui/src/widgets/cpu.rs`, render the curved `"{cur:.2} GHz / {max:.2} GHz"` label along the bottom arc (`0.7r`) using `epaint::TextShape` per-glyph rotation (`angle`).
  * Add a unit test verifying glyph positions lie symmetrically along the `0.7r` bottom arc around 6-o'clock and don't overlap adjacent rings.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`. Confirm the curved text is **right-side up, legible, centered at the bottom, and follows the `0.7r` arc** without touching adjacent rings.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T15: Memory 2D Block-Matrix Widget (`widgets/memory.rs`)**
  * Rewrite `crates/ott-ui/src/widgets/memory.rs` to match `SPEC.md` §5.2:
    * Top header row (15px Exo): bold `MEMORY` top-left, regular binary-formatted `Used / Total GiB` (e.g. `9.31 GiB / 16.0 GiB`) top-right (`accesskit::Role::Label` nodes).
    * Centered 2D square-cell matrix (`8×8px` cells, `4px` gap → `12px` pitch, `columns = floor(W/12)`, `rows = floor(H/12)`), deterministic shuffled fill order, active (`#FFFFFF`), buff/cache (`rgb(150,150,150)`), free (`rgb(50,50,50)`), zero cell strokes/borders, strictly contained inside content rect.
  * Add focused unit tests for grid math (`rows`, `columns`, centering offsets, cell counts, deterministic shuffle, no overflow on tiny rects) and update `tests/ui_snapshots.rs` assertions for memory header text, grid invariants, and non-zero step diff.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/memory_matrix.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file` (do NOT run Python/PIL crops). Verify header alignment, cell density/pitch, active/buffcache/free contrast, zero overlaps/clipping, and zero pastel colors.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T16: Final Ultra-Wide Check & Clean Build**
  * Run full build + tests and verify both `dashboard_standard.png` (`1440×900`) and `dashboard_ultrawide.png` (`2400×600`) pass strict monochrome enforcement (zero `#699CC2`/`#9E69C2`/`#C269B9` pixels) and layout invariants.
  * **Visual Self-Check:** Open `refactor/poc/reference/v1_reference_full.png`, `refactor/poc/artifacts/dashboard_standard.png`, AND `refactor/poc/artifacts/dashboard_ultrawide.png` with `view_file`. Verify both layouts (especially ultra-wide proportions, dot-lattice visibility, and borderless composition) match v1 cleanly with zero overlaps/clipping. Fix any remaining defects before checking off.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --workspace`
