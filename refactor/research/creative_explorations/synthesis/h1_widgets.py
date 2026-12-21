#!/usr/bin/env python3
"""Hybrid 1 (C10) — instrument widgets (dial, matrix, dotflow, disks, bar)."""
import math
import random

from h1_lib import (BG, DOT, INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, BRK, RED, REDDK,
                    FILLHI, FILLDK, WELL, OKHEX, line, rect, text, hex_glyph, hex_pts,
                    led_bar, lcd, chip)


# ------------------------------------------------------------------ CPU dial
def dial(cx, cy, r_out, seed=7, core_loads=None):
    """Core-DNA instrument: full-contrast 72-seg history ring, 60-tick ring,
    8-arc load band, red core dots, hub readout. Ring contrast never dimmed."""
    rng = random.Random(seed)
    o = []
    # history ring (outer): 72 segments, white = recent, gray = older tail
    hist = []
    for k in range(72):
        v = 0.55 + 0.45 * math.sin(k * 0.31 + 1.2) * rng.uniform(0.7, 1.0)
        if 44 <= k <= 66:
            v *= 0.35                      # older tail dips -> gray zone
        hist.append(max(0.0, min(1.0, v)))
    r_in, r_o = r_out - 16, r_out
    rm = (r_in + r_o) / 2
    for k in range(72):
        a0 = -90 + k * 5
        a1 = a0 + 4.2
        v = hist[k]
        col = INK if v > 0.42 else ("#8a8a8a" if v > 0.16 else "#3a3a3a")
        x0, y0 = cx + rm * math.cos(math.radians(a0)), cy + rm * math.sin(math.radians(a0))
        x1, y1 = cx + rm * math.cos(math.radians(a1)), cy + rm * math.sin(math.radians(a1))
        o.append(f'<path d="M {x0:.2f} {y0:.2f} A {rm:.2f} {rm:.2f} 0 0 1 {x1:.2f} {y1:.2f}" '
                 f'fill="none" stroke="{col}" stroke-width="{r_o - r_in}"/>')
    # 60-tick ring
    for t in range(60):
        a = math.radians(t * 6 - 90)
        r0, r1 = (r_out - 26, r_out - 19) if t % 5 else (r_out - 28, r_out - 19)
        col = SUB if t % 5 == 0 else HAIR2
        o.append(line(cx + r0 * math.cos(a), cy + r0 * math.sin(a),
                      cx + r1 * math.cos(a), cy + r1 * math.sin(a), col, 1.0))
    # 8-arc load band (per-core load -> arc length)
    loads = core_loads or [0.88, 0.31, 0.29, 0.25, 0.16, 0.13, 0.10, 0.05]
    rl = r_out - 40
    for i in range(8):
        a0 = i * 45 + 90
        ln = 16 + loads[i] * 26
        x0, y0 = cx + rl * math.cos(math.radians(a0)), cy + rl * math.sin(math.radians(a0))
        x1, y1 = cx + rl * math.cos(math.radians(a0 + ln)), cy + rl * math.sin(math.radians(a0 + ln))
        o.append(f'<path d="M {x0:.2f} {y0:.2f} A {rl:.2f} {rl:.2f} 0 0 1 {x1:.2f} {y1:.2f}" '
                 f'fill="none" stroke="{INK}" stroke-width="13"/>')
    # inner well + core dots + hub
    o.append(f'<circle cx="{cx}" cy="{cy}" r="{r_out - 52}" fill="#262626" stroke="{HAIR}"/>')
    for i in range(8):
        a = math.radians(i * 45 + 22.5)
        rr = r_out - 62
        col = RED if loads[i] > 0.55 else "#4d4d4d"
        o.append(f'<circle cx="{cx + rr * math.cos(a):.2f}" cy="{cy + rr * math.sin(a):.2f}" '
                 f'r="2.2" fill="{col}"/>')
    o.append(text(cx, cy + 6, "66", 34 if r_out > 100 else 26, INK, 700, anchor="middle"))
    o.append(text(cx, cy + 22, "CPU", 8.5 if r_out > 100 else 7.5, DIM, 500,
                  anchor="middle", ls=2))
    return "".join(o)


def ghz_window(x, y, w, s="1.97 GHz / 3.60 GHz"):
    """Crisp horizontal framed window — no textPath (rsvg drops it)."""
    return (rect(x, y, w, 24, fill=WELL, stroke=HAIR2) +
            text(x + w / 2, y + 16, s, 11.5, INK, 500, anchor="middle"))


