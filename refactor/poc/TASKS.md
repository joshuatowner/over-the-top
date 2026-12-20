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

- [x] **T14: CPU Dial — Curved Bottom `GHz` Label**
  * In `crates/ott-ui/src/widgets/cpu.rs`, render the curved `"{cur:.2} GHz / {max:.2} GHz"` label along the bottom arc (`0.7r`) using `epaint::TextShape` per-glyph rotation (`angle`).
  * Add a unit test verifying glyph positions lie symmetrically along the `0.7r` bottom arc around 6-o'clock and don't overlap adjacent rings.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`. Confirm the curved text is **right-side up, legible, centered at the bottom, and follows the `0.7r` arc** without touching adjacent rings.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T15: Memory 2D Block-Matrix Widget (`widgets/memory.rs`)**
  * Rewrite `crates/ott-ui/src/widgets/memory.rs` to match `SPEC.md` §5.2:
    * Top header row (15px Exo): bold `MEMORY` top-left, regular binary-formatted `Used / Total GiB` (e.g. `9.31 GiB / 16.0 GiB`) top-right (`accesskit::Role::Label` nodes).
    * Centered 2D square-cell matrix (`8×8px` cells, `4px` gap → `12px` pitch, `columns = floor(W/12)`, `rows = floor(H/12)`), deterministic shuffled fill order, active (`#FFFFFF`), buff/cache (`rgb(150,150,150)`), free (`rgb(50,50,50)`), zero cell strokes/borders, strictly contained inside content rect.
  * Add focused unit tests for grid math (`rows`, `columns`, centering offsets, cell counts, deterministic shuffle, no overflow on tiny rects) and update `tests/ui_snapshots.rs` assertions for memory header text, grid invariants, and non-zero step diff.
  * **Visual Self-Check:** Run `cargo test` and open `refactor/poc/reference/memory_matrix.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file` (do NOT run Python/PIL crops). Verify header alignment, cell density/pitch, active/buffcache/free contrast, zero overlaps/clipping, and zero pastel colors.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T16: Final Ultra-Wide Check & Clean Build**
  * Run full build + tests and verify both `dashboard_standard.png` (`1440×900`) and `dashboard_ultrawide.png` (`2400×600`) pass strict monochrome enforcement (zero `#699CC2`/`#9E69C2`/`#C269B9` pixels) and layout invariants.
  * **Visual Self-Check:** Open `refactor/poc/reference/v1_reference_full.png`, `refactor/poc/artifacts/dashboard_standard.png`, AND `refactor/poc/artifacts/dashboard_ultrawide.png` with `view_file`. Verify both layouts (especially ultra-wide proportions, dot-lattice visibility, and borderless composition) match v1 cleanly with zero overlaps/clipping. Fix any remaining defects before checking off.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --workspace`

---

## Phase 2 — v1 Parity Polish, Smooth Interpolation & Write-Head Fixes

- [x] **T17: CPU Dial — Outer History Ring Inset, Guides & Write-Head**
  * Update `crates/ott-ui/src/widgets/cpu.rs` outer history ring to match v1 (`src/ts/ui/cpu/graph/history/bars.tsx`):
    * Add `3·r/145`-scaled inset on **both** band edges (`inner = 0.8r + inset`, `outer = r - inset`) so 100% spikes never overdraw the guide circles or `CPU_DIVIDER`.
    * Hide the outer guide circle (matches active `modern` theme `.cpu-history-background-outer { display: none }`).
    * Switch from scrolling-at-12-o'clock to v1's **fixed angular slots + rotating write head** advancing clockwise from 3 o'clock (flagging the slot 25% ahead to fade out to `0` alpha, never flooring at `0.067`).
  * Update unit tests for inset radii, write-head advance/overwrite order, and fade target `0.0`.
  * **Visual Self-Check:** Run `cargo test` and inspect `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T18: CPU Dial — Temperature Orbit Write-Head**
  * Update `crates/ott-ui/src/widgets/cpu.rs` temp orbit to match v1 (`src/ts/ui/cpu/graph/temperature/index.tsx`): 12 fixed angular slots starting at 3 o'clock with a rotating write head advancing clockwise, flagging the slot 6 slots ahead (half orbit) to fade out to `0` alpha.
  * Update unit tests for slot advance, half-orbit fade trigger, and `TempReading::Unavailable` handling.
  * **Visual Self-Check:** Run `cargo test` and inspect `refactor/poc/reference/cpu_dial.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T19: Memory Matrix — Match v1 2-Tier Behavior (No Gray Buff/Cache Squares)**
  * Update `crates/ott-ui/src/widgets/memory.rs` to match v1 (`src/ts/ui/memory/graph.tsx:16-21`, where `buff/cache` is commented out): strictly **2-tier** binary shading (`active = #FFFFFF`, `free = rgb(50,50,50)`), no mid-gray `rgb(150,150,150)` squares.
  * Cache the shuffled permutation per `(rows, cols)` (regenerated only on resize, not every paint) and keep memory polling calm on its own **5s** interval (`config.memory_poll_interval_ms` or per-subsystem timer) rather than churning every 1s.
  * Update unit & snapshot tests for 2-tier coloring, cached permutation, and 5s cadence.
  * **Visual Self-Check:** Run `cargo test` and inspect `refactor/poc/reference/memory_matrix.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T20: Live Interpolation, Easing & Fade-Out Primitives (`ott-ui/src/anim.rs`)**
  * Implement pure, deterministic time-based animation helpers mirroring v1:
    * `LinearInterpolator`: tracks `(old_val, old_t) → (new_val, new_t)` and returns lagged linear interpolation (`now - period`), matching `src/ts/data/observable/linearInterpolatedObservable.ts`.
    * `EaseValue`: 250ms ease-in-out interpolation for per-core CPU bars (`src/scss/cpu.scss:6-9`).
    * `FadeOut`: 5s wall-clock `1.0 → 0.0` fade helper (`src/scss/main.scss:50-61`).
  * Wire them into `cpu.rs` (speed arc + per-core bars + history/temp fade-out) with live-mode repaint scheduling (`ctx.request_repaint_after`) while keeping headless snapshots deterministic (`t = frozen`).
  * Add unit tests verifying start/mid/end interpolation values, clamping, and exact 5s fade-to-zero.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T21: Layout Engine Extension (All Widgets & Conditional Hiding)**
  * Extend `crates/ott-ui/src/layout.rs` with v1 rects for Processes & Disk (standard layout) and Network, Ping/Web, GPU, & Processes (ultra-wide row layout), including v1 conditional hiding rules (net `<14×6`, pingweb `<6`).
  * Add exact `±0px` unit tests at `1800×1000`, `1440×900`, and `2400×600` plus non-overlap (`≥40px`) and in-bounds (`≥15px`) assertions.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

---

## Phase 3 — Processes List, Network & Status Badges

- [x] **T22: `ott-core` Process Engine (Read-Only List + Grouping)**
  * Add `ProcessInstance`, `ProcessGroup`, `reduce_by_name` (idle filter, KiB→bytes), `SysinfoProvider` process refresh (3s cadence), and deterministic mock process rows in `ott-core`.
  * Keep kill out of scope (deferred to T35 as a no-op button first).
  * Add unit tests for grouping sums, idle exclusion, sorting, and empty list; confirm `cargo tree -p ott-core` stays UI-free.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T23: Split Oversized `widgets/cpu.rs` into Focused Submodules**
  * Split `crates/ott-ui/src/widgets/cpu.rs` (~2,300 lines) into focused submodules under `crates/ott-ui/src/widgets/cpu/` (`mod.rs`, `history.rs`, `speed.rs`, `cores.rs`, `temp.rs`, `readout.rs`, and `tests.rs` or inline `#[cfg(test)]` per file) so every non-test file is well under 500 lines. Zero behavior or visual changes.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T24: Add `clippy.toml` Complexity/Length Lints & File-Size Gate**
  * Add `refactor/poc/clippy.toml` (`too-many-lines-threshold = 80`, `cognitive-complexity-threshold = 15`, `too-many-arguments-threshold = 5`) and enable `clippy::too_many_lines`, `clippy::cognitive_complexity`, and `clippy::too_many_arguments` in workspace lints (do NOT enable `missing_docs_in_private_items`).
  * Add a tiny `refactor/poc/scripts/check_file_len.sh` checking non-test `.rs` files ≤500 lines and fix any violations triggered by the new lints (no behavior changes).
  * **Self-Verification Gate:**
    * `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T25: Processes List Widget (`widgets/processes.rs`)**
  * Render v1 `PROCESS / CPU / MEM` legend row with sort toggles (default CPU desc), per-row subtle background tints (`cpu/100` & `mem/capacity`), right-aligned 85px value columns, hover highlight, and `egui::ScrollArea`.
  * Add sort-order unit tests + kittest semantic assertions (`PROCESS`, `CPU`, `MEM`, mock row names) + tint pixel probe.
  * **Visual Self-Check:** Run `cargo test` and inspect `refactor/poc/reference/processes_list.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T26: `ott-core` Network Telemetry (Throughput + Mock-First Ping/Web)**
  * Implement interface resolution + tx/rx byte-rate deltas via `sysinfo`, plus `PingProbe` / `HttpProbe` traits (mock-first for deterministic tests, then `surge-ping` / `reqwest` behind graceful error fallback).
  * Add delta math and error-fallback unit tests; confirm `cargo tree -p ott-core` stays UI-free.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T27: Network Dotflow V2 Widget (`widgets/network.rs`)**
  * Implement up/down dotflow lanes using `LinearInterpolator` (T20), guides (`#2B2B2B`), legend, `floor(w/6)` columns, `round(v·15)` dots, and `normalizePower`.
  * Add column/dot/guide unit tests + pixel probe for `#FFFFFF` dots and `#2B2B2B` guides.
  * **Visual Self-Check:** Run `cargo test` and inspect `refactor/poc/reference/network_dotflow.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T28: Ping & Web Hexagon Status Badges (`widgets/net_status.rs`)**
  * Implement pointy-top hexagon (`0.7×` inner), outer-ring 5s fadeout (T20), `#c40606` error fill, and `PING` / `WEB` / latency/code labels.
  * Add hex geometry test + error-state pixel probe + semantic text assertions.
  * **Visual Self-Check:** Run `cargo test` and inspect `refactor/poc/reference/net_hexagons.png` AND `refactor/poc/artifacts/dashboard_standard.png` with `view_file`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

