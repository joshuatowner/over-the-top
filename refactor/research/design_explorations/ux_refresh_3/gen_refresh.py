#!/usr/bin/env python3
"""D7 — UX Reviewer #3: "Drafting Table" visual refresh POC.

Generates design_refresh_standard.svg (1440x900) and
design_refresh_ultrawide.svg (2400x600) deterministically.

Direction: the dashboard as a printed precision-instrument sheet —
monochrome ink-ramp hierarchy, registration corner brackets, one header
grammar, tabular ledger columns, unified hexagon probe grammar, and a
single desaturated alert ink reserved for ERR / disk >= 90%.

Panel rects mirror refactor/research/design_explorations/aspect_ratios/REPORT.md
section 2 (shipped ott-ui layout engine), so the refresh is chrome-only.
"""
import math
import os
import random

OUT = os.path.dirname(os.path.abspath(__file__))

# ---------------------------------------------------------------- tokens ----
BG = "#242424"
LATTICE = "#2D2D2D"
INK100 = "#FFFFFF"   # hero numerals, titles, live primary data
INK70 = "#C2C2C2"    # secondary values, table body
INK45 = "#8A8A8A"    # tertiary: units, sub-labels, cool temp dots
INK25 = "#565656"    # strong hairlines, arrows, inactive speed ticks
INK12 = "#383838"    # faint guides, header rules
ROWLINE = "#303030"  # table row hairlines
BRACKET = "#4A4A4A"  # registration marks
ALERT = "#E5484D"    # reserved: probe ERR, disk usage >= 90%, hot temps
FREE = "#303030"     # memory free tier (lifted 2 steps for substrate)
CACHE = "#8A8A8A"    # memory buff/cache tier
FONT = "Exo, sans-serif"

# ------------------------------------------------------------- telemetry ----
CPU_TOTAL = 66
CORES = [82, 45, 91, 30, 66, 12, 58, 74]
SPEED, SPEED_MAX = 1.97, 3.60
TEMPS = [62, 64, 61, 66, 63, 68, 71, 74, 81, 88, 92, 77]
HISTORY = []
_rh = random.Random(0x0D7A)
for _i in range(60):
    _v = 25 + 45 * abs(math.sin(_i * 0.35)) + _rh.uniform(-8, 8)
    if _i in (20, 41, 55):
        _v = 92 + _rh.uniform(-3, 3)
    HISTORY.append(max(5.0, min(97.0, _v)))
MEM_TOTAL, MEM_ACTIVE, MEM_CACHE = 16.0, 9.01, 2.1
PROCS_STD = [
    ("cargo", "88.00", "320.0", "MiB"),
    ("ott-ui", "31.25", "148.0", "MiB"),
    ("chrome", "28.50", "1.01", "GiB"),
    ("rust-analyzer", "24.50", "512.0", "MiB"),
    ("node", "15.50", "275.0", "MiB"),
    ("webstorm", "12.75", "980.0", "MiB"),
    ("Xorg", "8.25", "180.0", "MiB"),
    ("systemd", "6.50", "96.0", "MiB"),
    ("dockerd", "4.00", "220.0", "MiB"),
    ("pulseaudio", "2.75", "64.0", "MiB"),
    ("sshd", "1.50", "32.0", "MiB"),
    ("rsyslogd", "0.75", "48.0", "MiB"),
]
PROCS_UW = PROCS_STD[:3]
DISKS = [
    ("sdb2", "93.9%", "1.8", "TB", "fuseblk"),
    ("nvme0n1p6", "64.1%", "745.6", "GB", "ext4"),
]


def esc(t):
    return t.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


