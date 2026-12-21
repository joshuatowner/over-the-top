#!/usr/bin/env python3
"""C8 — Open-Ended Creative Redesign #2: "Thick-Film Hybrid Plate".

Over-the-Top v2 reimagined as a military thick-film hybrid microcircuit:
one full-bleed substrate plate (#242424 dot lattice), sections expressed as
component footprints with silkscreen designators (U1, U2, X1, J2, U3/U4, U5,
S1..S3), 45-degree trace routing with vias, brass-plated edge fingers, pin-1
dots and registration crosses. Breaks the 6-box grid entirely; density stays
at precision-instrument level. All five HUD anchors held:
  1. complex instrument density          2. CPU dial ring contrast as-is
  3. dense vertical-column net dotflow   4. 2.5px stroked ERR-red / OK-white hexes
  5. unclipped process names (chrome, rust-analyzer)
"""
import math
import random

BG = "#242424"
LAT = "#2e2e2e"
INK = "#ececec"
MID = "#b9b9b9"
DIM = "#8a8a8a"
FAINT = "#3a3a3a"
TRACE = "#343434"
BRASS = "#9c8557"
RED = "#c40606"
PANEL = "#282828"
WINDOW = "#1c1c1c"
FONT = "Exo, 'DejaVu Sans', sans-serif"


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


class SVG:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.out = []

    def rect(self, x, y, w, h, fill="none", stroke="none", sw=1, opacity=1):
        o = f' opacity="{opacity}"' if opacity != 1 else ""
        self.out.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" '
                        f'fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{o}/>')

    def line(self, x1, y1, x2, y2, stroke=FAINT, sw=1):
        self.out.append(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
                        f'stroke="{stroke}" stroke-width="{sw}"/>')

    def circle(self, cx, cy, r, fill="none", stroke="none", sw=1):
        self.out.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" '
                        f'fill="{fill}" stroke="{stroke}" stroke-width="{sw}"/>')

    def text(self, x, y, s, size=11, fill=MID, weight=400, anchor="start", ls=None):
        l = f' letter-spacing="{ls}"' if ls else ""
        self.out.append(f'<text x="{x:.1f}" y="{y:.1f}" font-family="{FONT}" '
                        f'font-size="{size}" font-weight="{weight}" fill="{fill}" '
                        f'text-anchor="{anchor}"{l}>{esc(s)}</text>')

    def path(self, d, stroke=TRACE, sw=1):
        self.out.append(f'<path d="{d}" stroke="{stroke}" stroke-width="{sw}" fill="none"/>')

    def save(self, path):
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.w}" height="{self.h}" '
                f'viewBox="0 0 {self.w} {self.h}"><defs>'
                f'<pattern id="lat" width="50" height="50" patternUnits="userSpaceOnUse">'
                f'<circle cx="0.5" cy="0.5" r="0.9" fill="{LAT}"/></pattern>'
                f'<pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" '
                f'patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="6" '
                f'stroke="{DIM}" stroke-width="1.2" opacity="0.55"/></pattern></defs>'
                f'<rect width="{self.w}" height="{self.h}" fill="{BG}"/>'
                f'<rect width="{self.w}" height="{self.h}" fill="url(#lat)"/>')
        with open(path, "w") as f:
            f.write(head + "\n".join(self.out) + "</svg>\n")


# ---------------------------------------------------------------- primitives

def cross(svg, x, y, r=6, stroke=FAINT):
    svg.line(x - r, y + 0.5, x + r, y + 0.5, stroke, 1)
    svg.line(x + 0.5, y - r, x + 0.5, y + r, stroke, 1)


def designator(svg, x, y, tag, title):
    w = 8 + 7.2 * len(tag)
    svg.rect(x, y - 11, w, 15, stroke=FAINT, sw=1)
    svg.text(x + w / 2, y, tag, 10, MID, 700, "middle", 0.5)
    svg.text(x + w + 8, y, title, 10.5, DIM, 500, "start", 1.6)


def via(svg, x, y):
    svg.circle(x, y, 2.6, fill=BG, stroke=FAINT, sw=1)
    svg.circle(x, y, 0.9, fill=FAINT)


def trace(svg, pts):
    svg.path("M " + " L ".join(f"{p[0]:.1f} {p[1]:.1f}" for p in pts), TRACE, 1)
    via(svg, *pts[0])
    via(svg, *pts[-1])


