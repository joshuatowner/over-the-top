# C11 — Master Synthesis #2: Alternative Counter-Proposal (`hybrid_2`)

Outputs: `hybrid_2_bold_rethink.svg|png` (**1440×900**) + `hybrid_2_ultrawide.svg|png`
(**2400×600**), dims verified via `identify`. Generators: `gen_hybrid2.py` +
`h2_lib.py` (counter-proposal chrome) + `h2_widgets.py` (tapes/cores/probes/events)
+ `h2_std.py` / `h2_uw.py` (assemblies). Reuses `h1_lib`/`h1_widgets` primitives
(dial, dotflow, annunciator, hexes) so the DNA instruments stay byte-faithful.
Render: `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w/-h`.

## Critique of Hybrid 1 — where it played it safe

1. **Corner-parked hero.** Hybrid 1 kept the CPU dial in the top-left corner, the
   exact slot of the 6-box DNA. C5's boldest compositional move — the dial as a
   hero-centered primary instrument flanked by telemetry tapes — was rejected and
   never tried in composition, only echoed as "framed cells".
2. **All metaphor chrome parked.** C4 coordinate rails/title block, C6 rack ears +
   amber index, C7 stratigraphic cores, C8 silkscreen designators, C9 graticule:
   Hybrid 1 adopted only the slim header band. The result is a *refinement*, not a
   counter-proposal — compositionally identical topology to the baseline.
3. **Monochrome-only dogma.** C6 and C8 independently validated a second technical
   accent (brass amber / brass plating) that cannot be confused with alert red.
   Hybrid 1 banned it; Hybrid 2 admits it under strict semantics.
4. **Most tabular storage option.** Cartridge bank (C1 Alt 1) is the safest read but
   also the flattest: C7's stratigraphic cores answer the same three questions
   spatially (one core per disk, strata = partitions, fill height = fullness,
   hatch cap = unallocated) with far more instrument character.
5. **Untouched memory.** The block matrix survived C10 verbatim; C5/C6's vertical
   LED tapes read level-at-a-glance faster and pair with peak-hold semantics.

## Hybrid 2 philosophy — "Command Deck: Issued Instrument Sheet"

Hybrid 2 is what C10 *promised* but parked: the sheet is an **issued drawing**
(C4 rails, zone plates, leaders, title block) whose **composition** is a hero-
centered command deck (C5), whose **meter language** is tactile LED segments with
brass-amber index/peak-hold marks (C6), and whose **storage** is stratigraphy (C7).
Every metaphor is load-bearing (coordinates, tapes, strata all carry meaning), so
the boldness stays coherent instead of pastiche.

## Decision matrix — element provenance (C1–C10)

| Zone / element | Source | What Hybrid 2 took | vs. Hybrid 1 |
|---|---|---|---|
| Composition | C5 | Hero dial **centered** (r160) with cardinal reticle triangles; tapes flank it | H1: dial in top-left corner |
| MEM / SWAP | C5 + C6 | Vertical LED telemetry tapes, bank hairlines, scale ticks, **amber peak-hold**, pointer chevron + framed value box | H1: untouched block matrix + C3 swap tier |
| Meter language | C6 | LED segment columns + amber peak-hold; LCD wells kept | H1: per-core LEDs kept, but no amber |
| Accent | C6 | **AMBER `#d9a441`** admitted — index plates, peak-hold, pointer chevrons, INDEX ramp swatch; NOTES 1 states it never carries alert meaning | H1: monochrome-only |
| Sheet chrome | C4 | Coordinate rails A–C / 1–4 with boundary ticks, zone index plates (`01 A1 · MEM TAPE`), leader line w/ anchor dot, bottom-right title block (SHEET/SCALE/REV/DRAWN) | H1: slim header band only |
| CPU dial | baseline DNA (unchanged) | 72-seg full-contrast history ring, 60-tick ring, 8-arc load band, red core dots, hub; horizontal windowed GHz caption | same ring, new position |
| Dotflow | C7 technique (via C10) | 6px columns, density floor, burst gating, 3 ink shades, lane guides, spine rule | unchanged |
| Probes | C9 + C2 | 2.5px stroked ERR-red / OK-white mains + 4-mini latency ledger | unchanged grammar |
| Process ledger | C6 + baseline fix | Unclipped `chrome` / `rust-analyzer`, CPU micro-bars, PID column | unchanged grammar |
| Advisories / events | C5 | CAS rows + 60-min tick ruler (compacted 3-row variant for the deck) | unchanged |
| Storage | **C7** | Stratigraphic cores: strata = partitions (band height = capacity share), bottom-up usage fill, hatched unalloc cap, red ≥90% + CRIT chip, per-core ledger; **ultrawide rotates to horizontal horizons** | H1: C1 cartridge bank |
| Multi-disk dataset | C1 | Shared reference dataset (nvme0n1 / sdb 2×94% / sda) | same data, new form |
| Framing mix | C2 + C10 | Tag rules on ledger-like zones; brackets dropped (rails + plates carry framing now) | H1: brackets + bezels |