# ------------------------------------------------------------------ memory
def matrix(x0, y0, cols, rows, pitch, seed=11, used=0.56, bank=11):
    """Block matrix (core DNA) with bank-group hairlines; free cells = FILLDK."""
    rng = random.Random(seed)
    o = []
    cw = pitch - 3
    for r in range(rows):
        for c in range(cols):
            v = rng.random()
            b = c // bank
            bu = used + (0.06 if b % 2 else -0.05)
            x, y = x0 + c * pitch, y0 + r * pitch
            if v < bu:
                col = INK if rng.random() < 0.82 else SUB
                o.append(rect(x, y, cw, cw, fill=col))
            else:
                o.append(rect(x, y, cw, cw, fill=FILLDK))
    c = bank
    while c < cols:
        o.append(line(x0 + c * pitch - 1.5, y0 - 2, x0 + c * pitch - 1.5,
                      y0 + rows * pitch - 1, BEZEL))
        c += bank
    return "".join(o)


def used_bar(x, y, w, frac, left, right):
    o = [text(x, y + 4, left, 9, SUB, 500, ls=0.5)]
    o.append(rect(x + len(left) * 6.2 + 8, y - 3, 120, 5, stroke=HAIR2))
    o.append(rect(x + len(left) * 6.2 + 9, y - 2, 118 * frac, 3, fill=INK2))
    o.append(text(x + w, y + 4, right, 9, DIM, 400, anchor="end"))
    return "".join(o)


def swap_tier(x0, x1, y_tag, y_hair, cols, pitch, seed=23, lit=0.16):
    """C3 refined Swap Alt 1: quiet #333 tier hairline + SWAP tag + 2-row band."""
    o = [line(x0, y_hair, x1, y_hair, BEZEL),
         text(x0, y_tag, "SWAP", 10, INK, 700, ls=1.5),
         text(x1, y_tag, "2.4 / 8.0 GiB", 9.5, SUB, 400, anchor="end")]
    rng = random.Random(seed)
    cw = pitch - 3
    for r in range(2):
        for c in range(cols):
            v = rng.random()
            x, y = x0 + c * pitch, y_tag + 10 + r * pitch
            o.append(rect(x, y, cw, cw, fill=INK2 if v < lit else FILLDK))
    return "".join(o)


# ------------------------------------------------------------------ dotflow
def dotflow(x0, x1, y_spine, up, band_h, seed=31, pitch=6):
    """Non-negotiable #3: dense vertical-column dotflow, 6px pitch, density
    floor >=1 dot/column, burst gating, 3 ink shades (C7 technique)."""
    rng = random.Random(seed)
    ph = [rng.uniform(0, 6.28) for _ in range(4)]
    o = []
    x = x0 + pitch / 2
    i = 0
    while x < x1:
        env = (0.42 + 0.30 * math.sin(x * 0.021 + ph[0])
               + 0.22 * math.sin(x * 0.007 + ph[1]) + 0.18 * math.sin(x * 0.05 + ph[2]))
        env = max(0.10, min(1.0, env))
        if rng.random() < 0.10:                      # quiet zone inside burst
            env *= 0.30
        L = band_h * env
        d = 3.0
        placed = 0
        while d < L:
            shade = rng.random()
            col = INK2 if shade < 0.60 else (SUB if shade < 0.85 else DIM)
            y = y_spine - d if up else y_spine + d
            o.append(f'<rect x="{x - 0.9:.2f}" y="{y - 0.9:.2f}" width="1.8" height="1.8" fill="{col}"/>')
            d += 3.6 if rng.random() < 0.8 else 5.2
            placed += 1
        if placed == 0:                              # density floor
            y = y_spine - 3 if up else y_spine + 3
            o.append(f'<rect x="{x - 0.9:.2f}" y="{y - 0.9:.2f}" width="1.8" height="1.8" fill="{SUB}"/>')
        x += pitch
        i += 1
    return "".join(o)


def lane_guides(x0, x1, y0, y1):
    o = []
    x = x0
    while x <= x1:
        o.append(line(x + 0.5, y0, x + 0.5, y1, "#2b2b2b"))
        x += 60
    return "".join(o)


# ------------------------------------------------------------------ annunciator
def ann_bar(x0, x1, y, h, cells):
    """C5 avionics annunciator: framed cells split by 1px #333 dividers."""
    o = [line(x0, y - 4.5, x1, y - 4.5, BEZEL), line(x0, y + h - 0.5, x1, y + h - 0.5, BEZEL)]
    n = len(cells)
    cw = (x1 - x0) / n
    for i, c in enumerate(cells):
        cx = x0 + i * cw
        if i:
            o.append(line(cx - 0.5, y + 4, cx - 0.5, y + h - 4, BEZEL))
        lx = cx + 12
        if c.get("hex"):
            o.append(hex_glyph(cx + 20, y + h / 2, 9, c["hex"], None, 2.0))
            lx = cx + 36
        o.append(text(lx, y + 16, c["label"], 8, DIM, 700, ls=1))
        o.append(text(lx, y + h - 12, c["value"], 10.5, c.get("vfill", INK), 500))
        if c.get("note"):
            o.append(text(cx + cw - 10, y + 16, c["note"], 8, c.get("nfill", DIM), 400,
                          anchor="end"))
    return "".join(o)


