"""ALT 3 — Marimekko / split-capacity mosaic bar with grouped ledger."""
from gen_disks import *

K = 882.0 / 3282.7  # column width per GiB (same in both views)
GUT = 18.0          # disk gutter
IGAP = 2.0          # inner column gap

def _columns():
    """Yield (disk, part, x, w) for the shared horizontal layout."""
    x = 56.0
    for d in DISKS:
        gx = x
        for p in d["parts"]:
            w = max(p["cap"] * K, 2.0)
            yield d, p, x, w
            x += w + IGAP
        x = gx + sum(max(p["cap"] * K, 2.0) for p in d["parts"]) + IGAP * (len(d["parts"]) - 1) + GUT

def build_strip():
    s = frame(40, 110, 950, 170, "SHALLOW STRIP · 950×170")
    seen = set()
    for d, p, x, w in _columns():
        if d["name"] in seen:
            continue
        seen.add(d["name"])
        gx = x
        gw = sum(max(q["cap"] * K, 2.0) for q in d["parts"]) + IGAP * (len(d["parts"]) - 1)
        s += T(gx, 136, d["name"], size=10.5, weight=700)
        s += T(gx + gw, 136, f'{d["pct"]:.1f}%', size=10, anchor="end", weight=700,
               fill=(RED if d["pct"] >= CRIT else SUB))
        s += L(gx, 141.5, gx + gw, 141.5, stroke=HAIR2, sw=1)
        s += L(gx, 141.5, gx, 145.5, stroke=HAIR2, sw=1)
        s += L(gx + gw, 141.5, gx + gw, 145.5, stroke=HAIR2, sw=1)
    for d, p, x, w in _columns():
        if is_unalloc(p):
            s += R(x, 150, w, 90, fill="url(#hatch)", stroke=FREEBRD, sw=1)
        else:
            s += R(x, 150, w, 90, fill=FREE, stroke=FREEBRD, sw=1)
            uh = 90 * pct(p) / 100.0
            s += R(x, 240 - uh, w, uh, fill=(RED if is_crit(p) else INK))
            if w >= 26:
                s += T(x + w / 2, 256, f'{p["nm"]} {pct(p):.0f}%', size=8.5,
                       fill=(RED if is_crit(p) else SUB), anchor="middle")
    return s

def build_panel():
    s = frame(40, 330, 950, 400, "TALL PANEL · 950×400")
    for d, p, x, w in _columns():
        if not is_unalloc(p) and w >= 22:
            s += T(x + w / 2, 382, f'{pct(p):.1f}%', size=9.5, anchor="middle",
                   fill=(RED if is_crit(p) else SUB), weight=600 if is_crit(p) else 400)
    seen = set()
    for d, p, x, w in _columns():
        if d["name"] in seen:
            continue
        seen.add(d["name"])
        gx = x
        gw = sum(max(q["cap"] * K, 2.0) for q in d["parts"]) + IGAP * (len(d["parts"]) - 1)
        s += L(gx, 622.5, gx + gw, 622.5, stroke=HAIR2, sw=1)
        s += T(gx, 638, d["name"], size=10.5, weight=700)
        s += T(gx + gw, 638, f'{d["cap"]:,.1f} GiB · {d["type"]}', size=9.5, fill=SUB, anchor="end")
    for d, p, x, w in _columns():
        if is_unalloc(p):
            s += R(x, 390, w, 210, fill="url(#hatch)", stroke=FREEBRD, sw=1)
        else:
            s += R(x, 390, w, 210, fill=FREE, stroke=FREEBRD, sw=1)
            uh = 210 * pct(p) / 100.0
            s += R(x, 600 - uh, w, uh, fill=(RED if is_crit(p) else INK))
            if w >= 18:
                s += T(x + w / 2, 616, p["nm"], size=8.5, fill=SUB, anchor="middle")
    s += T(56, 664, "GROUPED LEDGER", size=9.5, fill=DIM, weight=600, ls=1.5)
    s += L(56.5, 670.5, 974, 670.5, stroke=HAIR, sw=1)
    y = 684
    for d in DISKS:
        parts = "  ·  ".join(f'{p["nm"]} {p["cap"]:,.0f}→{p["used"]:,.0f} ({pct(p):.0f}%)'
                             for p in d["parts"] if not is_unalloc(p))
        un = [p for p in d["parts"] if is_unalloc(p)]
        if un:
            parts += f'  ·  free {un[0]["cap"]:,.0f}'
        s += T(56, y, d["name"], size=10, weight=700)
        s += T(170, y, parts, size=9.5, fill=SUB)
        y += 15
    return s
