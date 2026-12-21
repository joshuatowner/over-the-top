#!/usr/bin/env python3
"""C2 — Section Framing Grammar Study.

Emits framing_comparison.svg (1800x1200): five distinct framing grammars
applied to the IDENTICAL mini-cluster (CPU dial / Memory matrix / Ping-Web
probes / Processes ledger) on the #242424 50px dot lattice.

Shared HUD tokens match the rest of the exploration queue: monochrome ink
ramp, #c40606 alert, 2.5px stroked probe hexes, full-contrast CPU dial ring.
"""
import math

# ---------------------------------------------------------------- tokens
BG      = "#242424"
DOT     = "#2f2f2f"
INK     = "#f2f2f2"
SUB     = "#a9a9a9"
DIM     = "#707070"
HAIR    = "#3d3d3d"
HAIR2   = "#4d4d4d"
BEZEL   = "#333333"
BRK     = "#b5b5b5"
XHAIR   = "#9a9a9a"
RED     = "#c40606"
FONT    = "Exo, sans-serif"

W, H = 1800, 1200

# ---------------------------------------------------------------- helpers
def esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

def tw(t, size, ls=0.0):
    """Conservative width estimate for Exo (caps/digits ~0.62em)."""
    return len(t) * (0.62 * size + ls)

def T(x, y, txt, size=11, fill=INK, weight=400, anchor="start", ls=0, op=1):
    extra = f' letter-spacing="{ls}"' if ls else ""
    extra += f' opacity="{op}"' if op != 1 else ""
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-family="{FONT}" font-size="{size}" '
            f'font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{extra}>{esc(txt)}</text>')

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
    large = 1 if (a1 - a0) > 180 else 0
    x0, y0 = pol(cx, cy, r1, a0); x1, y1 = pol(cx, cy, r1, a1)
    x2, y2 = pol(cx, cy, r0, a1); x3, y3 = pol(cx, cy, r0, a0)
    return (f"M{x0:.2f} {y0:.2f} A{r1:.2f} {r1:.2f} 0 {large} 1 {x1:.2f} {y1:.2f} "
            f"L{x2:.2f} {y2:.2f} A{r0:.2f} {r0:.2f} 0 {large} 0 {x3:.2f} {y3:.2f} Z")

def hexpts(cx, cy, r):
    return " ".join(f"{pol(cx, cy, r, 60 * i)[0]:.1f},{pol(cx, cy, r, 60 * i)[1]:.1f}"
                    for i in range(6))

def _rnd(seed):
    st = [seed]
    def nxt():
        st[0] = (st[0] * 1103515245 + 12345) % 2147483648
        return st[0] / 2147483648.0
    return nxt

def DEFS():
    return f'''<defs>
<pattern id="dots" width="50" height="50" patternUnits="userSpaceOnUse">
  <rect x="24.2" y="24.2" width="1.6" height="1.6" fill="{DOT}"/>
</pattern>
</defs>'''
# ---------------------------------------------------------------- shared cluster content
def cpu_dial(x, y, w, h):
    cx = x + w / 2.0
    cy = y + 18 + 78
    s = ""
    rnd = _rnd(7)
    for i in range(72):                      # outer history ring — FULL contrast
        v = rnd()
        f = INK if v < 0.30 else ("#9a9a9a" if v < 0.60 else ("#4a4a4a" if v < 0.85 else "#6f6f6f"))
        s += f'<path d="{sector(cx, cy, 66, 78, i * 5 + 0.8, (i + 1) * 5 - 0.8)}" fill="{f}"/>'
    for i in range(60):                      # tick ring
        a = i * 6
        x0, y0 = pol(cx, cy, 56, a); x1, y1 = pol(cx, cy, 62, a)
        s += L(x0, y0, x1, y1, stroke=("#a9a9a9" if i % 5 == 0 else "#5c5c5c"), sw=1)
    for a0 in (15, 105, 195, 285):           # usage arc band
        s += f'<path d="{sector(cx, cy, 38, 52, a0, a0 + 65)}" fill="#e8e8e8"/>'
    s += f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="32" fill="none" stroke="{HAIR2}" stroke-width="1"/>'
    s += f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="26" fill="#1f1f1f" stroke="{HAIR}" stroke-width="1"/>'
    for a in (20, 140, 260):
        px, py = pol(cx, cy, 19, a)
        s += f'<circle cx="{px:.1f}" cy="{py:.1f}" r="1.3" fill="{RED}"/>'
    s += T(cx, cy + 3, "66", 22, INK, 700, anchor="middle")
    s += T(cx, cy + 15, "CPU", 7.5, SUB, 600, anchor="middle", ls=2)
    s += T(cx, cy + 94, "1.97 GHz / 3.60 GHz", 9.5, SUB, 400, anchor="middle", ls=0.5)
    return s