class Canvas:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.p = []

    def add(self, s):
        self.p.append(s)

    def rect(self, x, y, w, h, fill, op=None):
        o = f' opacity="{op}"' if op is not None else ""
        self.add(f'<rect x="{x:.2f}" y="{y:.2f}" width="{w:.2f}" height="{h:.2f}" fill="{fill}"{o}/>')

    def circle(self, cx, cy, r, fill=None, stroke=None, sw=1, dash=None):
        a = f' fill="{fill or "none"}"'
        if stroke:
            a += f' stroke="{stroke}" stroke-width="{sw}"'
        if dash:
            a += f' stroke-dasharray="{dash}"'
        self.add(f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="{r:.2f}"{a}/>')

    def line(self, x1, y1, x2, y2, stroke, sw=1, dash=None):
        # snap axis-aligned 1px lines to half-pixel for crispness
        if sw == 1 and abs(x1 - x2) < 0.01:
            x1 = x2 = math.floor(x1) + 0.5
        if sw == 1 and abs(y1 - y2) < 0.01:
            y1 = y2 = math.floor(y1) + 0.5
        d = f' stroke-dasharray="{dash}"' if dash else ""
        self.add(f'<line x1="{x1:.2f}" y1="{y1:.2f}" x2="{x2:.2f}" y2="{y2:.2f}" stroke="{stroke}" stroke-width="{sw}"{d}/>')

    def text(self, x, y, s, size=12, fill=INK70, weight=400, anchor="start", ls=None):
        l = f' letter-spacing="{ls}"' if ls is not None else ""
        self.add(
            f'<text x="{x:.2f}" y="{y:.2f}" font-family="{FONT}" font-size="{size}"'
            f' font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{l}>{esc(s)}</text>'
        )

    def tspan_text(self, x, y, parts, size=12, anchor="start"):
        """parts = list of (string, fill, weight) runs on one line."""
        runs = "".join(
            f'<tspan fill="{f}" font-weight="{w}">{esc(s)}</tspan>' for s, f, w in parts
        )
        self.add(
            f'<text x="{x:.2f}" y="{y:.2f}" font-family="{FONT}" font-size="{size}"'
            f' text-anchor="{anchor}">{runs}</text>'
        )

    def brackets(self, x0, y0, x1, y1, arm=10):
        """Registration corner marks at a panel envelope (signature move)."""
        c = BRACKET
        self.add(f'<path d="M {x0} {y0+arm} L {x0} {y0} L {x0+arm} {y0}" fill="none" stroke="{c}" stroke-width="1"/>')
        self.add(f'<path d="M {x1-arm} {y0} L {x1} {y0} L {x1} {y0+arm}" fill="none" stroke="{c}" stroke-width="1"/>')
        self.add(f'<path d="M {x1} {y1-arm} L {x1} {y1} L {x1-arm} {y1}" fill="none" stroke="{c}" stroke-width="1"/>')
        self.add(f'<path d="M {x0+arm} {y1} L {x0} {y1} L {x0} {y1-arm}" fill="none" stroke="{c}" stroke-width="1"/>')

    def write(self, name):
        head = (
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.w}" height="{self.h}"'
            f' viewBox="0 0 {self.w} {self.h}">'
        )
        body = f'<rect width="{self.w}" height="{self.h}" fill="{BG}"/>'
        with open(os.path.join(OUT, name), "w") as f:
            f.write(head + body + "\n".join(self.p) + "</svg>\n")
        print(f"wrote {name}")


def pt(cx, cy, r, a):
    return cx + r * math.cos(a), cy + r * math.sin(a)


def sector(cv, cx, cy, r0, r1, a0, a1, fill):
    large = 1 if (a1 - a0) > math.pi else 0
    x0i, y0i = pt(cx, cy, r0, a0)
    x0o, y0o = pt(cx, cy, r1, a0)
    x1o, y1o = pt(cx, cy, r1, a1)
    x1i, y1i = pt(cx, cy, r0, a1)
    cv.add(
        f'<path d="M {x0i:.2f} {y0i:.2f} L {x0o:.2f} {y0o:.2f}'
        f' A {r1:.2f} {r1:.2f} 0 {large} 1 {x1o:.2f} {y1o:.2f}'
        f' L {x1i:.2f} {y1i:.2f} A {r0:.2f} {r0:.2f} 0 {large} 0 {x0i:.2f} {y0i:.2f} Z"'
        f' fill="{fill}"/>'
    )


