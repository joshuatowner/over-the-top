# Over-the-Top v2 — Design Explorations Task Queue

Complete **exactly ONE unchecked task per fresh-context iteration**, strictly in order. Do **NOT** modify any existing Rust source files under `refactor/poc/crates/`. Render every SVG to PNG with `rsvg-convert` and verify the PNG exists and is non-empty before marking `- [x]`. Append 2–4 concise bullets to `refactor/research/design_explorations/PROGRESS.md` after each task.

---

- [x] **D1: Swap UX Mocks (2 Alternatives)**
  * Read `refactor/poc/SPEC.md` (§3–§5) and `refactor/poc/crates/ott-ui/src/widgets/memory.rs`. Note `ott-core` already collects `swap_total`/`swap_used` in `MemorySnapshot`.
  * Create 2 distinct `1440×900` full-dashboard-context SVG mockups showing proposed Swap UX (realistic RAM `9.31 / 16.0 GiB` + Swap `2.40 / 8.00 GiB`, matching the `#242424`/`#FFFFFF`/50px dot lattice monochrome HUD) and render each to PNG via `rsvg-convert -w 1440 -h 900`:
    * `refactor/research/design_explorations/swap/swap_alt1.svg` → `swap_alt1.png` (e.g., integrated Swap bar/tier inside the Memory widget)
    * `refactor/research/design_explorations/swap/swap_alt2.svg` → `swap_alt2.png` (e.g., dedicated slim Swap block strip / pressure indicator)
  * Write `refactor/research/design_explorations/swap/README.md` summarizing both alternatives, pros/cons, exact lattice/pixel fit, zero-swap handling, and macOS nuances (dynamic swapfile, memory pressure).

- [x] **D2: System Info Detail UX Mocks (2 Alternatives)**
  * Read `refactor/poc/SPEC.md` (§3–§5) briefly and note the Process Detail modal precedent (`refactor/poc/crates/ott-ui/src/widgets/process_detail/`).
  * Create 2 distinct `1440×900` SVG mockups for a System Info Detail view (OS/version, kernel, hostname, uptime, CPU model/arch/cores/max freq/cache, RAM/swap total, GPU model, disk models/interfaces) and render each to PNG via `rsvg-convert -w 1440 -h 900`:
    * `refactor/research/design_explorations/sysinfo/sysinfo_alt1.svg` → `sysinfo_alt1.png` (e.g., centered modal overlay matching Process Detail)
    * `refactor/research/design_explorations/sysinfo/sysinfo_alt2.svg` → `sysinfo_alt2.png` (e.g., full-viewport HUD tab/view or slide-out drawer)
  * Write `refactor/research/design_explorations/sysinfo/README.md` comparing triggers, keyboard navigation, trade-offs, and `sysinfo` field mapping.

- [x] **D3: Settings Page UX Mocks (2 Alternatives)**
  * Read `refactor/poc/README.md` (Configuration section) and `refactor/poc/SPEC.md` (§3–§5).
  * Cover: poll intervals (CPU/memory/GPU), `history_samples`, GPU toggle, network interface selector, ping target & web URL target selection, theme preset selector (monochrome default), config path + validation error banner (`#c40606`) + hot-reload status, save/reset buttons.
  * Create 2 distinct `1440×900` SVG mockups and render each to PNG via `rsvg-convert -w 1440 -h 900`:
    * `refactor/research/design_explorations/settings/settings_alt1.svg` → `settings_alt1.png` (e.g., categorized sidebar modal overlay)
    * `refactor/research/design_explorations/settings/settings_alt2.svg` → `settings_alt2.png` (e.g., lattice-aligned full-screen HUD settings sheet)
  * Write `refactor/research/design_explorations/settings/README.md` comparing both alternatives, validation/hot-reload UX, and migration from `config.toml`.

- [x] **D4: Aspect Ratio Audit & Layout Suggestions**
  * Read `refactor/poc/crates/ott-ui/src/layout/mod.rs` and `refactor/poc/SPEC.md` (§4).
  * Write a Python script in `refactor/research/design_explorations/aspect_ratios/` that faithfully replicates the dot-lattice layout math (standard vs. ultra-wide `>3:1`, conditional hiding rules) across: `1280×720`, `1440×900`, `1920×1080`, `2560×1440`, `3440×1440`, `2400×600`, `1024×768`, `900×1400` (portrait), and `1800×1600` (tall).
  * Generate a visual comparison sheet SVG and render to PNG via `rsvg-convert`:
    * `refactor/research/design_explorations/aspect_ratios/aspect_ratios_matrix.svg` → `aspect_ratios_matrix.png`
  * Write `refactor/research/design_explorations/aspect_ratios/REPORT.md` documenting exact panel rects, hidden panels, utilization %, failure modes/awkward gaps, and prioritized layout algorithm improvements.

- [x] **D5: UX Reviewer #1 — Independent Visual Refresh POC**
  * **Strict isolation:** Do **NOT** read any other `ux_refresh_*` directory.
  * Follow the UX Reviewer Brief in `PROMPT.md`. Output to `refactor/research/design_explorations/ux_refresh_1/`:
    * `design_refresh_standard.svg` → `design_refresh_standard.png` (`1440×900`)
    * `design_refresh_ultrawide.svg` → `design_refresh_ultrawide.png` (`2400×600`)
    * `UX_REVIEW.md`

- [x] **D6: UX Reviewer #2 — Independent Visual Refresh POC**
  * **Strict isolation:** Do **NOT** read any other `ux_refresh_*` directory.
  * Follow the UX Reviewer Brief in `PROMPT.md`. Output to `refactor/research/design_explorations/ux_refresh_2/`:
    * `design_refresh_standard.svg` → `design_refresh_standard.png` (`1440×900`)
    * `design_refresh_ultrawide.svg` → `design_refresh_ultrawide.png` (`2400×600`)
    * `UX_REVIEW.md`

- [x] **D7: UX Reviewer #3 — Independent Visual Refresh POC**
  * **Strict isolation:** Do **NOT** read any other `ux_refresh_*` directory.
  * Follow the UX Reviewer Brief in `PROMPT.md`. Output to `refactor/research/design_explorations/ux_refresh_3/`:
    * `design_refresh_standard.svg` → `design_refresh_standard.png` (`1440×900`)
    * `design_refresh_ultrawide.svg` → `design_refresh_ultrawide.png` (`2400×600`)
    * `UX_REVIEW.md`
