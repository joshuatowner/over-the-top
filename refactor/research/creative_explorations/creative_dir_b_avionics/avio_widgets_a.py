#!/usr/bin/env python3
"""C5 widgets A — hero dial, telemetry tape, dotflow, hex glyph."""
from avio_lib import *
from avio_lib import _rnd

def hex_glyph(cx, cy, r, stroke, sw=2.5):
    return f'<polygon points="{hexpts(cx, cy, r)}" fill="none" stroke="{stroke}" stroke-width="{sw}"/>'

def hero_dial(cx, cy, R):
    s = ""; rnd = _rnd(7)
    for i in range(72):            # history ring — FULL contrast, as-is
        v = rnd()
        f = INK if v < 0.30 else ("#9a9a9a" if v < 0.60 else ("#4a4a4a" if v < 0.85 else "#6f6f6f"))
        s += f'<path d="{sector(cx, cy, R-16, R, i*5+0.8, (i+1)*5-0.8)}" fill="{f}"/>'
    for i in range(60):            # tick ring
        a = i * 6
        r0, r1 = (R-40, R-24) if i % 5 == 0 else (R-36, R-26)
        s += L(*pol(cx, cy, r0, a), *pol(cx, cy, r1, a),
               stroke=("#a9a9a9" if i % 5 == 0 else "#5c5c5c"), sw=1)
    for a0 in (15, 105, 195, 285):  # usage arc band
        s += f'<path d="{sector(cx, cy, R-72, R-46, a0, a0+65)}" fill="#e8e8e8"/>'
    s += f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{R-96}" fill="none" stroke="{HAIR2}" stroke-width="1"/>'
    s += f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{R-106}" fill="{PANEL}" stroke="{HAIR}" stroke-width="1"/>'
    for a in (20, 140, 260):
        px, py = pol(cx, cy, R-124, a)
        s += f'<circle cx="{px:.1f}" cy="{py:.1f}" r="1.6" fill="{RED}"/>'
    s += T(cx, cy + R*0.06, "66", R*0.17, INK, 700, anchor="middle")
    s += T(cx, cy + R*0.06 + R*0.11, "CPU", R*0.055, SUB, 600, anchor="middle", ls=2)
    for a in (0, 90, 180, 270):   # cardinal reticle triangles
        t = pol(cx, cy, R+10, a); b1 = pol(cx, cy, R+3, a-2.4); b2 = pol(cx, cy, R+3, a+2.4)
        s += f'<polygon points="{t[0]:.1f},{t[1]:.1f} {b1[0]:.1f},{b1[1]:.1f} {b2[0]:.1f},{b2[1]:.1f}" fill="{BRK}"/>'
    return s

def ghz_window(cx, cy, w, h, txt):
    s = R(cx-w/2, cy-h/2, w, h, fill=PANEL, stroke=HAIR2, sw=1)
    s += L(cx-w/2-6.5, cy+0.5, cx-w/2, cy+0.5, stroke=HAIR2, sw=1)
    s += L(cx+w/2, cy+0.5, cx+w/2+6.5, cy+0.5, stroke=HAIR2, sw=1)
    s += T(cx, cy+3.5, txt, 10, SUB, 400, anchor="middle", ls=0.5)
    return s

def vtape(x, y, w, h, vmax, frac, majors, minor, valstr):
    s = ""; ih = h - 16; y0, y1 = y + 8, y + 8 + ih
    v = 0
    while v <= vmax:               # scale ticks + major labels
        yy = y1 - (v / vmax) * ih
        mj = (v % majors == 0)
        s += L(x+2.5, yy+0.5, x+(10 if mj else 7)+0.5, yy+0.5,
               stroke=(HAIR2 if mj else HAIR), sw=1)
        if mj: s += T(x+13, yy+2.5, str(v), 7, DIM, 400)
        v += minor
    fw = w - 30 - 52
    s += R(x+30.5, y0+0.5, fw, ih, fill=WELL)
    fh = ih * frac
    s += R(x+30.5, y1-fh+0.5, fw, fh, fill=INK)
    yy = y1 - fh
    for k in range(4, int(fh), 4):  # segmented meter cuts
        s += L(x+30.5, y1-k+0.5, x+30.5+fw, y1-k+0.5, stroke=BG, sw=1)
    s += f'<polygon points="{x+30+fw+2:.1f},{yy:.1f} {x+30+fw+9:.1f},{yy-4.5:.1f} {x+30+fw+9:.1f},{yy+4.5:.1f}" fill="{INK}"/>'
    s += R(x+w-34.5, yy-8.5, 32, 17, fill=PANEL, stroke=HAIR2, sw=1)
    s += T(x+w-18.5, yy+3.5, valstr, 9, INK, 600, anchor="middle")
    return s

def dotflow(x, y, w, h, seed):
    p = 6; lanes = (w-10)//p; rows = (h-8)//p; rnd = _rnd(seed)
    raw = [rnd() for _ in range(lanes)]
    d = [0.12 + 0.72 * ((raw[max(i-1, 0)] + 2*raw[i] + raw[min(i+1, lanes-1)]) / 4)
         for i in range(lanes)]
    s = ""
    for c in range(0, lanes, 8):   # faint vertical column rules
        s += L(x+5+c*p-2.5, y+3.5, x+5+c*p-2.5, y+h-3.5, stroke="#2c2c2c", sw=1)
    for c in range(lanes):
        for r in range(rows):
            if rnd() < d[c]:
                v = rnd()
                f = INK if v < 0.45 else (SUB if v < 0.75 else DIM)
                s += f'<rect x="{x+5+c*p:.1f}" y="{y+4+r*p:.1f}" width="1.8" height="1.8" fill="{f}"/>'
    return s
