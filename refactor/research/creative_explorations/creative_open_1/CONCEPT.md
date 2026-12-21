# C7 — Open-Ended Redesign #1: "Monoscope Tape"

## Philosophy

Over-the-Top as a **continuous chart-recorder tape** rather than a grid of
boxes. Every metric is a *channel* printed on one long roll of paper:
horizontal instrument bands separated by double hairlines, perforated tape
margins, printed lane indices (`01 ·`, `02 ·`), and a colophon footer — the
visual grammar of a 1970s strip-chart recorder / mainframe line printer.
The topology deliberately breaks the 6-box layout: nothing is a card, there
are no fills or bezels, and sections flow as full-bleed channels.

## Layout topology

**Standard 1440×900** — four full-width bands:

1. `01 · CPU DRUM + PER-CORE TAPE` — CPU drum gauge left (full-contrast white
   history ring, compass ticks, segmented arc ring, dashed guide, horizontal
   windowed GHz caption — no textPath), 8-row per-core load tape right,
   MEMORY punch-card matrix right half with bank group hairlines.
2. `02 · NETWORK CHANNEL eth0` — RX dotflow above / TX dotflow below a printed
   spine row (`NETWORK eth0`, `^ UP`, `v DN`), dense vertical-column dots over
   faint 8px chart ruling + 60px column guides.
3. `03 · LINK / LEDGER / STORAGE CORES` — stroked status hexes (PING `ERR`
   red outline, WEB `53` white outline) + swap band; process ledger with
   unclipped names (`chrome`, `rust-analyzer`); three **stratigraphic disk
   cores** (hatched unallocated cap, partition strata filled bottom-up by
   usage, red stroke + red label ≥90%).
4. Footer colophon (`ROLL 042 · FRAME 2618`).

**Ultrawide 2400×600** — re-shelved into six vertical lanes divided by double
hairlines: CPU drum+cores / MEMORY / wide NET (RX·spine·TX) / LINK+SWAP /
PROC (rank column dropped for width) / STORAGE HORIZONS (disks rotated to
horizontal stratigraphic bars with label rows above, hatch cap, red ≥90%).

## Tokens

| token | value | use |
|---|---|---|
| BG | `#242424` | body + dot lattice (`#2A2A2A` dots, 50px) |
| INK | `#FFFFFF` | strokes, bars, primary text, history ring |
| SUB/GS/GT | `#444`/`#333`/`#2B2B2B` | hairlines, ruling, group lines, tape perforations |
| GP/GG/DIV | `#4D4D4D`/`#808080` | minor ticks, grey history ticks every 5th, sub-labels |
| DIM | `#9A9A9A` | secondary readouts |
| ERR | `#c40606` | PING hex outline, ≥90% disk strokes/labels |
| FREE | `#323232` | memory free cells, swap free band |
| type | Exo 300/400/500/700 | light center numeral, bold lane titles |

## What changed & why

- **Boxes → channels:** the 6-box grid implied equal-weight widgets; the tape
  implies one continuous recording with priority order top→bottom (CPU → NET
  → link/ledger/storage), matching how operators actually scan.
- **Disk Voronoi/list → stratigraphic cores:** vertical cores answer "how
  full, how grouped, how much slack" per physical disk in one glance; hatched
  caps read as unallocated sediment; rotation to horizontal horizons on
  ultrawide keeps the metaphor without squeezing labels.
- **Density floor in dotflow:** every 5px column carries ≥1 dot with
  sinusoidal burst gating — dense vertical columns everywhere, quiet zones
  only inside bursts, matching the live instrument's texture.
- **Anchors preserved:** white history ring undimmed; 2.5px stroked hexes;
  process names never truncated; precision density kept high (ruling, ticks,
  group lines, perforations) without SaaS-card softening.