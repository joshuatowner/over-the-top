#!/usr/bin/env python3
"""UX Reviewer #2 — visual refresh POC mockup generator.

Renders two standalone SVGs (1440x900 standard, 2400x600 ultrawide) of the
Over-the-Top v2 dashboard with the proposed "Signal & Substrate" refresh:
tonal hierarchy, unified caption headers, recessed plates, restrained accent.

Run:  python3 generate_mockups.py
Then: rsvg-convert -w W -h H in.svg -o out.png
"""
import math
import random

# ---------------------------------------------------------------- tokens ---
BG          = "#242424"
PLATE       = "#1E1E1E"   # recessed widget plate (figure-ground)
PLATE_EDGE  = "#2A2A2A"
LATTICE     = "#2C2C2C"
HAIRLINE    = "#2C2C2C"
ROW_LINE    = "#262626"

T_WHITE     = "#FFFFFF"   # primary / hero
T_HI        = "#E4E4E4"   # strong values
T_MID       = "#9E9E9E"   # secondary values
T_DIM       = "#6B6B6B"   # context ticks / old history
T_FAINT     = "#3A3A3A"   # guides, inactive arcs
T_TITLE     = "#A6A6A6"   # widget caption titles
T_CAP       = "#8F8F8F"   # small captions / units

FREE_CELL   = "#2A2A2A"
CACHE_CELL  = "#7E7E7E"
ALERT       = "#D03434"   # single semantic accent (thresholds / errors)

FONT = "Exo, sans-serif"


def pt(cx, cy, r, ang_deg):
    a = math.radians(ang_deg)
    return (cx + r * math.cos(a), cy + r * math.sin(a))


def mix(c1, c2, t):
    t = max(0.0, min(1.0, t))
    a = [int(c1[i:i + 2], 16) for i in (1, 3, 5)]
    b = [int(c2[i:i + 2], 16) for i in (1, 3, 5)]
    return "#%02X%02X%02X" % tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def sector(cx, cy, r0, r1, a0, a1):
    """Annulus sector path, angles deg, screen coords (y down)."""
    if r1 - r0 < 0.2:
        return ""
    large = 1 if (a1 - a0) > 180 else 0
    x0, y0 = pt(cx, cy, r1, a0)
    x1, y1 = pt(cx, cy, r1, a1)
    x2, y2 = pt(cx, cy, r0, a1)
    x3, y3 = pt(cx, cy, r0, a0)
    return (f"M {x0:.2f} {y0:.2f} A {r1:.2f} {r1:.2f} 0 {large} 1 {x1:.2f} {y1:.2f} "
            f"L {x2:.2f} {y2:.2f} A {r0:.2f} {r0:.2f} 0 {large} 0 {x3:.2f} {y3:.2f} Z")


def text(x, y, s, cls, anchor="start"):
    return f'<text x="{x:.1f}" y="{y:.1f}" text-anchor="{anchor}" class="{cls}">{s}</text>'


def plate(x, y, w, h, title, stat=None):
    out = [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8" '
           f'fill="{PLATE}" stroke="{PLATE_EDGE}"/>',
           text(x + 16, y + 25, title, "wtitle")]
    if stat:
        out.append(text(x + w - 16, y + 25, stat, "wstat", "end"))
    out.append(f'<line x1="{x+12}" y1="{y+35}" x2="{x+w-12}" y2="{y+35}" stroke="{HAIRLINE}"/>')
    return out


