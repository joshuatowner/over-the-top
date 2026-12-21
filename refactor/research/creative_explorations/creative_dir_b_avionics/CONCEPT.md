# C5 — Steered Direction B: "Avionics / Flight Deck HUD"

## Philosophy

Over-the-Top v2 re-cast as a **spacecraft primary flight display (PFD)**: one hero
instrument (the CPU dial) anchored dead-center, flanked by vertical telemetry
tapes the way a airliner PFD flanks the attitude indicator with airspeed/altitude
tapes. Status lives in a **top annunciator bar** (cockpit-style framed cells with
stroked hex probes), advisories live in a **CAS (Crew Alert System) panel** with
a 60-minute event timeline, and storage collapses into a compact **disk-bank
strip** of segmented LED-style meters. Nothing is a "card": every region is an
instrument panel zone separated by hairlines, rules and the dot lattice —
deliberately breaking the current 6-box grid topology.

## Layout topology

### Standard 1440×900
- **Reticle frame**: 2px corner brackets + edge midpoint ticks at the sheet margins.
- **Annunciator bar** (y24–78): identity block `OTT·PFD / PRIMARY FLIGHT DECK`,
  six framed cells (PING/WEB hex probes, NET, SWAP, THM, LOAD), UTC clock + uptime.
- **Left tape column** (x24–204): MEM vertical tape (0–16 GiB scale, segmented fill,
  pointer chevron + digital value box), SWAP tape below.
- **Center column** (x216–936): hero CPU dial (r168) with full-contrast 72-segment
  history ring, 60-tick ring, 4-arc usage band, cardinal reticle triangles, and a
  framed horizontal GHz window (no `textPath`); below it the RX/TX **dense
  vertical-column dotflow** split by a readout rule.
- **Right column** (x948–1416): process ledger (unclipped names), CAS advisory rows
  with severity hexes, event timeline with tick ruler + event marks.
- **Disk-bank strip** (y716–860): three bays (NVME0N1 / SDB / SDA) — proportional
  segmented partition meters (hatched unallocated, red fill ≥90%), per-partition
  ledger rows, SMART line.

### Ultrawide 2400×600
Same grammar compressed to one deck: annunciator rail → [MEM/SWAP tapes | hero dial |
wide RX/TX dotflow | processes + load bars | 16-core tape | CAS + events] → disk-bank
strip with inline segment labels.

## Tokens

`BG #242424` + 50px `DOT #2f2f2f` lattice · ink ramp `INK #f2f2f2 / SUB #a9a9a9 /
DIM #707070` · hairlines `HAIR #3d3d3d / HAIR2 #4d4d4d` · bezels `BEZEL #333333` ·
reticle `BRK #b5b5b5` · alert `RED #c40606` · panel wells `PANEL #1f1f1f / WELL #2b2b2b` ·
font Exo. Probe/status hexes: **2.5px stroke**, red outline ERR, `#e8e8e8` OK.

## What changed & why

1. **6-box grid → hero-anchored deck.** The dial becomes the primary flight
   instrument; memory/swap move to side tapes (vertical scales read faster than a
   block matrix for level-at-a-glance), probes move to the annunciator rail.
2. **CAS panel + event timeline** replace free space with avionics-native
   advisory density — alerts become first-class instead of a disk-table footnote.
3. **Disk bank as segmented meters** keeps the multi-disk overview one scan deep:
   bay → partition segments → ledger rows; critical bays glow red without a new color.
4. **Anchors preserved**: dial history ring at full contrast, dotflow stays dense
   vertical columns (not scatter/wave), hexes stay crisp stroked outlines, process
   names render in full.

## Files

- `gen_avionics.py` + `avio_lib.py` + `avio_widgets_a.py` + `avio_widgets_b.py`
- `standard_1440x900.svg|png` (1440×900), `ultrawide_2400x600.svg|png` (2400×600)
- Render: `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w/-h`
