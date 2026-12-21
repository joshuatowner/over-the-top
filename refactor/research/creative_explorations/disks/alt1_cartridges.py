"""ALT 1 — Proportional horizontal drive cartridges."""
from gen_disks import *

GAP = 2.0

def _bands(s, x, y, w, h, d, minw=2.0):
    n = len(d["parts"])
    inner = w - GAP * (n - 1)
    bx = x
    for p in d["parts"]:
        bw = max(p["cap"] / d["cap"] * inner, minw if p["cap"] > 0 else 0)
        if is_unalloc(p):
            s += R(bx, y, bw, h, fill="url(#hatch)", stroke=FREEBRD, sw=1)
        else:
            s += R(bx, y, bw, h, fill=FREE, stroke=FREEBRD, sw=1)
            uh = h * pct(p) / 100.0
            s += R(bx, y + h - uh, bw, uh, fill=(RED if is_crit(p) else INK))
            if is_crit(p):
                s += R(bx + 0.5, y + 0.5, bw - 1, h - 1, fill="none", stroke=RED, sw=1.5)
        bx += bw + GAP
    return s

def build_strip():
    s = frame(40, 110, 950, 170, "SHALLOW STRIP · 950×170")
    x = 56.0
    usable = 890.0
    for d in DISKS:
        w = d["cap"] / TOTAL_CAP * usable
        s += T(x, 134, d["name"], size=12, weight=700)
        s += T(x + w, 134, f'{d["cap"]:,.0f} GiB · {d["pct"]:.1f}%', size=10,
               fill=(RED if d["pct"] >= CRIT else SUB), anchor="end", weight=600)
        s += R(x + 0.5, 142.5, w, 88, fill="none", stroke=HAIR2, sw=1)
        s = _bands(s, x, 142, w, 88, d)
        bx = x
        for p in d["parts"]:
            bw = max(p["cap"] / d["cap"] * (w - GAP * (len(d["parts"]) - 1)), 2.0)
            if bw >= 34 and not is_unalloc(p):
                s += T(bx + bw / 2, 246, f'{p["nm"]} {pct(p):.0f}%', size=9,
                       fill=(RED if is_crit(p) else SUB), anchor="middle")
            bx += bw + GAP
        x += w + 14
    return s

def build_panel():
    s = frame(40, 330, 950, 400, "TALL PANEL · 950×400")
    k = 560.0 / 1863.0
    for i, d in enumerate(DISKS):
        r = 340 + i * 128
        s += T(56, r + 12, d["name"], size=12.5, weight=700)
        s += T(120, r + 12, f'{d["type"]} · {d["cap"]:,.1f} GiB', size=9.5, fill=SUB)
        s += T(282, r + 12, f'{d["pct"]:.1f}%', size=11, weight=700,
               fill=(RED if d["pct"] >= CRIT else INK), anchor="end")
        w = d["cap"] * k
        s += R(290.5, r + 18.5, w, 72, fill="none", stroke=HAIR2, sw=1)
        s = _bands(s, 290, r + 18, w, 72, d)
        lx = 290 + w + 16
        for j, p in enumerate(d["parts"]):
            y = r + 28 + j * 15
            if is_unalloc(p):
                fill, col = "url(#hatch)", DIM
            elif is_crit(p):
                fill, col = RED, RED
            else:
                fill, col = INK, SUB
            s += R(lx, y - 8, 8, 8, fill=fill, stroke=FREEBRD, sw=1)
            s += T(lx + 14, y, f'{p["nm"]} {p["mnt"]} · {pct(p):.0f}%', size=9.5, fill=col)
    return s
