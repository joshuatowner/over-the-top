#!/usr/bin/env python3
"""C7 'Monoscope Tape' — instrument widgets: memory card-field, dense
vertical-column dotflow, stroked status hexes, swap band, stratigraphic
disk cores, process ledger, sheet header/footer."""
import math
import random
from open1_base import (BG, INK, SUB, FEAT, DIV, GP, GS, GT, ERR, FREE, DIM,
                        txt, rect, line, hair, esc)

CORES = [82, 64, 91, 45, 73, 58, 88, 52]
PROCS = [("cargo", "88.00", "320 MiB"), ("ott-ui", "31.25", "148 MiB"),
         ("chrome", "28.50", "1.01 GiB"), ("rust-analyzer", "24.50", "512 MiB"),
         ("node", "15.50", "275 MiB"), ("firefox", "9.25", "410 MiB")]
DISKS = [
    {"name": "nvme0n1", "sub": "3 PART · 931 GB",
     "parts": [("/", 400, 0.64, "ext4"), ("/home", 200, 0.41, "ext4"),
               ("/boot", 1, 0.22, "fat32")], "un": 46},
    {"name": "sdb", "sub": "2 PART · 1.8 TB",
     "parts": [("sdb1", 900, 0.93, "fuseblk"), ("sdb2", 900, 0.96, "fuseblk")],
     "un": 0},
    {"name": "sda", "sub": "1 PART · 1.9 TB",
     "parts": [("sda1", 1800, 0.64, "fuseblk")], "un": 100},
]


