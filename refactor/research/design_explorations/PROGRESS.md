# PROGRESS — Over-the-Top v2 Design Explorations

Append-only handoff log between `local-subagent loop` iterations.

## D1: Swap UX Mocks (2 Alternatives)

- Delivered `swap/swap_alt1.svg|png` (integrated Swap tier inside the Memory
  widget: 20+220+16+20px budget fills the 980×276 content box exactly, 2×81
  swap band, 12px sub-header) and `swap/swap_alt2.svg|png` (dedicated 1-cell
  Swap strip at (395,275,1000,50) with sequential block ladder, 50%/75%
  pressure ticks and a dimmed LOW state word; Memory shrinks to 4 cells +
  1-cell gutter so the 6-cell envelope never shifts). Both are exactly
  1440×900 (`identify`), telemetry RAM 9.31/16.0 + Swap 2.40/8.00 GiB, and
  every non-swap widget is a 1:1 port of the poc mock RNG — pixel-verified
  against `refactor/poc/artifacts/dashboard_standard.png` (temp-orbit
  gradient/fade, dial readout, hexagons, disk/list geometry all match).
- `swap/gen_mocks.py` regenerates both SVGs deterministically;
  `swap/README.md` covers pros/cons, exact lattice fit, zero-swap handling
  and macOS nuances (dynamic swapfile totals, used≠distress, memory
  pressure), plus the v1 `SwapUsageWidget` precedent (commented out behind
  `swapHeight !== 0` in `engine/default.tsx`/`row.tsx`).
- Environment notes for the next iteration: this rsvg build silently drops
  `<textPath>` (GHz label is per-glyph placed via PIL-measured Exo
  advances); 1px strokes need half-pixel coords; render with
  `FONTCONFIG_FILE=/tmp/opencode/fonts.conf` pointing at
  `refactor/poc/crates/ott-ui/fonts/`.

## D2: System Info Detail UX Mocks (2 Alternatives)

- Delivered `sysinfo/sysinfo_alt1.svg|png` (centered modal overlay reusing the
  Process Detail chrome: black-alpha-140 backdrop, 960×560 panel at (240,170)
  with 1px #444 stroke, bold title + UPTIME usage run + ✕, #AAA section rules,
  two 440px ledger columns, ESC hint footer) and `sysinfo/sysinfo_alt2.svg|png`
  (full-viewport HUD view: header band + hairline, two 650px lattice-column
  ledgers at 44px row pitch, footer key hint). Shared ledger grammar: #808080
  keys / #FFFFFF values on a fixed value column, #333 row hairlines, bold
  titles over #AAAAAA rules.
- `sysinfo/gen_mocks.py` imports the D1 base (`../swap/gen_mocks.py`) for the
  dashboard backdrop (plain swap-free Memory matrix added locally) and writes
  both SVGs deterministically; `sysinfo/README.md` compares triggers
  (`i` toggle), keyboard nav, trade-offs, and maps every mock field to
  ott-core (`MemorySnapshot`/`max_freq_ghz`/`GpuSnapshot`/`PartitionInfo`
  exist; OS/kernel/hostname/uptime/brand/cores/cache/disk-model need a new
  one-shot `SystemInfoSnapshot` with per-field Unavailable).
- Both PNGs verified exactly 1440×900 (`identify`) and visually inspected
  (no clipping/overlap/duplicate titles); rendered with
  `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900`.

## D3: Settings Page UX Mocks (2 Alternatives)

- Delivered `settings/settings_alt1.svg|png` (categorized sidebar modal over
  the live dashboard: 1160×700 panel at (140,100) with process-detail chrome,
  210px sidebar whose selected row uses the v1 white-alpha-10 band, one 850px
  form column of stepper/toggle/dropdown/chip controls, shown in the invalid
  edit state — `#c40606` stepper border + banner + `PAUSED` hot-reload run +
  dimmed GPU poll) and `settings/settings_alt2.svg|png` (full-screen lattice
  sheet: header + hot-reload run, red banner strip for an external TOML
  error, two 650px columns at 44px pitch/15px type, `CONFIG PREVIEW` TOML
  ledger, grounded footer hairline + SAVE/RESET band).
- `settings/gen_mocks.py` imports the D1 base for the alt1 backdrop and keeps
  one shared control grammar (steppers, square-knob toggle, caret dropdown,
  preset chips, inverted-primary SAVE); `settings/README.md` compares
  triggers/keyboard, specifies the per-key validation + last-good-value +
  LIVE/PAUSED watcher state machine, and the `config.toml` migration
  (existing 5 keys unchanged, new namespaced sections, unknown keys warn
  instead of silently resetting the whole file).
- Both PNGs verified exactly 1440×900 (`identify`), SVGs well-formed, and
  visually inspected twice (fixed an unlabeled THEME row and added the
  alt2 footer grounding); rendered with
  `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900`.

## D4: Aspect Ratio Audit & Layout Suggestions

- Built `aspect_ratios/layout_sim.py`, a faithful Python replica of
  `ott-ui/src/layout/mod.rs` (lattice math, standard band, row engine,
  CPU raise rule, v1 hiding minimums); `aspect_ratios/self_check.py` replays
  every vector from `layout/tests.rs` — all pass, so the audit is grounded.