# ------------------------------------------------------------------ storage
def cartridge_bank(x0, x1, y_top, y_bot, bays, ledger_h=26):
    """C1 Alt 1 cartridges: bay width = capacity share, segments = partitions,
    bottom-up ink fill, hatched unalloc, red >=90%, per-bay ledger under."""
    total = sum(b["cap"] for b in bays)
    gut = 16
    avail = (x1 - x0) - gut * (len(bays) - 1)
    o = []
    x = x0
    bh = y_bot - y_top
    for b in bays:
        bw = avail * b["cap"] / total
        crit = any(p["pct"] >= 90 for p in b["parts"]) or any(p.get("unalloc") and p["pct"] >= 90 for p in b["parts"])
        # header
        o.append(text(x, y_top - 8, b["name"], 10.5, INK, 700, ls=0.5))
        hx = x + len(b["name"]) * 6.8 + 10
        o.append(text(hx, y_top - 8, f'{b["type"]} · {b["cap"]:.1f} GiB', 8, DIM, 400))
        pct = sum(p["cap"] * p["pct"] for p in b["parts"]) / b["cap"]
        pcol = RED if pct >= 90 else INK
        o.append(text(x + bw, y_top - 8, f"{pct:.1f}%", 10, pcol, 700, anchor="end"))
        if pct >= 90:
            o.append(chip(x + bw - 96, y_top - 21, "CRIT"))
        # bay body: outline + proportional segments
        o.append(rect(x + 0.5, y_top + 0.5, bw - 1, bh - 1, stroke=HAIR2,
                      sw=1.0 if not any(p["pct"] >= 90 for p in b["parts"]) else 1.5))
        sx = x + 2
        seg_w_avail = bw - 4 - 2 * (len(b["parts"]) - 1)
        for p in b["parts"]:
            pw = max(2.0, seg_w_avail * p["cap"] / b["cap"])
            if p.get("unalloc"):
                o.append(rect(sx, y_top + 2, pw, bh - 4, fill="url(#hatch)"))
            else:
                fillh = (bh - 4) * p["pct"] / 100.0
                col = RED if p["pct"] >= 90 else FILLHI
                o.append(rect(sx, y_top + 2, pw, bh - 4, fill=FILLDK))
                o.append(rect(sx, y_top + 2 + (bh - 4) - fillh, pw, fillh, fill=col))
                if p["pct"] >= 90:
                    o.append(rect(sx + 0.5, y_top + 2.5, pw - 1, bh - 5, stroke=RED, sw=1.0))
            sx += pw + 2
        # ledger lines
        ly = y_bot + 12
        o.append(text(x, ly, b["ledger1"], 8, RED if pct >= 90 else DIM, 400))
        o.append(text(x, ly + 12, b["ledger2"], 8, DIM, 400))
        x += bw + gut
    return "".join(o)


# ------------------------------------------------------------------ advisories / events
def advisories(x0, x1, y_tag, rows):
    o = [text(x0, y_tag, "ADVISORIES", 10.5, INK, 700, ls=1.5),
         text(x1, y_tag, f"{sum(1 for r in rows if r[0])} ACTIVE", 8.5,
              RED if any(r[0] for r in rows) else DIM, 400, anchor="end"),
         line(x0, y_tag + 5.5, x1, y_tag + 5.5, HAIR2)]
    y = y_tag + 22
    for sev, msg in rows:
        col = RED if sev else SUB
        o.append(hex_glyph(x0 + 7, y - 3, 6.5, col, None, 1.8))
        o.append(text(x0 + 20, y, msg, 9, col, 400 if not sev else 500))
        y += 21
    return "".join(o)


def events(x0, x1, y_tag, ruler_y, marks, rows):
    """C5 — 60-min event tick ruler + listed marks."""
    o = [text(x0, y_tag, "EVENTS · LAST 60 MIN", 10.5, INK, 700, ls=1.5),
         line(x0, y_tag + 5.5, x1, y_tag + 5.5, HAIR2),
         line(x0, ruler_y + 0.5, x1, ruler_y + 0.5, HAIR2)]
    w = x1 - x0
    for m in range(13):                      # 5-min ticks
        xx = x0 + w * m / 12
        o.append(line(xx, ruler_y - (5 if m % 3 == 0 else 3), xx, ruler_y, DIM))
        if m % 3 == 0:
            o.append(text(xx, ruler_y + 11, f"{m * 5 - 60}", 7, DIM, 400, anchor="middle"))
    for frac, col in marks:
        xx = x0 + w * frac
        o.append(line(xx, ruler_y - 10, xx, ruler_y, col, 2.0))
    y = ruler_y + 30
    for t, msg, col in rows:
        o.append(text(x0, y, t, 8, DIM, 400))
        o.append(text(x0 + 44, y, msg, 9, col, 400))
        y += 23
    return "".join(o)
