#!/usr/bin/env python3
"""C1 — Disk & Partition Visualization: 4 geometric alternatives as comparison sheets.

Emits four 1440x900 SVG sheets, each showing one alternative at BOTH a shallow
950x170 strip and a tall 950x400 panel over an identical reference dataset.
Shared HUD tokens: #242424 dot lattice, monochrome ink, #c40606 critical accent.
"""
import math
import importlib

# ---------------------------------------------------------------- tokens
BG      = "#242424"
DOT     = "#2f2f2f"
INK     = "#f2f2f2"
SUB     = "#a9a9a9"
DIM     = "#707070"
HAIR    = "#3d3d3d"
HAIR2   = "#4d4d4d"
FREE    = "#2b2b2b"
FREEBRD = "#3a3a3a"
RED     = "#c40606"
FONT    = "Exo, sans-serif"
CRIT    = 90.0

# ---------------------------------------------------------------- dataset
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
TOTAL_CAP = sum(d["cap"] for d in DISKS)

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

def DEFS():
    return f'''<defs>
<pattern id="dots" width="24" height="24" patternUnits="userSpaceOnUse">
  <rect x="11.2" y="11.2" width="1.6" height="1.6" fill="{DOT}"/>
</pattern>
<pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
  <rect width="6" height="6" fill="{FREE}"/>
  <line x1="0" y1="0" x2="0" y2="6" stroke="{HAIR2}" stroke-width="1.4"/>
</pattern>
</defs>'''

# ---------------------------------------------------------------- chrome
def frame(x, y, w, h, label):
    s = R(x + 0.5, y + 0.5, w, h, fill="none", stroke=HAIR, sw=1)
    s += T(x, y - 8, label, size=10, fill=DIM, weight=600, ls=1.6)
    return s

def header(no, title, subtitle):
    s = T(40, 52, f"ALT {no}", size=13, fill=RED, weight=700, ls=3)
    s += T(100, 53, "/", size=13, fill=DIM, weight=400)
    s += T(112, 52, title, size=24, fill=INK, weight=700, ls=0.5)
    s += T(40, 76, subtitle, size=12, fill=SUB, weight=400)
    s += T(1400, 52, "C1 · DISK & PARTITION STUDY", size=10, fill=DIM, weight=600, anchor="end", ls=1.6)
    s += L(40.5, 88.5, 1400, 88.5, stroke=HAIR, sw=1)
    return s

def rail(notes):
    x = 1030
    s = T(x, 128, "HOW TO READ", size=11, fill=INK, weight=700, ls=2)
    s += L(x, 136.5, x + 370, 136.5, stroke=HAIR, sw=1)
    sw = [
        (INK, None, "USED — solid ink fill"),
        (FREE, FREEBRD, "FREE — dark cell, hairline edge"),
        (RED, None, "CRITICAL — partition >= 90%"),
        ("url(#hatch)", None, "UNALLOCATED — hatched"),
    ]
    y = 156
    for fill, brd, label in sw:
        s += R(x, y - 9, 14, 10, fill=fill, stroke=brd, sw=1)
        s += T(x + 24, y, label, size=10.5, fill=SUB)
        y += 20
    s += T(x, y + 14, "THREE QUESTIONS", size=11, fill=INK, weight=700, ls=2)
    s += L(x, y + 22.5, x + 370, y + 22.5, stroke=HAIR, sw=1)
    y += 40
    for q in ["Q1  how many physical disks",
              "Q2  partitions grouped per disk",
              "Q3  fill vs capacity per disk/part"]:
        s += T(x, y, q, size=10.5, fill=SUB); y += 17
    s += T(x, y + 14, "DESIGN NOTES", size=11, fill=INK, weight=700, ls=2)
    s += L(x, y + 22.5, x + 370, y + 22.5, stroke=HAIR, sw=1)
    y += 40
    for n in notes:
        s += T(x, y, "·", size=10.5, fill=DIM)
        s += T(x + 12, y, n, size=10.5, fill=SUB); y += 16
    return s