## Tokens (delta over canonical DNA)

`AMBER #d9a441` (index/peak-hold only) · `AMBERD #8a6a2f` · `PLATE #2c2c2c`
(engraved plates) · `ONFILL #1f1f1f` (labels seated on lit fill) — everything else
identical to the C2/C4 ramp (`BG #242424`, `DOT #2f2f2f`, INK/SUB/DIM, HAIR/HAIR2,
BEZEL, BRK, LEAD, `RED #c40606` alert-only, FILLHI/FILLDK, WELL, hatch).

## Non-negotiables — how each is held

1. **Precision density** — rails + plates + tapes + scale ticks + peak holds + LCD
   wells + core ledgers + event ruler + title block: denser than H1, zero card rounding.
2. **CPU dial ring contrast as-is** — same widget, full `#f2f2f2` history ring, gray
   tail; only the position moved to center stage.
3. **Dense vertical-column dotflow** — 6px pitch, ≥1 dot/column floor, burst gating,
   spine rule with duplex readout; RX above / TX below on both sheets.
4. **2.5px stroked hexes** — PING ERR red / WEB 53 white mains at 2.5px; 1.8px copies
   on minis/advisories; no fills.
5. **Unclipped process names** — 190px (std) / 176px (uw) name columns; `chrome`,
   `rust-analyzer` render in full.
   Multi-disk overview: 3 cores answer count / grouping / fullness in one scan.

## Hybrid 1 vs. Hybrid 2 at a glance

| | Hybrid 1 (safe) | Hybrid 2 (bold) |
|---|---|---|
| Topology | 6-box DNA refined | hero-centered deck on issued sheet |
| Accent | monochrome + red | monochrome + red + amber index |
| Memory | block matrix | vertical LED tapes |
| Storage | cartridge bank | stratigraphic cores / horizons |
| Chrome | slim header | rails, plates, leaders, title block |
| Risk | lowest | moderate (new chrome vocabulary) |

## Phased implementation roadmap for `ott-ui`

1. **P1 — tokens & chrome painters (≈1–2 d):** add AMBER/PLATE/ONFILL tokens; port
   `idx_plate`, `coord_rails`, `title_block`, `leader` to egui painters (rect/line
   on `Painter`, half-pixel aligned). No behavior change; feature-flag `deck_mode`.
2. **P2 — hero deck (≈3–4 d):** new `vtape` painter (segment rects + scale + peak
   tick + pointer box); reposition existing dial painter to deck center with reticle
   triangles; per-core `led_bar2` + LCD wells re-flowed into the deck grid.
3. **P3 — stratigraphic storage (≈2–3 d):** replace cartridge painter with
   `strat_core` (proportional bands, bottom-up fills, hatch via 45° tessellation,
   contrast-aware strata labels) + CRIT chip; ultrawide path swaps to horizontal
   horizons when width > 2000px.
4. **P4 — responsive re-shelf (≈2 d):** single `deck_layout(width)` deciding
   std vs. wide shelf (tapes ∥ dial ∥ dotflow ∥ probes+ledger ∥ advisories+events).
5. **P5 — polish gates (≈1 d):** contrast lint for on-fill labels (the defect caught
   in this loop's self-check), hairline half-pixel audit, a11y pass, docs.
   Total ≈ 9–12 dev-days; P1–P3 ship independently behind `deck_mode = classic`.

## Visual self-check log

- Render 1: both sheets inspected full-frame; zoom crops (std: MEM/SWAP tapes,
  probe bank, storage cores, title block; uw: horizon bars, E column) exposed one
  real defect — strata `%` labels drawn in light ink **on the lit fill** and red-on-
  red on crit bands (unreadable both ways).
- Render 2 (final): strata labels re-seated at band center with contrast-aware ink
  (`#1f1f1f` on lit fill, SUB on unlit, DIM on hatch); CRIT chip re-seated right of
  the pct readout so it clears narrow core headers; re-cropped std storage (nvme0n1
  `64%` dark-on-light, sdb `94%` dark-on-red, sda `48%` light-on-dark) and uw
  horizons (`66%`/`64%`/`94%`/`48%`) — all legible; dimensions re-verified
  1440×900 / 2400×600 via `identify`.