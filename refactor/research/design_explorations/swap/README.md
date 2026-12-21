# D1 — Swap UX Mocks (2 Alternatives)

Two `1440×900` full-dashboard mockups proposing where Swap belongs in the
Over-the-Top v2 HUD. Both render the complete standard dashboard with
realistic telemetry — RAM `9.31 / 16.0 GiB`, Swap `2.40 / 8.00 GiB` — in the
`#242424` / `#FFFFFF` / 50px dot-lattice monochrome language of
`refactor/poc/SPEC.md` §3–§5, and both were pixel-forensically matched
against `refactor/poc/artifacts/dashboard_standard.png` (every widget that
is *not* the swap subject is a 1:1 port of the poc mock RNG, seed
`0x0DEAD` + preseed sequence, cell shuffle seed `0x5EED`).

| File | Alternative |
| --- | --- |
| `swap_alt1.svg` → `swap_alt1.png` | Alt 1 — integrated Swap tier inside the Memory widget |
| `swap_alt2.svg` → `swap_alt2.png` | Alt 2 — dedicated slim Swap strip panel |
| `gen_mocks.py` | Deterministic generator for both SVGs |

Render with the project Exo fonts on fontconfig's path:

```sh
FONTCONFIG_FILE=/tmp/opencode/fonts.conf \
  rsvg-convert -w 1440 -h 900 swap_alt1.svg -o swap_alt1.png
```

## Context

- `SPEC.md` §5.2 explicitly defers swap: *"v1 subtracts nothing for swap in
  Phase 1; the swap widget is separate and out of scope."*
- v1 precedent: `SwapUsageWidget` (`src/ts/ui/memory/index.tsx`, "SWAP USAGE"
  title + scrolling `SwapUsageGraph`) existed but is **commented out** in
  `src/ts/ui/layout/engine/default.tsx` and `engine/row.tsx` behind a
  `swapHeight !== 0` guard — hidden entirely when no swap is configured.
- `ott-core`'s `MemorySnapshot` already collects `swap_total` / `swap_used`,
  so both proposals are pure presentation-layer choices.

## Alt 1 — Integrated Swap tier (inside the Memory widget)

The Memory widget keeps one panel and one header story: the RAM header stays
at the top, and a subordinate **SWAP** tier is stacked inside the same
980×276 content box — same 8px-cell / 12px-pitch matrix language, same
shuffled scatter fill, at 12px sub-header type to signal subordination.

Vertical budget (fills the content box *exactly*, no overflow):

| Band | Height | Content |
| --- | --- | --- |
| RAM header | 20px | `MEMORY` + `9.31 GiB / 16.0 GiB` (15px bold / regular) |
| RAM body | 220px | 18×81 matrix (968×212 grid, centered, `oy` 61) |
| SWAP sub-header | 16px | `SWAP` + `2.40 GiB / 8.00 GiB` (12px type) |
| Swap band | 20px | 2×81 matrix (968×20 grid, `oy` 293) |
| **Total** | **276px** | = content height (300 − 2×12) |

Swap fill: 2.40/8.00 = 30% → 49 of 162 cells white; RAM 9.31/16.0 = 58.19%
→ 848 of 1458 cells.

**Pros**

- One widget, one glance: RAM vs. swap comparison lives in a single panel;
  no new visual grammar (identical cell + scatter language as RAM).
- Layout is *static*: the band is always present, so a swapfile appearing or
  disappearing (macOS!) never reflows the dashboard. SPEC §4 topology and the
  second band are untouched.
- The budget fits the existing content box exactly — zero changes to the
  lattice layout math, only the memory widget's internal split.

**Cons**

- The swap tier steals vertical space from the RAM matrix: 18 rows vs. the
  ~21 rows (`floor(256/12)`) a swap-less widget computes, i.e. ~15% coarser
  per-cell RAM resolution.
- 2 rows of scatter are a weak carrier for exact swap values; the 12px
  sub-header carries the numbers instead.
- No pressure signal — it shows capacity, not whether swapping *hurts*.

## Alt 2 — Dedicated Swap strip (own lattice panel)

The Memory panel shrinks to 4 lattice cells and a 1-cell-tall **Swap strip**
panel takes the 5th, with the 6th cell left as the standard 1-cell gutter:

```
(395, 25, 1000, 200)   Memory, 4 cells — 13×81 RAM matrix (968×152 grid)
(395, 225, 1000, 50)   1-cell gutter (standard padding = 1)
(395, 275, 1000, 50)   Swap strip, 1 cell — full lattice width
```

4 + 1 + 1 = the original 6 cells, so the top-row envelope and every panel
below it stay exactly where they are. The strip uses a custom 10px/8px
content inset (980×34) because the standard 20w/24h inset would not fit a
header + cell row in 50px:

- Header row: `SWAP` (12px bold) left; `2.40 GiB / 8.00 GiB` + a dimmed
  `LOW` state word (`#808080`, LOW/MED/HIGH ladder) right.
- **Sequential block ladder**: 81 cells filled left-to-right (24 full white
  + a 0.30 fractional edge cell) — the GPU-strip language rather than RAM's
  scatter, because swap reads as a directional gauge.
