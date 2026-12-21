#!/usr/bin/env python3
"""C5 shared tokens + SVG primitives (Over-the-Top v2 creative explorations)."""
import math

BG = "#242424"; DOT = "#2f2f2f"; INK = "#f2f2f2"; SUB = "#a9a9a9"; DIM = "#707070"
HAIR = "#3d3d3d"; HAIR2 = "#4d4d4d"; BEZEL = "#333333"; BRK = "#b5b5b5"
RED = "#c40606"; PANEL = "#1f1f1f"; WELL = "#2b2b2b"; ROWLN = "#2e2e2e"
FONT = "Exo, sans-serif"

def esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

def tw(t, size, ls=0.0):
    return len(t) * (0.62 * size + ls)

def T(x, y, txt, size=11, fill=INK, weight=400, anchor="start", ls=0, op=1):
    e = f' letter-spacing="{ls}"' if ls else ""
    e += f' opacity="{op}"' if op != 1 else ""
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-family="{FONT}" font-size="{size}" '
            f'font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{e}>{esc(txt)}</text>')

def R(x, y, w, h, fill="none", stroke=None, sw=1, dash=None, op=1):
    a = f' fill="{fill}"' if fill != "none" else ' fill="none"'
    if stroke: a += f' stroke="{stroke}" stroke-width="{sw}"'
    if dash: a += f' stroke-dasharray="{dash}"'
    if op != 1: a += f' opacity="{op}"'
    return f'<rect x="{x:.1f}" y="{y:.1f}" width="{max(w,0):.1f}" height="{max(h,0):.1f}"{a}/>'

def L(x1, y1, x2, y2, stroke=HAIR, sw=1, dash=None):
    d = f' stroke-dasharray="{dash}"' if dash else ""
    return (f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
            f'stroke="{stroke}" stroke-width="{sw}"{d}/>')

def pol(cx, cy, r, a):
    rad = math.radians(a - 90)
    return cx + r * math.cos(rad), cy + r * math.sin(rad)

def sector(cx, cy, r0, r1, a0, a1):
    lg = 1 if (a1 - a0) > 180 else 0
    x0, y0 = pol(cx, cy, r1, a0); x1, y1 = pol(cx, cy, r1, a1)
    x2, y2 = pol(cx, cy, r0, a1); x3, y3 = pol(cx, cy, r0, a0)
    return (f"M{x0:.2f} {y0:.2f} A{r1:.2f} {r1:.2f} 0 {lg} 1 {x1:.2f} {y1:.2f} "
            f"L{x2:.2f} {y2:.2f} A{r0:.2f} {r0:.2f} 0 {lg} 0 {x3:.2f} {y3:.2f} Z")

def hexpts(cx, cy, r):
    return " ".join(f"{pol(cx, cy, r, 60*i)[0]:.1f},{pol(cx, cy, r, 60*i)[1]:.1f}"
                    for i in range(6))

def _rnd(seed):
    st = [seed]
    def nxt():
        st[0] = (st[0] * 1103515245 + 12345) % 2147483648
        return st[0] / 2147483648.0
    return nxt

def DEFS():
    return ('<defs><pattern id="dots" width="50" height="50" patternUnits="userSpaceOnUse">'
            f'<rect x="24.2" y="24.2" width="1.6" height="1.6" fill="{DOT}"/></pattern>'
            '<pattern id="hatch" width="5" height="5" patternUnits="userSpaceOnUse" '
            'patternTransform="rotate(45)">'
            f'<line x1="0" y1="0" x2="0" y2="5" stroke="#3a3a3a" stroke-width="1.2"/></pattern>'
            '</defs>')

def sheet(w, h, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" '
            f'viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="{BG}"/>'
            + DEFS() + f'<rect width="{w}" height="{h}" fill="url(#dots)"/>'
            + body + "</svg>")