# ------------------------------------------------------------------ dial ----
def draw_cpu(x, y, w, h, stat):
    s = plate(x, y, w, h, "CPU", stat)
    cx, cy = x + w / 2, y + 35 + (h - 35) / 2 + 4
    r = min(w, h - 35) / 2 - 16

    # history tick backdrop (cleaner: 12 major, 60 minor)
    band0, band1 = 0.80 * r, 1.00 * r
    b = band1 - band0
    # faint full-circumference track so bars read as values on a gauge,
    # and the age seam at "now" (top) becomes a designed feature
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{(band0+band1)/2:.2f}" fill="none" '
             f'stroke="#262626" stroke-width="{b:.2f}"/>')
    for i in range(72):
        a = i * 5
        if i % 6 == 0:
            p0, p1, col = band0, band0 + 0.72 * b, T_DIM
        else:
            p0, p1, col = band0, band0 + 0.45 * b, "#333333"
        x0, y0 = pt(cx, cy, p0, a)
        x1, y1 = pt(cx, cy, p1, a)
        s.append(f'<line x1="{x0:.2f}" y1="{y0:.2f}" x2="{x1:.2f}" y2="{y1:.2f}" stroke="{col}"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{band1:.2f}" fill="none" stroke="{T_FAINT}"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{band0:.2f}" fill="none" stroke="{T_FAINT}"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{band0+0.25*b:.2f}" fill="none" stroke="{ROW_LINE}"/>')

    # history bars: 60 sectors, tonal ramp recent->old (context recedes)
    hist = [66, 58, 71, 63, 55, 60, 74, 82, 69, 57, 49, 52, 61, 68, 77,
            84, 91, 79, 65, 54, 47, 51, 59, 66, 72, 64, 56, 48, 44, 50,
            58, 67, 75, 83, 76, 62, 53, 46, 50, 57, 64, 70, 63, 55, 49,
            45, 52, 60, 68, 73, 66, 58, 51, 47, 53, 61, 69, 74, 67, 59, 52, 48]
    for i, v in enumerate(hist):
        a0 = i * 6 - 90 + 0.8   # "now" at 12 o'clock, age runs clockwise
        a1 = (i + 1) * 6 - 90 - 0.8
        r1 = band0 + b * (v / 100)
        col = mix(T_WHITE, "#666666", (i / 59) ** 0.85)
        s.append(f'<path d="{sector(cx, cy, band0, r1, a0, a1)}" fill="{col}"/>')

    # speed arc: 54 ticks over 270deg, gap at top-left
    sp0, sp1 = 0.65 * r, 0.75 * r
    active = 0.547  # 1.97 / 3.60 GHz
    n = 54
    for i in range(n):
        a = 270 + (i + 0.5) * (270 / n)
        x0, y0 = pt(cx, cy, sp0, a)
        x1, y1 = pt(cx, cy, sp1, a)
        col = T_HI if i / n < active else T_FAINT
        s.append(f'<line x1="{x0:.2f}" y1="{y0:.2f}" x2="{x1:.2f}" y2="{y1:.2f}" stroke="{col}"/>')

    # NOTE: v1's curved GHz textPath label is intentionally replaced by the
    # horizontal header stat ("1.97 / 3.60 GHz") — curved micro-type was the
    # least legible element on the dial (see UX_REVIEW.md).

    # per-core annulus: 8 wedges as clean radial bars
    c0, c1 = 0.40 * r, 0.60 * r
    cores = [72, 34, 88, 51, 23, 67, 45, 95]
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{c1:.2f}" fill="none" stroke="{ROW_LINE}"/>')
    s.append(f'<circle cx="{cx}" cy="{cy}" r="{c0:.2f}" fill="none" stroke="{ROW_LINE}"/>')
    for i, v in enumerate(cores):
        a0 = i * 45 + 2.2
        a1 = (i + 1) * 45 - 2.2
        r1 = c0 + (c1 - c0) * (v / 100)
        s.append(f'<path d="{sector(cx, cy, c0, r1, a0, a1)}" fill="#F2F2F2"/>')

    # temp orbit: dim->red lerp so hot dots pop
    temps = [62, 65, 68, 71, 74, 77, 81, 86, 92, 66, 64, 63]
    rdot = max(2.0, r * 0.019)
    for i, t in enumerate(temps):
        a = -90 + i * 30
        px, py = pt(cx, cy, 0.30 * r, a)
        col = mix("#9A9A9A", ALERT, (t - 70) / 25)
        s.append(f'<circle cx="{px:.2f}" cy="{py:.2f}" r="{rdot:.2f}" fill="{col}"/>')

    # center readout
    fs_n = max(30, r * 0.34)
    s.append(f'<text x="{cx:.1f}" y="{cy+fs_n*0.30:.1f}" text-anchor="middle" '
             f'font-size="{fs_n:.0f}" font-weight="200" fill="{T_WHITE}">66</text>')
    s.append(f'<text x="{cx:.1f}" y="{cy+fs_n*0.30+max(12, r*0.13):.1f}" text-anchor="middle" '
             f'font-size="{max(9, r*0.075):.1f}" font-weight="600" letter-spacing="2.5" '
             f'fill="{T_CAP}">CPU</text>')
    return s


