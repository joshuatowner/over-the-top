"""ALT 2 — Drive-bay wafer tiles (fixed-grid block matrices, 8 GiB cells)."""
from gen_disks import *

COLS = {"nvme0n1": 12, "sdb": 24, "sda": 6}
ROWS = 10

def _split_cols(d, cols):
    """Every real region gets >=1 column; surplus/deficit taken from/given
    to the largest capacity so the partition ratio stays sane."""
    out = [max(1, int(round(p["cap"] / d["cap"] * cols))) if p["cap"] > 0 else 0
           for p in d["parts"]]
    while sum(out) > cols:
        i = max(range(len(out)), key=lambda k: d["parts"][k]["cap"] if out[k] > 1 else -1)
        out[i] -= 1
    while sum(out) < cols:
        i = max(range(len(out)), key=lambda k: d["parts"][k]["cap"])
        out[i] += 1
    return out

def _matrix(s, x, y, d, pitch, cell):
    cols = COLS[d["name"]]
    w = cols * pitch - (pitch - cell)
    h = ROWS * pitch - (pitch - cell)
    counts = _split_cols(d, cols)
    s += R(x - 4.5, y - 4.5, w + 9, h + 9, fill="none", stroke=HAIR, sw=1)
    bx = x
    bounds = []
    for cnt, p in zip(counts, d["parts"]):
        rows_used = 0 if is_unalloc(p) else int(round(pct(p) / 100.0 * ROWS))
        for c in range(cnt):
            for t in range(ROWS):
                cx = bx + c * pitch
                cy = y + t * pitch
                if is_unalloc(p):
                    s += R(cx, cy, cell, cell, fill="url(#hatch)", stroke=FREEBRD, sw=0.75)
                elif ROWS - 1 - t < rows_used:
                    s += R(cx, cy, cell, cell, fill=(RED if is_crit(p) else INK))
                else:
                    s += R(cx, cy, cell, cell, fill=FREE, stroke=FREEBRD, sw=0.75)
        if cnt:
            bounds.append(bx + cnt * pitch - (pitch - cell) + (pitch - cell) / 2)
        bx += cnt * pitch
    for b in bounds[:-1]:
        s += L(b, y - 4, b, y + h + 4, stroke=HAIR2, sw=1)
    return s, w, h

def _scale_block(s, x, y):
    s += T(x, y, "SCALE", size=10, fill=INK, weight=700, ls=1.5)
    s += L(x, y + 7.5, x + 240, y + 7.5, stroke=HAIR, sw=1)
    rows = [(INK, None, "1 cell = 8 GiB used"),
            (FREE, FREEBRD, "cell = 8 GiB free"),
            (RED, None, "cell in critical partition"),
            ("url(#hatch)", None, "cell unallocated")]
    yy = y + 24
    for fill, brd, label in rows:
        s += R(x, yy - 8, 9, 9, fill=fill, stroke=brd, sw=1)
        s += T(x + 16, yy, label, size=9.5, fill=SUB)
        yy += 16
    return s

def build_strip():
    s = frame(40, 110, 950, 170, "SHALLOW STRIP · 950×170")
    xs = [70, 236, 510]
    for d, x in zip(DISKS, xs):
        s += T(x, 134, d["name"], size=11.5, weight=700)
        s, w, h = _matrix(s, x, 142, d, 9, 7)
        s += T(x, 246, f'{d["cap"]:,.1f} GiB · {d["pct"]:.1f}%', size=9.5,
               fill=(RED if d["pct"] >= CRIT else SUB))
    return s + _scale_block(s, 700, 140)

def build_panel():
    s = frame(40, 330, 950, 400, "TALL PANEL · 950×400")
    xs = [60, 300, 730]
    s += T(974, 352, "SCALE · 1 CELL = 8 GiB · CELLS STACK BOTTOM-UP PER BAND", size=9.5,
           fill=DIM, anchor="end", ls=1)
    for d, x in zip(DISKS, xs):
        s += T(x, 368, d["name"], size=12.5, weight=700)
        s, w, h = _matrix(s, x, 376, d, 16, 13)
        s += T(x, 548, f'{d["cap"]:,.1f} GiB · {d["type"]} · {d["pct"]:.1f}%', size=9.5,
               fill=(RED if d["pct"] >= CRIT else SUB))
        for j, p in enumerate(d["parts"]):
            y = 566 + j * 13
            if is_unalloc(p):
                fill, col = "url(#hatch)", DIM
            elif is_crit(p):
                fill, col = RED, RED
            else:
                fill, col = INK, SUB
            s += R(x, y - 7, 7, 7, fill=fill, stroke=FREEBRD, sw=0.75)
            s += T(x + 13, y, f'{p["nm"]} {p["mnt"]} · {p["fs"]} · {p["cap"]:,.1f} GiB · {pct(p):.1f}%',
                   size=9, fill=col)
    return s
