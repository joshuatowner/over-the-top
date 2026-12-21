# Over-the-Top v2 — Phase 1 POC Specification (`ott-core` + `egui`/`eframe`)

> **Visual ground truth:** the v1 (Electron/React/SVG) frontend is the source of truth for the dashboard's look. This spec is derived from the real v1 sources:
> `src/scss/theme/modern/main.scss`, `src/scss/main.scss`, `src/scss/cpu.scss`, `src/scss/memory.scss`, `src/scss/fonts.scss`,
> `src/ts/ui/constants/styles.ts`, `src/ts/ui/cpu/**` (incl. `graph/index.tsx`, `graph/speed/*`, `graph/history/*`, `graph/cores/*`, `graph/temperature/*`),
> `src/ts/ui/memory/**` (incl. `graph.tsx`, `label.tsx`, `grid/index.tsx`, `grid/item.tsx`), `src/ts/ui/layout/**` (incl. `engine/default.tsx`, `engine/row.tsx`, `points.ts`, `dotBackground.tsx`, `widget.tsx`), and `src/ts/ui/shapes/getArcSegment.ts`.
> The rendered screenshot `refactor/poc/reference/v1_reference_full.png` is the visual acceptance target (see §6).

## 1. Goal & Scope (Phase 1 Only)

Build Phase 1 of the cross-platform, GPU-accelerated native desktop system monitor in **Rust** under `refactor/poc/`, following the [Feasibility Study Recommendation](../research/feasibility/REPORT.md#9-final-recommendation-risk-register--poc-roadmap):

- **UI-agnostic telemetry core (`crates/ott-core`)**: zero UI dependencies, native OS APIs (zero shell-spawning), cleanly reusable by `egui`, `iced`, Electron (`napi-rs`), or Tauri 3 CEF.
- **Native GPU UI (`crates/ott-ui`)**: `eframe` / `egui` faithfully porting **over-the-top**'s monochrome dark HUD: `#242424` background, pure-white (`#FFFFFF`) foreground, 50px dot lattice, a **concentric precision-instrument CPU dial** (per-core annulus + radial tick history ring + 270° GHz speed arc + orbital temp dots + center number/`CPU` label), and a **Memory 2D block-matrix** grid with `MEMORY` / `Used / Total GiB` header.
- **Built-in headless self-verification**: `egui_kittest` semantic assertions + PNG export (`refactor/poc/artifacts/*.png`) + programmatic geometry, non-overlap, in-bounds, and pixel/color checks so autonomous loop iterations verify their own work before marking tasks done.

### In Scope (Phase 1)
1. Cargo workspace (`refactor/poc/Cargo.toml`) with `crates/ott-core` and `crates/ott-ui`.
2. `ott-core`:
   - `TelemetryProvider` trait, `SystemSnapshot`, `CpuSnapshot`, `MemorySnapshot` (incl. `active`, `buff_cache`, `used`, `total`), `TempReading` (`Celsius(f32)` | `Unavailable`), and `RingBuffer<T>` (fixed capacity, default 60).
   - `SysinfoProvider` (real cross-platform telemetry via `sysinfo`, Linux `hwmon` CPU temp via `procfs` or `/sys/class/hwmon`, explicit `Unavailable` where unsupported).
   - `MockTelemetryProvider` (deterministic synthetic telemetry with step-able frames for tests and `--demo` mode; snapshot tests MUST pre-seed **100 realistic samples** (config `history_samples`), never empty — see §6.2).
3. `ott-ui`:
   - Monochrome palette + Exo typography (§3).
   - Dot-grid background (`egui::Painter`, 50px spacing / 25px padding, 2px dots).
   - Pure, unit-tested responsive layout calculator: standard 2D layout (`totalWidth <= totalHeight * 3`) vs. ultra-wide single-row layout (`totalWidth > totalHeight * 3`), with exact sub-rect budgets (§4).
   - **CPU dial widget** (custom `egui::Painter` / `epaint::Shape`) replicating the v1 radial instrument: outer 100-sample radial history ring (config `history_samples`, v1 `historyNumSegments`) with 72-tick radial graduation, 270° GHz speed arc with curved label, per-core annulus wedges, orbital temperature dots, center `%` + `CPU` readout (§5.1).
   - **Memory block-matrix widget**: square-cell 2D grid (8px cells / 4px spacing) shaded by usage state (active / buff-cache / free) with top-left `MEMORY` and top-right `Used / Total GiB` header row (§5.2).
   - Live background polling thread/channel driving `eframe` repaint-on-demand (`ctx.request_repaint()`), plus `--demo` CLI flag.
4. Automated headless UI verification (`egui_kittest` + geometry/pixel gates + PNG export to `refactor/poc/artifacts/dashboard_standard.png` (`1440x900`) and `dashboard_ultrawide.png` (`2400x600`)), plus the mandatory vision-model review gate (§6).

### Out of Scope (Deferred to Phase 2+)
- Processes widget, search/sort, detail modal, and kill action (Phase 2).
- Network widgets (v1 dot-flow / ping / web-request widgets) and Disk usage-blob widget (Phase 4).
- Visual go/no-go gate vs. `iced` fallback (Phase 3).
- GPU widget (`nvml-wrapper`), packaging, and settings UI (Phase 5).

---

## 2. Crate Stack & Cross-Platform Rules

| Crate | Target Version | Role |
| :--- | :--- | :--- |
| `eframe` / `egui` | `0.38` (latest compatible `0.38.x`) | Native GPU UI (`wgpu` / `glow`) |
| `egui_kittest` | `0.38` (dev-dep, matching `egui`, with `wgpu` + `snapshot` features) | Headless off-screen rendering & UI testing |
| `sysinfo` | `0.40` (or latest `0.33+` on crates.io) | Cross-platform CPU & Memory telemetry |
| `serde` + `toml` + `directories` | latest stable | Optional config file with typed defaults |
| `image` | `0.25` (dev-dep) | PNG export & programmatic pixel assertions |

> **Cross-platform rules:**
> - Never shell out (`Command::new("ps" | "sensors" | "wmic" | ...)`) for telemetry.
> - `crates/ott-core` MUST NOT depend on `egui`, `eframe`, or any UI crate.
> - Any Linux-only sensor code (e.g. `/sys/class/hwmon`) must be gated behind `#[cfg(target_os = "linux")]` with `TempReading::Unavailable` on other OSes.

---

## 3. Visual Design System (v1 monochrome HUD — exact values)

### 3.1 Palette

Derived from `src/scss/theme/modern/main.scss` (`$background: #242424`, `$primary: #FFFFFF`) and `src/ts/ui/constants/styles.ts`. The v1 modern theme is a **monochrome white-on-charcoal HUD**; colored accents exist only in the legacy config and MUST NOT be used for the CPU/Memory widgets (the v1 reference screenshot is monochrome).

| Token | Hex / Value | v1 source & usage |
| :--- | :--- | :--- |
| `BG` | `#242424` | `$background` — window/body/annulus segment separators, disk inner fill |
| `PRIMARY` | `#FFFFFF` | `$primary` — all primary strokes, bars, history bars, core bars, speed arc (active), labels |
| `SECONDARY` | `#444444` | `$secondary` — divider/hairline color (process/disk row borders); used for subtle rules only |
| `FEATURE_BG` | `#333333` | config `color.featureBackground` (reserved; unused by CPU/MEM widgets) |
| `CPU_DIVIDER` | `#808080` | `color.adjust(#FFFFFF, lightness: -50%)` — `.cpu-divider`, `.cpu-history-background-inner`, `.cpu-cores-frame-segment` stroke base |
| `GUIDE_PRIMARY` | `#4D4D4D` | `lightness: -70%` — `.guide-primary`, `.cpu-speed-bar` (inactive), `.cpu-cores-background-outer`, `.cpu-history-background-compass-guide-primary` |
| `GUIDE_SECONDARY` | `#333333` | `lightness: -80%` — `.guide-secondary`, compass minor ticks, history guide circles |
| `GUIDE_TERTIARY` | `#2B2B2B` | `lightness: -83%` — `.guide-tertiary` |
| `FREE_CELL` | `rgb(50,50,50)` | `GREY_WHITE_GRADIENT` stop 0 — memory grid free-cell fill |
| `USED_CELL` | `#FFFFFF` | `GREY_WHITE_GRADIENT` stop 1 — memory grid fully-used-cell fill |
| `TEMP_HOT` | `#FF0000` | `WHITE_RED_GRADIENT` stop 1 — temp dot at ≥100°C (80°C → white, linear lerp between) |
| `OK` / `WARNING` / `ERROR` | `#46b94a` / `#ffbb1c` / `#c40606` | v1 theme vars, reserved for future widgets; **not** used by Phase-1 CPU/MEM |

### 3.2 Typography

- **Font family:** `Exo` (`src/scss/fonts.scss` `@font-face` + `common.scss` `body { font-family: 'Exo', sans-serif }`). Weights shipped: 200 (ExtraLight), 300 (Light), 400 (Medium), 600 (Bold). Bundle the four weights in `ott-ui` (`egui` `Fonts::add`) and map Bold→600, Light→300.
- **Center CPU number** (`.cpu-overall`): 30px, weight **300** (light), `#FFFFFF`, centered (`dominant-baseline: central; text-anchor: middle`). Integer only, `toFixed(0)`.
- **`CPU` label** (`.cpu-title`): 12px, **bold** (600), `#FFFFFF`, centered under the number.
- **GHz curved label** (`.cpu-speed-label`): 12px, weight normal, `#FFFFFF`, rendered on a text path (v1 `SpeedLabel` `textPath` at 50% offset), format `"{:.2} GHz / {:.2} GHz"` (e.g. `2.40 GHz / 3.60 GHz`).
- **Memory header** (`memory-title` in `.memory-info`): 15px base (`main.scss .value-label/.value-value: font-size: 15px`), title **bold**, `#FFFFFF`; right side regular weight, format `formatBinaryBytes(active) + " / " + formatBinaryBytes(capacity)` (binary units `B/KiB/MiB/GiB`, 3 significant digits, e.g. `9.31 GiB / 15.6 GiB`).

### 3.3 Surface rules

- **Borderless floating widgets:** v1 `Widget` (`layout/widget.tsx`) is an absolutely-positioned div with **no borders, no background, no drop shadow** — widgets float directly on the `#242424` dot-lattice background. Do NOT draw widget frames, title bars, or borders (supersedes the old `#999999` border spec).
- **Dot background** (`dotBackground.tsx` + `points.ts`): lattice spacing **50px**, minimum padding **25px**, dots are **2px** circles (r=1) centered on lattice points; lattice is centered in the window (`marginX/Y = ((dim - 2*25) % 50) / 2`); dot color follows `body`/`fill` i.e. subtle on `#242424` (use `SECONDARY`-adjacent tone if not purely decorative; keep pixel-diff tolerance accordingly).
- **Hairlines** (dividers between graph sub-rings) are `BACKGROUND`-colored strokes of 4px separating annulus segments (`.cpu-cores-frame-segment { stroke-width: 4px; stroke: $background }`) — they act as negative-space separators, not borders.

---

## 4. Layout (dot-lattice grid, exact proportions)

### 4.1 Grid model (from `points.ts` + `engine/default.tsx`)

All widget positions are integer multiples of a **50px lattice** with a minimum 25px padding:

```
numPointsX = floor((W - 50) / 50) + 1     // "totalWidth  = numPointsX - 1" cells
numPointsY = floor((H - 50) / 50) + 1     // "totalHeight = numPointsY - 1" cells
pointToPixel(p) = 25 + margin + 50 * p    // margin = ((dim - 50) % 50) / 2, centered
```

Widgets occupy grid cells; adjacent widgets are separated by **1 cell of gutter** (`padding = 1` in `engine/default.tsx`). Standard layout is used when `totalWidth <= totalHeight * 3`; otherwise the single-row ultra-wide layout.

### 4.2 Standard layout — 1800×1000 (and 1440×900)

For **1800×1000**: `totalWidth = 35`, `totalHeight = 19` cells.
CPU size rule (v1): `cpuSize = min(6, H, W)`, raised to `ceil(0.3 * totalHeight)` if `cpuSize/totalHeight < 0.3` → `ceil(0.3*19) = 6`; `fullCpuSize = cpuSize + 1 = 7`.
Memory takes the rest of the top row: `memoryWidth = totalWidth - fullCpuSize = 28` cells wide, same 6 cells tall.

Exact pixel budgets (px, at ppp=1; verified against `pointToPixel`): at 1800×1000 margin = (0,0), so CPU rect is x∈[25, 325], y∈[25, 325] (300×300) and Memory rect is x∈[375, 1775], y∈[25, 325] (1400×300). At 1440×900 the lattice centers with marginX = 20: CPU x∈[45, 345], y∈[25, 325]; Memory x∈[395, 1395], y∈[25, 325] (1000×300).

```
1800 x 1000 (totalWidth=35, totalHeight=19 cells of 50px)
┌──────────────────────────────────────────────────────────────────────────────┐
│  25px pad                                                                     │
│   ┌───────────────┬──────────────────────────────────────────────────────┐    │
│   │ CPU (6×6)     │ MEMORY (28×6)                                        │    │
│   │ 300 × 300 px  │ 1400 × 300 px                                        │    │
│   │ x=25, y=25    │ x=375, y=25                                          │    │
│   └───────────────┴──────────────────────────────────────────────────────┘    │
│   ▸ 1-cell (50px) gutter                                                      │
│   ┌───────────────────────────────┬─────────────────────────────────────┐     │
│   │ (Phase 2+) Processes          │ (Phase 4+) Network / Disk           │     │
│   │ Phase 1 leaves every cell     │                                     │     │
│   │ below the top row empty                                 │             │
│   └───────────────────────────────┴─────────────────────────────────────┘     │
│  25px pad                                                                     │
└──────────────────────────────────────────────────────────────────────────────┘
```

For **1440×900** (`totalWidth = 27`, `totalHeight = 17`): `cpuSize = max(min(6,17,27), ceil(0.3*17)=6) = 6`; CPU `[45, 25]` 300×300; Memory `20×6` cells at x=395, size `1000×300`. Same topology, narrower memory row.

**Phase-1 sub-rect budget (standard, hard contract):**

| Widget | Grid cell rect | Pixel rect (1800×1000) | Pixel rect (1440×900) |
| :--- | :--- | :--- | :--- |
| CPU dial | (0,0)–(6,6) | x∈[25, 325], y∈[25, 325] | x∈[45, 345], y∈[25, 325] |
| Memory matrix | (7,0)–(35,6) | x∈[375, 1775], y∈[25, 325] | x∈[395, 1395], y∈[25, 325] |
| Gutter | 1 cell | 50px | 50px |
| Everything else | empty | — | — |

Widget content inset (v1 `Widget.getContentSize`): content box is pixel rect minus `20px` width / `24px` height; the dial/matrix draw inside the content box so nothing ever touches the window edge or the gutter.

### 4.3 Ultra-wide layout — >3:1 (e.g. 2400×600)

For **2400×600**: `totalWidth = floor((2400-50)/50)+1 - 1 = 47`, `totalHeight = floor((600-50)/50)+1 - 1 = 11`; `47 > 33` → `RowLayoutEngine` single row. CPU is full height: `cpuSize = totalHeight = 11` cells, `fullCpuSize = 12`. Phase-1 row contains only CPU + Memory: `memoryWidth = totalWidth - fullCpuSize = 35` cells.

Pixel rects (margin = (0,0), no centering offset at these dimensions): CPU rect size `550×550` at x∈[25, 575], y∈[25, 575]; 50px gutter; Memory 35×11 cells, size `1750×550` at x∈[625, 2375], y∈[25, 575].

```
2400 x 600 (ultrawide, single row; totalWidth=47, totalHeight=11)
┌────────────────────────────────────────────────────────────────────┐
│ ┌───────────┬─┬──────────────────────────────────────────────────┐ │
│ │ CPU 11×11 │ │ │ MEMORY 35×11                                   │ │
│ │ 550×550px │50│ │ 1750 × 550 px                                 │ │
│ │x=25,y=25  │px│ │ x=625, y=25                                  │ │
│ └───────────┴─┴──────────────────────────────────────────────────┘ │
│ (network/ping/processes cells exist in v1 row layout — Phase 4+,   │
│  left empty in Phase 1; they MUST NOT shrink CPU/Memory rects)     │
└────────────────────────────────────────────────────────────────────┘
```

> Note: v1 row engine centers the whole widget cluster by giving CPU a leading offset; our Rust layout MUST reproduce the same formula (`pointToPixel` with `marginX` centering) so that dot lattice and widgets stay in register.

**Non-overlap contract:** every widget pixel rect must be pairwise disjoint with ≥40px separation, and every rect must be strictly inside the window with ≥15px margin. These are asserted programmatically (§6.3).

---

## 5. Widget Specifications

### 5.1 CPU Dial (precision instrument, v1 `src/ts/ui/cpu/graph/**`)

Single square SVG-equivalent canvas (v1 `viewBox 0 0 300 300`, `r = 145`, center `cx=cy=150`). Rings are concentric annuli defined as fractions of `r`, drawn outside-in:

| Ring | Radius band (×r) | v1 component | Rendering (v2) |
| :--- | :--- | :--- | :--- |
| History ring | `0.8r → r` (116→145) | `CpuHistoryGraph` | **100 radial bars** (config `history_samples`, default = v1's 100 slots). Each bar is an annulus sector spanning `2π/100` minus 0.005 rad angular padding, filled outward to `inner + (outer-inner)·usage`. Fill `PRIMARY` (`.cpu-history-bar` = `fill: #FFFFFF`); bars older than the most recent 75 samples (the oldest quarter of the ring) fade to transparent over 5s (v1 `cpu-fade-out`). Radial guides behind it (§ below). |
| History tick backdrop | same band | `CpuHistoryGraphBackground` | **72 radial tick marks** every 5°: every 3rd tick (i%3==0, i.e. 24 major ticks) is `GUIDE_PRIMARY` and longer (inner end at ¾ of band), minor ticks `GUIDE_SECONDARY` ending at ⅞ of band. Plus concentric guide circles at `inner + ¼·band` and `inner + ½·band` (`GUIDE_SECONDARY`), and inner/outer boundary circles (`CPU_DIVIDER` / `GUIDE_PRIMARY`). |
| Speed arc | `0.65r → 0.75r` (94.25→108.75) | `CpuSpeedGraph` + `SpeedBar` | **76 radial tick lines** (75 segments, `i/75`) spanning **270°** from `0.75π` to `2.25π` (gap at top-left, i.e. 135°→405°, opening at the upper-left/9-o'clock-to-12-o'clock side per v1 angles). Ticks are 1px lines from inner to outer radius; ticks ≤ `speed/maxSpeed` are `PRIMARY`, the rest `GUIDE_PRIMARY`. Value is linearly interpolated over 50 samples (v1 `LinearInterpolatedObservable`). |
| Speed label | mid-band `(0.65+0.75)/2·r = 0.7r` | `SpeedLabel` | Curved text `"{cur:.2} GHz / {max:.2} GHz"` on a semicircular path at radius `0.7r`, centered at bottom (`M cx-ρ cy A ρ ρ 0 0 0 cx+ρ cy`), `text-anchor` at 50% offset → bottom-center; 12px Exo regular `PRIMARY`. |
| Per-core annulus | `0.4r → 0.6r` (58→87), bars inset ±2px | `CpuCoreUsageGraph` + `CpuCoreUsageGraphBar` | **N wedge pie segments** (N = core count; wedge = `2π/N` from `getStartAngle/getEndAngle`). Each wedge is a filled pie slice (`PieSegment`) scaled about the center by `(inner + (outer-inner)·coreUsage)/outer` with 250ms ease — producing the v1 "radial bar per core" effect. Fill `PRIMARY` (`.cpu-cores-bar`). Per-core wedges separated by 4px `BACKGROUND`-colored stroke frame segments (`cpu-cores-frame-segment`), plus guide circle at mid-radius and inner/outer boundary circles (`GUIDE_SECONDARY`/`GUIDE_PRIMARY` inner circle). |
| Temp orbit | center band, dot ring at `0.3r` (mid of inverted 0.2r–0.4r band) | `CpuTemperatureGraph` | **12 dots, r=2px**, equally spaced on a circle of radius `(0.2r+0.4r)/2 = 0.3r` (43.5px in viewBox units); dot color lerps `#FFFFFF → #FF0000` over temp 80→100°C (`WHITE_RED_GRADIENT`), clamped; each new sample replaces the oldest dot, dots fade out 5s after half an orbit. If `TempReading::Unavailable`, draw nothing (graceful absence, no placeholder dot). |
| Center readout | center | `CpuUsageOverall` | Two text runs at `(cx, cy-5)` and `(cx, cy+20)` (viewBox units): overall usage integer (`toFixed(0)`, no `%` glyph in v1) 30px Exo Light `PRIMARY`, and `CPU` 12px Exo Bold `PRIMARY` beneath. Update throttled 1-in-4 samples in v1; v2 may update per poll. |

**Angles/geometry:** all angles start at 0 = 3-o'clock, increasing clockwise-in-screen (v1 SVG convention `y+`). Speed arc sweep = 270°. History has 100 equal sectors (config `history_samples`). Cores: `wedge = 2π/N`, no rotation.

**egui mapping:** draw with `epaint::Shape::convex_path` / `circle_path` + `Mesh` vertices; curved GHz label may use `epaint` text on a path approximation (manual per-glyph rotation) or a horizontal bottom-center fallback ONLY if the vision review explicitly passes it (default: implement the curve).

### 5.2 Memory Widget (2D block matrix, v1 `src/ts/ui/memory/**`)

- **Header row** (`label.tsx` + `.memory-info`): full widget width minus 12px (6px side margins), single row at the top (~15–20px tall):
  - Top-left: `MEMORY` — Exo **bold**, `#FFFFFF`.
  - Top-right: `formatBinaryBytes(active) / formatBinaryBytes(total)` — e.g. `9.31 GiB / 15.6 GiB` — Exo regular, `#FFFFFF`, right-aligned.
- **Body** (`graph.tsx` + `grid/index.tsx` + `grid/item.tsx`): a **2D square-cell matrix** filling the remaining area (v1 subtracts nothing for swap in Phase 1; the swap widget is separate and out of scope):
  - Cell size **8×8px**, inter-cell spacing **4px** → 12px pitch.
  - `columns = floor(W_avail / 12)`, `rows = floor(H_avail / 12)` where `W_avail/H_avail` is the body area below the header.
  - Grid is **centered** in the body: `offset = ((bodySize - (n * 12 - 4)) / 2)` per axis.
  - Cell count is `rows × columns`; the fill order follows a **fixed shuffled accessor permutation** (v1 `shuffleArray`, seeded deterministically in v2 so snapshots are stable) — cells do NOT fill row-by-row; they light up in pseudo-random scatter.
  - **Cell states** (fill from `GREY_WHITE_GRADIENT`, lerp by fraction of cell):
    | State | Value | Color |
    | :--- | :--- | :--- |
    | Free | 0.0 | `rgb(50,50,50)` (`FREE_CELL`) |
    | Partial (edge cell) | 0<x<1 | lerp `#323232 → #FFFFFF` |
    | Active | 1.0 | `#FFFFFF` |
    | Buff/cache (reserved) | mapped to same gradient at a lower alpha/level | lerp toward `rgb(150,150,150)` mid-gray so buff/cache reads as a distinct dimmer tier than active (v1's graph.tsx currently comments cache out; v2 spec: active = white tier, buff/cache = mid-gray tier, free = `#323232`) |
  - No strokes on cells (`.usage-grid-item { stroke: none }`), no rounding (square blocks), no borders around the grid.
- The matrix must never overflow its content box: if the body cannot fit ≥1 cell + header, the widget renders header only.

---

## 6. Visual & Screenshot Validation

Ground truth: **`refactor/poc/reference/v1_reference_full.png`** (97KB, full-dashboard v1 screenshot). All visual work is validated against it.

### 6.1 Two-tier validation gate

| Tier | When | What |
| :--- | :--- | :--- |
| **Tier 1 — automated** | every loop iteration, before a task can be checked off | `cargo fmt --check` + `clippy -D warnings` + `cargo test --workspace` + **geometry/non-overlap/in-bounds assertions** + **rendered PNG export & pixel checks** (below) |
| **Tier 2 — vision review** | at each phase completion (and before marking Phase 1 done) | A vision model performs a **side-by-side comparison** of `refactor/poc/artifacts/dashboard_standard.png` / `dashboard_ultrawide.png` against `refactor/poc/reference/v1_reference_full.png` and signs off on: monochrome palette fidelity, dial ring geometry (tick counts, arc span), center number+`CPU` placement, memory grid density/header layout, dot-lattice registration. Any mismatch of palette, layout, or widget identity is a blocking defect. Tier 2 does NOT replace Tier 1; Tier 1 failures block immediately. |

### 6.2 Pre-seeded 100-sample mock data (mandatory)

Snapshot tests MUST run against `MockTelemetryProvider` **pre-seeded with 100 realistic samples** (config `history_samples`) — NOT 4 (or any near-empty) samples:

- CPU history ring: 100 samples of plausible load (e.g. seeded PRNG band 20–70% with a couple of spikes to 90%+ so fade/alert states appear); ring buffer fully filled before first render.
- Per-core usages: non-uniform per-core values (0–100%) so wedge scales differ.
- CPU speed: mid-range (e.g. 2.2 GHz) against a 3.6 GHz max → ~61% of the 270° arc active.
- Temperature: within 80–100°C on at least one dot to exercise the white→red gradient (other dots below 80°C remain white).
- Memory: e.g. total 16 GiB, active ≈ 9.3 GiB (≈58% white cells scattered), buff/cache ≈ 2 GiB (mid-gray tier), remainder free — header must read a plausible `x.xx GiB / 16.x GiB` pair.
- Determinism: seed fixed (e.g. `mock(seed=0x0TT0)`), identical output every run so pixel assertions are stable.

### 6.3 Required automated assertions (in `tests/ui_snapshots.rs`)

1. **Geometry / sub-rect contract** (pure unit + integration):
   - For 1800×1000, 1440×900 (standard) and 2400×600 (ultra-wide): assert each widget's computed pixel rect equals the §4.2/§4.3 budget table entries exactly (±0px).
   - **Non-overlap:** all widget rect pairs are pairwise disjoint with ≥40px separation.
   - **In-bounds:** every rect lies strictly inside the window with ≥15px margin on all sides; CPU/MEM rects never intersect the 25px pad ring except where the lattice centers dictate.
   - Dial: assert ring radii bands, 100 history sectors (config `history_samples`), 72 ticks, 76 speed ticks, 270° sweep, N core wedges == core count, 12 temp-dot slots (unit-testable via the shape-list builder).
   - Memory: assert `rows = floor(bodyH/12)`, `columns = floor(bodyW/12)`, grid centered, header texts present (`MEMORY`, `GiB` / `GiB` pattern) via accesskit label nodes.
2. **PNG export:** every snapshot run writes `refactor/poc/artifacts/dashboard_standard.png` (1440×900) and `dashboard_ultrawide.png` (2400×600) — exact dimensions asserted.
3. **Pixel checks:** background pixel at a lattice-off corner == `#242424`; ≥N pixels of pure `#FFFFFF` inside the CPU dial rect (history bars + core wedges) and inside the memory grid rect (active cells); ≥1 pixel in the `#FFFFFF→#FF0000` hot range within the temp-dot band if temp ≥80°C in mock; zero `#699CC2`/`#9E69C2`/`#C269B9` accent pixels (monochrome enforcement); mock step → non-zero pixel diff (proves data-driven rendering).

### 6.4 Every-task gate (unchanged baseline, extended)

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Plus task-specific verification (e.g., `ott-core` dependency check `cargo tree -p ott-core | grep -iE 'egui|eframe|wgpu|winit'` → empty; `egui_kittest` semantic + geometry + pixel assertions; non-empty PNGs in `refactor/poc/artifacts/`). Visual-touching tasks additionally require the Tier-2 vision review at phase completion.

---

## 7. Workspace Layout

```text
refactor/poc/
├── Cargo.toml                  # Cargo workspace
├── .gitignore                  # Ignores target/ and artifacts/
├── SPEC.md
├── TASKS.md
├── PROMPT.md
├── PROGRESS.md                 # Append-only handoff log between loop iterations
├── reference/
│   └── v1_reference_full.png   # Visual ground truth (v1 dashboard screenshot)
├── artifacts/                  # Headless PNG snapshots (gitignored)
└── crates/
    ├── ott-core/
    │   ├── Cargo.toml          # ZERO UI dependencies
    │   └── src/
    │       ├── lib.rs          # TelemetryProvider, snapshots, RingBuffer<T>
    │       ├── config.rs       # Typed Config + defaults + TOML loader
    │       ├── sysinfo_provider.rs
    │       └── mock_provider.rs # 100-sample pre-seeded deterministic mock
    └── ott-ui/
        ├── Cargo.toml          # Depends on ott-core, eframe, egui (+ egui_kittest, image in dev-deps)
        ├── src/
        │   ├── main.rs         # Entrypoint + --demo flag
        │   ├── app.rs          # OverTheTopApp (eframe::App) + background poll bridge
        │   ├── theme.rs        # Monochrome palette (§3) + Exo fonts + egui::Visuals
        │   ├── format.rs       # Bytes (binary, 3 sig digits), GHz, %, °C formatting
        │   ├── layout.rs       # Pure dot-lattice standard vs. ultra-wide (>3:1) rect math (§4)
        │   └── widgets/
        │       ├── mod.rs
        │       ├── dot_grid.rs # Background dot lattice (50px / 25px pad / 2px dots)
        │       ├── cpu.rs      # Concentric dial: history ring+ticks, speed arc, cores, temps
        │       └── memory.rs   # Block-matrix grid + MEMORY / Used / Total GiB header
        └── tests/
            └── ui_snapshots.rs # egui_kittest headless tests + geometry/in-bounds/non-overlap +
                                # PNG export + pixel checks (§6.3)
```

> **Note:** the legacy `widgets/frame.rs` (titled, bordered container) is REMOVED — v1 widgets are borderless floaters. Dot lattice is decorative background only.