def hex_path(cx, cy, r):
    pts = []
    for i in range(6):
        a = math.radians(90 + 60 * i)  # pointy-top
        pts.append((cx + r * math.cos(a), cy - r * math.sin(a)))
    return "M " + " L ".join(f"{x:.1f} {y:.1f}" for x, y in pts) + " Z", pts


# ---------------------------------------------------------------- widgets

def cpu_can(svg, cx, cy, R=132, gh_below=False):
    """U1 — hermetic metal-can package housing the CPU dial (contrast as-is)."""
    for i in range(13):  # bottom pin row (brass)
        a = math.radians(20 + i * 10)
        svg.line(cx + (R + 2) * math.cos(a), cy + (R + 2) * math.sin(a),
                 cx + (R + 11) * math.cos(a), cy + (R + 11) * math.sin(a), BRASS, 2.4)
    svg.circle(cx, cy, R + 1.5, fill=PANEL, stroke="#4a4a4a", sw=1.5)
    svg.circle(cx, cy, R - 8, stroke=FAINT, sw=1)
    r_mid = R - 24  # outer history ring: 72 segments, full contrast
    seg = 360 / 72
    for i in range(72):
        a0 = math.radians(-90 + i * seg + 1.4)
        a1 = math.radians(-90 + (i + 1) * seg - 1.4)
        bright = i < 50 or (56 <= i < 66)
        col = "#f0f0f0" if bright else "#7d7d7d"
        svg.path(f"M {cx + r_mid * math.cos(a0):.1f} {cy + r_mid * math.sin(a0):.1f} "
                 f"A {r_mid} {r_mid} 0 0 1 "
                 f"{cx + r_mid * math.cos(a1):.1f} {cy + r_mid * math.sin(a1):.1f}", col, 20)
    for i in range(60):  # tick ring
        a = math.radians(-90 + i * 6)
        major = i % 5 == 0
        r1 = R - 42
        r2 = R - 50 if major else R - 46
        svg.line(cx + r1 * math.cos(a), cy + r1 * math.sin(a),
                 cx + r2 * math.cos(a), cy + r2 * math.sin(a),
                 "#a8a8a8" if major else "#5c5c5c", 2 if major else 1)
    r_load = R - 62  # load arcs, 66% lit
    for i in range(12):
        a0 = math.radians(-90 + i * 30 + 4)
        a1 = math.radians(-90 + (i + 1) * 30 - 4)
        col = "#f0f0f0" if i < 8 else "#3d3d3d"
        svg.path(f"M {cx + r_load * math.cos(a0):.1f} {cy + r_load * math.sin(a0):.1f} "
                 f"A {r_load} {r_load} 0 0 1 "
                 f"{cx + r_load * math.cos(a1):.1f} {cy + r_load * math.sin(a1):.1f}", col, 15)
    svg.circle(cx, cy, R - 76, fill=BG, stroke="#3d3d3d", sw=1)
    for i in range(4):  # red cardinal dots
        a = math.radians(45 + 90 * i)
        svg.circle(cx + (R - 86) * math.cos(a), cy + (R - 86) * math.sin(a), 2.4, fill=RED)
    svg.text(cx, cy + 6, "66", 42, INK, 700, "middle", 1)
    svg.text(cx, cy + 24, "CPU", 10.5, MID, 500, "middle", 2.5)
    if gh_below:  # small can: windowed caption sits under the package
        svg.rect(cx - 62, cy + R + 16, 124, 16, fill=WINDOW, stroke=FAINT, sw=1)
        svg.text(cx, cy + R + 28, "1.97 GHz / 3.60 GHz", 10, "#c9c9c9", 500,
                 "middle", 0.6)
    else:
        svg.rect(cx - 66, cy + 36, 132, 17, fill=WINDOW, stroke=FAINT, sw=1)
        svg.text(cx, cy + 48.5, "1.97 GHz / 3.60 GHz", 10, "#c9c9c9", 500, "middle", 0.6)
    svg.circle(cx - R - 6, cy - R + 22, 3, fill=MID)  # pin-1 dot


