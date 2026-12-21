# C10 — Master Synthesis #1: Evolutionary Best-of-Breed (`hybrid_1`)

Outputs: `hybrid_1_refined_hud.svg|png` (**1440×900**) + `hybrid_1_ultrawide.svg|png`
(**2400×600**), dims verified via `identify`. Generators: `gen_hybrid1.py` +
`h1_lib.py` (tokens/chrome) + `h1_widgets.py` (instruments) + `h1_std.py` /
`h1_uw.py` (assemblies). Render: `FONTCONFIG_FILE=/tmp/opencode/fonts.conf
rsvg-convert -w/-h`.

## Philosophy

Hybrid 1 is the **safe evolutionary path**: it keeps Over-the-Top's recognizable
skeleton — hero CPU dial top-left, memory block matrix center, RX/TX dotflow,
stroked hex probes, process ledger right, storage band bottom — and upgrades
*every zone* with the single best element found in C1–C9, rather than adopting any
exploration's metaphor wholesale. Monochrome ink + `#c40606` alert only; the
drafting sheet, rack chassis, tape roll, hybrid plate and chart field are all
rejected here as too alien to the product DNA (they remain candidates for the
bolder `hybrid_2` counter-proposal in C11).

## Element provenance

| Zone / element | Source | What was taken |
|---|---|---|
| Sheet frame + corner registration crosses, slim header band | C4 | 1px `#3d3d3d` frame, `+` crosses at frame corners, title + LIVE meta over a hairline |
| Annunciator bar (framed cells: PING/WEB hex, NET, SWAP, THM, LOAD, UTC) | C5 | Whole bar, compressed to 40–44px; hexes at 2.0–2.5px stroke |
| CPU zone corner brackets | C2 (grammar 01) + C4 | 2px `#b5b5b5` L-brackets on the hero instrument only |
| Dial: 72-seg history ring, 60-tick ring, 8-arc load band, red core dots, hub | Baseline DNA (unchanged contrast) | Ring stays full `#f2f2f2`/gray-tail; GHz in a framed horizontal window (no textPath) |
| Per-core LED segment columns + peak-hold ticks | C6 | 8 columns beside the dial, `#e8e8e8` segments on `#2b2b2b`, SUB peak tick |
| LCD readout windows (LOAD 1M / TEMP / PROCS / IO) | C6 | `#202020` wells, hairline bezel, micro-caps label over value |
| Memory zone brackets + bank-group hairlines + USED bar | C2 + C8/C4 | Brackets on MEM; 4 bank groups separated by `#333`; used-fraction bar under matrix |
| Refined Swap tier: `#333` hairline separator + SWAP tag row + 2-row band | C3 | Exact C3 margin discipline (16-row matrix, quiet tier rule, rebalanced air) |
| NETWORK hairline+inline-tag rule, spine row, lane ruling | C2 (grammar 02) + C7 | Tag rule carries `eth0` + live UP/DN; double-hairline spine; 60px guides |
| Dotflow: 6px vertical columns, ≥1 dot/column density floor, burst gating, 3 ink shades | C7 technique (validated in C5/C6/C8/C9) | Never scatter, never solid wave |
| Probe cluster micro-bezel + main hexes + **mini probe hexes with latency ledger** | C2 (grammar 05) + C9 buoyage | 2.5px stroked ERR-red / OK-white mains; 4 mini hexes (gw, 1.1.1.1, 8.8.8.8 LOST, cloudflare) |
| PROCESS ledger: hairline+tag, CPU micro-bars, PID column, unclipped names | C2 (02) + C6 + baseline fix | `chrome`, `rust-analyzer` full length; 46×4 LED micro-bar per row |
| ADVISORIES (CAS rows w/ severity hexes) + EVENTS 60-min tick ruler | C5 | 3 advisories; ruler with 5-min ticks, red/white event marks, listed rows |
| STORAGE: full-width **Alt-1 cartridge bank** (proportional bays, bottom-up fill, hatched unalloc, red ≥90%, CRIT chip, per-bay ledger) | C1 recommendation + C6 CRIT chip | Shared C1 reference dataset: nvme0n1 953.9 GiB (p1/p2/p3 + 52.9 free), sdb 1863 GiB 94% ×2, sda 465.8 GiB 48% + 20.5 free |
| Footer ink ramp + anchor notes | C2/C4 | INK/SUB/DIM/HAIR/ALERT swatches + non-negotiable reminders |
| Ultrawide: re-shelved 5 columns + full-width disk strip | C4 ultrawide pattern | CPU ∥ MEM+SWAP ∥ NET ∥ PROBE+PROC ∥ ADV+EVENTS over the cartridge bank; partition ledger drill-down noted in footer |

## Tokens (canonical HUD DNA — unchanged from C2/C4)

`BG #242424` · `DOT #2f2f2f` @50px · `INK #f2f2f2` / `SUB #a9a9a9` / `DIM #707070` ·
`HAIR #3d3d3d` / `HAIR2 #4d4d4d` / `BEZEL #333333` · `BRK #b5b5b5` · `LEAD #5c5c5c` ·
`RED #c40606` (alert-only) · `FILLHI #d6d6d6` usage fill · `FILLDK #2b2b2b` free cells ·
`WELL #1f1f1f` / LCD `#202020` · hatch = 45° `#3a3a3a` on `#2b2b2b` · OK hex `#e8e8e8` ·
type: Exo 300–700, 6.5–20px. **No amber/brass, no second accent** — red stays the only
color with meaning.

## Non-negotiables — how each is held

1. **Precision density** — annunciator cells, per-core LEDs + peak holds, 4 LCD wells,
   bank-hairlined matrix, lane ruling, tick rings, event ruler, PID column, per-bay
   ledgers: denser than the 6-box baseline, zero SaaS-card rounding.
2. **CPU dial ring contrast as-is** — 72-seg history ring at full `#f2f2f2` with gray
   older tail, never dimmed; tick ring + load arcs echo baseline grammar.
3. **Dense vertical-column dotflow** — 6px column pitch both sheets, density floor
   ≥1 dot/column, burst gating, 3 ink shades; RX above / TX below the spine.
4. **2.5px stroked hexes** — PING `ERR` red outline, WEB `53` white outline (mains),
   1.8–2.0px on annunciator/mini/advisory copies; no fills anywhere.
5. **Unclipped process names** — 190px name column; `chrome` and `rust-analyzer`
   render in full on both sheets.

## Rejected here (parked for C11 hybrid_2 consideration)

C5 vertical telemetry tapes + hero-centered dial · C6 brass-amber accent + rack ears/
screws + vent plate · C7 perforated tape margins + stratigraphic cores · C8 EPROM-window
memory chips, traces/vias, data-matrix stamp · C9 graticule/rose/soundings + bathymetric
memory profile · C4 full coordinate rails + title block (only the slim header band kept).

## Visual self-check log

- Render 1: LCD chips overlapped label+value (baselines y+11/y+14) → chips re-heighted to
  24px with stacked label/value; bezel/lane-guide/advisory/event hairlines moved to
  half-pixel coordinates for crisp 1px.
- Render 2: `eth0` sub-label touched `NETWORK` in tag rules → sub offset widened to
  `len(left)*7.8+10`; CRIT chip re-seated left of the pct readout to avoid collision.
- Render 3 (final): both sheets inspected full-frame + 3 zoom crops (probe mini ledger,
  network tag, LCD chips) — no clipping, overlaps, or contrast failures; dimensions
  1440×900 / 2400×600 confirmed via `identify`.
