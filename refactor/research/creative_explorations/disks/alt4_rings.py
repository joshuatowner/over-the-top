"""ALT 4 — Segmented radial ring gauges (CPU-dial instrument grammar)."""
from gen_disks import *

def _ring(s, cx, cy, r_out, r_in, d, tick_step, label_min, labeled):
    span_total = 360.0 - 2.0 * len(d["parts"])
    a = 0.0
    for p in d["parts"]:
        span = p["cap"] / d["cap"] * span_total
        a1 = a + span
        if is_unalloc(p):
            s += f'<path d="{sector(cx, cy, r_in, r_out, a + 1, a1 - 1)}" fill="url(#hatch)" stroke="{HAIR2}" stroke-width="1" stroke-dasharray="3 2"/>'
        else:
            s += f'<path d="{sector(cx, cy, r_in, r_out, a, a1)}" fill="{FREE}" stroke="{FREEBRD}" stroke-width="0.75"/>'
            f = pct(p) / 100.0
            if f > 0:
                fill = RED if is_crit(p) else INK
                s += f'<path d="{sector(cx, cy, r_in, r_in + (r_out - r_in) * f, a, a1)}" fill="{fill}"/>'
        if labeled and span >= label_min:
            mid = (a + a1) / 2
            x0, y0 = pol(cx, cy, r_out + 8, mid)
            x1, y1 = pol(cx, cy, r_out + 12, mid)
            xt, yt = pol(cx, cy, r_out + 16, mid)
            anchor = "start" if xt >= cx else "end"
            s += L(x0, y0, x1, y1, stroke=HAIR2, sw=1)
            label = (f'free {p["cap"]:,.0f} GiB' if is_unalloc(p)
                     else f'{p["nm"]} {pct(p):.0f}%')
            s += T(xt + (4 if anchor == "start" else -4), yt + 3, label,
                   size=9, fill=(RED if is_crit(p) else SUB), anchor=anchor)
        a = a1 + 2.0
    for t in range(0, 360, tick_step):
        x0, y0 = pol(cx, cy, r_out + (2 if labeled else 3), t)
        x1, y1 = pol(cx, cy, r_out + (5 if labeled else 6), t)
        s += L(x0, y0, x1, y1, stroke=(HAIR2 if t % (tick_step * 3) == 0 else HAIR), sw=1)
    return s

def build_strip():
    s = frame(40, 110, 950, 170, "SHALLOW STRIP · 950×170")
    for d, cx in zip(DISKS, (150, 430, 710)):
        s += T(cx, 132, d["name"], size=11.5, weight=700, anchor="middle")
        s = _ring(s, cx, 196, 50, 35, d, 6, 20, False)
        s += T(cx, 194, f'{d["pct"]:.0f}%', size=13, weight=700, anchor="middle",
               fill=(RED if d["pct"] >= CRIT else INK))
        s += T(cx, 206, "USED", size=7.5, fill=DIM, anchor="middle", ls=1)
        s += T(cx, 264, f'{d["type"]} · {d["cap"]:,.0f} GiB', size=9.5, fill=SUB, anchor="middle")
    return s

def build_panel():
    s = frame(40, 330, 950, 400, "TALL PANEL · 950×400")
    for d, cx in zip(DISKS, (210, 500, 800)):
        s = _ring(s, cx, 500, 100, 68, d, 5, 12, True)
        s += T(cx, 490, d["name"], size=13, weight=700, anchor="middle")
        s += T(cx, 512, f'{d["pct"]:.1f}%', size=19, weight=700, anchor="middle",
               fill=(RED if d["pct"] >= CRIT else INK))
        s += T(cx, 528, f'OF {d["cap"]:,.1f} GiB', size=8.5, fill=DIM, anchor="middle", ls=1)
        for j, p in enumerate(d["parts"]):
            y = 646 + j * 13
            if is_unalloc(p):
                fill, col = "url(#hatch)", DIM
            elif is_crit(p):
                fill, col = RED, RED
            else:
                fill, col = INK, SUB
            s += R(cx - 92, y - 7, 7, 7, fill=fill, stroke=FREEBRD, sw=0.75)
            s += T(cx - 80, y, f'{p["nm"]} {p["mnt"]} · {p["fs"]} · {p["cap"]:,.1f} GiB · {pct(p):.1f}%',
                   size=9, fill=col)
    return s
