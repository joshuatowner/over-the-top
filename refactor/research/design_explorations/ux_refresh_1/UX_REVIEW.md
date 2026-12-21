# UX Review #1 — "Etched Luminance Hierarchy"

Independent review & visual refresh POC for Over-the-Top v2 (`refactor/poc/`).
Reviewer #1. Mocks: `design_refresh_standard.svg|png` (1440×900),
`design_refresh_ultrawide.svg|png` (2400×600), generated deterministically by
`gen_refresh.py` (telemetry ported 1:1 from `ott-core` mock seed `0x0DEAD`,
panel rects from `ott-ui/src/layout` per `aspect_ratios/REPORT.md` §2).

---

## (a) Critique of the current HUD

Inspected: `artifacts/dashboard_standard.png`, `artifacts/dashboard_ultrawide.png`,
`reference/v1_reference_full.png`. The instrument character is right — radial
dial, block matrix, dotflow, hexagon badges, lattice — but the *tonal
discipline* is missing.

1. **Flat hierarchy / no entry point.** Every foreground is pure `#FFFFFF` at
   maximum luminance: titles, values, guides-adjacent chrome, list text, dial
   rings. The eye gets no "read here first" signal; all widgets shout equally.
2. **Memory matrix reads as TV static.** Free cells (`#323232`) are nearly
   invisible against `#242424`, so the white scatter looks like floating
   glitches instead of a lit/unlit field; the used fraction is not glanceable
   and the matrix touches the widget edges (no breathing room).
3. **Semantic accent blowout.** The solid red ping hexagon is the loudest
   element on screen while reporting a minor status; WEB's faded ring leaves
   an orphan number in a void.
4. **Dial clutter.** History bars, core wedges and speed ticks are all pure
   white at similar density; interior guide circles add noise; the 30px center
   number is too small to anchor the instrument.
5. **Inconsistent widget grammar.** MEMORY header is bare text; PROCESS/DISK
   use bold+rule; NETWORK puts its legend *mid-widget*; the three lists use
   three different rule colors (`#AAA`, `#444`, `#2B2B2B`). No unifying
   header/legend rhythm.
6. **Whitespace imbalance & overflow defects.** Void under the 5-row process
   list and right of the disk table; network lanes underfilled; on ultrawide
   the process list is **clipped mid-glyph** at the bottom edge.
7. **Truncation that looks broken** (`chr…`, `rus…`) instead of measured
   ellipsis; type scale is flat (almost everything 15px bold/regular white).

## (b) Refresh philosophy & design tokens

Keep the precision-instrument HUD; fix it with four disciplines:
**luminance hierarchy** (white = live data only), **etched surfaces**
(restrained elevation where figure-ground is weak), **accent restraint**
(semantic color only as small status glyphs), **one header grammar**
everywhere. No borders-as-chrome, no SaaS cards, no color washes.

### Color ramp (monochrome + disciplined accents)

| Token | Hex | Role |
| :--- | :--- | :--- |
| `BG` | `#242424` | window/body (unchanged) |
| `T0` | `#FFFFFF` | live primary data: center %, lit cells, UP dots, names, values |
| `T1` | `#C9C9C9` | secondary data: history bars, DN dots, row values |
| `T2` | `#8F8F8F` | widget titles / column keys |
| `T3` | `#5C5C5C` | tertiary: targets, iface, units, micro labels |
| `T4` | `#3A3A3A` | major ticks, hairlines, tick combs, dividers |
| `LANE` | `#2B2B2B` | faintest dashed lane guides |
| `PLATE` / `PLATE_LINE` | `#282828` / `#3C3C3C` | memory matrix recessed plate + 1px stroke |
| `FREE_T` / `CACHE_T` | `#353535` / `#9A9A9A` | memory unlit tile / buff-cache tier |
| `LATTICE` | `#383838` | dot lattice (dimmed so widgets pop) |
| `ERROR` | `#C40606` | status glyph only: failing hexagon *outline*, ≥90% disk bar |
| (reserved) | `#46b94a` / `#ffbb1c` | OK/WARN, same glyph-only rule |

### Type scale (Exo; 5 stops)

- **DISPLAY** 44px Light (56 on the 550px dial) — CPU center number, T0.
- **TITLE** 11px Bold, +1.5px tracking, uppercase, T2 — every widget header.
- **VALUE** 14px Regular T0 (header right runs); **BODY** 13px T0/T1 rows.
- **MICRO** 10px Bold +1px tracking, T3 — units, targets, column keys.

### Spacing / radii

50px lattice and 25px pad unchanged; content inset 10px x / 12px y; matrix
plate inset with 10px cell breathing room; list pitch 35px standard / 30px
ultrawide; header row 20–22px. Radii: **zero everywhere** (square v1 grammar,
including the plate) — elevation is tonal, not geometric.