# --------------------------------------------------------------- memory -----
def draw_memory(x, y, w, h, seed=1337):
    s = plate(x, y, w, h, "MEMORY", "9.01 / 16.0 GiB")
    legend_h = 22
    cols = (w - 32) // 12
    rows = (h - 35 - legend_h - 16) // 12
    gw, gh = cols * 12 - 4, rows * 12 - 4
    ox = x + (w - gw) / 2
    oy = y + 35 + 12
    rng = random.Random(seed)
    idx = list(range(cols * rows))
    rng.shuffle(idx)
    used = int(cols * rows * 0.55)
    cache = int(cols * rows * 0.10)
    rank = {i: k for k, i in enumerate(idx)}
    for r_ in range(rows):
        for c_ in range(cols):
            k = rank[r_ * cols + c_]
            px, py = ox + c_ * 12, oy + r_ * 12
            if k < used:
                col = T_WHITE
            elif k < used + cache:
                col = CACHE_CELL
            else:
                col = FREE_CELL
            s.append(f'<rect x="{px}" y="{py}" width="8" height="8" fill="{col}"/>')
    # legend for encoding clarity
    ly = y + h - legend_h / 2 - 2
    items = [("ACTIVE", T_WHITE), ("CACHE", CACHE_CELL), ("FREE", FREE_CELL)]
    widths = [58, 52, 46]
    total = sum(widths)
    lx = x + (w - total) / 2
    for (label, col), lw in zip(items, widths):
        s.append(f'<rect x="{lx:.0f}" y="{ly-6:.0f}" width="7" height="7" fill="{col}"/>')
        s.append(text(lx + 12, ly, label, "legend"))
        lx += lw
    return s


# --------------------------------------------------------------- network ----
def draw_network(x, y, w, h, seed=7):
    s = plate(x, y, w, h, "NETWORK  ·  eth0", None)
    s.append(text(x + w - 16, y + 25, "↑ 829 kB/s    ↓ 3.34 MB/s", "wstat", "end"))
    rng = random.Random(seed)
    mid = y + 35 + (h - 35) / 2
    up = [rng.uniform(0.08, 0.55) for _ in range(60)]
    dn = [rng.uniform(0.15, 0.95) for _ in range(60)]
    up[20], up[21] = 0.92, 0.64   # realistic burst spikes
    dn[35], dn[36] = 1.00, 0.71
    plots = [(y + 35 + 16, mid - 12, "↑ UP", up),
             (mid + 12, y + h - 14, "↓ DN", dn)]
    for top, bot, cap, series in plots:
        s.append(text(x + 16, top + 2, cap, "cap"))
        # faint gridlines
        for g in range(1, 3):
            gy = top + (bot - top) * g / 3
            s.append(f'<line x1="{x+16}" y1="{gy:.1f}" x2="{x+w-16}" y2="{gy:.1f}" stroke="{ROW_LINE}"/>')
        n = len(series)
        for i, v in enumerate(series):
            px = x + 16 + (w - 32) * i / (n - 1)
            py = bot - (bot - top - 14) * v - 2
            col = "#D6D6D6" if i >= n - 12 else mix("#7A7A7A", "#9E9E9E", v)
            s.append(f'<circle cx="{px:.1f}" cy="{py:.1f}" r="1.6" fill="{col}"/>')
    s.append(f'<line x1="{x+12}" y1="{mid:.1f}" x2="{x+w-12}" y2="{mid:.1f}" stroke="{HAIRLINE}"/>')
    return s


