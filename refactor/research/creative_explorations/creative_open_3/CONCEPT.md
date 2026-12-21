# C9 — Open-Ended Creative Redesign #3: "Hydrographic Chart Console" (Chart No. OTT-2)

## Philosophy

Over-the-Top as an **electronic nautical chart display (ECDIS)**: the machine's state is
surveyed, not boxed. Every zone is an annotation on one continuous chart field — a
hydrographer's sheet where CPU is the own-ship instrument, memory is a sediment survey
profile, storage is an anchorage of berths with drying heights, network is the tide
register, probes are buoys in a buoyage system, and processes are AIS traffic contacts.
The topology deliberately breaks the 6-box grid: nothing lives in a card. Zones are
separated only by hairline rules with inline chart-note tags (`MEMORY · SURVEY PROFILE`),
edge graticules, and open water. It is the furthest cartographic departure from the POC
while staying a dark, monochrome, precision instrument.

## Layout topology

**Standard 1440×900** (asymmetric chart sheet, five open zones + bottom bank):
- `OWN SHIP · CPU` — hero dial left: full-contrast 72-block history ring (white, gray
  tail, as-is), 60-tick ring, segmented 300° load arc, 8 red core LEDs, north bearing
  tab, and a **windowed horizontal GHz caption** (no textPath).
- `MEMORY · SURVEY PROFILE` — bathymetric section: 1-GiB depth grid, smooth sediment
  curve filled `#313131`, dashed waterline at 9.01 GiB with framed value box.
- `RESERVE · SWAP` — horizontal tank gauge, 0.5-GiB segment ticks, committed pointer.
- `NETWORK eth0` — dense vertical-column dotflow, UP above / DN below the rule bar
  (6px column pitch, density floor, burst columns, 3 ink shades).
- `NAV STATUS · BUOYAGE` — PING/WEB summary hexes (2.5px stroke; red = ERR/extinct,
  white = at station) plus mini probe hexes with latency ledger.
- `AIS TRAFFIC · PROCESSES` — contact ledger; `chrome`, `rust-analyzer` full length.
- `ANCHORAGE & BERTHS · STORAGE BANK` — three proportional partition basins
  (nvme0n1 / sdb / sda); usage filled bottom-up, ≥90% red + CRIT chip, unallocated as
  hatched drying height; per-bay ledger line under each basin (no truncation).
- Chart chrome: double frame, corner registration crosses, lon labels + ticks top/bottom,
  rotated lat labels + ticks outside the side margins, 4-point rose, scattered dim
  soundings, ambient depth contours, chart-note footer (datum, edition, office).

**Ultrawide 2400×600** re-shelves the same grammar into one horizontal strip:
dial + rose left, profile/swap/dotflow centre-left, buoyage + traffic centre,
berths right; graticule rails top/bottom; strip-sheet footer.

## Tokens

`#242424` bg + 50px `#2f2f2f` dot lattice · ink `#f2f2f2` · sub `#a9a9a9` · dim `#707070`
· hairlines `#333`/`#3d3d3d`/`#4d4d4d` · contour `#2b2b2b` · sounding `#585858` ·
critical `#c40606` (dim `#7a1414` core LEDs) · OK hex `#cfcfcf` · hatch = 45° `#3a3a3a`
on `#2b2b2b` · type: Exo (700/600/400), 7–12px chart annotations, 40px dial readout.

## Non-negotiables held

1. Precision density kept high (graticule, ticks, soundings, contours, segment gauges).
2. CPU history ring contrast as-is — bright white blocks, undimmed.
3. Dense vertical-column dotflow retained verbatim in grammar (columns, not scatter/wave).
4. Ping/Web hexes crisp 2–3px stroked, red ERR / white-OK, plus mini probe hexes.
5. Process names unclipped in the AIS ledger.

## What changed & why

- 6-box grid → continuous chart field with tag-ruled zones: removes card thinking,
  adds cartographic information density without new colour.
- Memory matrix → survey profile: the matrix's "how full" question becomes a depth
  section with a waterline pointer; grid + curve + ticks keep density.
- Disk table → berth basins: physical-disk → partition grouping becomes spatial
  (proportional columns inside one basin per disk), hatched unallocated matches chart
  drying-height convention exactly.
- Truncated POC process rows → full-length AIS contact ledger.
- Side graticule labels moved outside the frame (rotated) after the first render
  collided with the traffic MEM column and berth basins; ultrawide traffic pitch
  tightened 26→24px to clear the ledger footnote; rose shrunk clear of the footer rule.

## Files

`gen_open3.py` (assembler + renderer), `open3_lib.py` (tokens/dataset/primitives/
chrome), `open3_widgets.py` (dial, profile, swap, dotflow, buoys, traffic, berths,
footer) · outputs `standard_1440x900.svg|png`, `ultrawide_2400x600.svg|png`.
Render: `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w/-h`.