## (c) Widget-by-widget changes

- **CPU dial** — history bars `T1` with wider angular padding; core wedges
  stay `T0` (the dial's primary data); speed-arc active ticks `T2`, inactive
  `T4`; tick backdrop minor `T4` / major `T3`; interior guide circles removed
  (boundary circles only); center number 44px Light over a 10px tracked `T2`
  "CPU" key; GHz curve stays, in `T1`.
- **Memory** — unified header (T2 title left; `56% USED` micro + `9.01 GiB /
  16.0 GiB` T0 right). Matrix recessed on a `#282828` plate with a 1px
  `#3C3C3C` stroke; three visible tiers (unlit `#353535` field, cache
  `#9A9A9A`, active `#FFFFFF`) so the scatter reads as an LED wall; 10px inset
  inside the plate.
- **Network** — legend moved to the TOP as the standard header grammar
  (title + `eth0` micro left; `↑UP`/`↓DN` micro keys with T0 rates right);
  UP dots `T0`, DN dots `T1`; denser dot norms so lanes read as living
  fields; guides dimmed to `LANE`/`T4`.
- **Ping/Web** — hexagons become 2px **outlines** (`ERROR` only while failing,
  `T2` otherwise) with the latency/`ERR` readout inside in T0; titles to the
  T2 grammar; targets T3. The red mass is gone; red remains the only hue.
- **Processes** — T2 title + caret, micro `CPU`/`MEM` keys, T0 names / T1
  values, `T4` hairlines; row count computed from panel height (12 rows fill
  the standard panel; 4 fit ultrawide with **no clipping**); names get a
  measured column so `rust-analyzer` never truncates.
- **Disk** — same ledger grammar (the old `#AAA` rule → `T4`); new 56×4px
  inline usage bar per row (`T4` track, `T0` fill, `ERROR` at ≥90%) so usage
  is glanceable; third row fills the 150px panel.
- **Lattice** — dots dimmed to `#383838`.

## (d) Porting steps into `refactor/poc/crates/ott-ui/`

Layout rects are untouched, so `layout/` and its geometry tests stay green;
all changes are paint-level:

1. **`theme.rs`** — add the ramp: `T1..T4`, `LANE`, `PLATE`, `PLATE_LINE`,
   `FREE_T`, `CACHE_T`; recolor `SECONDARY`-family guides per ramp; keep
   `BG`/`ERROR`. Add `exo(size, weight)` helper is already sufficient; egui
   0.38 has no native letter-spacing — render titles at 11px Bold T2 without
   tracking (accept the small rhythm loss) or fake tracking with hair spaces.
2. **`widgets/dot_grid.rs`** — dot color `LATTICE`.
3. **`widgets/memory.rs`** — draw plate (`Painter.rect` fill + `rect_stroke`
   1px) before cells; 3-tier fill; 10px inset; header via the shared grammar
   (T2 title, T0 value, T3 micro percent right-aligned).
4. **`widgets/cpu/`** — `history.rs`: bars `T1`, pad 0.35°, drop the two
   interior guide circles; `speed.rs`: active `T2` / inactive `T4`;
   `cores.rs`: wedges stay `T0`, circles `T3`/`T4` only; `readout.rs`:
   44px Light + 10px Bold T2 key; `temp.rs`: dot r 1.84→ keep, cool-dot
   alpha ×0.8.
5. **`widgets/network/mod.rs`** — move the legend row above the lanes;
   arrows as 1.5px `T1` polylines; UP `T0` / DN `T1` dots; norms 0.42/0.55.
6. **`widgets/net_status.rs`** — hexagon → `Shape::circle_path`-style stroke
   outline (stroke 2px, `ERROR`/`T2`), label centered inside in T0.
7. **`widgets/processes.rs`, `widgets/disk.rs`** — shared row renderer:
   T0/T1/T3 text, `T4` hairlines, micro column keys; `rows = floor(avail_h /
   pitch)` with the last partial row dropped (fixes the ultrawide clip);
   name column = remaining width, ellipsis only when `measure(name) > col_w`;
   disk adds the 56×4 usage bar with the ≥90% `ERROR` rule.
8. **`tests/ui_snapshots.rs`** — pixel gates: memory rect still contains pure
   `#FFFFFF` (active tier) and now also `#9A9A9A` (cache); the monochrome
   enforcement must whitelist `#C40606` inside the net-status and disk rects
   only; add ramp-presence assertions (e.g. `T2` pixel in a title run).

Net effect: same instrument DNA, same lattice, same widgets — but a screen
you can read at a glance, with white earned by data and red earned by failure.