# ----------------------------------------------------------- ping / web -----
def draw_ping(x, y, w, h):
    s = plate(x, y, w, h, "PING")
    cx = x + w / 2
    hy = y + 35 + (h - 35) / 2 - 14
    hr = min(28, w * 0.18)
    pts = " ".join(f"{cx + hr * math.cos(math.radians(60 * i - 30)):.1f},"
                   f"{hy + hr * math.sin(math.radians(60 * i - 30)):.1f}" for i in range(6))
    s.append(f'<polygon points="{pts}" fill="none" stroke="{ALERT}" stroke-width="2"/>')
    s.append(text(cx, hy + 4, "ERR", "alert", "middle"))
    s.append(text(cx, hy + hr + 20, "8.8.8.8", "cap", "middle"))
    s.append(text(cx, hy + hr + 34, "no response", "capdim", "middle"))
    return s


def draw_web(x, y, w, h):
    s = plate(x, y, w, h, "WEB")
    cx = x + w / 2
    by = y + 35 + (h - 35) / 2 - 6
    s.append(f'<text x="{cx-6:.1f}" y="{by:.1f}" text-anchor="middle" font-size="34" '
             f'font-weight="200" fill="{T_WHITE}">53</text>')
    s.append(text(cx + 16, by, "ms", "cap"))
    s.append(text(cx, by + 22, "google.com", "cap", "middle"))
    return s