def memory(x, y, w, h, labeled=True):
    s = ""
    if labeled:  # hairline-tag grammar carries the name+value on the rule instead
        s += T(x + 10, y + 22, "MEMORY", 10, INK, 600, ls=1.6)
        s += T(x + w - 10, y + 22, "9.01 / 16.0 GiB", 9.5, SUB, 400, anchor="end")
    rnd = _rnd(42)
    cols, rows, cell, gap = 27, 9, 6.5, 2.0
    x0, y0 = x + 10, y + 34
    for r in range(rows):
        for c in range(cols):
            v = rnd()
            f = "#313131" if v < 0.50 else ("#5c5c5c" if v < 0.72 else ("#a9a9a9" if v < 0.90 else "#f2f2f2"))
            s += R(x0 + c * (cell + gap), y0 + r * (cell + gap), cell, cell, fill=f)
    yb = y0 + rows * (cell + gap) + 6
    s += L(x + 10, yb + 8.5, x + w - 10, yb + 8.5, stroke=HAIR, sw=1)
    s += T(x + 10, yb + 24, "USED 56%", 9, DIM, 600, ls=1)
    s += R(x + 64, yb + 16, 100, 5, fill="#2b2b2b")
    s += R(x + 64, yb + 16, 56, 5, fill="#d6d6d6")
    s += T(x + w - 10, yb + 24, "AVAIL 7.0 GiB", 9, DIM, 400, anchor="end")
    s += T(x + 10, yb + 42, "SWAP 0.9 / 8.0 GiB · CACHE 2.1 GiB", 8.5, DIM)
    return s

def probes(x, y, w, h):
    cx1, cx2 = x + 70, x + w - 70
    cy = y + 102
    s = T(cx1, y + 26, "PING", 10, INK, 600, anchor="middle", ls=1.6)
    s += T(cx1, y + 40, "8.8.8.8", 8.5, DIM, anchor="middle")
    s += T(cx2, y + 26, "WEB", 10, INK, 600, anchor="middle", ls=1.6)
    s += T(cx2, y + 40, "google.com", 8.5, DIM, anchor="middle")
    s += f'<polygon points="{hexpts(cx1, cy, 26)}" fill="none" stroke="{RED}" stroke-width="2.5"/>'
    s += T(cx1, cy + 4, "ERR", 9.5, RED, 700, anchor="middle", ls=1.5)
    s += f'<polygon points="{hexpts(cx2, cy, 26)}" fill="none" stroke="#e8e8e8" stroke-width="2.5"/>'
    s += T(cx2, cy + 2, "53", 12, INK, 700, anchor="middle")
    s += T(cx2, cy + 12, "MS", 7, DIM, 600, anchor="middle", ls=1)
    s += T(cx1, y + h - 16, "LOSS 0.0%", 8.5, DIM, anchor="middle", ls=0.8)
    s += T(cx2, y + h - 16, "JITTER 2 MS", 8.5, DIM, anchor="middle", ls=0.8)
    return s

PROC_ROWS = [("cargo", "88.00", "320.0 MiB"), ("chrome", "28.50", "1.01 GiB"),
             ("rust-analyzer", "24.50", "512.0 MiB"), ("node", "15.50", "275.0 MiB"),
             ("webstorm", "12.75", "980.0 MiB"), ("Xorg", "8.25", "180.0 MiB")]

def processes(x, y, w, h):
    s = T(x + 10, y + 22, "PROCESS", 9.5, INK, 600, ls=1.4)
    s += T(x + w - 64, y + 22, "CPU", 9.5, DIM, 600, anchor="end", ls=1)
    s += T(x + w - 10, y + 22, "MEM", 9.5, DIM, 600, anchor="end", ls=1)
    yy = y + 40
    for nm, c, m in PROC_ROWS:
        s += L(x + 10, yy + 6.5, x + w - 10, yy + 6.5, stroke="#2e2e2e", sw=1)
        s += T(x + 10, yy, nm, 10, INK)
        s += T(x + w - 64, yy, c, 10, SUB, anchor="end")
        s += T(x + w - 10, yy, m, 10, DIM, anchor="end")
        yy += 20
    return s

CLUSTER = [
    ("CPU", "66% · 1.97 GHz", "01/CPU", cpu_dial),
    ("MEMORY", "9.01 / 16.0 GiB", "02/MEM", memory),
    ("PROBES", "ERR · 53 MS", "03/PROBE", probes),
    ("PROCESSES", "TOP 6 BY CPU", "04/PROC", processes),
]