def hexagon(cv, cx, cy, r, stroke, sw=2.5):
    pts = " ".join(
        f"{cx + r * math.cos(math.radians(a)):.2f},{cy + r * math.sin(math.radians(a)):.2f}"
        for a in (-90, -30, 30, 90, 150, 210)
    )
    cv.add(f'<polygon points="{pts}" fill="none" stroke="{stroke}" stroke-width="{sw}"/>')


from PIL import ImageFont

_FONTS = os.path.join(OUT, "..", "..", "..", "poc", "crates", "ott-ui", "fonts")
_FONT_CACHE = {}


def _font(size, weight):
    key = (size, weight)
    if key not in _FONT_CACHE:
        name = "Exo-Bold.ttf" if weight >= 600 else "Exo-Regular.ttf"
        _FONT_CACHE[key] = ImageFont.truetype(os.path.join(_FONTS, name), size)
    return _FONT_CACHE[key]


def right_runs(cv, x_right, y, parts, size=12, gap=6):
    """Right-aligned multi-ink run group. rsvg trims whitespace at tspan
    boundaries, so each run is a separate measured <text> with explicit x."""
    widths = [_font(size, w).getlength(s) for s, _, w in parts]
    x = x_right - (sum(widths) + gap * (len(parts) - 1))
    for (s, fill, w), wd in zip(parts, widths):
        cv.text(x, y, s, size=size, fill=fill, weight=w)
        x += wd + gap


def arrow(cv, x, y, up, color):
    """Small solid triangle (Exo lacks U+25B2/25BC; avoid fallback glyphs)."""
    s = 4
    if up:
        cv.add(f'<path d="M {x} {y-s} L {x+s} {y+s*0.6} L {x-s} {y+s*0.6} Z" fill="{color}"/>')
    else:
        cv.add(f'<path d="M {x} {y+s} L {x+s} {y-s*0.6} L {x-s} {y-s*0.6} Z" fill="{color}"/>')


def lerp_hex(a, b, t):
    pa = [int(a[i:i + 2], 16) for i in (1, 3, 5)]
    pb = [int(b[i:i + 2], 16) for i in (1, 3, 5)]
    return "#%02X%02X%02X" % tuple(
        round(pa[k] + (pb[k] - pa[k]) * t) for k in range(3)
    )