# ------------------------------------------------------------- tables -------
def draw_process(x, y, w, h, stat=None):
    pad = 12 if w < 300 else 16
    all_rows = [("cargo", "88.00", "320 MiB"), ("ott-ui", "31.25", "148 MiB"),
                ("chrome", "28.50", "1.0 GiB"), ("node", "15.50", "275 MiB"),
                ("fish", "9.25", "96 MiB"), ("python3", "7.75", "412 MiB"),
                ("Xorg", "5.50", "188 MiB"), ("pipewire", "3.25", "64 MiB")]
    n = 8 if h >= 400 else 5
    rows = all_rows[:n]
    s = plate(x, y, w, h, "PROCESS", stat or f"TOP {n}")
    hy = y + 35 + 16
    cpu_r = x + w - (64 if w < 300 else 84)
    mem_r = x + w - pad
    s.append(text(x + pad, hy, "NAME", "cap"))
    s.append(text(cpu_r, hy, "CPU", "cap", "end"))
    s.append(text(mem_r, hy, "MEM", "cap", "end"))
    avail = h - 35 - 26
    rh = min(56, avail // n)
    top = hy + 6 + (avail - rh * n) // 2
    for k, (name, cpu, mem) in enumerate(rows):
        ry = top + k * rh
        s.append(f'<line x1="{x+pad}" y1="{ry}" x2="{x+w-pad}" y2="{ry}" stroke="{ROW_LINE}"/>')
        ty = ry + rh // 2 + 4
        s.append(text(x + pad, ty, name, "cell"))
        s.append(text(cpu_r, ty, cpu, "cellhi", "end"))
        s.append(text(mem_r, ty, mem, "celldim", "end"))
    return s


def draw_disk(x, y, w, h, stat="2 DEVICES"):
    s = plate(x, y, w, h, "DISK", stat)
    pad = 12 if w < 700 else 16
    name_w = 150 if w < 700 else 220
    rows = [("sdb2", 93.9, "1.8 TB", "fuseblk"), ("nvme0n1p6", 64.1, "745.6 GB", "ext4")]
    hy = y + 35 + 16
    pct_r = x + w - (170 if w >= 700 else 150)
    cap_r = x + w - (86 if w >= 700 else 76)
    typ_r = x + w - pad
    s.append(text(x + pad, hy, "DEVICE", "cap"))
    s.append(text(pct_r, hy, "USAGE", "cap", "end"))
    s.append(text(cap_r, hy, "CAPACITY", "cap", "end"))
    s.append(text(typ_r, hy, "TYPE", "cap", "end"))
    avail = h - 35 - 26
    rh = min(52, avail // len(rows))
    top = hy + 6 + (avail - rh * len(rows)) // 2
    bar0 = x + pad + name_w
    bar1 = min(pct_r - 24, bar0 + 200)   # cap bar length so it stays subordinate
    for k, (name, pct, cap, typ) in enumerate(rows):
        ry = top + k * rh
        s.append(f'<line x1="{x+pad}" y1="{ry}" x2="{x+w-pad}" y2="{ry}" stroke="{ROW_LINE}"/>')
        ty = ry + rh // 2 + 4
        s.append(text(x + pad, ty, name, "cell"))
        # proportional usage bar; red only past 90% threshold
        byc = ry + rh // 2
        s.append(f'<rect x="{bar0:.0f}" y="{byc-2:.0f}" width="{max(20, bar1-bar0):.0f}" height="4" rx="2" fill="#2A2A2A"/>')
        fill = ALERT if pct > 90 else T_MID
        s.append(f'<rect x="{bar0:.0f}" y="{byc-2:.0f}" width="{max(4, (bar1-bar0)*pct/100):.0f}" height="4" rx="2" fill="{fill}"/>')
        s.append(text(pct_r, ty, f"{pct:.1f}%", "cellhi", "end"))
        s.append(text(cap_r, ty, cap, "celldim", "end"))
        s.append(text(typ_r, ty, typ, "celldim", "end"))
    return s


# ------------------------------------------------------------- assembly -----
STYLE = f"""<style>
text {{ font-family: {FONT}; }}
.wtitle {{ font-size: 11px; font-weight: 600; letter-spacing: 1.6px; fill: {T_TITLE}; }}
.wstat  {{ font-size: 12px; fill: {T_HI}; }}
.cap    {{ font-size: 9.5px; letter-spacing: 1.2px; fill: {T_CAP}; }}
.capdim {{ font-size: 9px; letter-spacing: 0.8px; fill: {T_DIM}; }}
.legend {{ font-size: 8.5px; letter-spacing: 1.1px; fill: {T_CAP}; }}
.alert  {{ font-size: 11px; font-weight: 600; letter-spacing: 1.5px; fill: {T_HI}; }}
.cell   {{ font-size: 11px; fill: #DDDDDD; }}
.cellhi {{ font-size: 11px; fill: {T_HI}; }}
.celldim {{ font-size: 10.5px; fill: {T_MID}; }}
</style>"""


def lattice(w, h):
    mx = ((w - 50) % 50) / 2
    my = ((h - 50) % 50) / 2
    out = []
    px = 25 + mx
    while px < w:
        py = 25 + my
        while py < h:
            out.append(f'<circle cx="{px}" cy="{py}" r="1" fill="{LATTICE}"/>')
            py += 50
        px += 50
    return out


def svg(w, h, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" '
            f'viewBox="0 0 {w} {h}">'
            f'<rect width="{w}" height="{h}" fill="{BG}"/>'
            f'{"".join(lattice(w, h))}{STYLE}{"".join(body)}</svg>')


def standard():
    b = []
    b += draw_cpu(45, 25, 300, 300, "1.97 / 3.60 GHz")
    b += draw_memory(395, 25, 1000, 300)
    b += draw_network(45, 375, 700, 250)
    b += draw_ping(795, 375, 150, 250)
    b += draw_web(995, 375, 150, 250)
    b += draw_process(1195, 375, 200, 500)
    b += draw_disk(45, 675, 1100, 200)
    return svg(1440, 900, b)


def ultrawide():
    b = []
    b += draw_cpu(25, 25, 550, 550, "1.97 / 3.60 GHz")
    b += draw_memory(625, 25, 700, 550, seed=2024)
    b += draw_network(1375, 25, 500, 300)
    b += draw_disk(1375, 375, 500, 200)
    b += draw_ping(1925, 25, 200, 250)
    b += draw_web(2175, 25, 200, 250)
    b += draw_process(1925, 325, 450, 250)
    return svg(2400, 600, b)


if __name__ == "__main__":
    with open("design_refresh_standard.svg", "w") as f:
        f.write(standard())
    with open("design_refresh_ultrawide.svg", "w") as f:
        f.write(ultrawide())
    print("wrote design_refresh_standard.svg, design_refresh_ultrawide.svg")