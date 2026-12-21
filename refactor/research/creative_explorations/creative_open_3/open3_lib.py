#!/usr/bin/env python3
"""C9 — Hydrographic Chart Console: shared tokens, dataset, primitives.

Topology: full-bleed nautical electronic chart sheet (ECDIS-inspired) on the
#242424 50px dot lattice. Zones are separated by hairline annotation rules and
chart-note tags, never boxed cards. Anchors held: full-contrast CPU history
ring, dense vertical-column dotflow, 2.5px stroked Ping/Web hexes (red ERR /
white-OK), unclipped process names, precision density.
"""
import math
import random

# ---------------------------------------------------------------- tokens
BG      = "#242424"
DOT     = "#2f2f2f"
INK     = "#f2f2f2"
SUB     = "#a9a9a9"
DIM     = "#707070"
FAINT   = "#3a3a3a"
HAIR    = "#333333"
HAIR2   = "#4d4d4d"
CONTOUR = "#2b2b2b"
SOUND   = "#585858"
FREE    = "#2b2b2b"
FREEBRD = "#3a3a3a"
RED     = "#c40606"
REDDIM  = "#7a1414"
OKLINE  = "#cfcfcf"
FONT    = "Exo, sans-serif"
CRIT    = 90.0

# ---------------------------------------------------------------- dataset
CPU = dict(load=66, ghz=1.97, ghz_max=3.60, cores=[.9, .4, .7, .2, .55, .85, .3, .6])
MEM = dict(used=9.01, cap=16.0)
SWAP = dict(used=2.4, cap=8.0)
NET = dict(up="829 kB/s", dn="3.34 MB/s")
PROCS = [
    ("cargo",          "88.00", "320.0 MiB"),
    ("ott-ui",         "31.25", "148.0 MiB"),
    ("chrome",         "28.50", "1.01 GiB"),
    ("rust-analyzer",  "24.50", "512.0 MiB"),
    ("node",           "15.50", "275.0 MiB"),
    ("code",            "9.75", "640.0 MiB"),
    ("ffmpeg",          "4.25", "96.0 MiB"),
]
PING = dict(host="8.8.8.8", state="ERR",
            mini=[("gw", "OK", "0.4 ms"), ("1.1.1.1", "OK", "12 ms"), ("8.8.8.8", "ERR", "loss")])
WEB = dict(host="google.com", state="OK", val="53",
           mini=[("google.com", "OK", "53 ms"), ("cloudflare", "OK", "21 ms")])
DISKS = [
    dict(name="nvme0n1", type="NVMe SSD", cap=953.9, parts=[
        dict(nm="p1", mnt="/boot",  cap=1.0,    used=0.4,   fs="ext4"),
        dict(nm="p2", mnt="/",      cap=100.0,  used=65.6,  fs="ext4"),
        dict(nm="p3", mnt="/home",  cap=800.0,  used=512.4, fs="ext4"),
        dict(nm="--", mnt="unalloc", cap=52.9,  used=0.0,   fs="--"),
    ]),
    dict(name="sdb", type="HDD", cap=1863.0, parts=[
        dict(nm="sdb1", mnt="/data",  cap=465.8,  used=439.0,  fs="fuseblk"),
        dict(nm="sdb2", mnt="/media", cap=1397.2, used=1312.0, fs="fuseblk"),
    ]),
    dict(name="sda", type="SATA SSD", cap=465.8, parts=[
        dict(nm="sda1", mnt="/vault", cap=445.3, used=214.0, fs="ext4"),
        dict(nm="--",   mnt="unalloc", cap=20.5, used=0.0,  fs="--"),
    ]),
]
for d in DISKS:
    d["used"] = sum(p["used"] for p in d["parts"])
    d["pct"] = 100.0 * d["used"] / d["cap"]

def pct(p):
    return 100.0 * p["used"] / p["cap"] if p["cap"] else 0.0

def is_crit(p):
    return p["mnt"] != "unalloc" and pct(p) >= CRIT