# ---------------------------------------------------------------- widgets ----
def draw_dial(cv, cx, cy, R, u):
    hist0, hist1 = 0.80 * R, R
    band = hist1 - hist0
    # tick backdrop (72 ticks, majors every 3rd)
    for i in range(72):
        a = math.radians(i * 5 - 90)
        major = i % 3 == 0
        r0 = hist0 + (0.20 if major else 0.45) * band
        cv.line(cx + r0 * math.cos(a), cy + r0 * math.sin(a),
                cx + hist1 * math.cos(a), cy + hist1 * math.sin(a),
                INK25 if major else INK12)
    cv.circle(cx, cy, hist0, stroke=INK25)
    cv.circle(cx, cy, hist1, stroke=INK25)
    cv.circle(cx, cy, hist0 + 0.25 * band, stroke=INK12)
    cv.circle(cx, cy, hist0 + 0.50 * band, stroke=INK12)
    # history ring: 60 radial bars, ink-ramp by age (newest brightest)
    n = len(HISTORY)
    for i, v in enumerate(HISTORY):
        a0 = math.radians(i * 360 / n - 90) + 0.008
        a1 = math.radians((i + 1) * 360 / n - 90) - 0.008
        r1 = hist0 + band * (v / 100.0)
        if r1 > hist0 + 1:
            sector(cv, cx, cy, hist0, r1, a0, a1, lerp_hex("#6E6E6E", "#E3E3E3", i / (n - 1)))
    # speed arc: 76 ticks over 270deg
    s0, s1 = 0.65 * R, 0.75 * R
    frac = SPEED / SPEED_MAX
    a_start, a_end = math.radians(135), math.radians(405)
    for i in range(76):
        a = a_start + (a_end - a_start) * i / 75
        active = i < round(76 * frac)
        cv.line(cx + s0 * math.cos(a), cy + s0 * math.sin(a),
                cx + s1 * math.cos(a), cy + s1 * math.sin(a),
                INK70 if active else INK25)
    # GHz caption: printed label window (rsvg drops textPath)
    pw, ph = 150 * u, 18 * u
    cv.rect(cx - pw / 2, cy + 0.70 * R - ph / 2, pw, ph, BG, op=0.92)
    cv.text(cx, cy + 0.70 * R + min(4.5, 3.4 * u), f"{SPEED:.2f} GHz / {SPEED_MAX:.2f} GHz",
            size=min(15, 10.5 * u), fill=INK70, anchor="middle")
    # per-core wedges (ink-100 = the live ring)
    c0, c1 = 0.40 * R, 0.60 * R
    cv.circle(cx, cy, c0, stroke=INK25)
    cv.circle(cx, cy, (c0 + c1) / 2, stroke=INK12)
    cv.circle(cx, cy, c1, stroke=INK25)
    ncores = len(CORES)
    for i, ucv in enumerate(CORES):
        a0 = math.radians(i * 360 / ncores) + 0.03
        a1 = math.radians((i + 1) * 360 / ncores) - 0.03
        r1 = c0 + (c1 - c0) * ucv / 100.0
        sector(cv, cx, cy, c0, r1, a0, a1, INK100)
    # temp orbit: cool dots quiet, hot dots alert ink
    rt = 0.30 * R
    for i, t in enumerate(TEMPS):
        a = math.radians(i * 30 - 90)
        x, y = pt(cx, cy, rt, a)
        if t < 80:
            col = INK45
        else:
            inten = min(1.0, (t - 80) / 20.0)
            col = lerp_hex("#9A9A9A", ALERT, 0.5 + 0.5 * inten)
        cv.circle(x, y, min(3, 2 * u), fill=col)
    # center readout
    cv.circle(cx, cy, 0.21 * R, stroke=INK12, dash="3 4")
    hero = min(56, 32 * u)
    hb = cy + hero * 0.30 - 8
    cv.text(cx, hb, str(CPU_TOTAL), size=hero, fill=INK100, weight=300, anchor="middle")
    cv.text(cx, hb + 16 + (hero - 32) * 0.5, "CPU", size=min(13, 10 * u), fill=INK70,
            weight=600, anchor="middle", ls=2)