- `aspect_ratios/aspect_ratios_matrix.svg|png` (exactly 2240×2160,
  `identify`; rendered with `FONTCONFIG_FILE=/tmp/opencode/fonts.conf
  rsvg-convert -w 2240 -h 2160`) shows all 9 viewports with lattice dots,
  panel rects + cell counts, grid/mode/utilization bars, and hidden-panel
  callouts; visually inspected twice (fixed an invisible white-on-white
  ULTRAWIDE badge and corrected footer stats to the computed values).
- `aspect_ratios/REPORT.md` documents exact per-panel pixel rects, utilization
  (66.7% @1280×720 → 85.2% @1800×1600), and 7 failure modes — worst: 1280×720
  hides Processes+Disk, row engine emits zero-height Net/Ping lanes below
  ~7 grid rows (2400×250) and renders CPU-only at 901×300, and 3440×1440
  (2.39:1) never reaches UltraWide — plus 7 prioritized (P0–P3) layout
  improvements. No Rust sources touched.

## D5: UX Reviewer #1 — Independent Visual Refresh POC

- Delivered `ux_refresh_1/design_refresh_standard.svg|png` (1440×900) and
  `ux_refresh_1/design_refresh_ultrawide.svg|png` (2400×600), both
  `identify`-verified exact, plus `UX_REVIEW.md` (critique, tokens,
  widget-by-widget, port steps) and `gen_refresh.py` (deterministic; telemetry
  ported from mock seed 0x0DEAD, rects per aspect_ratios/REPORT.md §2).
- Refresh direction "Etched Luminance Hierarchy": 6-stop ramp reserves #FFF
  for live data (titles/keys step to #8F8F8F/#5C5C5C, guides to #3A3A3A);
  memory matrix recessed on a #282828 plate with 3 visible tiers (unlit /
  cache / active) so scatter reads as an LED wall; red hexagon demoted to a
  2px ERROR outline; unified top header grammar on every widget; disk rows
  gain 56×4 usage bars (ERROR at ≥90%); processes fill the panel (12 rows /
  4 ultrawide) fixing the mid-glyph clip; network lanes densified.
- Rendered with `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert`;
  two visual inspection passes (fixed disk-bar/text collision, faint free
  cells, sparse dotflow, plate stroke crispness). No Rust sources touched.

## D6: UX Reviewer #2 — Independent Visual Refresh POC

- Delivered `ux_refresh_2/design_refresh_standard.svg|png` (1440×900) and
  `ux_refresh_2/design_refresh_ultrawide.svg|png` (2400×600), both `file`-verified
  exact, plus `UX_REVIEW.md` (critique, tokens, widget-by-widget, port steps) and
  `generate_mockups.py` (deterministic generator; isolation-tested layers).
- Refresh direction "Signal & Substrate": recessed `#1E1E1E` plates for figure-ground;
  tonal ramp reserving `#FFFFFF` for live values (history age-ramps to `#666`, cache
  tier `#7E7E7E`, free `#2A2A2A` + ACTIVE/CACHE/FREE legend); unified letter-spaced
  caption headers with right-aligned stats; dial history track ring + "now" rotated to
  12 o'clock (fixes 3-o'clock seam artifact found under 6× zoom); curved GHz textPath
  (unrenderable in rsvg) replaced by horizontal header stat; single desaturated alert
  `#D03434` for ERR and >90% disk thresholds with capped 200px usage bars.
- Layout rebalanced: standard gains 200×500 PROCESS right column + 1100×200 DISK strip
  (dead zone gone); ultrawide adds DISK under NETWORK and PROCESS bottom-right, fixing
  the clipped-row defect. No Rust sources touched.

## D7: UX Reviewer #3 — Independent Visual Refresh POC

- Delivered `ux_refresh_3/design_refresh_standard.svg|png` (1440×900) and
  `design_refresh_ultrawide.svg|png` (2400×600), both `identify`-verified
  exact, plus `UX_REVIEW.md` (critique, tokens, widget-by-widget, port steps)
  and `gen_refresh.py` (deterministic; telemetry matches the poc artifacts,
  panel rects per aspect_ratios/REPORT.md §2 — chrome-only refresh, layout
  untouched).
- Refresh direction "Drafting Table": monochrome ink-luminance ramp (#FFF
  reserved for live data; units/column headers stepped to #8A8A8A),
  registration corner brackets on every panel, unified micro-caps header
  grammar, tabular ledger columns replacing boxed tables, shared hexagon
  probe grammar with a single desaturated alert #E5484D (ERR, disk ≥90%, hot
  temps), dial ring ink-separation with age-ramped history, and a printed
  GHz label window (rsvg drops `textPath`).
- Balance fixes without moving geometry: process envelope filled (12 rows
  standard / 3 ultrawide) killing the standard void and the ultrawide
  mid-glyph clip; probe hexagon radius scales with panel height. Two visual
  passes fixed rsvg tspan whitespace-trimming via PIL-measured Exo run
  groups; rendered with `FONTCONFIG_FILE=/tmp/opencode/fonts.conf`.
