# Over-the-Top Modernization — Feasibility Study Specification

## 1. Objective

Conduct a thorough, evidence-backed technical feasibility study to select the best **UI framework** and **cross-platform telemetry data-sourcing strategy** for modernizing **over-the-top** (a stylized, custom-graphics desktop system monitor targeting **Linux, Windows, and macOS**).

This study is **research and architecture only**—do **not** implement the application or scaffold a POC project during this study.

---

## 2. Project Context & Requirements to Evaluate Against

The existing app (`src/` in the repository root) is an Electron + React + TypeScript monitor using `systeminformation`, `fkill`, `two.js`, and `voronoijs`. Any candidate modernization stack must be evaluated against:

1. **Cross-Platform Parity (Day 1):** Linux (X11 + Wayland), Windows 10/11, macOS (Apple Silicon + Intel).
2. **Custom Stylized Graphics:** Must cleanly render custom 2D vector/procedural visuals (dot-grid background, radial/annulus CPU rings, segmented history bars, Voronoi/blob disk usage, smooth 60 FPS resizing & hover states).
3. **Low Resource Overhead:** A system monitor should not noticeably tax the system it measures (goal: low idle RAM, minimal idle CPU, no shell-spawning on hot poll paths).
4. **Full Telemetry Surface (POC + Post-POC):**
   * **POC Core:** CPU (overall, per-core, frequency, temperature), Memory & Swap, Processes (grouped by name, command line, per-PID stats, search/sort, graceful terminate & force kill).
   * **Post-POC:** Network (adapter, throughput, ping, HTTP check), Disk (partitions, usage, I/O), GPU (utilization & VRAM across NVIDIA, AMD, Intel, Apple Silicon).
5. **Automated / Agent-Friendly UI Verification:** Ability to test UI interactions and capture screenshots headlessly (or via minimal tooling) inside an autonomous coding loop.
6. **Licensing & Distribution:** Open-source friendly licensing, reasonable cross-platform build/CI complexity, and single-binary or clean installer story.

---

## 3. Frameworks & Telemetry Stacks in Scope

### UI Frameworks
1. **Rust + `iced`** (`wgpu`)
2. **Rust + `egui`** (`eframe`)
3. **Rust + `GPUI`** (Zed)
4. **Rust/C++ + `Slint`**
5. **Flutter Desktop (Dart)** + Rust FFI (`flutter_rust_bridge`)
6. **Qt 6 + QML** (C++ or Rust via `cxx-qt`)
7. **Tauri v2** (Rust backend + WebView/React/Canvas frontend)
8. **Modernized Electron** (`electron-vite` + `contextBridge` + Rust `napi-rs` addon) — *baseline comparison*

### Telemetry Data-Sourcing Approaches
1. **Pure Rust:** `sysinfo`, `nvml-wrapper`, `heim` / `procfs` / `windows-rs` / `mach2`, `netdev`, `surge-ping`, etc.
2. **C / C++:** Direct OS APIs (`/proc`, `sysfs`, `libproc`/Mach, Win32 PDH/WMI/NT APIs, NVML) — referencing how `btop++` and `Mission Center` do it.
3. **Dart / Flutter:** Platform channels vs. `flutter_rust_bridge` to Rust telemetry.
4. **Node.js / TypeScript:** `systeminformation` (current) vs. custom `napi-rs` Rust native addon.

---

## 4. Evidence & Rigor Standards

* **Be concrete:** Name exact crates, packages, APIs, OS permissions/privileges required (e.g., whether CPU temp on Windows or Apple Silicon needs admin/SMC/driver access), and known failure modes.
* **Verify claims:** Use the web research MCP tools (`searxng`, `crawl4ai`, `parallel`) when checking current library versions, maintenance status, licensing terms, or headless testing capabilities. Cite URLs inline or in a Sources subsection for each task.
* **Inspect the repo for ground truth:** When referencing existing **over-the-top** features, read the actual files under `src/` (`../../../src/`) rather than guessing.
* **No hand-waving:** Explicitly call out where a framework or telemetry library has a real gap (e.g., Wayland quirks, WebKitGTK rendering differences, immediate-mode idle CPU cost, GPL/commercial licensing, or missing AMD/Apple Silicon GPU APIs).

---

## 5. Fresh-Context Ralph Loop Protocol

This study is executed by a local subagent running in an iterative loop where **each iteration starts with fresh context**:

1. Read `SPEC.md`, `TASKS.md`, and the relevant existing sections of `REPORT.md`.
2. Select the **single next unchecked task** (`- [ ]`) in `TASKS.md`.
3. Conduct the research (local repo inspection + web search).
4. Write findings into the designated `<!-- SECTION: T# -->` block in `REPORT.md`. **Do not erase or rewrite other completed sections** (unless specifically instructed in `T8`/`T9` to synthesize).
5. Append a concise 1–3 line entry to `PROGRESS.md` (created on first run) noting what was completed, key takeaways, and any open threads for later tasks.
6. Mark the task complete (`- [x]`) in `TASKS.md` and exit cleanly so the next iteration starts fresh.