def draw_memory(cv, x0, y0, x1, y1):
    cv.text(x0 + 20, y0 + 26, "MEMORY", size=10, fill=INK100, weight=600, ls=1.6)
    tw = len("MEMORY") * 7.6
    cv.line(x0 + 24 + tw, y0 + 22, x0 + 48 + tw, y0 + 22, INK25)
    right_runs(cv, x1 - 20, y0 + 26, [
        (f"{MEM_ACTIVE:.2f}", INK70, 400), ("GiB", INK45, 400),
        ("/", INK25, 400),
        (f"{MEM_TOTAL:.1f}", INK70, 400), ("GiB", INK45, 400),
    ], size=12, gap=6)
    cv.line(x0 + 20, y0 + 36, x1 - 20, y0 + 36, INK12)
    bx0, bx1, by0, by1 = x0 + 20, x1 - 20, y0 + 44, y1 - 20
    cols = int((bx1 - bx0) // 12)
    rows = int((by1 - by0) // 12)
    gw, gh = cols * 12 - 4, rows * 12 - 4
    ox = bx0 + ((bx1 - bx0) - gw) / 2
    oy = by0 + ((by1 - by0) - gh) / 2
    n = rows * cols
    n_act = round(n * MEM_ACTIVE / MEM_TOTAL)
    n_cac = round(n * MEM_CACHE / MEM_TOTAL)
    idx = list(range(n))
    random.Random(0x0D7A3).shuffle(idx)
    state = {}
    for k, i in enumerate(idx):
        state[i] = 0 if k >= n_act + n_cac else (1 if k >= n_act else 2)
    for r in range(rows):
        for c in range(cols):
            st = state[r * cols + c]
            col = (FREE, CACHE, INK100)[st]
            cv.rect(ox + c * 12, oy + r * 12, 8, 8, col)


def draw_network(cv, x0, y0, x1, y1):
    h = y1 - y0
    mid0 = y0 + int(h * 0.43)
    mid1 = mid0 + 40
    lanes = [(y0 + 18, mid0 - 8, 130), (mid1 + 8, y1 - 18, 180)]
    for (la, lb, cnt) in lanes:
        y = la
        while y <= lb:
            cv.line(x0 + 20, y, x1 - 20, y, "#2A2A2A")
            y += 10
    rng = random.Random(0xD07A)
    for (la, lb, cnt) in lanes:
        for _ in range(cnt):
            x = rng.uniform(x0 + 24, x1 - 24)
            y = rng.uniform(la + 4, lb - 4)
            cv.circle(x, y, 1.3, fill=rng.choice([INK70, INK70, INK45]))
    cv.line(x0 + 20, mid0, x1 - 20, mid0, INK12)
    cv.line(x0 + 20, mid1, x1 - 20, mid1, INK12)
    mbc = (mid0 + mid1) / 2 + 4
    cv.text(x0 + 20, mbc, "NETWORK", size=10, fill=INK100, weight=600, ls=1.6)
    cv.text(x0 + 20 + len("NETWORK") * 7.6 + 10, mbc, "eth0", size=10, fill=INK45)
    dv = x1 - 20
    dn_parts = [("DN", INK45, 600), ("3.34 MB/s", INK70, 400)]
    dn_w = sum(_font(11, w).getlength(s) for s, _, w in dn_parts) + 6
    arrow(cv, dv - dn_w - 12, mbc - 4, False, INK25)
    right_runs(cv, dv, mbc, dn_parts, size=11)
    uv = dv - dn_w - 32
    up_parts = [("UP", INK45, 600), ("829 kB/s", INK70, 400)]
    up_w = sum(_font(11, w).getlength(s) for s, _, w in up_parts) + 6
    arrow(cv, uv - up_w - 12, mbc - 4, True, INK25)
    right_runs(cv, uv, mbc, up_parts, size=11)


def draw_probes(cv, x0, y0, x1, y1):
    cw = (x1 - x0) / 2
    cv.line(x0 + cw, y0 + 20, x0 + cw, y1 - 20, INK12)
    cy = y0 + int((y1 - y0) * 0.60)
    r = max(30, min(44, int((y1 - y0) * 0.155)))
    cx1, cx2 = x0 + cw / 2, x0 + 1.5 * cw
    cv.text(cx1, y0 + 34, "PING", size=10, fill=INK100, weight=600, anchor="middle", ls=1.6)
    cv.text(cx1, y0 + 52, "8.8.8.8", size=11, fill=INK45, anchor="middle")
    hexagon(cv, cx1, cy, r, ALERT)
    cv.text(cx1, cy + 4, "ERR", size=10, fill=ALERT, weight=600, anchor="middle", ls=1.5)
    cv.text(cx2, y0 + 34, "WEB", size=10, fill=INK100, weight=600, anchor="middle", ls=1.6)
    cv.text(cx2, y0 + 52, "google.com", size=11, fill=INK45, anchor="middle")
    hexagon(cv, cx2, cy, r, INK100)
    cv.text(cx2, cy + 1, "53", size=14, fill=INK100, anchor="middle")
    cv.text(cx2, cy + 15, "MS", size=8, fill=INK45, weight=600, anchor="middle", ls=1)


def draw_processes(cv, x0, y0, x1, y1, rows, pitch):
    hb = y0 + 30
    cv.text(x0 + 20, hb, "PROCESS", size=10, fill=INK100, weight=600, ls=1.6)
    cv.text(x1 - 96, hb, "CPU", size=10, fill=INK45, weight=600, anchor="end", ls=1.2)
    arrow(cv, x1 - 88, hb - 4, False, INK45)
    cv.text(x1 - 20, hb, "MEM", size=10, fill=INK45, weight=600, anchor="end", ls=1.2)
    cv.line(x0 + 20, y0 + 38, x1 - 20, y0 + 38, INK25)
    top = y0 + 46
    for i, (name, cpu, mem, unit) in enumerate(rows):
        base = top + i * pitch + pitch * 0.62
        cv.text(x0 + 20, base, name, size=11, fill=INK70)
        cv.text(x1 - 96, base, cpu, size=11, fill=INK100 if i == 0 else INK70, anchor="end")
        right_runs(cv, x1 - 20, base, [(mem, INK70, 400), (unit, INK45, 400)],
                   size=11, gap=5)
        cv.line(x0 + 20, top + (i + 1) * pitch - 5, x1 - 20, top + (i + 1) * pitch - 5, ROWLINE)


def draw_disk(cv, x0, y0, x1, y1):
    hb = y0 + 28
    cv.text(x0 + 20, hb, "DISK", size=10, fill=INK100, weight=600, ls=1.6)
    ux = x0 + 520
    cv.text(ux, hb, "USAGE", size=10, fill=INK45, weight=600, anchor="end", ls=1.2)
    cv.text(x0 + 760, hb, "CAPACITY", size=10, fill=INK45, weight=600, anchor="end", ls=1.2)
    cv.text(x1 - 20, hb, "TYPE", size=10, fill=INK45, weight=600, anchor="end", ls=1.2)
    cv.line(x0 + 20, y0 + 36, x1 - 20, y0 + 36, INK25)
    top = y0 + 44
    for i, (name, usage, cap, cunit, dtype) in enumerate(DISKS):
        base = top + i * 30 + 19
        cv.text(x0 + 20, base, name, size=11, fill=INK70)
        hot = float(usage.rstrip("%")) >= 90
        cv.text(ux, base, usage, size=11, fill=ALERT if hot else INK70, anchor="end")
        right_runs(cv, x0 + 760, base, [(cap, INK70, 400), (cunit, INK45, 400)],
                   size=11, gap=5)
        cv.text(x1 - 20, base, dtype, size=11, fill=INK45, anchor="end")
        cv.line(x0 + 20, top + (i + 1) * 30 - 5, x1 - 20, top + (i + 1) * 30 - 5, ROWLINE)


def lattice(cv, w, h):
    mx = ((w - 50) % 50) / 2
    my = ((h - 50) % 50) / 2
    x = 25 + mx
    while x <= w - 20:
        y = 25 + my
        while y <= h - 20:
            cv.circle(x, y, 1, fill=LATTICE)
            y += 50
        x += 50


def build_standard():
    cv = Canvas(1440, 900)
    lattice(cv, 1440, 900)
    panels = [
        (45, 25, 345, 325), (395, 25, 1395, 325), (45, 375, 745, 675),
        (795, 425, 1095, 625), (1145, 375, 1395, 875), (45, 725, 1095, 875),
    ]
    for p in panels:
        cv.brackets(*p)
    draw_dial(cv, 195, 175, 145, 1.0)
    draw_memory(cv, 395, 25, 1395, 325)
    draw_network(cv, 45, 375, 745, 675)
    draw_probes(cv, 795, 425, 1095, 625)
    draw_processes(cv, 1145, 375, 1395, 875, PROCS_STD, 34)
    draw_disk(cv, 45, 725, 1095, 875)
    cv.write("design_refresh_standard.svg")


def build_ultrawide():
    cv = Canvas(2400, 600)
    lattice(cv, 2400, 600)
    panels = [
        (25, 25, 575, 575), (625, 25, 1475, 575), (1525, 25, 2025, 375),
        (2075, 25, 2375, 375), (1525, 425, 2375, 575),
    ]
    for p in panels:
        cv.brackets(*p)
    draw_dial(cv, 300, 300, 265, 265 / 145)
    draw_memory(cv, 625, 25, 1475, 575)
    draw_network(cv, 1525, 25, 2025, 375)
    draw_probes(cv, 2075, 25, 2375, 375)
    draw_processes(cv, 1525, 425, 2375, 575, PROCS_UW, 30)
    cv.write("design_refresh_ultrawide.svg")


if __name__ == "__main__":
    build_standard()
    build_ultrawide()
