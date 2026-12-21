#!/usr/bin/env python3
"""C4 — Steered Direction A: "Technical Drafting Sheet".

Over-the-Top v2 reimagined as a Swiss/Japanese precision architectural
drafting sheet on the dark #242424 50px dot lattice: edge coordinate rails
(A-D x 1-4), asymmetric editorial columns, hairline leader lines, drafting
corner brackets on the hero instrument, hairline+inline-tag grammar on the
ledger sections, an integrated multi-disk cartridge overview, and a
bottom-right drawing title block.

Emits standard_1440x900.svg and ultrawide_2400x600.svg.
Shared HUD tokens match the exploration queue: monochrome ink ramp,
#c40606 alert, 2.5px stroked probe hexes, full-contrast CPU dial history
ring, dense vertical-column network dotflow, unclipped process names.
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
BRK     = "#b5b5b5"
LEAD    = "#5c5c5c"
RED     = "#c40606"
FILLHI  = "#d6d6d6"
FILLDK  = "#2b2b2b"
GUIDE   = "#2b2b2b"
FONT    = "Exo, sans-serif"

# ---------------------------------------------------------------- helpers
def esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

def tw(t, size, ls=0.0):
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
<pattern id="hatch" width="5" height="5" patternTransform="rotate(45)" patternUnits="userSpaceOnUse">
  <rect width="5" height="5" fill="{FILLDK}"/>
  <line x1="0" y1="0" x2="0" y2="5" stroke="{LEAD}" stroke-width="1.2"/>
</pattern>
</defs>'''

# ---------------------------------------------------------------- drafting chrome
def ztag(x, y, code):
    return T(x, y, code, 8.5, DIM, 600, ls=1.4)

def leader(x1, y1, x2, y2):
    return L(x1, y1, x2, y2, stroke=LEAD, sw=1) + \
        f'<circle cx="{x2:.1f}" cy="{y2:.1f}" r="1.6" fill="{LEAD}"/>'

def brackets(x, y, w, h, a=14):
    s = ""
    for px, py, dx, dy in [(x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)]:
        s += L(px, py, px + dx * a, py, stroke=BRK, sw=2)
        s += L(px, py, px, py + dy * a, stroke=BRK, sw=2)
    return s

def corner_ticks(x, y, w, h, a=6):
    s = ""
    for px, py, dx, dy in [(x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)]:
        s += L(px, py, px + dx * a, py, stroke=LEAD, sw=1)
        s += L(px, py, px, py + dy * a, stroke=LEAD, sw=1)
    return s

def hairtag(x, y, w, label, value):
    """Label + value sit above a hairline that bridges the gap between them."""
    yy = y + 16.5
    s = T(x, y + 10, label, 10, INK, 600, ls=1.6)
    s += T(x + w, y + 10, value, 9.5, SUB, 400, anchor="end", ls=0.5)
    seg0, seg1 = x + tw(label, 10, 1.6) + 10, x + w - tw(value, 9.5, 0.5) - 10
    if seg1 > seg0:
        s += L(seg0, yy, seg1, yy, stroke=HAIR2, sw=1)
    s += L(x, yy, x + 6, yy, stroke=HAIR2, sw=1)
    s += L(x + w - 6, yy, x + w, yy, stroke=HAIR2, sw=1)
    return s

def cross(cx, cy, a=5):
    return L(cx - a, cy, cx + a, cy, stroke=LEAD, sw=1) + L(cx, cy - a, cx, cy + a, stroke=LEAD, sw=1)

def rails(cols, rows, W, H):
    """Edge coordinate rails: letters A-D on top, digits 1-4 on left."""
    s = ""
    letters = "ABCDEFGH"
    for i, (x0, x1) in enumerate(cols):
        s += T((x0 + x1) / 2, 28, letters[i], 9, DIM, 600, anchor="middle", ls=1)
    for x0, x1 in zip(cols, cols[1:]):
        b = (x0[1] + x1[0]) / 2
        s += L(b, 12.5, b, 36.5, stroke=HAIR, sw=1)
    for i, (y0, y1) in enumerate(rows):
        s += T(24, (y0 + y1) / 2 + 3, str(i + 1), 9, DIM, 600, anchor="middle", ls=1)
    for (y0, y1), (ny0, ny1) in zip(rows, rows[1:]):
        b = (y1 + ny0) / 2
        s += L(12.5, b, 36.5, b, stroke=HAIR, sw=1)
    return s

# ---------------------------------------------------------------- instruments
def cpu_dial(cx, cy):
    s = ""
    rnd = _rnd(7)
    for i in range(72):                      # outer history ring — FULL contrast
        v = rnd()
        f = INK if v < 0.30 else ("#9a9a9a" if v < 0.60 else ("#4a4a4a" if v < 0.85 else "#6f6f6f"))
        s += f'<path d="{sector(cx, cy, 66, 78, i * 5 + 0.8, (i + 1) * 5 - 0.8)}" fill="{f}"/>'
    for i in range(60):                      # tick ring
        a = i * 6
        x0, y0 = pol(cx, cy, 56, a); x1, y1 = pol(cx, cy, 62, a)
        s += L(x0, y0, x1, y1, stroke=("#a9a9a9" if i % 5 == 0 else LEAD), sw=1)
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

def cpu_zone(x, y, w, h):
    s = brackets(x, y, w, h)
    s += ztag(x + 10, y + 20, "A1")
    cx, cy = x + w / 2, y + 108
    s += cpu_dial(cx, cy)
    s += leader(x + 34, y + 26, pol(cx, cy, 80, 315)[0], pol(cx, cy, 80, 315)[1])
    return s

def memory_matrix(x, y, w, rows=11, cell=9, gap=3):
    cols = int((w + gap) // (cell + gap))
    rnd = _rnd(42)
    s = ""
    for r in range(rows):
        for c in range(cols):
            v = rnd()
            f = "#313131" if v < 0.50 else ("#5c5c5c" if v < 0.72 else ("#a9a9a9" if v < 0.90 else "#f2f2f2"))
            s += R(x + c * (cell + gap), y + r * (cell + gap), cell, cell, fill=f)
    return s

def mem_zone(x, y, w, h):
    rows = 11 if h >= 245 else 8
    s = ztag(x + 6, y + 12, "B1-C1")
    s += hairtag(x + 10, y + 14, w - 20, "MEMORY", "9.01 / 16.0 GiB")
    mx, my = x + 10, y + 44
    s += memory_matrix(mx, my, w - 20, rows=rows)
    mh = rows * 12 - 3
    yb = my + mh + 12
    s += L(x + 10, yb + 8.5, x + w - 10, yb + 8.5, stroke=HAIR, sw=1)
    s += T(x + 10, yb + 24, "USED 56%", 9, DIM, 600, ls=1)
    s += R(x + 64, yb + 16, 100, 5, fill=FILLDK)
    s += R(x + 64, yb + 16, 56, 5, fill=FILLHI)
    s += T(x + w - 10, yb + 24, "AVAIL 7.0 GiB", 9, DIM, 400, anchor="end")
    s += T(x + 10, yb + 42, "SWAP 0.9 / 8.0 GiB · CACHE 2.1 GiB", 8.5, DIM)
    return s

def probes_zone(x, y, w, h):
    s = corner_ticks(x, y, w, h)
    s += ztag(x + 12, y + 20, "A2")
    cx1, cx2 = x + w * 0.36, x + w * 0.72
    cy = y + h * 0.55
    s += T(cx1, y + 44, "PING", 10, INK, 600, anchor="middle", ls=1.6)
    s += T(cx1, y + 58, "8.8.8.8", 8.5, DIM, anchor="middle")
    s += T(cx2, y + 44, "WEB", 10, INK, 600, anchor="middle", ls=1.6)
    s += T(cx2, y + 58, "google.com", 8.5, DIM, anchor="middle")
    s += f'<polygon points="{hexpts(cx1, cy, 26)}" fill="none" stroke="{RED}" stroke-width="2.5"/>'
    s += T(cx1, cy + 4, "ERR", 9.5, RED, 700, anchor="middle", ls=1.5)
    s += f'<polygon points="{hexpts(cx2, cy, 26)}" fill="none" stroke="#e8e8e8" stroke-width="2.5"/>'
    s += T(cx2, cy + 2, "53", 12, INK, 700, anchor="middle")
    s += T(cx2, cy + 13, "MS", 7, DIM, 600, anchor="middle", ls=1)
    s += T(cx1, y + h - 14, "LOSS 0.0%", 8.5, DIM, anchor="middle", ls=0.8)
    s += T(cx2, y + h - 14, "JITTER 2 MS", 8.5, DIM, anchor="middle", ls=0.8)
    return s

def net_zone(x, y, w, h):
    s = ztag(x + 6, y + 12, "B2-C2")
    s += hairtag(x + 10, y + 14, w - 20, "NETWORK", "eth0")
    lx, lw = x + 10, w - 20
    up_y = y + 44
    lane_h = 70
    lp = lane_h / 15.0
    # dashed lane guides + dotflow columns
    rnd = _rnd(11)
    cols = int((lw - 4) // 6)
    def lane(y0, seed, base):
        s = ""
        r = _rnd(seed)
        for li in range(15):
            gy = y0 + li * lp + lp / 2
            s += L(lx, gy, lx + lw, gy, stroke=GUIDE, sw=1, dash="2,5")
        v = base
        for c in range(cols):
            v = max(0.05, min(1.0, v + (r() - 0.5) * 0.35))
            n = int(round(v * 15))
            lanes = list(range(15))
            # deterministic shuffle
            for i in range(14, 0, -1):
                j = int(r() * (i + 1)); lanes[i], lanes[j] = lanes[j], lanes[i]
            for li in lanes[:n]:
                s += f'<circle cx="{lx + 4 + c * 6:.1f}" cy="{y0 + li * lp + lp / 2:.1f}" r="1.5" fill="#e8e8e8" opacity="0.92"/>'
        return s
    s += lane(up_y, 21, 0.55)
    # legend row between the two lanes
    ly = up_y + lane_h + 4
    s += L(lx, ly, lx + lw, ly, stroke=HAIR, sw=1)
    s += L(lx, ly + 26, lx + lw, ly + 26, stroke=HAIR, sw=1)
    s += R(lx, ly, 150, 26, fill="#1f1f1f", stroke=HAIR2, sw=1)
    s += f'<polygon points="{lx + 12:.1f},{ly + 16:.1f} {lx + 20:.1f},{ly + 16:.1f} {lx + 16:.1f},{ly + 9:.1f}" fill="{INK}"/>'
    s += T(lx + 28, ly + 17, "UP 829 kB/s", 9, INK, 600, ls=0.8)
    s += R(lx + lw - 150, ly, 150, 26, fill="#1f1f1f", stroke=HAIR2, sw=1)
    s += f'<polygon points="{lx + lw - 138:.1f},{ly + 10:.1f} {lx + lw - 130:.1f},{ly + 10:.1f} {lx + lw - 134:.1f},{ly + 17:.1f}" fill="{SUB}"/>'
    s += T(lx + lw - 122, ly + 17, "DN 3.34 MB/s", 9, SUB, 600, ls=0.8)
    s += T(lx + lw / 2, ly + 17, "DOTFLOW · 15 LANES · 6PX COLS", 8.5, DIM, 400, anchor="middle", ls=0.8)
    s += lane(ly + 30, 22, 0.40)
    return s

PROC_ROWS = [("cargo", "88.00", "320.0 MiB"), ("ott-ui", "31.25", "148.0 MiB"),
             ("chrome", "28.50", "1.01 GiB"), ("rust-analyzer", "24.50", "512.0 MiB"),
             ("node", "15.50", "275.0 MiB"), ("webstorm", "12.75", "980.0 MiB"),
             ("Xorg", "8.25", "180.0 MiB"), ("systemd", "2.25", "64.0 MiB")]

def proc_zone(x, y, w, h, pitch=34):
    s = ztag(x + 6, y + 12, "D1-D2")
    s += hairtag(x + 10, y + 14, w - 20, "PROCESS", "TOP 8 BY CPU")
    yy = y + 52
    s += T(x + 10, yy, "NAME", 8.5, DIM, 600, ls=1)
    s += T(x + w - 96, yy, "CPU %", 8.5, DIM, 600, anchor="end", ls=1)
    s += T(x + w - 10, yy, "MEM", 8.5, DIM, 600, anchor="end", ls=1)
    yy += 12
    for nm, c, m in PROC_ROWS:
        s += T(x + 10, yy + 12, nm, 10, INK)
        s += T(x + w - 96, yy + 12, c, 10, SUB, anchor="end")
        s += T(x + w - 10, yy + 12, m, 10, DIM, anchor="end")
        s += L(x + 10, yy + pitch - 6, x + w - 10, yy + pitch - 6, stroke="#2e2e2e", sw=1)
        yy += pitch
    s += T(x + 10, yy + 8, "8 OF 214 PROCESSES · SORTED BY CPU DESC", 8.5, DIM, ls=0.6)
    return s

# ---------------------------------------------------------------- disk overview (C1 cartridges)
DISKS = [
    dict(name="NVME0N1", type="NVMe SSD", cap=953.9, parts=[
        dict(nm="p1", mnt="/boot",  cap=1.0,    used=0.4,   fs="ext4"),
        dict(nm="p2", mnt="/",      cap=100.0,  used=65.6,  fs="ext4"),
        dict(nm="p3", mnt="/home",  cap=800.0,  used=512.4, fs="ext4"),
        dict(nm="--", mnt="unalloc", cap=52.9,  used=0.0,   fs="--"),
    ]),
    dict(name="SDB", type="HDD", cap=1863.0, parts=[
        dict(nm="sdb1", mnt="/data",  cap=465.8,  used=439.0,  fs="fuseblk"),
        dict(nm="sdb2", mnt="/media", cap=1397.2, used=1312.0, fs="fuseblk"),
    ]),
    dict(name="SDA", type="SATA SSD", cap=465.8, parts=[
        dict(nm="sda1", mnt="/vault", cap=445.3, used=214.0, fs="ext4"),
        dict(nm="--",   mnt="unalloc", cap=20.5,  used=0.0,   fs="--"),
    ]),
]
for _d in DISKS:
    _d["used"] = sum(p["used"] for p in _d["parts"])
    _d["pct"] = 100.0 * _d["used"] / _d["cap"]

def disk_bay(bx, by, bw, d, body_h, hy):
    """One physical-disk cartridge: header, proportional partition segments,
    bottom-up usage fill, hatched unallocated, red for >=90% critical."""
    s = ""
    crit = d["pct"] >= 90.0
    pf = RED if crit else SUB
    # adaptive header: narrow bays drop type/capacity (the ledger names them)
    nm, pc = f'{d["name"]} · {d["type"]}', f'{d["cap"]:,.1f} GiB · {d["pct"]:.1f}%'
    if tw(nm, 9.5, 1) + tw(pc, 9) + 10 > bw:
        nm, pc = d["name"], pc
    if tw(nm, 9.5, 1) + tw(pc, 9) + 10 > bw:
        pc = f'{d["pct"]:.0f}%'
    s += T(bx, hy, nm, 9.5, INK, 600, ls=1)
    s += T(bx + bw, hy, pc, 9, pf, 600 if crit else 400, anchor="end")
    s += R(bx, by, bw, body_h, fill="#1f1f1f", stroke=HAIR2, sw=1)
    # segment widths proportional to capacity, min 2.5px sliver (ledgers name them)
    widths = []
    for p in d["parts"]:
        widths.append(max(2.5, p["cap"] / d["cap"] * bw))
    over = sum(widths) - bw
    if over > 0:  # take the excess from the widest segment
        wi = max(range(len(widths)), key=lambda i: widths[i])
        widths[wi] -= over
    cx = bx
    n = len(d["parts"])
    for i, (p, sw_) in enumerate(zip(d["parts"], widths)):
        if p["mnt"] == "unalloc":
            s += R(cx + 0.5, by + 1, max(sw_ - 1, 1), body_h - 2, fill="url(#hatch)")
        else:
            pc = 100.0 * p["used"] / p["cap"]
            fh = (body_h - 2) * pc / 100.0
            s += R(cx + 0.5, by + 1 + (body_h - 2) - fh, max(sw_ - 1, 1), fh,
                   fill=RED if pc >= 90.0 else FILLHI, op=0.92 if pc >= 90.0 else 1)
        if sw_ > 4 and i < n - 1:
            s += L(cx + sw_, by + 2, cx + sw_, by + body_h - 2, stroke=BG, sw=1)
        cx += sw_
    return s

def disk_ledger(bx, by, bw, d):
    s = ""
    cells = []
    for p in d["parts"]:
        if p["mnt"] == "unalloc":
            cells.append(f'free {p["cap"]:.1f}G')
        else:
            cells.append(f'{p["nm"]} {p["mnt"]} {p["cap"]:,.0f}G {100.0 * p["used"] / p["cap"]:.0f}%')
    txt = " · ".join(cells)
    while tw(txt, 8) > bw and len(cells) > 1:
        cells.pop()
        txt = " · ".join(cells)
    if tw(txt, 8) > bw:  # last resort: char-trim
        while tw(txt, 8) > bw and len(txt) > 8:
            txt = txt[:-1]
    s += T(bx, by, txt, 8, DIM, ls=0.4)
    return s

def disk_band(x, y, w, h, zcode="A3-D3", ledger=True, body_h=56):
    s = ztag(x + 6, y + 12, zcode)
    s += hairtag(x + 10, y + 14, w - 20, "DISK BANK", "3 PHYSICAL · 3.28 TiB POOL")
    gut = 16
    avail = w - gut * (len(DISKS) - 1)
    total = sum(d["cap"] for d in DISKS)
    hy = y + 44
    by = y + 50
    cx = x
    bays = []
    for d in DISKS:
        bw = d["cap"] / total * avail
        s += disk_bay(cx, by, bw, d, body_h, hy)
        if ledger:
            s += disk_ledger(cx, by + body_h + 14, bw, d)
        bays.append((cx, bw))
        cx += bw + gut
    # dimension line with boundary ticks
    dy = y + h - 8
    s += L(x, dy, x + w, dy, stroke=HAIR2, sw=1)
    s += L(x, dy - 4, x, dy + 4, stroke=HAIR2, sw=1)
    s += L(x + w, dy - 4, x + w, dy + 4, stroke=HAIR2, sw=1)
    for (bx, bw) in bays:
        for tx in (bx, bx + bw):
            s += L(tx, dy - 3, tx, dy + 3, stroke=LEAD, sw=1)
    return s

def disk_ledger_table(x, y, w, h):
    """Tall-panel drill-down ledger: one indented block per physical disk."""
    s = ztag(x + 6, y + 12, "C1-C2")
    s += hairtag(x + 10, y + 14, w - 20, "PARTITION LEDGER", "DRILL-DOWN TARGET")
    yy = y + 46
    for d in DISKS:
        crit = d["pct"] >= 90.0
        s += T(x + 10, yy + 10, f'{d["name"]} · {d["type"]}', 9.5, INK, 600, ls=1)
        s += T(x + w - 10, yy + 10, f'{d["used"]:,.1f} / {d["cap"]:,.1f} GiB · {d["pct"]:.1f}%',
               9, RED if crit else SUB, 600 if crit else 400, anchor="end")
        yy += 14
        s += L(x + 10, yy + 0.5, x + w - 10, yy + 0.5, stroke=HAIR, sw=1)
        yy += 4.5
        for p in d["parts"]:
            pc = 100.0 * p["used"] / p["cap"] if p["cap"] else 0.0
            nm = p["nm"] if p["mnt"] != "unalloc" else "--"
            s += T(x + 22, yy + 9, f'{nm}  {p["mnt"]}', 9, SUB if p["mnt"] != "unalloc" else DIM)
            s += T(x + 200, yy + 9, p["fs"], 8.5, DIM)
            s += T(x + 280, yy + 9, f'{p["cap"]:,.1f} GiB', 9, SUB, anchor="end")
            s += T(x + w - 10, yy + 9, "--" if p["mnt"] == "unalloc" else f'{pc:.0f}%',
                   9, RED if pc >= 90.0 else DIM, anchor="end")
            yy += 12.5
        yy += 2
    return s

# ---------------------------------------------------------------- footer / title block
def ink_ramp(x, y):
    s = T(x, y + 9, "INK RAMP", 8.5, DIM, 600, ls=1.2)
    x += 66
    for c, lbl in [(INK, "INK"), (SUB, "SUB"), (DIM, "DIM"), (HAIR, "HAIR"), (RED, "ALERT")]:
        s += R(x, y, 11, 10, fill=c)
        s += T(x + 16, y + 9, lbl, 8.5, SUB, 600, ls=0.8)
        x += 16 + tw(lbl, 8.5, 0.8) + 18
    return s

def title_block(x, y, w, h, sheet, tag):
    s = R(x + 0.5, y + 0.5, w - 1, h - 1, stroke=HAIR2, sw=1)
    r1 = h * 0.34
    r2 = h * 0.33
    s += L(x, y + r1, x + w, y + r1, stroke=HAIR2, sw=1)
    s += L(x, y + r1 + r2, x + w, y + r1 + r2, stroke=HAIR2, sw=1)
    s += T(x + 10, y + r1 - 7, "OVER-THE-TOP v2", 10, INK, 700, ls=1.4)
    s += T(x + w - 10, y + r1 - 7, tag, 8.5, DIM, 400, anchor="end", ls=0.8)
    cw = w / 3
    for i, cell in enumerate(["SHEET " + sheet, "SCALE 1:1", "REV C"]):
        s += T(x + cw * i + cw / 2, y + r1 + r2 - 8, cell, 8.5, SUB, 600, anchor="middle", ls=0.8)
        if i:
            s += L(x + cw * i, y + r1, x + cw * i, y + r1 + r2, stroke=HAIR2, sw=1)
    s += T(x + 10, y + h - 8, "2026-12-20 · WINDOW 60S · LIVE", 8.5, DIM, ls=0.6)
    s += T(x + w - 10, y + h - 8, "DRAWN OTT · CHK --", 8.5, DIM, 400, anchor="end", ls=0.6)
    return s

def notes(x, y, w):
    s = T(x, y + 9, "NOTES", 9, INK, 700, ls=1.4)
    s += T(x + 52, y + 9, "1 · LATTICE DOTS #2F2F2F @ 50PX — SECTIONS SNAP TO LATTICE.", 8.5, DIM, ls=0.4)
    s += T(x + 52, y + 25, "2 · LEADERS 1PX #5C5C5C · BRACKETS 2PX #B5B5B5 · CRIT >=90% #C40606.", 8.5, DIM, ls=0.4)
    return s

# ---------------------------------------------------------------- sheet assembly
def sheet_header(x, y, w, big=True):
    s = ""
    if big:
        s += T(x, y + 26, "OVER-THE-TOP", 22, INK, 700, ls=2)
        s += T(x + tw("OVER-THE-TOP", 22, 2) + 10, y + 26, "v2", 22, RED, 700)
        s += T(x, y + 44, "TECHNICAL DRAFTING SHEET · SWISS/JAPANESE PRECISION ON THE #242424 50PX LATTICE", 9.5, DIM, ls=0.6)
    else:
        s += T(x, y + 20, "OVER-THE-TOP", 17, INK, 700, ls=2)
        s += T(x + tw("OVER-THE-TOP", 17, 2) + 8, y + 20, "v2", 17, RED, 700)
        s += T(x, y + 36, "TECHNICAL DRAFTING SHEET · ULTRAWIDE BAND", 8.5, DIM, ls=0.6)
    s += T(x + w, y + 20, "LIVE · 60S WINDOW · 2026-12-20 14:32 UTC", 9.5, SUB, 400, anchor="end", ls=0.6)
    return s

def standard():
    W, H = 1440, 900
    s = f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">'
    s += f'<rect width="{W}" height="{H}" fill="{BG}"/>'
    s += DEFS()
    s += f'<rect width="{W}" height="{H}" fill="url(#dots)"/>'
    # sheet frame + registration crosses
    s += R(12.5, 12.5, W - 25, H - 25, stroke=HAIR, sw=1)
    for cx, cy in [(24, 24), (W - 24, 24), (24, H - 24), (W - 24, H - 24)]:
        s += cross(cx, cy)
    cols = [(40, 330), (350, 690), (710, 1030), (1050, 1400)]
    rows = [(112, 372), (392, 612), (632, 772), (792, 860)]
    s += rails(cols, rows, W, H)
    # structural rules
    s += sheet_header(40, 34, 1360)
    s += L(40, 96.5, 1400, 96.5, stroke=HAIR, sw=1)
    s += L(340.5, 96, 340.5, 632, stroke=HAIR, sw=1)
    s += L(1040.5, 96, 1040.5, 632, stroke=HAIR, sw=1)
    s += L(40, 782.5, 1400, 782.5, stroke=HAIR, sw=1)
    # instruments
    s += cpu_zone(40, 112, 290, 260)
    s += mem_zone(350, 112, 680, 260)
    s += proc_zone(1050, 112, 350, 500, pitch=40)
    s += T(1060, 612 - 14, "ROW CLICK -> PROCESS DETAIL MODAL", 8.5, DIM, ls=0.6)
    s += probes_zone(40, 392, 290, 220)
    s += net_zone(350, 392, 680, 220)
    s += disk_band(40, 632, 1360, 140)
    # footer
    s += notes(40, 800, 900)
    s += ink_ramp(620, 800)
    s += title_block(1100, 796, 300, 60, "01", "STANDARD 1440x900")
    s += "</svg>"
    with open("standard_1440x900.svg", "w") as f:
        f.write(s)
    print("wrote standard_1440x900.svg")

def ultrawide():
    W, H = 2400, 600
    s = f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">'
    s += f'<rect width="{W}" height="{H}" fill="{BG}"/>'
    s += DEFS()
    s += f'<rect width="{W}" height="{H}" fill="url(#dots)"/>'
    s += R(12.5, 12.5, W - 25, H - 25, stroke=HAIR, sw=1)
    for cx, cy in [(24, 24), (W - 24, 24), (24, H - 24), (W - 24, H - 24)]:
        s += cross(cx, cy)
    cols = [(40, 330), (350, 1150), (1170, 1850), (1870, 2360)]
    rows = [(100, 320), (336, 560), (566, 584)]
    s += rails(cols, rows, W, H)
    s += sheet_header(40, 26, 2320, big=False)
    s += L(40, 88.5, 2360, 88.5, stroke=HAIR, sw=1)
    s += L(340.5, 88, 340.5, 560, stroke=HAIR, sw=1)
    s += L(1160.5, 88, 1160.5, 560, stroke=HAIR, sw=1)
    s += L(1860.5, 88, 1860.5, 560, stroke=HAIR, sw=1)
    s += L(40, 328.5, 1860, 328.5, stroke=HAIR, sw=1)
    s += L(40, 564.5, 2360, 564.5, stroke=HAIR, sw=1)
    # instruments
    s += cpu_zone(40, 100, 290, 220)
    s += mem_zone(350, 100, 800, 220)
    s += disk_band(1170, 100, 680, 220, ledger=False, body_h=76)
    s += disk_ledger_table(1170, 336, 680, 224)
    s += proc_zone(1870, 100, 490, 460, pitch=44)
    s += probes_zone(40, 336, 290, 224)
    s += net_zone(350, 336, 800, 224)
    # footer single line
    s += T(40, 579, "NOTES 1 · LATTICE #2F2F2F@50PX · 2 · LEADERS #5C5C5C · 3 · CRIT >=90% #C40606 · 4 · PROBE HEX 2.5PX STROKE", 8, DIM, ls=0.4)
    s += T(2360, 579, "SHEET 01-UW · SCALE 1:1 · REV C · 2026-12-20", 8, DIM, 400, anchor="end", ls=0.6)
    s += "</svg>"
    with open("ultrawide_2400x600.svg", "w") as f:
        f.write(s)
    print("wrote ultrawide_2400x600.svg")

def main():
    standard()
    ultrawide()

if __name__ == "__main__":
    main()