# C8 — Open-Ended Creative Redesign #2 · "Thick-Film Hybrid Plate"

## Philosophy

Over-the-Top v2 recast as a **military thick-film hybrid microcircuit**: one full-bleed
substrate plate carrying every instrument as a *component footprint* instead of a box.
The metaphor earns its density — real hybrid plates are absurdly instrument-dense
(designators, pin combs, test points, traces, lot codes), which is exactly the HUD's
precision DNA. Where the current dashboard is a 6-box grid, this plate has **no boxes**:
sections are declared by silkscreen designator tags (`U1`, `U2`, `X1`, `U3`, `U5`, `S1..S3`,
`EA`) plus hairline rules, and the negative space between them is *board*, not padding —
copper traces and vias route through the corridors like a real layout.

## Layout topology

**Standard 1440×900** — three editorial columns on the board:
- *Left*: `U1` CPU can (hermetic round package, bottom brass pin row) over `J2` network
  connector field (two dotflow lanes + 24-pin header + pinout legend), then `EA` assembly
  block + 12×12 data-matrix stamp.
- *Middle*: `U2` memory as 2×2 EPROM-window chips (lit window = used fraction), `X1` swap
  crystal can, `U6` temp window, `U3`/`U4` hex QFN link packages + TP1–TP4 test points.
- *Right*: `U5` process ledger, stacked `S1..S3` storage bays (proportional segment bars,
  hatched unallocated, CRIT chip), NOTES block.
- Chrome: board outline + corner registration crosses + tooling holes, brass edge fingers,
  lot/rev silkscreen strip, 45° traces with vias routed only through empty corridors.

**Ultrawide 2400×600** — re-shelved, not cropped: U1 can left, U2 row + X1 + U6 thermal
segment bar centre-left, J2 wide dotflow centre, hexes + TPs centre-right, U5 ledger right,
full-width `S1..S3` storage band over a 4-cell SMART/alarm annunciator strip.

## Tokens

| token | value | role |
|---|---|---|
| substrate | `#242424` + 50px dot lattice | unchanged HUD ground |
| ink / mid / dim | `#ececec` / `#b9b9b9` / `#8a8a8a` | monochrome ink ramp |
| structure hairline | `#3a3a3a` | rules, footprints, traces `#343434` |
| brass plating | `#9c8557` | pins, pads, edge fingers, test points (only accent besides alert) |
| alert | `#c40606` | ERR hex stroke, CRIT chip, ≥90% fills, alarm cell |
| package / window | `#282828` / `#1c1c1c` | chip bodies, unlit windows |

## The five non-negotiables, held

1. **Density** — every corridor carries silkscreen information (designators, pinouts, lot
   codes, notes, test points); nothing was dumb-ed down to card grids.
2. **CPU dial ring contrast as-is** — 72-segment history ring at full `#f0f0f0`/`#7d7d7d`
   contrast, tick ring, 12-segment load arc, red cardinal dots; GHz caption in a crisp
   horizontal window (inside the can at 1440×900, under the package on the smaller
   ultrawide can) — no `textPath`.
3. **Dense vertical-column dotflow** — J2 lanes draw 6px-pitch vertical dot columns with a
   ≥3-dot-per-column floor and bursty heights; never a scatter, never a solid wave.
4. **Ping/Web hexes** — pointy-top QFN packages, 2.5px stroke, `ERR` in `#c40606`, `53` in
   `#d6d6d6`, brass corner pads, inner hairline echo.
5. **Process names** — `chrome` and `rust-analyzer` render in full at 12px in the U5 ledger;
   the ledger's name column is sized for the longest name, never ellipsised.

## What changed & why

- **6-box grid → component plate**: boxes imply "containers"; footprints imply "hardware
  you can probe". Designator tags give faster wayfinding than section titles alone.
- **Voronoi/list disk panels → edge-connector bays**: proportional segment bars answer
  "how full, which partition, how much free" in one glance per disk; hatched unallocated
  and the CRIT chip keep multi-disk state unmissable.
- **Memory matrix → EPROM-window chips**: bank-per-chip windows make "which bank is hot"
  scannable while keeping the blocky, punch-card density the HUD already owns.
- **Traces/vias as connective tissue**: replace box margins with routed copper, so empty
  space still reads as intentional board real-estate (verified: no trace crosses text or
  dotflow corridors).
- Self-check fixes during build: unallocated ledger rows now read `N GiB free` (not `0.0%`);
  window ruling lines drawn over the unlit region only (was striping the lit fill);
  voids filled with EA assembly block, U6 thermal, notes + alarm annunciator; ultrawide
  trace that would have crossed the notes block removed. Both PNGs re-rendered and
  re-inspected clean (1440×900 / 2400×600 verified via `identify`).