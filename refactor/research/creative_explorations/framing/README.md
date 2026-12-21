# C2 — Section Framing Grammar Study

Sheet: `framing_comparison.svg` → `framing_comparison.png` (`1800×1200`, dims verified via `identify`).
Generator: `gen_framing.py` (pure Python → SVG, rendered with `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1800 -h 1200`).

All five panels frame the **identical mini-cluster** — CPU dial (full-contrast history ring), Memory block-matrix, Ping/Web probe hexes (2.5px stroke, ERR red / OK white), Processes ledger (`rust-analyzer`, `chrome` fully legible) — on the `#242424` 50px dot lattice. Only the frame changes.

## The five grammars

1. **Drafting Corner Brackets** — 2px `#b5b5b5` L-brackets (14px arms) pinned exactly at section corners, zero fill.
2. **Top Hairline + Inline Tag** — 1px `#4d4d4d` rule across the section top with the name and a live value knocked into it: `── MEMORY ──────── 9.01 / 16.0 GiB ──`.
3. **Left Coordinate Index Rail** — 2px vertical bar on the left edge plus a rotated micro-caps code (`01/CPU` … `04/PROC`) in the gutter.
4. **Blueprint Crosshairs & Ticks** — `+` registration crosses at section corners and edge midpoints, dashed (`2,4`) sector rules through the gutters.
5. **Micro-Bezel Hairline** — 1px `#333333` square frame, zero fill; the dot lattice stays visible inside.

## Evaluation

| Grammar | Visual calm | Lattice preserved | Aspect scalability | Ink-hierarchy pairing |
|---|---|---|---|---|
| 01 Brackets | Medium — four bright corners per section add edge noise when stacked | **High** — nothing painted inside | High — corners survive any crop | High — brackets sit outside the INK/SUB/DIM ramp |
| 02 Hairline+Tag | **High** — one quiet line; the tag *is* the metadata, no duplicate label | Medium — the rule cuts a horizontal band across the lattice | High — degrades gracefully to a plain underline in shallow strips | **High** — tag uses SUB, value stays SUB/DIM so INK still owns the data |
| 03 Index Rail | Medium — the bright bar is a strong repeated vertical | High | Medium — the rail + rotated code need ~16px of left gutter; awkward under ~320px section width | High — rail reads as chrome, not data |
| 04 Crosshairs | Low — the busiest frame; every corner and midpoint draws | Medium — dashes fight the dot grid | Medium — needs gutter space for the sector rules | Medium — crosses use XHAIR, one step louder than HAIR |
| 05 Micro-Bezel | **High** — nearly invisible; sections become "cuts" in the lattice | **High** — no fill, no interior strokes | **High** — a frame is aspect-agnostic | Medium — at `#333` the frame almost disappears against `#242424`, so it carries little hierarchy on its own |

## Notes from the sheet

- The hairline-tag grammar forces a discipline the others lack: the section title and one live value must live **on** the rule, so the built-in section label is suppressed there (implemented via `memory(..., labeled=False)` in the generator) — no duplicated MEMORY text.
- Crosshairs only earn their noise when section rects snap to the 50px lattice; in production the layout engine should register section corners to lattice intersections so the `+` marks coincide with dots.
- The index rail is the best fit for ledger-like sections (Processes, Disks) where a stable left anchor helps scanning; the rotated code doubles as a future hover/click target.
- Bezel is the safest default for dense dashboards (it disappears when everything is framed) but is too weak as the *only* identifier at a glance.

## Recommendation

Mix, don't pick one: **brackets** for primary instrument sections (CPU, Memory), **hairline+tag** for ledger-like sections (Processes, Disk list) where a value belongs on the rule, and **bezel** as the ambient default for secondary clusters. Keep **crosshairs** as a diagnostics/dense-grid toggle and the **index rail** reserved for sections that get numbered navigation (`01/CPU` …). All five preserve the non-negotiables: dial ring contrast, dense dotflow substrate, 2.5px stroked hexes, unclipped process names.