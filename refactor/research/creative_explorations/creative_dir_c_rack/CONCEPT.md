# C6 — Steered Direction C: "Modular Hardware Rack / Telemetry Console"

## Philosophy

Over-the-Top as a **precision studio/lab instrument rack** — the bench language of
Teenage Engineering / Braun / oscilloscope stacks, translated to the dark `#242424`
dot lattice. The metaphor is *physical hardware*: every dashboard section is a
rack-mounted module screwed between rack ears, every meter is a tactile LED
segment bar, and the chassis carries vent slots, registration crosses and an
engraved title plate. Information density stays instrument-grade (no SaaS card
grids): the rack simply reorganizes it into horizontal 1U/2U/3U units instead of
a 6-box matrix.

## Layout topology

**Standard 1440×900** — full-width stacked rack units inside a hairline chassis
frame with corner registration crosses:

| Unit | Height | Content |
|------|--------|---------|
| Top plate | 40 | engraved title + amber rule, 26 vent slots, PWR/LINK/SYNC LEDs, clock |
| 01 CPU CORE | 250 | hero dial (left) · 8-column per-core LED bank · 3×2 framed LCD readout windows · FREQ window + SPEED/AVG meters · 120-segment LOAD HISTORY strip + 4 stat chips |
| 02 MEMORY | 96 | 64-segment LED bar with amber peak-hold + 4 bank mini-meters + SWAP strip (ultrawide: tall variant) |
| 03 NETWORK | 168 | TX/RX oscilloscope ruling with dense vertical-column dotflow, centre band `eth0 · UP/DN · full duplex` |
| 04 LINK STATUS ∥ 05 PROCESS REGISTRY | 168 | 2.5px stroked hexes (PING ERR red / WEB 53 white) ∥ name/CPU-bar/MEM/PID/STATE ledger |
| 06 STORAGE BANK | 116 | 3 disk bays: partition segments with usage fills, LED teeth, hatched unallocated, CRIT chip on `sdb` |

**Ultrawide 2400×600** — three-column shelf (CPU+MEM stack ∥ wide NET scope ∥
LINK+PROC stack) over a full-width STORAGE BANK strip; same modules, re-shelved.

## Tokens

- Chassis/lattice: `#242424` bg, `#3a3a3a` 50px lattice dots, `#3a3a3a` chassis hairline.
- Module furniture: `#2a2a2a` rack ears + slotted screws (`#303030`/`#454545`), `#333`
  module hairlines, `#2c2c2c` engraved label plates, `#202020` LCD window fills.
- Ink ramp: `#ffffff` / `#e8e8e8` / `#a6a6a6` / `#7a7a7a`, guides `#4d4d4d`/`#2b2b2b`.
- **Accent: brass-amber `#d9a441`** — module index tags, FREQ window, peak-hold
  markers, PWR LED, LOAD HISTORY tag. Used sparingly; it never carries alert meaning.
- **Alert: `#c40606`** — ERR hexagon stroke, `sdb` partition fills + CRIT chip,
  red dial orbit dots, LINK LED. Reserved exclusively for error state.
- Type: bundled Exo (Light 300 for the dial numeral, Medium 500 ledger values,
  Bold 700 + letterspaced micro-caps for plates/titles).

## Non-negotiables — how each is held

1. **Precision density** — 8 per-core LED columns, 6+4 LCD windows, history strip,
   stat chips, bank meters, PID/STATE columns: denser than the 6-box baseline.
2. **CPU dial ring contrast as-is** — history ring redrawn at full `#ffffff`/`#e8e8e8`
   brightness (never dimmed); speed ticks, white segmented bracket ring, hub and
   index knob echo the baseline instrument grammar. GHz label is a crisp framed
   horizontal window (no `textPath`).
3. **Dense vertical-column dotflow** — TX/RX scopes keep 6px dot columns on 36px
   guide rulings with edge ticks; spike envelopes + tail spike keep all widths dense.
4. **2.5px stroked hexagons** — PING `ERR` in `#c40606`, WEB `53` in white, each with
   a faint inner bezel echo; no fills.
5. **Unclipped process names** — 190px name column on standard: `chrome`,
   `rust-analyzer` fully legible; ledger adds CPU LED bars, MEM, PID, STATE.
6. **Multi-disk at a glance** — three bays answer disk count / partition grouping /
   fullness simultaneously; unallocated hatched; ≥90% partitions red with CRIT chip.

## What changed & why

- **6-box grid → rack units:** horizontal modules with ears/screws give the HUD a
  physical chassis without rounding anything into SaaS cards; the lattice stays
  visible inside every module (micro-bezel discipline).
- **Block matrices → LED segment meters:** memory and per-core load become tactile
  segmented bars with amber peak-hold — the rack's signature meter language.
- **One amber accent:** the monochrome HUD needed a single technical accent that
  cannot be confused with the alert red; brass amber reads "instrument" and stays
  subordinate to `#c40606`.
- **LCD window readouts:** framed `#202020` windows with amber keycaps replace
  loose text rows — bench-console legibility at small sizes.

## Files

- `gen_rack.py` — deterministic generator for both sheets.
- `standard_1440x900.svg|png`, `ultrawide_2400x600.svg|png` — dims verified with
  `identify` (1440×900, 2400×600); rendered via
  `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w <W> -h <H>`.