def memory(x, y, w, h, seed=7, frac=0.563):
    rnd = random.Random(seed)
    pitch, cell = 15, 12
    cols = int((w + 2) // pitch)
    rows = int((h + 2) // pitch)
    s = ""
    for i in range(8, cols, 8):
        s += line(x + i * pitch - 1.5, y - 2, x + i * pitch - 1.5, y + rows * pitch - 3, GS, 1)
    for j in range(rows):
        for i in range(cols):
            raw = (math.sin(i * 0.37 + seed) * 0.5 + math.sin(j * 0.61 + i * 0.13) * 0.3
                   + (rnd.random() - 0.5) * 0.6)
            used = (0.5 + raw * 0.5) < frac
            s += rect(x + i * pitch, y + j * pitch, cell, cell,
                      fill=INK if used else FREE)
    return s


def dotflow(x, y, w, h, seed=3):
    """Dense vertical-column dotflow over faint chart ruling."""
    rnd = random.Random(seed)
    s = ""
    yy = y + 4
    while yy < y + h:
        s += line(x, yy + 0.5, x + w, yy + 0.5, GT, 1, op=0.55)
        yy += 8
    gx = x + 60
    while gx < x + w:
        s += line(gx + 0.5, y, gx + 0.5, y + h, GS, 1)
        gx += 60
    c = x + 3
    while c < x + w:
        t = (c - x) / w
        v = (0.55 * math.sin(t * 9 + seed) + 0.45 * math.sin(t * 23 + seed * 2)
             + 0.35 * math.sin(t * 51) + 0.55)
        nd = max(1, int(v * 7)) + (1 if rnd.random() < v else 0)
        for _ in range(nd):
            dy = y + 4 + rnd.random() * (h - 8)
            r = 0.7 + rnd.random() * 0.9
            col = INK if rnd.random() > 0.25 else GP
            s += (f'<circle cx="{c:.1f}" cy="{dy:.1f}" r="{r:.2f}" fill="{col}" '
                  f'opacity="{0.5 + 0.5 * rnd.random():.2f}"/>')
        c += 5
    return s


def hexg(cx, cy, r, stroke, label, lw=2.5):
    pts = []
    for i in range(6):
        a = math.pi / 2 + i * math.pi / 3
        pts.append(f"{cx + r * math.cos(a):.1f},{cy + r * math.sin(a):.1f}")
    s = (f'<polygon points="{" ".join(pts)}" fill="none" stroke="{stroke}" '
         f'stroke-width="{lw}" stroke-linejoin="miter"/>')
    return s + txt(cx, cy + 5, label, 13, INK, 700, "middle", ls=1)


def swap_band(x, y, w, frac=0.26, val="2.1 / 8.0 GiB"):
    s = txt(x, y + 12, "SWAP", 12, INK, 700, ls=2)
    bx = x + 52
    bw = w - 52 - 118
    s += rect(bx, y, bw, 14, fill=FREE)
    s += rect(bx, y, bw * frac, 14, fill=INK)
    s += txt(x + w, y + 12, val, 12, DIM, 400, "end")
    return s


def disk_cores(x, y, w, h):
    """Stratigraphic core columns: hatched unallocated cap, partition strata
    filled bottom-up by usage, red stroke at >=90%."""
    s = ""
    n = len(DISKS)
    gap = 80
    colw = min(64, (w - (n - 1) * gap) / n)
    for d_i, d in enumerate(DISKS):
        cx = x + d_i * (colw + gap)
        total = d["un"] + sum(p[1] for p in d["parts"])
        yy = y
        if d["un"]:
            hu = h * d["un"] / total
            s += rect(cx, yy, colw, hu, fill="url(#hatch)", stroke=GS, sw=1)
            yy += hu
        for label, size, use, fs in d["parts"]:
            seg = h * size / total
            crit = use >= 0.9
            s += rect(cx, yy, colw, seg, fill="#2E2E2E",
                      stroke=ERR if crit else SUB, sw=1 if not crit else 1.5)
            s += rect(cx, yy + seg * (1 - use), colw, seg * use, fill=INK)
            if seg > 14:
                s += txt(cx + colw + 6, yy + seg / 2 + 4,
                         f"{label} {int(use * 100)}%", 10, ERR if crit else DIV, 500)
            yy += seg
        s += txt(cx + colw / 2, y + h + 18, d["name"], 11, INK, 700, "middle", ls=1)
        s += txt(cx + colw / 2, y + h + 32, d["sub"], 10, DIV, 400, "middle")
    return s


def processes(x, y, w, pitch=26, name_size=15, rank=True):
    s = txt(x, y, "PROCESS", 13, INK, 700, ls=2)
    s += txt(x + w - 74, y, "CPU", 12, INK, 700, "end")
    s += txt(x + w, y, "MEM", 12, INK, 700, "end")
    s += line(x, y + 8, x + w, y + 8, SUB, 1)
    yy = y + 8
    for i, (name, cpu, mem) in enumerate(PROCS):
        yy += pitch
        if rank:
            s += txt(x, yy + 14, f"{i + 1:02d}", 10, GP, 500)
        s += txt(x + (28 if rank else 0), yy + 15, name, name_size, INK, 400)
        s += txt(x + w - 74, yy + 15, cpu, 14, INK, 700, "end")
        s += txt(x + w, yy + 15, mem, 13, DIM, 400, "end")
        s += line(x, yy + pitch - 6, x + w, yy + pitch - 6, GT, 1)
    return s


def status(x, y, w):
    """PING ERR (red outline) + WEB OK (white outline) stroked hexes."""
    s = txt(x + 60, y + 12, "PING", 13, INK, 700, "middle", ls=2)
    s += hexg(x + 60, y + 62, 32, ERR, "ERR")
    s += txt(x + 60, y + 112, "8.8.8.8 · 3/4 LOST", 11, DIV, 400, "middle")
    s += line(x + w / 2 + 10, y + 16, x + w / 2 + 10, y + 116, GS, 1)
    s += txt(x + w / 2 + 10 + (w / 2 - 10) / 2, y + 12, "WEB", 13, INK, 700, "middle", ls=2)
    s += hexg(x + w / 2 + 10 + (w / 2 - 10) / 2, y + 62, 32, INK, "53")
    s += txt(x + w / 2 + 10 + (w / 2 - 10) / 2, y + 112, "google.com · 200", 11, DIV, 400, "middle")
    return s


def header(W, right):
    s = txt(40, 44, "OVER-THE-TOP", 20, INK, 700, ls=6)
    s += txt(258, 44, "MONOSCOPE TAPE", 13, DIM, 500, ls=4)
    s += txt(W - 40, 44, right, 11, DIV, 400, "end", ls=2)
    return s + hair(54, 40, W - 40)


def footer(W, y, left, right):
    s = hair(y, 40, W - 40)
    s += txt(40, y + 24, left, 10, GP, 500, ls=2)
    s += txt(W - 40, y + 24, right, 10, GP, 500, "end", ls=2)
    return s