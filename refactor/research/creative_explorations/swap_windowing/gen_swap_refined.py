#!/usr/bin/env python3
"""C3 — Swap Alt 1 margin-polish generator.

Rebuilds ``design_explorations/swap/swap_alt1`` with a balanced vertical
rhythm inside the Memory widget's 1000x300 lattice cell. The original spent
its 276px content budget exactly flush (20 header + 220 body + 16 subheader
+ 20 band = 276), jamming the SWAP sub-header against the RAM matrix and the
swap band against the widget's bottom inset.

Refined budget (same envelope, 16-row RAM matrix instead of 18):

    37..57    RAM header row            (20px)
    57..67    air                       (10px)
    67..255   RAM matrix, 16x81         (188px grid)
    255..266  air                       (11.5px)
    266.5     hairline tier separator   (#333, crisp half-pixel)
    266..282  SWAP sub-header band      (16px, 12px type)
    282..286  air                       (4px)
    286..306  swap band, 2x81           (20px)
    306..313  bottom margin             (6.5px, + 12px widget inset)

Reuses every other widget verbatim from ``gen_mocks.py`` (lattice math, CPU
dial, network dotflow, hexes, processes, disk) so the comparison sheet stays
a faithful full-dashboard mock.

Usage:  python3 gen_swap_refined.py
Render: FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert \
        -w 1440 -h 900 swap_alt1_refined.svg -o swap_alt1_refined.png
"""

import os
import sys

SWAP_DIR = "/home/joshua/Documents/Projects/over-the-top/refactor/research/design_explorations/swap"
sys.path.insert(0, SWAP_DIR)
import gen_mocks as gm  # noqa: E402

gm.OUT_DIR = os.path.dirname(os.path.abspath(__file__))


# --------------------------- ALT 1 refined: balanced swap tier ---------------
def draw_memory_refined(svg):
    """Memory widget (395,25,1000,300): RAM header+matrix, hairline, SWAP
    sub-header + 2-row swap band, with deliberate air between every tier."""
    rx, ry = 395.0, 25.0
    content_x, content_y = rx + 10.0, ry + 12.0  # 405, 37
    cw = 980.0

    # RAM header row (20px): MEMORY / 9.31 GiB / 16.0 GiB
    ram_value = f"{gm.RAM_ACTIVE_GIB:.2f} GiB / {gm.RAM_TOTAL_GIB:.1f} GiB"
    gm.draw_memory_header(svg, content_x, content_x + cw, content_y + 10.0,
                          "MEMORY", ram_value)

    # RAM matrix: 16 rows x 81 cols (was 18), grid 968x188, 10px of air
    # below the header row.
    rows, cols = 16, 81
    oy = content_y + 30.0  # 67
    ox = content_x + (cw - (cols * 12.0 - 4.0)) / 2.0  # 411
    frac = gm.RAM_ACTIVE_GIB / gm.RAM_TOTAL_GIB
    gm.draw_cell_grid(svg, ox, oy, rows, cols,
                      gm.cell_states(rows * cols, frac),
                      gm.shuffled_accessors(rows * cols))

    # SWAP tier: hairline separator gives the sub-tier its own band (quiet
    # #333 rule, quieter than the disk #AAA / network #4D4D4D ledger rules).
    sep_y = 266.5
    svg.line(content_x, sep_y, content_x + cw, sep_y, gm.GUIDE_SECONDARY, 1.0)

    # SWAP sub-header (12px type) centered in its 16px band.
    swap_value = f"{gm.SWAP_USED_GIB:.2f} GiB / {gm.SWAP_TOTAL_GIB:.2f} GiB"
    gm.draw_memory_header(svg, content_x, content_x + cw, sep_y + 8.0,
                          "SWAP", swap_value, size=12.0)

    # Swap band: 2 rows x 81 cols, same cell language + shuffled scatter,
    # 4px below the sub-header and a 6.5px bottom margin before the inset.
    srows, scols = 2, 81
    sox = content_x + (cw - (scols * 12.0 - 4.0)) / 2.0
    soy = sep_y + 20.0  # 286.5
    sfrac = gm.SWAP_USED_GIB / gm.SWAP_TOTAL_GIB
    gm.draw_cell_grid(svg, sox, soy, srows, scols,
                      gm.cell_states(srows * scols, sfrac),
                      gm.shuffled_accessors(srows * scols))


if __name__ == "__main__":
    p = gm.build("swap_alt1_refined.svg", draw_memory_refined)
    print("wrote", p)