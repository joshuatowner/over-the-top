# Feasibility Study — Task Queue

Complete **one task per fresh-context iteration**, strictly in order. Write findings to the matching section in `REPORT.md`, log a brief note in `PROGRESS.md`, and check off the task here before exiting.

---

- [x] **T1: Audit Existing v1 Codebase & Telemetry Contract**
  * Read `src/ts/backend/` and `src/ts/ui/` to document the exact data points, polling intervals, visual primitives (hexagons, annulus rings, dot background, Voronoi blobs, responsive `>3:1` layout), and user actions (process detail, kill, config) currently in **over-the-top**.
  * Output: Populate `SECTION: T1` in `REPORT.md` with a structured ground-truth table of current metrics, UI primitives, and pain points.

- [x] **T2: Telemetry Data Sourcing Deep Dive — Rust Ecosystem**
  * Investigate how to collect every metric from `T1` in Rust across **Linux, Windows, and macOS** without spawning shell commands.
  * Cover: `sysinfo` (CPU, RAM/Swap, Processes, Disk, Network), CPU frequency & temperature caveats per OS (especially Windows & Apple Silicon), GPU metrics (NVIDIA `nvml-wrapper`, AMD `sysfs`/ROCm/ADL, Intel, Apple Silicon `IOReport`), ICMP ping / HTTP checks, and process termination (`SIGTERM` vs `SIGKILL` vs Windows `TerminateProcess`).
  * Output: Populate `SECTION: T2` in `REPORT.md` with an OS-by-OS capability & crate matrix.

- [x] **T3: Telemetry Data Sourcing Deep Dive — C++, Dart/Flutter, and Node/NAPI-RS**
  * Compare how C++ (e.g., `btop++` / `Mission Center` patterns), Dart/Flutter (`flutter_rust_bridge` vs platform channels), and Electron/Node (`systeminformation` vs `napi-rs` Rust addon) source the same metrics cross-platform.
  * Quantify maintenance burden, cross-compilation/packaging complexity, and privilege requirements.
  * Output: Populate `SECTION: T3` in `REPORT.md`.

- [x] **T4: UI Framework Deep Dive — Pure Rust GPU Frameworks (`iced`, `egui`, `GPUI`)**
  * Evaluate `iced` (0.13/0.14), `egui` (`eframe`), and `GPUI` (Zed) on:
    * Custom 2D vector/canvas & shader support (radial rings, Voronoi blobs, dot grids)
    * Responsive layouts & multi-window / modal overlays
    * Idle CPU/RAM footprint & 60–120 FPS behavior
    * Cross-platform stability (Linux Wayland/X11, Windows, macOS)
    * Ecosystem maturity, docs, and AI-agent codegen friendliness
  * Output: Populate `SECTION: T4` in `REPORT.md`.

- [x] **T5: UI Framework Deep Dive — Declarative & Hybrid Native (`Slint`, `Flutter Desktop`, `Qt 6 / QML`)**
  * Evaluate `Slint`, `Flutter Desktop (+ Rust FFI)`, and `Qt 6 + QML (C++ or cxx-qt)` on:
    * Custom graphics/animations/shaders
    * Licensing (OSS vs commercial), binary size, RAM footprint, build/toolchain friction
    * Cross-platform desktop polish (windowing, HiDPI, fonts, scrolling large tables)
  * Output: Populate `SECTION: T5` in `REPORT.md`.

- [x] **T6: UI Framework Deep Dive — Web-UI Desktop Baselines (`Tauri v2`, `Modernized Electron`)**
  * Evaluate **Tauri v2 (Rust + WebView + React/Canvas)** vs **Modernized Electron (`electron-vite` + `contextBridge` + `napi-rs`)**:
    * Reuse of existing `over-the-top` React/SCSS/Canvas code vs rewrite cost
    * Cross-OS WebView inconsistencies (WebKitGTK on Linux, WebView2 on Windows, WKWebView on macOS)
    * IPC throughput for 1Hz process lists & chart updates
    * Memory/bundle footprint
  * Output: Populate `SECTION: T6` in `REPORT.md`.

- [x] **T7: Automated UI Inspection, Headless Testing & Agent-Loop Ergonomics**
  * For each finalist framework, evaluate how an autonomous coding agent (running locally on Linux without a human clicking around) can **build, test interactions, and visually inspect screenshots**:
    * Headless rendering / snapshot tools (e.g., `iced_test::Simulator`, `egui_kittest`, Flutter golden tests, Playwright/WebDriver for Tauri/Electron, `xvfb-run` + ImageMagick fallback)
    * Speed of edit -> compile -> test -> screenshot feedback loop
  * Output: Populate `SECTION: T7` in `REPORT.md`.

- [x] **T8: Master Comparison Matrix & Tradeoff Synthesis**
  * Read all prior sections (`T1`–`T7`) and synthesize a weighted comparison matrix across all 8 UI frameworks and 4 telemetry approaches.
  * Highlight non-obvious blockers, deal-breakers, and hidden costs.
  * Output: Populate `SECTION: T8` in `REPORT.md`.

- [x] **T9: Final Recommendation, Architecture Blueprint & POC Plan**
  * Deliver a clear **Primary Recommendation** and **Runner-Up** with rationale tied directly to `T1`–`T8`.
  * Include: exact recommended crates/packages/versions, cross-platform risk register + mitigations, and a concrete phased POC roadmap (starting with CPU + Memory + Processes, cleanly extensible to Network + Disk + GPU).
  * Output: Populate `SECTION: T9` in `REPORT.md`.