def is_unalloc(p):
    return p["mnt"] == "unalloc"

# ---------------------------------------------------------------- primitives
def esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

def T(x, y, txt, size=11, fill=INK, weight=400, anchor="start", ls=0, op=1):
    extra = f' letter-spacing="{ls}"' if ls else ""
    extra += f' opacity="{op}"' if op != 1 else ""
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-family="{FONT}" font-size="{size}" '
            f'font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{extra}>{esc(txt)}</text>')

def R(x, y, w, h, fill="none", stroke=None, sw=1, dash=None, op=1, rx=0):
    a = f' fill="{fill}"' if fill != "none" else ' fill="none"'
    if stroke: a += f' stroke="{stroke}" stroke-width="{sw}"'
    if dash: a += f' stroke-dasharray="{dash}"'
    if op != 1: a += f' opacity="{op}"'
    if rx: a += f' rx="{rx}"'
    return f'<rect x="{x:.1f}" y="{y:.1f}" width="{max(w,0):.1f}" height="{max(h,0):.1f}"{a}/>'

def L(x1, y1, x2, y2, stroke=HAIR, sw=1, dash=None):
    d = f' stroke-dasharray="{dash}"' if dash else ""
    return (f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
            f'stroke="{stroke}" stroke-width="{sw}"{d}/>')

def P(points, fill="none", stroke=None, sw=1, op=1, dash=None):
    pts = " ".join(f"{x:.1f},{y:.1f}" for x, y in points)
    a = f' fill="{fill}"' if fill != "none" else ' fill="none"'
    if stroke: a += f' stroke="{stroke}" stroke-width="{sw}"'
    if op != 1: a += f' opacity="{op}"'
    if dash: a += f' stroke-dasharray="{dash}"'
    return f'<polygon points="{pts}"{a}/>'

def pt(cx, cy, r, a):
    """angle a in degrees, clockwise from 12 o'clock."""
    t = math.radians(a)
    return cx + r * math.sin(t), cy - r * math.cos(t)

def arc_seg(cx, cy, r1, r2, a1, a2, fill, op=1):
    x1, y1 = pt(cx, cy, r2, a1); x2, y2 = pt(cx, cy, r2, a2)
    x3, y3 = pt(cx, cy, r1, a2); x4, y4 = pt(cx, cy, r1, a1)
    la = 1 if (a2 - a1) > 180 else 0
    return (f'<path d="M {x1:.1f} {y1:.1f} A {r2} {r2} 0 {la} 1 {x2:.1f} {y2:.1f} '
            f'L {x3:.1f} {y3:.1f} A {r1} {r1} 0 {la} 0 {x4:.1f} {y4:.1f} Z" '
            f'fill="{fill}"' + (f' opacity="{op}"' if op != 1 else "") + "/>")

def circle(cx, cy, r, stroke=None, sw=1, fill="none", dash=None, op=1):
    a = f' fill="{fill}"' if fill != "none" else ' fill="none"'
    if stroke: a += f' stroke="{stroke}" stroke-width="{sw}"'
    if dash: a += f' stroke-dasharray="{dash}"'
    if op != 1: a += f' opacity="{op}"'
    return f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}"{a}/>'

def hex_pts(cx, cy, r):
    """pointy-top hexagon (matches POC dashboard buoy glyphs)."""
    return [pt(cx, cy, r, 60 * i) for i in range(6)]

def hexagon(cx, cy, r, stroke, sw=2.5, fill="none", op=1):
    return P(hex_pts(cx, cy, r), fill=fill, stroke=stroke, sw=sw, op=op)

# ---------------------------------------------------------------- sheet chrome
def defs_svg():
    return ('<defs><pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" '
            'patternTransform="rotate(45)">'
            f'<rect width="6" height="6" fill="{FREE}"/>'
            f'<line x1="0" y1="0" x2="0" y2="6" stroke="{FREEBRD}" stroke-width="1.4"/>'
            '</pattern></defs>')