---

## Phase 4 — Disk (List + Phased Voronoi) & GPU

- [x] **T29: `ott-core` Disk Telemetry, Decimal Formatter & Partition List Widget**
  * Add `sysinfo` partition filter/sort in `ott-core` (mock + real), 1-decimal TB-max formatter in `format.rs`, and the `DISK / USAGE / CAPACITY / TYPE` list widget.
  * Add filter/sort/format unit tests + semantic text assertions + VLM check vs. `refactor/poc/reference/disk_list.png`.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T30: Voronoi Core — Seeded Site Generation & Diagram Geometry (`ott-core::voronoi`)**
  * Pure math, zero UI: seeded PRNG (no `Math.random`), 16 boundary sites at `r=288`, interior sites, and Voronoi cell construction (unit-tested for site counts, bounds, and determinism).
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [x] **T31: Voronoi Core — Lloyd Relaxation & Circular Clip (`ott-core::voronoi`)**
  * Implement 5-iteration Lloyd relaxation + `r=180` circular clip on the T30 diagram with unit tests verifying all clipped vertices lie within `r=180` and determinism holds.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T32: Voronoi Core — Disk Assigner Chain & Border Tracing (`ott-core::voronoi`)**
  * Port the 3-stage assigner (`EdgeProportional → ErodingRiver → Optimizing`) + disk capacity-proportional cell counts + used-cell count (`floor(n·pct)`) + border/centroid tracing with pure unit tests.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T33: Disk Voronoi Blob Chart Widget (`widgets/disk_blobs.rs`)**
  * Render T32's polygon cells, disk borders, labels, and hover sync with the T29 partition list inside a tall-viewport snapshot test (so the `≥400px` strip is visibly rendered and VLM-checked).
  * **Visual Self-Check:** Open `refactor/poc/reference/disk_voronoi.png` AND the rendered Voronoi snapshot with `view_file` and verify clean disk regions, crisp borders, readable labels, and zero overlap.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T34: GPU Core & VRAM Bars Widget (Capability-Gated, Off by Default)**
  * Add mock-first GPU telemetry + feature/boot-probe `nvml-wrapper` provider in `ott-core`, plus monochrome VRAM bars (`rgb(50,50,50)`→`#FFFFFF`) in the ultra-wide row layout (off by default so existing dashboards stay byte-identical when absent).
  * Add bar-count/spacing/gradient unit tests + off-by-default snapshot verification.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

