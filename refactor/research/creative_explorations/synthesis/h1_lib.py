#!/usr/bin/env python3
"""Hybrid 1 (C10) — shared tokens + chrome primitives.

Tokens are the canonical HUD DNA ramp used across C2/C4 (unchanged):
BG #242424 + 50px DOT #2f2f2f lattice, INK/SUB/DIM ink ramp, HAIR/HAIR2
rules, BRK drafting brackets, RED #c40606 alert-only, FILLHI usage fill,
FILLDK free cells, hatch = 45deg #3a3a3a on #2b2b2b.
"""
import math

BG     = "#242424"
DOT    = "#2f2f2f"
INK    = "#f2f2f2"
INK2   = "#e8e8e8"
SUB    = "#a9a9a9"
DIM    = "#707070"
HAIR   = "#3d3d3d"
HAIR2  = "#4d4d4d"
BEZEL  = "#333333"
BRK    = "#b5b5b5"
LEAD   = "#5c5c5c"
RED    = "#c40606"
REDDK  = "#7a1414"
FILLHI = "#d6d6d6"
FILLDK = "#2b2b2b"
WELL   = "#1f1f1f"
HATCHL = "#3a3a3a"
OKHEX  = "#e8e8e8"
FONT   = "Exo"


def esc(s):
    return (s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;"))


def line(x0, y0, x1, y1, stroke=HAIR, w=1.0, dash=None, op=None):
    a = f' stroke-dasharray="{dash}"' if dash else ""
    o = f' opacity="{op}"' if op is not None else ""
    return (f'<line x1="{x0}" y1="{y0}" x2="{x1}" y2="{y1}" '
            f'stroke="{stroke}" stroke-width="{w}"{a}{o}/>')


def rect(x, y, w, h, fill="none", stroke=None, sw=1.0, dash=None):
    f = f' fill="{fill}"' if fill else ' fill="none"'
    s = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ' stroke="none"'
    d = f' stroke-dasharray="{dash}"' if dash else ""
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}"{f}{s}{d}/>')


def text(x, y, s, size=10, fill=INK, weight=400, anchor="start", ls=None, op=None):
    l = f' letter-spacing="{ls}"' if ls else ""
    o = f' opacity="{op}"' if op is not None else ""
    return (f'<text x="{x}" y="{y}" font-family="{FONT}" font-size="{size}" '
            f'font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{l}{o}>'
            f'{esc(s)}</text>')


def poly(pts, stroke, sw=1.0, fill="none"):
    p = " ".join(f"{x:.2f},{y:.2f}" for x, y in pts)
    return f'<polygon points="{p}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"/>'


def lattice(x0, y0, x1, y1, step=50):
    """50px dot lattice, 1.6px dots on lattice intersections."""
    out = []
    y = y0
    while y <= y1:
        x = x0
        while x <= x1:
            out.append(f'<rect x="{x-0.8}" y="{y-0.8}" width="1.6" height="1.6" fill="{DOT}"/>')
            x += step
        y += step
    return "".join(out)


def sheet_frame(w, h, inset=12.5):
    """1px sheet frame + corner registration crosses (C4 chrome)."""
    x0, y0, x1, y1 = inset, inset, w - inset, h - inset
    o = [rect(x0, y0, x1 - x0, y1 - y0, stroke=HAIR)]
    for cx, cy in ((x0, y0), (x1, y0), (x0, y1), (x1, y1)):
        o.append(line(cx - 6, cy, cx + 6, cy, LEAD))
        o.append(line(cx, cy - 6, cx, cy + 6, LEAD))
    return "".join(o)


def brackets(x0, y0, x1, y1, arm=14, stroke=BRK, w=2.0):
    """C2 grammar 01 — drafting corner brackets, zero fill."""
    o = []
    for cx, cy, sx, sy in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1), (x1, y1, -1, -1)):
        o.append(line(cx, cy, cx + sx * arm, cy, stroke, w))
        o.append(line(cx, cy, cx, cy + sy * arm, stroke, w))
    return "".join(o)