def mem_chip(svg, x, y, w, h, tag, used, total):
    """U2x — EPROM-window chip; lit window from bottom = used fraction."""
    for i in range(7):
        py = y + 8 + i * ((h - 16) / 6)
        svg.rect(x - 6, py - 2, 6, 4, fill=BRASS)
        svg.rect(x + w, py - 2, 6, 4, fill=BRASS)
    svg.rect(x, y, w, h, fill=PANEL, stroke="#3d3d3d", sw=1)
    svg.circle(x + 10, y + 10, 2.5, stroke=DIM, sw=1)
    wx, wy, ww, wh = x + 16, y + 20, w - 32, h - 40
    svg.rect(wx, wy, ww, wh, fill=WINDOW, stroke=FAINT, sw=1)
    fh = wh * used / total
    svg.rect(wx + 1, wy + wh - fh, ww - 2, fh - 1, fill="#e6e6e6")
    for i in range(1, 4):  # ruling over unlit window only
        ry = wy + wh * i / 4
        if ry < wy + wh - fh:
            svg.line(wx, ry + 0.5, wx + ww, ry + 0.5, "#2f2f2f", 1)
    svg.text(x + 2, y - 5, tag, 9.5, DIM, 500, "start", 0.8)
    svg.text(x + w / 2, y + h + 12, f"{used:.2f}/{total:.0f} GiB", 9.5, MID, 500,
             "middle", 0.4)


def swap_x1(svg, x, y, w=200):
    svg.rect(x, y, w, 44, fill=PANEL, stroke="#3d3d3d", sw=1)
    svg.rect(x + 12, y + 10, w - 24, 24, fill=WINDOW, stroke=FAINT, sw=1)
    svg.rect(x + 13, y + 11, (w - 26) * (2.31 / 8.0), 22, fill="#e6e6e6")
    for i in range(8):
        svg.line(x + 12 + i * ((w - 24) / 7), y + 34, x + 12 + i * ((w - 24) / 7),
                 y + 42, BRASS, 2)
    svg.text(x + w + 8, y + 27, "Y1", 10, DIM, 500, "start", 0.8)


def qfn_hex(svg, cx, cy, r, inner_txt, sub, head, head_sub, err):
    stroke = RED if err else "#d6d6d6"
    d, pts = hex_path(cx, cy, r)
    svg.path(d, stroke, 2.5)
    svg.path(hex_path(cx, cy, r - 9)[0], "#3d3d3d", 1)
    for (px, py) in pts:
        svg.rect(px - 3, py - 3, 6, 6, fill=BRASS)
    svg.text(cx, cy - 2, inner_txt, 15, "#f0d4d4" if err else INK, 700, "middle", 1.5)
    svg.text(cx, cy + 14, sub, 9, DIM, 500, "middle", 0.6)
    svg.text(cx, cy - r - 24, head, 12.5, INK, 700, "middle", 1.5)
    svg.text(cx, cy - r - 11, head_sub, 9.5, DIM, 500, "middle", 0.6)