- **50% / 75% pressure ticks** (`#4D4D4D`, y 311–315, x 895.5 / 1137.5)
  under the ladder — instrument character, no labels; the state word carries
  the reading.

RAM keeps 613/1053 cells white (58.2%); ladder = 24.3 of 81 cells (30%).

**Pros**

- Swap is a first-class citizen: full 980px width, its own header, and a
  *gauge* (sequential ladder + threshold ticks + LOW/MED/HIGH state word)
  that communicates pressure, not just capacity — the actionable signal.
- The two panels are independent; the RAM matrix keeps a wide 13×81 field
  and the strip can evolve (pressure coloring, rate ticks) without touching
  the memory widget.
- Envelope-preserving: identical lattice fit as today's 6-cell memory row.

**Cons**

- A new conditional panel in the layout code (5-cell vs. 6-cell memory
  row). If the strip collapses at zero swap the v1 way (`swapHeight !== 0`),
  the RAM panel must resize — visible reflow when macOS swaps in and out;
  keeping the strip always-on avoids that but shows an empty panel.
- Two panels to read for the RAM+swap story; the strip's 10px/8px inset is
  a deliberate deviation from the standard content inset.
- Introduces a second cell-fill grammar (sequential ladder vs. scatter) in
  the same row — defensible (gauge vs. field) but it is new vocabulary.

## Exact lattice / pixel fit (both)

- 1440×900 lattice: `numPointsX = 28`, `numPointsY = 18`; 2×2px `#404040`
  dots at `x = 45 + 50p` (p 0..27), `y = 25 + 50q` (q 0..17).
- Memory panel rect `(395, 25)–(1395, 325)` = 20×6 cells = 1000×300px;
  standard content inset 20w/24h → 980×276 content box.
- Cell math identical to `ott-ui/src/widgets/memory.rs`: 8px cells on a
  12px pitch (4px spacing); 81 columns (`floor(968/12)`-centered at `ox` 411,
  grid width `81×12 − 4 = 968` ≤ 980); column-major draw through the
  shuffled accessor permutation.
- Alt 1 budget 20+220+16+20 = 276px fills the content box exactly; Alt 2
  splits the same 6 cells as 4 + 1 gutter + 1 strip.

## Zero-swap handling

- **Alt 1**: the band degrades to an all-`FREE_CELL` (`#323232`) 2×81 matrix
  with `0.00 GiB / 8.00 GiB` in the sub-header — the same visual as unused
  RAM, so no special case is needed and the layout never moves. (Optional
  polish: dim the sub-header to `#808080` when total = 0.)
- **Alt 2**: the ladder renders empty with the `LOW` state word; the strip
  can alternatively collapse (v1's `swapHeight !== 0` guard) and hand the
  cell back to the RAM panel — that is the v1 behavior, at the cost of the
  reflow noted above. Recommendation: keep it always-on; on macOS a zero
  swap is the *normal* state and an empty strip is honest, stable, and
  lattice-aligned.
- Both mocks would look correct at 0 swap with no code paths beyond the
  standard free-cell fill.

## macOS nuances

- **Dynamic swapfile**: macOS creates/removes `/private/var/vm/swapfile*` on
  demand; `vm.swapusage` total is *not* a fixed constant and can change
  between polls (e.g. 2.0 → 6.5 GiB). Percentage readouts and Alt 2's 50/75%
  ticks are relative to the *current* total, so they stay meaningful; but a
  sudden total change makes cell counts jump — worth a one-line note in the
  widget tooltip rather than special rendering.
- **Used swap ≠ current distress**: macOS compresses memory first and can
  leave swap resident as a high-water mark after pressure passes. Raw
  `swap_used` therefore overstates urgency; the actionable signal is the
  kernel memory-pressure level (normal / warning / critical). This is the
  strongest argument for Alt 2's state word + threshold ticks — or, in a
  follow-up, tinting the state word (`#c40606` at critical) while staying
  monochrome elsewhere.
- **Zero swap is common** on roomy machines (and right after boot), which is
  why both alternatives must render 0-swap gracefully without reflow.
- Apple Silicon machines aggregate swap differently (no discrete per-file
  totals in some versions); treat `swap_total` as best-effort and never
  divide by zero.

## Reproduction & verification notes

- `python3 gen_mocks.py` regenerates both SVGs (deterministic; prints the
  ported snapshot values). Render exactly as above and verify with
  `identify` — both PNGs are 1440×900.
- This rsvg build (2.63.5) does **not** render `<textPath>`; the dial's
  curved GHz label is placed per-glyph along the 0.7r semicircle using Exo
  advance widths measured with PIL (SPEC §5.1 permits manual placement).
- 1px lines need half-pixel coordinates to stay crisp (integer coords
  straddle two columns); lattice dots are 2×2 `<rect>`s so they land pure
  `#404040` instead of antialiasing to `#3A3A3A`.
- Temp-orbit dots reproduce `cpu/temp.rs` exactly: white→red gradient over
  80–100°C with floored channels, newest half-orbit solid, older dots on the
  measured `(s−39)/15` fade ramp.