def ledger():
    s = T(40, 762, "REFERENCE DATASET", size=10, fill=DIM, weight=600, ls=1.6)
    s += L(40.5, 770.5, 990, 770.5, stroke=HAIR, sw=1)
    cols = [(40, "DISK / PART", "start"), (250, "MOUNT", "start"), (400, "FS", "start"),
            (560, "CAP", "end"), (700, "USED", "end"), (830, "USE%", "end")]
    for cx, label, anch in cols:
        s += T(cx, 786, label, size=9.5, fill=DIM, weight=600, anchor=anch, ls=1)
    y = 800
    for d in DISKS:
        s += T(40, y, d["name"], size=10.5, fill=INK, weight=700)
        s += T(250, y, d["type"], size=10.5, fill=SUB)
        s += T(560, y, f'{d["cap"]:,.1f} GiB', size=10.5, fill=SUB, anchor="end")
        s += T(700, y, f'{d["used"]:,.1f}', size=10.5, fill=SUB, anchor="end")
        s += T(830, y, f'{d["pct"]:.1f}', size=10.5, fill=(RED if d["pct"] >= CRIT else INK), anchor="end", weight=700 if d["pct"] >= CRIT else 400)
        y += 17
        for p in d["parts"]:
            s += T(56, y, p["nm"], size=10, fill=SUB)
            s += T(250, y, p["mnt"], size=10, fill=SUB)
            s += T(400, y, p["fs"], size=10, fill=DIM)
            s += T(560, y, f'{p["cap"]:,.1f}', size=10, fill=SUB, anchor="end")
            s += T(700, y, f'{p["used"]:,.1f}', size=10, fill=SUB, anchor="end")
            c = RED if is_crit(p) else (DIM if is_unalloc(p) else SUB)
            s += T(830, y, f'{pct(p):.1f}', size=10, fill=c, anchor="end")
            y += 15
    return s

def sheet(no, title, subtitle, notes, strip_fn, panel_fn):
    s = f'<svg xmlns="http://www.w3.org/2000/svg" width="1440" height="900" viewBox="0 0 1440 900">'
    s += f'<rect width="1440" height="900" fill="{BG}"/><rect width="1440" height="900" fill="url(#dots)"/>'
    s += DEFS() + header(no, title, subtitle)
    s += strip_fn() + panel_fn() + rail(notes) + ledger()
    s += "</svg>"
    return s

BUILDERS = {
    1: ("disk_alt1_cartridges", "Proportional Drive Cartridges",
        "Physical disk as a cartridge bay — width encodes disk share of total storage, segments encode partitions, vertical fill encodes usage.",
        ["Cartridge width = share of the 3.2 TiB pool (Q1 reads as bay sizes).",
         "Bottom-up ink fill per segment = used vs free (Q3).",
         "2px gutter + bracket = disk grouping (Q2).",
         "1 GiB /boot is a hairline sliver — honest linear scale;",
         "leader line rescues small partitions in tall view."],
        "alt1_cartridges"),
    2: ("disk_alt2_wafers", "Drive-Bay Wafer Tiles",
        "Fixed-grid mini-matrices echoing the Memory block-matrix — one wafer per disk, 8 GiB cells, partition regions fill bottom-up.",
        ["Cell quantum 8 GiB keeps matrices compact (Q3 as density).",
         "Contiguous column bands = partitions (Q2).",
         "One wafer per disk outline (Q1) — scales to 6 bays in a row.",
         "Hatched cells = unallocated; red cells = critical.",
         "Deepest lattice affinity — mirrors MEMORY module."],
        "alt2_wafers"),
    3: ("disk_alt3_mekko", "Marimekko Split-Capacity Bar",
        "Mosaic plot grammar — column width = partition share of the pool, height = fill, grouped under disk brackets with a tabular ledger.",
        ["Width = share of total capacity (Q1/Q2 via grouping).",
         "Column height = used fraction (Q3) — no inner fill split.",
         "Disk bracket above each group + ledger below (Q2).",
         "Red columns flag critical disks instantly.",
         "Ledger doubles as drill-down target list."],
        "alt3_mekko"),
    4: ("disk_alt4_radial_rings", "Segmented Radial Ring Gauges",
        "Instrument grammar of the CPU dial — one ring per disk, arc span = partition size, radial thickness = fill, hub carries the disk readout.",
        ["Arc span = partition share of disk (Q2 as segments).",
         "Radial fill thickness = usage (Q3), echoes CPU dial.",
         "One ring per disk = bay count (Q1) at a glance.",
         "Dashed arc = unallocated; red arc = critical.",
         "Rings drill down to partition manager on click."],
        "alt4_rings"),
}

def main():
    for no, (fname, title, sub, notes, modname) in BUILDERS.items():
        mod = importlib.import_module(modname)
        svg = sheet(no, title, sub, notes, mod.build_strip, mod.build_panel)
        with open(f"{fname}.svg", "w") as f:
            f.write(svg)
        print("wrote", fname + ".svg")

if __name__ == "__main__":
    main()
