# C4 — Steered Direction A: "Technical Drafting Sheet"

Over-the-Top v2 as a Swiss/Japanese precision architectural drafting sheet: the HUD is
read as an issued drawing — coordinate rails, zone indices, leader lines, a title
block, and notes — rather than as six floating widgets.

## Philosophy

- **The sheet is the frame.** A 1px `#3d3d3d` sheet frame with corner registration
  crosses, plus top (A–D) and left (1–4) coordinate rails with boundary ticks, turns
  the 50px dot lattice into a drawing grid. Every instrument is indexed (`A1`, `B1-C1`,
  `D1-D2`, `A3-D3`) so space has *coordinates*, not cards.
- **Asymmetry over symmetry.** A narrow left rail (dial + probes), a wide two-column
  center stack (memory over dotflow), a right ledger rail (processes), and a full-width
  disk bank — column widths 290 / 680 / 350 (std) keep the composition editorial.
- **Ink hierarchy does the framing.** No fills or bezels: 2px `#b5b5b5` drafting
  brackets only on the hero CPU zone (C2 verdict), hairline+inline-tag rules on
  ledger-like sections, 1px `#5c5c5c` leader lines with anchor dots, structural hairlines
  at column gutters and band edges.

## Layout topology

### standard_1440x900
- Frame 12.5px inset; rails 12.5–36.5px; content 40–1400 × 40–860.
- Header band (title + LIVE meta) over rule y=96.5.
- `A1` CPU dial w/ brackets + leader · `B1-C1` MEMORY matrix · `D1-D2` PROCESS ledger.
- `A2` PROBES (stroked hexes) · `B2-C2` NETWORK dotflow · `A3-D3` DISK BANK cartridge
  strip with dimension line + boundary ticks.
- Footer: NOTES 1/2, ink ramp, bottom-right drawing title block (SHEET/SCALE/REV/date).

### ultrawide_2400x600
- Same grammar compressed: rails + 4 columns (290/800/680/490).
- `C1` disk cartridge strip pairs with a `C1-C2` PARTITION LEDGER drill-down table
  (the C1 report's "ledger stays adjacent" rule) since narrow bays drop type/capacity.
- Single-line footer notes; title meta rides the right of the header.

## Tokens (unchanged HUD DNA + drafting additions)

| Token | Value | Use |
|---|---|---|
| BG / DOT | `#242424` / `#2f2f2f` | lattice 50px |
| INK / SUB / DIM | `#f2f2f2` / `#a9a9a9` / `#707070` | ink ramp |
| HAIR / HAIR2 | `#3d3d3d` / `#4d4d4d` | rules, bay outlines |
| BRK / LEAD | `#b5b5b5` / `#5c5c5c` | brackets / leaders+ticks |
| RED | `#c40606` | alerts, ERR hex, ≥90% disk |
| FILLHI / FILLDK | `#d6d6d6` / `#2b2b2b` | bottom-up usage fills |

Non-negotiables held: full-contrast CPU history ring; dense 15-lane/6px-column dotflow
with dashed lane guides; 2.5px stroked hexes (red ERR / white OK); `chrome` and
`rust-analyzer` unclipped; precision density kept (no SaaS-card smoothing).

## What changed & why

1. **Six-box grid → indexed sheet.** Zone tags + rails + leaders replace boxed panels;
   sections now relate by grid coordinates, the drafting-sheet move.
2. **Cartridge disk overview integrated** (C1 Alt 1) as a full-width dimensioned band —
   the sheet's "plan view"; ultrawide adds the partition ledger beneath it.
3. **Adaptive bay headers** drop type/capacity when a bay is <260px (ledgers name them),
   fixing ultrawide header collisions found in visual self-check.
4. **Title block + NOTES footer** borrow the architectural drawing convention, giving
   the HUD a self-documenting frame (scale/rev/date/drawn-checked).