# ---------------------------------------------------------------- framing grammars
def f_brackets(x, y, w, h):
    a = 14
    s = ""
    for px, py, dx, dy in [(x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)]:
        s += L(px, py, px + dx * a, py, stroke=BRK, sw=2)
        s += L(px, py, px, py + dy * a, stroke=BRK, sw=2)
    return s

def f_hairtag(x, y, w, h, label, value):
    yy = y + 0.5
    lab_x = x + 10
    val_end = x + w - 10
    val_x = val_end - tw(value, 9.5, 0.5)
    lab_end = lab_x + tw(label, 9.5, 1.2)
    s = L(x, yy, x + 6, yy, stroke=HAIR2, sw=1)
    s += T(lab_x, yy + 3.5, label, 9.5, SUB, 600, ls=1.2)
    seg0, seg1 = lab_end + 8, val_x - 8
    if seg1 > seg0:
        s += L(seg0, yy, seg1, yy, stroke=HAIR2, sw=1)
    s += T(val_x, yy + 3.5, value, 9.5, SUB, 400, ls=0.5)
    s += L(x + w - 6, yy, x + w, yy, stroke=HAIR2, sw=1)
    return s

def f_rail(x, y, w, h, code):
    s = R(x, y + 2, 2, h - 4, fill=BRK)
    s += (f'<text transform="translate({x - 5:.1f} {y + h / 2:.1f}) rotate(-90)" '
          f'font-family="{FONT}" font-size="8.5" font-weight="600" fill="{DIM}" '
          f'letter-spacing="1.2" text-anchor="middle">{esc(code)}</text>')
    return s

def f_cross(x, y, w, h):
    a = 6
    s = ""
    for px, py in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]:
        s += L(px - a, py, px + a, py, stroke=XHAIR, sw=1)
        s += L(px, py - a, px, py + a, stroke=XHAIR, sw=1)
    mx, my = x + w / 2, y + h / 2
    s += L(mx - 4, y, mx + 4, y, stroke=XHAIR, sw=1)
    s += L(mx - 4, y + h, mx + 4, y + h, stroke=XHAIR, sw=1)
    s += L(x, my - 4, x, my + 4, stroke=XHAIR, sw=1)
    s += L(x + w, my - 4, x + w, my + 4, stroke=XHAIR, sw=1)
    return s

def f_bezel(x, y, w, h):
    return R(x + 0.5, y + 0.5, w - 1, h - 1, stroke=BEZEL, sw=1)

FRAME = [f_brackets, None, f_rail, f_cross, f_bezel]

GRAMMARS = [
    ("01", "DRAFTING CORNER BRACKETS", "2px L-brackets pin each corner — zero fill, lattice fully visible."),
    ("02", "TOP HAIRLINE + INLINE TAG", "Section name and live value ride the top hairline — ledger-style."),
    ("03", "LEFT COORDINATE INDEX RAIL", "2px rail + rotated index code anchor the left edge — rack feel."),
    ("04", "BLUEPRINT CROSSHAIRS & TICKS", "Registration crosses + dashed sector rules — drafting precision."),
    ("05", "MICRO-BEZEL HAIRLINE", "1px #333 bezel, no fill — the section reads as a cut in the lattice."),
]

PW, PH = 552, 505
XS = [40, 624, 1208]
ROW_Y = [120, 648]

def panel(gi, gx, gy):
    no, name, cap = GRAMMARS[gi]
    s = T(gx, gy + 24, no, 13, INK, 700, ls=1)
    s += T(gx + 24, gy + 24, "/", 13, DIM)
    s += T(gx + 34, gy + 24, name, 13, INK, 700, ls=1)
    s += T(gx, gy + 40, cap, 9.5, DIM)
    cx0, cy0 = gx + 14, gy + 50
    cw, ch = PW - 28, PH - 62
    sw_, sh = (cw - 13) / 2, (ch - 13) / 2
    boxes = [(cx0, cy0), (cx0 + sw_ + 13, cy0), (cx0, cy0 + sh + 13), (cx0 + sw_ + 13, cy0 + sh + 13)]
    if gi == 3:
        s += L(cx0 + sw_ + 6.5, cy0, cx0 + sw_ + 6.5, cy0 + ch, stroke=HAIR2, sw=1, dash="2,4")
        s += L(cx0, cy0 + sh + 6.5, cx0 + cw, cy0 + sh + 6.5, stroke=HAIR2, sw=1, dash="2,4")
    for (bx, by), (label, value, code, fn) in zip(boxes, CLUSTER):
        if fn is memory:
            s += fn(bx, by, sw_, sh, labeled=(gi != 1))
        else:
            s += fn(bx, by, sw_, sh)
        if gi == 0:
            s += f_brackets(bx, by, sw_, sh)
        elif gi == 1:
            s += f_hairtag(bx, by, sw_, sh, label, value)
        elif gi == 2:
            s += f_rail(bx, by, sw_, sh, code)
        elif gi == 3:
            s += f_cross(bx, by, sw_, sh)
        else:
            s += f_bezel(bx, by, sw_, sh)
    return s

