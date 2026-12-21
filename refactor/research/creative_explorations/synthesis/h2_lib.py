#!/usr/bin/env python3
"""Hybrid 2 (C11) — shared tokens + bold-counter-proposal chrome.

Builds on the canonical HUD DNA (h1_lib: BG/DOT lattice, ink ramp, HAIR rules,
BRK brackets, RED alert-only, hatch) and adds the C11 counter-proposal tokens:
  AMBER #d9a441 (C6) — instrument INDEX + PEAK-HOLD semantics only, never alert.
Plus C4 drafting-sheet chrome: coordinate rails, zone index plates, leader
lines, title block; and an ink ramp extended with the amber swatch.
"""
import math

from h1_lib import (BG, DOT, INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, BRK, LEAD,
                    RED, REDDK, FILLHI, FILLDK, WELL, HATCHL, OKHEX, FONT, esc,
                    line, rect, text, poly, lattice, sheet_frame, brackets, bezel,
                    tag_rule, hex_pts, hex_glyph, lcd, chip, hatch_defs)

AMBER  = "#d9a441"   # C6 brass-amber: index/peak-hold ONLY, never alert
AMBERD = "#8a6a2f"   # dim amber for subdued plate edges
PLATE  = "#2c2c2c"   # C6 engraved label-plate fill


# ------------------------------------------------------------------ index plate
def idx_plate(x, y, label, coord=None):
    """C6 engraved index plate (amber micro-caps) + C4 coordinate tag + leader.

    (x, y) = plate top-left; plate 34x14; coord tag rides right in DIM.
    """
    o = [rect(x + 0.5, y + 0.5, 34, 14, fill=PLATE, stroke=HAIR),
         text(x + 17, y + 10.5, label, 7.5, AMBER, 700, anchor="middle", ls=1)]
    if coord:
        o.append(text(x + 40, y + 10.5, coord, 7.5, DIM, 500, ls=1))
    return "".join(o)


def leader(x0, y0, x1, y1):
    """C4 — 1px leader line with a 2px anchor dot at the instrument end."""
    return (line(x0, y0 + 0.5, x1, y1 + 0.5, LEAD) +
            f'<circle cx="{x1}" cy="{y1}" r="1.6" fill="{LEAD}"/>')


# ------------------------------------------------------------------ coordinate rails
def coord_rails(x0, y0, x1, y1, cols, rows):
    """C4 — top (A..) + left (1..) coordinate rails with boundary ticks.

    cols: [(xa, xb, letter)] along the top rule; rows: [(ya, yb, numeral)]
    along the left rule. Rules sit 2px inside the given margins.
    """
    ry, rx = y0 - 4.5, x0 - 4.5
    o = [line(x0, ry + 0.5, x1, ry + 0.5, HAIR),
         line(rx + 0.5, y0, rx + 0.5, y1, HAIR)]
    for xa, xb, letter in cols:
        cx = (xa + xb) / 2
        o.append(text(cx, ry - 4, letter, 8, DIM, 700, anchor="middle", ls=1))
        o.append(line(cx + 0.5, ry, cx + 0.5, ry + 4, DIM))   # boundary tick
    for ya, yb, num in rows:
        cy = (ya + yb) / 2
        o.append(text(rx - 6, cy + 3, num, 8, DIM, 700, anchor="middle", ls=1))
        o.append(line(rx, cy + 0.5, rx + 4, cy + 0.5, DIM))
    return "".join(o)


# ------------------------------------------------------------------ title block
def title_block(x, y, w, h, lines):
    """C4 — bottom-right issued-drawing title block (framed, ruled rows)."""
    o = [rect(x + 0.5, y + 0.5, w, h, stroke=HAIR2),
         line(x + 0.5, y + 0.5, x + 0.5 + w, y + 0.5, HAIR2)]
    rh = h / len(lines)
    for i, (s, col, wt, sz) in enumerate(lines):
        if i:
            o.append(line(x + 0.5, y + i * rh + 0.5, x + 0.5 + w, y + i * rh + 0.5, HAIR))
        o.append(text(x + 8, y + i * rh + rh / 2 + 3.5, s, sz, col, wt, ls=0.8))
    return "".join(o)


# ------------------------------------------------------------------ amber LED bar
def led_bar2(x, y_top, y_bot, w, frac, peak=None, seg=4, gap=2, peak_col=AMBER):
    """C6 tactile LED segment column — peak-hold tick in amber (index/hold)."""
    h = y_bot - y_top
    n = int(h / (seg + gap))
    lit = int(round(max(0.0, min(1.0, frac)) * n))
    o = []
    for i in range(n):
        yy = y_bot - (i + 1) * (seg + gap) + gap
        o.append(rect(x, yy, w, seg, fill=INK2 if i < lit else FILLDK))
    if peak is not None:
        pi = int(round(max(0.0, min(1.0, peak)) * n))
        pi = min(n - 1, max(lit, pi))
        py = y_bot - (pi + 1) * (seg + gap) + gap - 1.5
        o.append(rect(x - 1, py, w + 2, 1.5, fill=peak_col))
    return "".join(o)


# ------------------------------------------------------------------ amber ramp
def h2_ramp(x, y):
    o = []
    for i, (c, name) in enumerate(((INK, "INK"), (SUB, "SUB"), (DIM, "DIM"),
                                   (HAIR, "HAIR"), (AMBER, "INDEX"), (RED, "ALERT"))):
        xx = x + i * 66
        o.append(rect(xx, y, 9, 9, fill=c))
        o.append(text(xx + 13, y + 8, name, 7, DIM, 400, ls=0.5))
    return "".join(o)


# ------------------------------------------------------------------ reticle
def reticle(cx, cy, r_out):
    """C5 — cardinal reticle triangles pointing inward at the hero dial."""
    o = []
    for a in (0, 90, 180, 270):
        ar = math.radians(a - 90)
        px, py = cx + (r_out + 7) * math.cos(ar), cy + (r_out + 7) * math.sin(ar)
        tx, ty = cx + (r_out + 1) * math.cos(ar), cy + (r_out + 1) * math.sin(ar)
        perp = math.radians(a)
        bx, by = 4 * math.cos(perp), 4 * math.sin(perp)
        o.append(poly([(px, py), (tx + bx, ty + by), (tx - bx, ty - by)], BRK, 0, BRK))
    return "".join(o)