def lattice(W, H):
    out = []
    for y in range(25, H, 50):
        for x in range(25, W, 50):
            out.append(f'<circle cx="{x}" cy="{y}" r="0.9" fill="{DOT}"/>')
    return "".join(out)

def frame_and_graticule(W, H):
    o = []
    o.append(R(24.5, 24.5, W - 49, H - 49, stroke=HAIR2))
    o.append(R(30.5, 30.5, W - 61, H - 61, stroke=HAIR))
    # corner registration crosses
    for cx, cy in ((24, 24), (W - 24, 24), (24, H - 24), (W - 24, H - 24)):
        o.append(L(cx - 7, cy, cx + 7, cy, stroke=HAIR2))
        o.append(L(cx, cy - 7, cx, cy + 7, stroke=HAIR2))
    # graticule ticks + labels
    lon0, lat0 = 4, 51
    i = 0
    for x in range(130, W - 60, 100):
        o.append(L(x, 30.5, x, 36.5, stroke=DIM))
        o.append(L(x, H - 36.5, x, H - 30.5, stroke=DIM))
        o.append(T(x, 21.5, f"0{lon0 + i:02d}°{(20 + 7 * i) % 60}.0'W", 7, DIM, anchor="middle"))
        o.append(T(x, H - 12.5, f"0{lon0 + i:02d}°{(20 + 7 * i) % 60}.0'W", 7, DIM, anchor="middle"))
        i += 1
    j = 0
    for y in range(130, H - 60, 100):
        o.append(L(18.5, y, 24.5, y, stroke=DIM))
        o.append(L(W - 24.5, y, W - 18.5, y, stroke=DIM))
        lab = f"{lat0}°{(28 + 6 * j) % 60}.5'N"
        o.append(f'<text x="13" y="{y}" font-family="{FONT}" font-size="7" fill="{DIM}" '
                 f'text-anchor="middle" transform="rotate(-90 13 {y})">{esc(lab)}</text>')
        o.append(f'<text x="{W - 13}" y="{y}" font-family="{FONT}" font-size="7" fill="{DIM}" '
                 f'text-anchor="middle" transform="rotate(90 {W - 13} {y})">{esc(lab)}</text>')
        j += 1
    return "".join(o)

def contours(path_list):
    return "".join(f'<path d="{d}" fill="none" stroke="{CONTOUR}" stroke-width="1"/>'
                   for d in path_list)

def rose(cx, cy, r):
    o = [circle(cx, cy, r, stroke=FAINT), circle(cx, cy, r * 0.62, stroke=FAINT)]
    for i in range(8):
        a = i * 45
        long_ = i % 2 == 0
        r_tip = r * (0.98 if long_ else 0.62)
        r_base = r * 0.16
        p1 = pt(cx, cy, r_base, a - 12); p2 = pt(cx, cy, r_tip, a); p3 = pt(cx, cy, r_base, a + 12)
        o.append(P([p1, p2, p3], fill=FAINT if long_ else "#2e2e2e"))
    o.append(circle(cx, cy, r * 0.10, fill=BG, stroke=HAIR2))
    o.append(T(cx, cy - r - 5, "N", 9, DIM, anchor="middle", weight=600))
    return "".join(o)

def soundings(items):
    return "".join(T(x, y, v, 8, SOUND, anchor="middle") for x, y, v in items)

def rule_with_tag(x, y, x2, label, right_txt=None):
    """horizontal hairline broken by an inline zone tag; optional right value."""
    tw = 6.6 * len(label) + 16
    o = [L(x, y + 0.5, x + tw, y + 0.5, stroke=HAIR)]
    o.append(T(x + tw + 8, y + 4, label, 10, SUB, weight=600, ls=1.5))
    o.append(L(x + tw + 12 + 6.6 * len(label), y + 0.5, x2, y + 0.5, stroke=HAIR))
    if right_txt:
        o.append(T(x2, y + 4, right_txt, 10, DIM, anchor="end"))
    return "".join(o)