def notes(gx, gy):
    s = T(gx, gy + 24, "EVALUATION", 13, INK, 700, ls=1)
    s += T(gx + 104, gy + 24, "READ-OUT", 13, DIM, 600, ls=1)
    s += T(gx, gy + 40, "Identical cluster in all five frames; ratings on four axes.", 9.5, DIM)
    cols = [("CALM", gx + 250), ("LATTICE", gx + 340), ("ASPECT", gx + 430), ("INK", gx + 500)]
    for lbl, cx in cols:
        s += T(cx, gy + 76, lbl, 9, DIM, 600, anchor="middle", ls=1)
    rates = [("01 BRACKETS", ["MED", "HIGH", "HIGH", "HIGH"]),
             ("02 HAIRLINE+TAG", ["HIGH", "MED", "HIGH", "HIGH"]),
             ("03 INDEX RAIL", ["MED", "HIGH", "MED", "HIGH"]),
             ("04 CROSSHAIRS", ["LOW", "MED", "MED", "MED"]),
             ("05 MICRO-BEZEL", ["HIGH", "HIGH", "HIGH", "MED"])]
    y = gy + 100
    for nm, vals in rates:
        s += T(gx, y, nm, 10, INK, 600)
        for (lbl, cx), v in zip(cols, vals):
            f = INK if v == "HIGH" else (SUB if v == "MED" else DIM)
            s += T(cx, y, v, 10, f, 600 if v == "HIGH" else 400, anchor="middle")
        y += 26
    s += L(gx, y + 2.5, gx + PW, y + 2.5, stroke=HAIR, sw=1)
    s += T(gx, y + 26, "SHEET VERDICT", 10, INK, 700, ls=1.6)
    yy = y + 48
    for b in ["Brackets + hairline-tag are the calmest lattice-safe pair.",
              "Rail suits ledger-like sections; crosshairs stay diagnostic.",
              "Bezel reads as a cut in the lattice — strongest at 1:1.",
              "Production: snap section rects to the 50px lattice."]:
        s += T(gx, yy, "·", 10, DIM)
        s += T(gx + 12, yy, b, 10, SUB)
        yy += 18
    return s

def header():
    s = T(40, 60, "C2", 15, RED, 700, ls=2)
    s += T(86, 60, "SECTION FRAMING GRAMMAR", 24, INK, 700, ls=1)
    s += T(40, 84, "Five ways to identify a dashboard section on the #242424 dot lattice — precision instruments, not SaaS cards.", 11, SUB)
    s += T(1760, 56, "OVER-THE-TOP v2 · CREATIVE EXPLORATIONS", 10, DIM, 600, anchor="end", ls=1.6)
    s += T(1760, 78, "50PX LATTICE · MONOCHROME INK · #C40606 ALERT", 9.5, DIM, 400, anchor="end", ls=1)
    s += L(40.5, 100.5, 1760, 100.5, stroke=HAIR, sw=1)
    return s

def footer():
    s = L(40.5, 1160.5, 1760, 1160.5, stroke=HAIR, sw=1)
    x = 40
    s += T(x, 1182, "INK RAMP", 9, DIM, 600, ls=1.4)
    x += 78
    for c, lbl in [(INK, "INK"), (SUB, "SUB"), (DIM, "DIM"), (HAIR, "HAIR"), (RED, "ALERT")]:
        s += R(x, 1173, 12, 10, fill=c)
        s += T(x + 18, 1182, lbl, 9, SUB, 600, ls=1)
        x += 18 + tw(lbl, 9, 1) + 26
    s += T(1760, 1182, "PROBE HEX 2.5PX STROKE · ERR #C40606 / OK #E8E8E8 · LATTICE DOTS #2F2F2F @ 50PX",
           9, DIM, 400, anchor="end", ls=0.8)
    return s

def main():
    s = f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">'
    s += f'<rect width="{W}" height="{H}" fill="{BG}"/>'
    s += DEFS()
    s += f'<rect width="{W}" height="{H}" fill="url(#dots)"/>'
    s += header()
    s += panel(0, XS[0], ROW_Y[0]) + panel(1, XS[1], ROW_Y[0]) + panel(2, XS[2], ROW_Y[0])
    s += panel(3, XS[0], ROW_Y[1]) + panel(4, XS[1], ROW_Y[1])
    s += notes(XS[2], ROW_Y[1])
    s += footer()
    s += "</svg>"
    with open("framing_comparison.svg", "w") as f:
        f.write(s)
    print("wrote framing_comparison.svg")

if __name__ == "__main__":
    main()