def bezel(x0, y0, x1, y1):
    """C2 grammar 05 — micro-bezel hairline, lattice stays visible inside."""
    return rect(x0 + 0.5, y0 + 0.5, x1 - x0 - 1, y1 - y0 - 1, stroke=BEZEL)


def tag_rule(x0, x1, y, left, right=None, sub=None, tag_fill=INK, rfill=SUB):
    """C2 grammar 02 — name (+live value) riding a top hairline."""
    o = [text(x0, y - 5, left, 10.5, tag_fill, 700, ls=1.5)]
    if sub:
        w = len(left) * 7.8
        o.append(text(x0 + w + 10, y - 5, sub, 8.5, DIM, 400, ls=0.5))
    if right:
        o.append(text(x1, y - 5, right, 9.5, rfill, 400, anchor="end"))
    o.append(line(x0, y + 0.5, x1, y + 0.5, HAIR2))
    return "".join(o)


def hex_pts(cx, cy, r):
    """Pointy-top hexagon vertices."""
    return [(cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a)))
            for a in (90, 150, 210, 270, 330, 30)]


def hex_glyph(cx, cy, r, stroke, label=None, sw=2.5, lab_fill=None, lab_size=None):
    """Non-negotiable #4: crisp 2.5px stroked hex, red ERR / white-gray OK."""
    o = [poly(hex_pts(cx, cy, r), stroke, sw)]
    if label:
        o.append(text(cx, cy + (lab_size or 10) * 0.35, label, lab_size or 10,
                      lab_fill or stroke, 700, anchor="middle", ls=0.5))
    return "".join(o)


def led_bar(x, y_top, y_bot, w, frac, seed_rng, peak=None, seg=4, gap=2):
    """C6 rack — vertical LED segment column with peak-hold tick."""
    h = y_bot - y_top
    n = int(h / (seg + gap))
    lit = int(round(max(0.0, min(1.0, frac)) * n))
    o = []
    for i in range(n):
        yy = y_bot - (i + 1) * (seg + gap) + gap
        if i < lit:
            o.append(rect(x, yy, w, seg, fill=INK2))
        else:
            o.append(rect(x, yy, w, seg, fill=FILLDK))
    if peak is not None:
        pi = int(round(max(0.0, min(1.0, peak)) * n))
        pi = min(n - 1, max(lit, pi))
        py = y_bot - (pi + 1) * (seg + gap) + gap - 1.5
        o.append(rect(x - 1, py, w + 2, 1.5, fill=SUB))
    return "".join(o)


def lcd(x, y, w, h, label, value, vsize=10.5):
    """C6 rack — framed LCD readout window (#202020 well, hairline bezel)."""
    o = [rect(x, y, w, h, fill="#202020", stroke=HAIR),
         text(x + 6, y + 9, label, 6.5, DIM, 700, ls=1)]
    o.append(text(x + 6, y + h - 4, value, vsize, INK, 500))
    return "".join(o)


def chip(x, y, label, stroke=RED, tfill=RED):
    return rect(x, y, 34, 13, stroke=stroke) + text(x + 17, y + 9.5, label, 8, tfill, 700,
                                                    anchor="middle", ls=0.5)


def hatch_defs():
    return ('<defs><pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" '
            f'patternTransform="rotate(45)"><rect width="6" height="6" fill="{FILLDK}"/>'
            f'<line x1="0" y1="0" x2="0" y2="6" stroke="{HATCHL}" stroke-width="2"/></pattern></defs>')


def ink_ramp(x, y):
    o = []
    for i, (c, name) in enumerate(((INK, "INK"), (SUB, "SUB"), (DIM, "DIM"),
                                   (HAIR, "HAIR"), (RED, "ALERT"))):
        xx = x + i * 62
        o.append(rect(xx, y, 9, 9, fill=c))
        o.append(text(xx + 13, y + 8, name, 7, DIM, 400, ls=0.5))
    return "".join(o)