---

## Phase 5 — Process Detail Modal (No-Op Kill) & Final Sign-Off

- [ ] **T35: Process Detail Modal Overlay (Kill Buttons = Safe No-Op)**
  * Clicking a process row opens an in-app modal overlay displaying the grouped header, per-PID table (PID, name, command, CPU, MEM), row selection, and **Stop / Force Stop** buttons wired to safe **no-op** handlers (clear feedback banner: `"Kill disabled in POC"` — no signals sent).
  * Add headless `egui_kittest` tests opening/closing the modal, selecting a PID row, and confirming the buttons execute cleanly with no OS side effects.
  * **Visual Self-Check:** Export and inspect a modal-open screenshot with `view_file` verifying readable table, clean centering, and zero clipping.
  * **Self-Verification Gate:**
    * `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T36: End-to-End Live Verification, Release Build & README**
  * Run full `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --release --workspace`.
  * Capture a short live Xvfb screenshot of the release binary (`--demo`) and visually compare against `refactor/poc/reference/v1_reference_full.png`.
  * Add concise `refactor/poc/README.md` with build, run (`--demo` + live), and test instructions.

- [ ] **T37: Trim Redundant Comments Across `refactor/poc/crates/`**
  * Review the heaviest-commented files (`anim.rs`, `app.rs`, `theme.rs`, `memory.rs`, and the split `widgets/cpu/*.rs` files) and condense repetitive doc/inline comments down to concise 1–2 line notes that state non-obvious `why` and v1 source references **once** (no behavior or logic changes).
  * **Self-Verification Gate:**
    * `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **T38: Verify All Live Metrics Against Authoritative OS Sources**
  * Write a quick verification report (saved to `refactor/poc/METRICS_AUDIT.md`) comparing live `SysinfoProvider` readings (and rendered UI labels in a fresh live capture) against authoritative Linux tools on this machine:
    * **CPU** overall %, per-core %, avg GHz, and package temp vs. `/proc/stat`, `/proc/cpuinfo` (or `lscpu`), and `sensors` / `/sys/class/hwmon`.
    * **Memory & Swap** total, active, used, available, swap vs. `free -b` and `/proc/meminfo`.
    * **Processes** top-10 grouped CPU % and RSS memory vs. `ps -eo comm,pcpu,rss` (check unit conversion, grouping sums, and scaling).
    * **Network** interface name, tx/rx rates, ping ms, and HTTP status/latency vs. `/proc/net/dev`, `ping -c 2`, and `curl -w`.
    * **Disk** partitions, used/total capacity (decimal vs. binary units!), and filesystem type vs. `df -B1 -T`.
    * **GPU** (if enabled/available) vs. `nvidia-smi`.
  * Fix any real unit/scaling/formula bug found (or document clearly if only sampling-window skew), then re-run all gates.
  * **Self-Verification Gate:**
    * `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