def dotflow(svg, x, y, w, h, seed):
    """J2 — dense vertical-column dotflow (connector pin field). Never sparse."""
    rnd = random.Random(seed)
    pitch = 6
    n = int(w // pitch)
    for c in range(n):
        base = rnd.random()
        col_h = min(h, max(2, int(h * (0.3 + 0.7 * base) * (0.7 + 0.3 * rnd.random()))))
        dots = max(3, int(col_h / pitch))
        off = rnd.random() * pitch
        for d in range(dots):
            yy = y + h - off - d * pitch
            if yy < y:
                break
            a = 0.4 + 0.6 * (1 - d / max(1, dots - 1)) * (0.65 + 0.35 * base)
            svg.rect(x + c * pitch + 1.8, yy, 2.4, 2.4, fill="#dcdcdc",
                     opacity=min(1, a))


def process_ledger(svg, x, y, w, rows):
    svg.text(x, y, "PROCESS", 12, INK, 700, "start", 1.4)
    svg.text(x + w - 82, y, "CPU", 10, DIM, 500, "end", 1)
    svg.text(x + w, y, "MEM", 10, DIM, 500, "end", 1)
    svg.line(x, y + 7.5, x + w, y + 7.5, FAINT, 1)
    ry = y
    for (name, cpu, mem) in rows:
        ry += 25
        svg.text(x, ry, name, 12, "#e2e2e2", 500)
        svg.text(x + w - 82, ry, cpu, 11.5, MID, 500, "end")
        svg.text(x + w, ry, mem, 11.5, DIM, 400, "end")
        svg.line(x, ry + 7.5, x + w, ry + 7.5, "#2e2e2e", 1)


def disk_bay(svg, x, y, w, tag, name, cap, parts, crit):
    """S# — edge-connector storage bay: proportional segment bar + ledger."""
    designator(svg, x, y + 10, tag, f"{name} · {cap}")
    if crit:
        svg.rect(x + w - 40, y - 2, 40, 15, fill=RED)
        svg.text(x + w - 20, y + 9.5, "CRIT", 9.5, "#ffffff", 700, "middle", 1)
    by, bh = y + 20, 22
    segs = [(p[0], p[1], p[2], False) for p in parts]
    free_total = sum(p[3] for p in parts)
    if free_total > 0:
        segs.append(("free", free_total, 0, True))
    scale = (w - 4) / sum(s[1] for s in segs)
    sx = x + 2
    for (_pn, psize, pct, is_free) in segs:
        sw = max(6, psize * scale)
        svg.rect(sx, by, sw - 1, bh, fill=WINDOW, stroke=FAINT, sw=1)
        if is_free:
            svg.rect(sx + 1, by + 1, sw - 3, bh - 2, fill="url(#hatch)")
        else:
            fh = (bh - 2) * pct / 100
            svg.rect(sx + 1, by + bh - 1 - fh, sw - 3, fh, fill=RED if crit else "#e6e6e6")
        sx += sw
    ly = by + bh + 16
    for (pname, _ps, pct, free, mount) in parts:
        svg.text(x + 2, ly, f"{pname} {mount}", 10, MID, 500)
        right = f"{free:.0f} GiB free" if pname == "--" else f"{pct:.1f}%"
        svg.text(x + w - 2, ly, right, 10, RED if crit else DIM, 500, "end")
        ly += 14
    return ly


def data_matrix(svg, x, y, n=12, m=5, seed=7):
    rnd = random.Random(seed)
    for r in range(n):
        for c in range(n):
            if rnd.random() < 0.45:
                svg.rect(x + c * m, y + r * m, m - 1, m - 1, fill=MID)


def thermal_bar(svg, x, y, w, pct=61):
    svg.rect(x, y, w, 30, fill=WINDOW, stroke=FAINT, sw=1)
    n = int((w - 8) / 10)
    lit = int(n * pct / 100)
    for i in range(n):
        svg.rect(x + 4 + i * 10, y + 8, 7, 14, fill="#e6e6e6" if i < lit else "#3d3d3d")
    sx = x + 4 + lit * 10 + 2
    svg.line(sx + 0.5, y - 3, sx + 0.5, y + 33, DIM, 1)


# ---------------------------------------------------------------- chrome

def board_chrome(svg, w, h, inset=16):
    x0, y0 = inset + 0.5, inset + 0.5
    svg.rect(x0, y0, w - 2 * inset, h - 2 * inset, stroke=FAINT, sw=1)
    for (cx, cy) in [(x0 + 14, y0 + 14), (x0 + w - 2 * inset - 14, y0 + 14),
                     (x0 + 14, y0 + h - 2 * inset - 14),
                     (x0 + w - 2 * inset - 14, y0 + h - 2 * inset - 14)]:
        cross(svg, cx, cy, 5)
    svg.circle(w / 2, y0 + 9, 3.5, fill=BG, stroke=FAINT, sw=1)
    svg.circle(w / 2, y0 + h - 2 * inset - 9, 3.5, fill=BG, stroke=FAINT, sw=1)


def edge_fingers(svg, x, y, n, fw=14, gap=9):
    for i in range(n):
        svg.rect(x + i * (fw + gap), y, fw, 15, fill="#6b5c3d")


def top_strip(svg, w, right_txt, y=36):
    svg.text(28, y, "OVER-THE-TOP v2 · THICK-FILM HYBRID PLATE", 12.5, INK, 700,
             "start", 2.2)
    svg.text(w - 28, y, right_txt, 10, DIM, 500, "end", 1.2)
    svg.line(28, y + 10.5, w - 28, y + 10.5, FAINT, 1)


# ---------------------------------------------------------------- datasets

PROCS = [("cargo", "88.00", "320.0 MiB"), ("ott-ui", "31.25", "148.0 MiB"),
         ("chrome", "28.50", "1.01 GiB"), ("rust-analyzer", "24.50", "512.0 MiB"),
         ("node", "15.50", "275.0 MiB"), ("xorg", "2.10", "96.0 MiB")]

DISKS = [
    ("S1", "NVME0N1", "1.0 TB", [
        ("p1", 0.5, 22.0, 0.0, "/boot"), ("p2", 745.6, 64.1, 0.0, "/"),
        ("p3", 200.0, 41.2, 0.0, "/home"), ("--", 0.0, 0.0, 78.0, "unalloc")], False),
    ("S2", "SDB", "1.8 TB", [
        ("sdb1", 400.0, 91.4, 0.0, "/var"), ("sdb2", 1400.0, 93.9, 0.0, "/data")], True),
    ("S3", "SDA", "2.0 TB", [
        ("sda1", 1800.0, 57.3, 0.0, "/mnt"), ("--", 0.0, 0.0, 200.0, "unalloc")], False),
]

NOTES = ["SDB1/SDB2 BOTH ≥90% — SCHEDULE PURGE",
         "ETH0 DN BURST 3.34 MB/s — WITHIN BUDGET",
         "PING 8.8.8.8 UNREACHABLE — U3 FAULT LATCHED"]


# ---------------------------------------------------------------- sheets

def build_standard(path):
    svg = SVG(1440, 900)
    board_chrome(svg, 1440, 900)
    top_strip(svg, 1440, "REV 2.0 · LOT 8842-C · SN 0042 · 2026-12-21")

    # trace layer (under silkscreen + packages), routed through empty corridors
    trace(svg, [(230, 412), (230, 444), (290, 444)])
    trace(svg, [(230, 126), (230, 100), (634, 100), (686, 152)])
    trace(svg, [(640, 600), (640, 700), (700, 760), (700, 800)])
    trace(svg, [(770, 682), (770, 780), (700, 850)])

    # U1 CPU can — left column
    designator(svg, 60, 84, "U1", "CPU CORE · 8-CORE")
    cpu_can(svg, 230, 262)

    # J2 network connector field — left column, lower
    designator(svg, 60, 462, "J2", "NETWORK · ETH0")
    svg.text(400, 462, "^UP 829 kB/s", 11, MID, 500, "end")
    svg.text(620, 462, "vDN 3.34 MB/s", 11, MID, 500, "end")
    svg.rect(60, 474, 560, 118, stroke=FAINT, sw=1)
    dotflow(svg, 66, 480, 548, 106, 11)
    svg.text(60, 608, "TX", 9.5, DIM, 500, "start", 1)
    svg.rect(60, 616, 560, 78, stroke=FAINT, sw=1)
    dotflow(svg, 66, 622, 548, 66, 22)
    svg.text(60, 710, "RX", 9.5, DIM, 500, "start", 1)
    for i in range(24):
        svg.rect(66 + i * 23, 720, 10, 12, fill=BRASS)
    svg.text(60, 752, "J2 PINOUT 1 TX+ 2 TX− 3 RX+ 4 RX− · SHIELDED", 9, DIM, 400,
             "start", 0.6)

    # U2 memory chips 2x2 + X1 swap — middle column
    designator(svg, 680, 84, "U2", "MEMORY · 9.01 / 16.0 GiB")
    banks = [(2.94, 4.0), (3.12, 4.0), (1.94, 4.0), (1.01, 4.0)]
    for i, (u, t) in enumerate(banks):
        mem_chip(svg, 692 + (i % 2) * 180, 116 + (i // 2) * 130, 150, 100,
                 f"U2{'ABCD'[i]}", u, t)
    designator(svg, 680, 396, "X1", "SWAP · 2.31 / 8.00 GiB")
    swap_x1(svg, 692, 410)
    designator(svg, 932, 396, "U6", "TEMP")
    svg.rect(932, 410, 100, 44, fill=PANEL, stroke="#3d3d3d", sw=1)
    svg.rect(940, 420, 84, 24, fill=WINDOW, stroke=FAINT, sw=1)
    svg.rect(941, 421, 82 * 0.61, 22, fill="#e6e6e6")
    svg.text(982, 468, "61°C", 10, MID, 500, "middle", 0.6)

    # U3/U4 hex QFN packages — middle column, lower
    designator(svg, 680, 512, "U3", "LINK STATE")
    qfn_hex(svg, 770, 622, 52, "ERR", "icmp", "PING", "DNS 8.8.8.8", True)
    qfn_hex(svg, 930, 622, 52, "53", "tls rtt", "WEB", "google.com", False)
    # test-point cluster
    for i, tp in enumerate(["TP1", "TP2", "TP3", "TP4"]):
        svg.circle(800 + i * 40, 726, 4, fill=BG, stroke=BRASS, sw=1.2)
        svg.text(800 + i * 40, 744, tp, 8.5, DIM, 500, "middle", 0.5)

    # U5 process ledger — right column top
    designator(svg, 1060, 84, "U5", "PROCESS TABLE")
    process_ledger(svg, 1060, 116, 320, PROCS)

    # storage bays stacked — right column
    svg.text(1060, 316, "STORAGE BANK", 10.5, DIM, 500, "start", 1.6)
    svg.line(1060, 322.5, 1380, 322.5, FAINT, 1)
    disk_bay(svg, 1060, 336, 320, *DISKS[0][:3], DISKS[0][3], DISKS[0][4])
    disk_bay(svg, 1060, 470, 320, *DISKS[1][:3], DISKS[1][3], DISKS[1][4])
    disk_bay(svg, 1060, 566, 320, *DISKS[2][:3], DISKS[2][3], DISKS[2][4])

    # notes block + folio + edge fingers
    svg.line(1060, 690.5, 1380, 690.5, FAINT, 1)
    svg.text(1060, 708, "NOTES", 10, MID, 700, "start", 1.4)
    ny = 726
    for n in NOTES:
        svg.text(1060, ny, n, 9.5, DIM, 400, "start", 0.4)
        ny += 15
    # EA assembly block + data-matrix stamp (bottom-left void)
    designator(svg, 60, 782, "EA", "ASSEMBLY")
    ay = 802
    for ln in ["SUBSTRATE ALN · FINISH ENIG", "TORQUE 0.6 N·M · QA-07",
               "LOT 8842-C · WAVE SOLDERED"]:
        svg.text(60, ay, ln, 9.5, DIM, 400, "start", 0.4)
        ay += 15
    data_matrix(svg, 360, 774, 12, 5, 7)
    svg.text(360, 846, "MATRIX 8842-C/01", 8.5, DIM, 500, "start", 0.5)
    svg.text(60, 866, "C8 · HYBRID PLATE · SHEET 1/1 · ALL DIMS MM", 9.5, DIM, 500,
             "start", 1.0)
    edge_fingers(svg, 420, 852, 26)
    svg.text(1080, 864, "EDGE FOLIO J3 →", 9, DIM, 500, "start", 0.8)
    svg.save(path)


def build_ultrawide(path):
    svg = SVG(2400, 600)
    board_chrome(svg, 2400, 600, 12)
    top_strip(svg, 2400, "REV 2.0 · LOT 8842-C · 2026-12-21", 30)

    trace(svg, [(170, 356), (170, 368), (230, 368)])
    trace(svg, [(170, 100), (170, 88), (300, 88), (336, 124)])
    trace(svg, [(1775, 244), (1775, 300), (1725, 350), (1725, 372)])

    # U1 CPU can — far left
    designator(svg, 40, 66, "U1", "CPU CORE")
    cpu_can(svg, 170, 216, R=112, gh_below=True)

    # U2 memory row + X1 — left-centre
    designator(svg, 330, 66, "U2", "MEMORY · 9.01 / 16.0 GiB")
    banks = [(2.94, 4.0), (3.12, 4.0), (1.94, 4.0), (1.01, 4.0)]
    for i, (u, t) in enumerate(banks):
        mem_chip(svg, 342 + i * 168, 96, 140, 92, f"U2{'ABCD'[i]}", u, t)
    designator(svg, 330, 262, "X1", "SWAP")
    swap_x1(svg, 342, 276, 180)
    # U6 thermal segment bar (centre void)
    designator(svg, 560, 262, "U6", "THERMAL · 61°C")
    thermal_bar(svg, 560, 276, 440)
    svg.text(560, 326, "FAN0 4200 RPM · FAN1 3800 RPM", 9.5, DIM, 400, "start", 0.4)
    svg.text(560, 341, "AMBIENT 24.1°C · VRM 68°C", 9.5, DIM, 400, "start", 0.4)

    # J2 network field — centre
    designator(svg, 1040, 66, "J2", "NETWORK · ETH0")
    svg.text(1360, 66, "^UP 829 kB/s", 11, MID, 500, "end")
    svg.text(1560, 66, "vDN 3.34 MB/s", 11, MID, 500, "end")
    svg.rect(1040, 78, 520, 108, stroke=FAINT, sw=1)
    dotflow(svg, 1046, 84, 508, 96, 33)
    svg.text(1040, 202, "TX", 9.5, DIM, 500, "start", 1)
    svg.rect(1040, 210, 520, 72, stroke=FAINT, sw=1)
    dotflow(svg, 1046, 216, 508, 60, 44)
    svg.text(1040, 298, "RX", 9.5, DIM, 500, "start", 1)
    for i in range(22):
        svg.rect(1046 + i * 23, 306, 10, 12, fill=BRASS)

    # U3/U4 hexes — centre-right
    designator(svg, 1620, 66, "U3", "LINK STATE")
    qfn_hex(svg, 1700, 190, 48, "ERR", "icmp", "PING", "8.8.8.8", True)
    qfn_hex(svg, 1850, 190, 48, "53", "tls", "WEB", "google.com", False)
    for i, tp in enumerate(["TP1", "TP2", "TP3"]):
        svg.circle(1660 + i * 40, 300, 4, fill=BG, stroke=BRASS, sw=1.2)
        svg.text(1660 + i * 40, 318, tp, 8.5, DIM, 500, "middle", 0.5)

    # U5 ledger — right
    designator(svg, 1960, 66, "U5", "PROCESS TABLE")
    process_ledger(svg, 1960, 98, 400, PROCS)
    # notes + matrix stamp (right void)
    svg.line(1960, 288.5, 2360, 288.5, FAINT, 1)
    svg.text(1960, 306, "NOTES", 10, MID, 700, "start", 1.4)
    ny = 324
    for n in NOTES:
        svg.text(1960, ny, n, 9.5, DIM, 400, "start", 0.4)
        ny += 15
    data_matrix(svg, 2280, 296, 12, 5, 17)

    # SMART/alarm annunciator strip (bottom void)
    cells = [("SDB2 SMART · REALLOC 41", 340, False), ("PENDING SECTORS 12", 300, False),
             ("BAY TEMP 47°C", 260, False), ("REMAP REQUIRED", 300, True)]
    cx = 40
    for (txt, cw, is_crit) in cells:
        if is_crit:
            svg.rect(cx, 506, cw, 36, fill=RED)
            svg.text(cx + cw / 2, 528, txt, 10, "#ffffff", 700, "middle", 1.2)
        else:
            svg.rect(cx, 506, cw, 36, stroke=FAINT, sw=1)
            svg.text(cx + cw / 2, 528, txt, 10, MID, 500, "middle", 1.2)
        cx += cw
    svg.text(cx + 16, 528, "U7 · ALARM BUS", 9.5, DIM, 500, "start", 1.0)

    # storage band — full width bottom
    svg.text(40, 372, "STORAGE BANK", 10.5, DIM, 500, "start", 1.6)
    svg.line(40, 378.5, 2360, 378.5, FAINT, 1)
    disk_bay(svg, 40, 392, 740, *DISKS[0][:3], DISKS[0][3], DISKS[0][4])
    disk_bay(svg, 820, 392, 740, *DISKS[1][:3], DISKS[1][3], DISKS[1][4])
    disk_bay(svg, 1600, 392, 760, *DISKS[2][:3], DISKS[2][3], DISKS[2][4])

    svg.text(40, 566, "C8 · HYBRID PLATE · SHEET 1/1 · ALL DIMS MM", 9.5, DIM, 500,
             "start", 1.0)
    edge_fingers(svg, 900, 560, 26)
    svg.save(path)


if __name__ == "__main__":
    import os
    here = os.path.dirname(os.path.abspath(__file__))
    build_standard(os.path.join(here, "standard_1440x900.svg"))
    build_ultrawide(os.path.join(here, "ultrawide_2400x600.svg"))
    print("ok")