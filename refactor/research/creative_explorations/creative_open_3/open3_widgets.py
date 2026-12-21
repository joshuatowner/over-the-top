#!/usr/bin/env python3
"""C9 — chart-console widgets: dial, survey profile, swap band, dotflow,
buoy annunciators, traffic ledger, anchorage berths, chart-note footer."""
import random
from open3_lib import (BG, INK, SUB, DIM, FAINT, HAIR, HAIR2, FREE, FREEBRD, RED,
                       REDDIM, OKLINE, CRIT, CPU, MEM, SWAP, NET, PROCS, PING, WEB,
                       DISKS, T, R, L, P, pt, arc_seg, circle, hexagon, pct,
                       is_crit, is_unalloc, rule_with_tag, esc)

# ---------------------------------------------------------------- CPU dial
def dial(cx, cy, RAD, tag=None):
    o = []
    if tag:
        o.append(rule_with_tag(cx - RAD, tag[1], cx + RAD, tag[0]))
    # protruding north tab (own-ship bearing pointer)
    o.append(R(cx - 4, cy - RAD - 9, 8, 10, fill=INK))
    # outer history ring — FULL CONTRAST as-is: 72 blocks, bright white, gray tail
    for i in range(72):
        a0 = i * 5.0
        fill = "#6a6a6a" if 30 <= i <= 44 else INK
        o.append(arc_seg(cx, cy, RAD - 14, RAD, a0 + 0.6, a0 + 4.4, fill))
    # tick ring
    for i in range(60):
        a = i * 6
        r1 = RAD - 30 if i % 5 else RAD - 34
        x1, y1 = pt(cx, cy, r1, a); x2, y2 = pt(cx, cy, RAD - 20, a)
        o.append(L(x1, y1, x2, y2, stroke=DIM if i % 5 else SUB, sw=1))
    # segmented load arc (24 segments over 300deg)
    lit = int(round(24 * CPU["load"] / 100.0))
    for i in range(24):
        a1 = -150 + i * 12.5 + 1.0
        o.append(arc_seg(cx, cy, RAD - 54, RAD - 36, a1, a1 + 10.5,
                         INK if i < lit else FAINT))
    # inner hairline + core LEDs + center readout
    o.append(circle(cx, cy, RAD - 62, stroke=FAINT))
    led_r = RAD - 78 if RAD >= 150 else RAD - 96
    for i, c in enumerate(CPU["cores"]):
        x, y = pt(cx, cy, led_r, i * 45 + 22.5)
        o.append(circle(x, y, 2.2, fill=RED if c >= 0.5 else REDDIM))
    o.append(T(cx, cy + 8, str(CPU["load"]), 40, INK, weight=700, anchor="middle"))
    o.append(T(cx, cy + 26, "CPU", 10, DIM, weight=600, anchor="middle", ls=3))
    # windowed horizontal GHz caption (no textPath); scaled to clear LEDs/arc
    w = RAD * 0.75
    wy = cy + RAD * 0.30
    o.append(R(cx - w / 2, wy, w, 16, fill=BG, stroke=HAIR2))
    o.append(T(cx, wy + 12, f"{CPU['ghz']:.2f} GHz / {CPU['ghz_max']:.2f} GHz",
               9.5 if RAD >= 150 else 9, SUB, anchor="middle"))
    return "".join(o)

# ---------------------------------------------------------------- memory survey profile
def mem_profile(x, y, x2, y2, tag="MEMORY · SURVEY PROFILE"):
    o = [rule_with_tag(x, y, x2, tag, f"{MEM['used']:.2f} / {MEM['cap']:.1f} GiB")]
    top, bot = y + 16, y2 - 18
    # depth grid: vertical 1-GiB columns, horizontal 2-GiB rows
    for g in range(0, 17):
        gx = x + (x2 - x) * g / 16.0
        o.append(L(gx + 0.5, top, gx + 0.5, bot, stroke=HAIR if g % 4 else "#3d3d3d"))
        if g % 4 == 0:
            o.append(T(gx, bot + 12, str(g), 8, DIM, anchor="middle"))
    for h in range(0, 17, 2):
        gy = top + (bot - top) * h / 16.0
        o.append(L(x, gy + 0.5, x2, gy + 0.5, stroke=HAIR))
    # seabed (used) profile: smooth deterministic curve, filled below
    rnd = random.Random(901)
    n = 48
    vals = []
    base = MEM["used"]
    for i in range(n + 1):
        t = i / n
        v = base + 2.1 * math_sin(t * 2.1) + 1.1 * math_sin(t * 5.3 + 1.7) + rnd.uniform(-0.35, 0.35)
        vals.append(min(max(v, 3.0), 14.5))
    pts = []
    for i, v in enumerate(vals):
        px = x + (x2 - x) * i / n
        py = top + (bot - top) * v / 16.0
        pts.append((px, py))
    poly = pts + [(x2, bot), (x, bot)]
    o.append(P(poly, fill="#313131"))
    o.append(P(pts, stroke=INK, sw=1.5))
    # waterline pointer at current usage
    py = top + (bot - top) * base / 16.0
    o.append(L(x, py + 0.5, x2, py + 0.5, stroke=SUB, dash="5 4"))
    o.append(R(x2 - 74, py - 9, 74, 16, fill=BG, stroke=HAIR2))
    o.append(T(x2 - 6, py + 3, f"{base:.2f} GiB", 9.5, SUB, anchor="end"))
    o.append(T(x + 2, top - 4, "SEDIMENT / USED GiB", 7.5, DIM, ls=1))
    o.append(T(x2, top - 4, "SURVEY LINE A–A′ · SOUNDINGS EVERY 8 PX", 7.5, DIM, anchor="end"))
    return "".join(o)

def math_sin(t):
    import math
    return math.sin(t)

# ---------------------------------------------------------------- swap band
def swap_band(x, y, x2, h=52, tag="RESERVE · SWAP"):
    o = [rule_with_tag(x, y, x2, tag, f"{SWAP['used']:.1f} / {SWAP['cap']:.1f} GiB")]
    ty = y + 14
    o.append(R(x + 0.5, ty + 0.5, x2 - x, h, stroke=HAIR2))
    fw = (x2 - x) * SWAP["used"] / SWAP["cap"]
    o.append(R(x + 1.5, ty + 1.5, fw - 2, h - 2, fill="#d8d8d8", op=0.9))
    for g in range(1, 16):
        gx = x + (x2 - x) * g / 16.0
        o.append(L(gx + 0.5, ty + 2, gx + 0.5, ty + h - 2, stroke=BG if g % 4 else HAIR))
    px = x + fw
    o.append(L(px + 0.5, ty - 3, px + 0.5, ty + h + 3, stroke=INK, sw=1.5))
    o.append(T(px + 6, ty + h + 12, f"{SWAP['used']:.1f} GiB COMMITTED", 8.5, DIM))
    o.append(T(x2, ty + h + 12, "RESERVE TANK", 8.5, DIM, anchor="end"))
    return "".join(o)

# ---------------------------------------------------------------- network dotflow
def _dotfield(x, y, w, h, seed, up):
    rnd = random.Random(seed)
    o = []
    cx = x + 2
    while cx < x + w - 1:
        r = rnd.random()
        n = 2
        if r < 0.18:
            n = rnd.randint(10, 16)          # burst column
        elif r < 0.55:
            n = rnd.randint(4, 8)
        else:
            n = rnd.randint(2, 4)
        if up and rnd.random() < 0.35:
            n = max(2, n - 2)
        for _ in range(n):
            dy = rnd.uniform(1.5, h - 1.5)
            inten = rnd.random()
            rr = 1.6 if inten > 0.8 else (1.25 if inten > 0.45 else 0.95)
            fill = INK if inten > 0.8 else (SUB if inten > 0.45 else DIM)
            o.append(f'<circle cx="{cx:.1f}" cy="{y + dy:.1f}" r="{rr}" fill="{fill}"/>')
        cx += 6
    return "".join(o)

def dotflow(x, y, x2, y2):
    """dense vertical-column dotflow: UP field above rule, DN below (anchor)."""
    o = []
    mid = y + (y2 - y) * 0.46
    o.append(_dotfield(x, y + 14, x2 - x, mid - y - 20, 71, True))
    o.append(R(x + 0.5, mid + 0.5, x2 - x, 22, fill=BG, stroke=HAIR))
    o.append(T(x + 8, mid + 15, "NETWORK eth0", 10.5, INK, weight=600, ls=1))
    o.append(T(x + 118, mid + 15, f"▲ UP {NET['up']}", 10, SUB))
    o.append(T(x + 250, mid + 15, f"▼ DN {NET['dn']}", 10, SUB))
    o.append(T(x2 - 8, mid + 15, "1 DOT = PACKET CLUSTER", 8, DIM, anchor="end"))
    o.append(_dotfield(x, mid + 28, x2 - x, y2 - mid - 30, 72, False))
    o.append(T(x + 2, y + 8, "TIDE REGISTER · CURRENT STREAM", 7.5, DIM, ls=1))
    return "".join(o)

# ---------------------------------------------------------------- nav buoy annunciators
def nav_buoys(x, y, x2, y2):
    """two stacked station rows: summary hex + mini probe hexes (2.5px strokes)."""
    o = [rule_with_tag(x, y, x2, "NAV STATUS · BUOYAGE")]
    # PING row
    o.append(T(x + 4, y + 30, "PING", 12, INK, weight=700, ls=1))
    o.append(T(x + 52, y + 30, PING["host"], 9, DIM))
    o.append(hexagon(x + 34, y + 84, 24, RED, 2.5))
    o.append(T(x + 34, y + 89, "ERR", 11.5, INK, weight=700, anchor="middle"))
    mx = x + 96
    for nm, st, val in PING["mini"]:
        col = RED if st == "ERR" else OKLINE
        o.append(hexagon(mx, y + 76, 9, col, 2))
        o.append(T(mx, y + 96, nm, 8, SUB, anchor="middle"))
        o.append(T(mx, y + 107, val, 8, DIM if st == "OK" else RED, anchor="middle"))
        mx += 56
    # WEB row
    o.append(T(x + 4, y + 140, "WEB", 12, INK, weight=700, ls=1))
    o.append(T(x + 52, y + 140, WEB["host"], 9, DIM))
    o.append(hexagon(x + 34, y + 192, 24, OKLINE, 2.5))
    o.append(T(x + 34, y + 197, WEB["val"], 11.5, INK, weight=700, anchor="middle"))
    mx = x + 96
    for nm, st, val in WEB["mini"]:
        col = RED if st == "ERR" else OKLINE
        o.append(hexagon(mx, y + 184, 9, col, 2))
        o.append(T(mx, y + 204, nm[:11], 8, SUB, anchor="middle"))
        o.append(T(mx, y + 215, val, 8, DIM, anchor="middle"))
        mx += 56
    o.append(T(x + 4, y2 - 2, "RED = LIGHT EXTINCT · WHITE = AT STATION", 7.5, DIM, ls=0.5))
    return "".join(o)

# ---------------------------------------------------------------- traffic ledger
def traffic(x, y, x2, y2, pitch=26):
    o = [rule_with_tag(x, y, x2, "AIS TRAFFIC · PROCESSES")]
    hy = y + 26
    o.append(T(x + 2, hy, "CONTACT", 8.5, DIM, weight=600, ls=1))
    o.append(T(x2 - 96, hy, "CPU %", 8.5, DIM, weight=600, anchor="end", ls=1))
    o.append(T(x2 - 2, hy, "MEM", 8.5, DIM, weight=600, anchor="end", ls=1))
    o.append(L(x, hy + 6.5, x2, hy + 6.5, stroke=HAIR2))
    ry = hy + 6.5
    for nm, c, m in PROCS:
        ry += pitch
        o.append(T(x + 2, ry, nm, 12, INK))                      # unclipped names
        o.append(T(x2 - 96, ry, c, 11, SUB, anchor="end"))
        o.append(T(x2 - 2, ry, m, 11, DIM, anchor="end"))
        o.append(L(x, ry + 7.5, x2, ry + 7.5, stroke=HAIR))
    o.append(T(x + 2, y2 - 4, "RANKED BY CPU · ALL NAMES FULL LENGTH", 7.5, DIM))
    return "".join(o)

# ---------------------------------------------------------------- anchorage berths (disks)
def berths(x, y, x2, y2, basin_top=None, basin_bot=None):
    o = [rule_with_tag(x, y, x2, "ANCHORAGE & BERTHS · STORAGE BANK")]
    o.append(T(x2, y + 4, "HATCHED = DRYING HEIGHT (UNALLOCATED) · RED = ≥90%", 8, DIM, anchor="end"))
    bt = basin_top if basin_top else y + 44
    bb = basin_bot if basin_bot else y2 - 34
    n = len(DISKS)
    gap = 24
    bw = (x2 - x - gap * (n - 1)) / n
    for di, d in enumerate(DISKS):
        bx = x + di * (bw + gap)
        crit = any(is_crit(p) for p in d["parts"])
        o.append(T(bx, bt - 22, d["name"], 12, INK, weight=700))
        o.append(T(bx + 78, bt - 22, d["type"], 9, DIM))
        o.append(T(bx + bw, bt - 22, f"{d['pct']:.1f}%", 12, RED if crit else INK,
                   weight=700, anchor="end"))
        if crit:
            o.append(R(bx + bw - 118, bt - 33, 40, 14, stroke=RED, sw=1.5))
            o.append(T(bx + bw - 98, bt - 22.5, "CRIT", 8.5, RED, weight=700, anchor="middle"))
        o.append(R(bx + 0.5, bt + 0.5, bw, bb - bt, stroke=HAIR2))
        # proportional partition columns (min 6px, deficit taken from wide cols)
        usable = bw - 8
        total = sum(p["cap"] for p in d["parts"])
        raw = [max(usable * p["cap"] / total, 6) for p in d["parts"]]
        deficit = sum(raw) - usable
        if deficit > 0:
            big = [i for i, w in enumerate(raw) if w > 6]
            bigsum = sum(raw[i] for i in big) or 1
            raw = [w - (deficit * w / bigsum if w > 6 else 0) for w in raw]
        cx = bx + 4
        for p, w in zip(d["parts"], raw):
            h = bb - bt - 8
            if is_unalloc(p):
                o.append(R(cx + 0.5, bt + 4.5, w - 2, h, fill="url(#hatch)", stroke=FREEBRD))
            else:
                pc = pct(p)
                fh = h * pc / 100.0
                fill = RED if is_crit(p) else "#e8e8e8"
                o.append(R(cx + 0.5, bt + 4.5, w - 2, h, stroke=FREEBRD))
                o.append(R(cx + 1.5, bb - 4 - fh, w - 4, fh - 1, fill=fill,
                           op=0.92 if is_crit(p) else 0.85))
            cx += w
        # ledger line under basin (no truncation)
        led = "  ·  ".join(
            f"{p['nm']} {p['mnt']} {pct(p):.0f}%" if not is_unalloc(p)
            else f"{p['nm']} FREE {p['cap']:.0f} GB" for p in d["parts"])
        o.append(T(bx, bb + 16, led, 8.5, SUB))
        o.append(T(bx, bb + 28, f"{d['used']:.0f} / {d['cap']:.0f} GiB USED", 8, DIM))
    return "".join(o)

# ---------------------------------------------------------------- chart-note footer
def chart_footer(x, y, x2, sheet):
    o = [L(x, y - 10.5, x2, y - 10.5, stroke=HAIR)]
    o.append(T(x, y + 2, "SOUNDINGS IN GiB · DATUM 1024 · UNITS DECIMAL", 8, DIM))
    o.append(T((x + x2) / 2, y + 2, f"CHART No. OTT-2 · ELECTRONIC CHART · {sheet}",
               8, SUB, anchor="middle", ls=1))
    o.append(T(x2, y + 2, "OVER-THE-TOP v2 · HYDROGRAPHIC OFFICE", 8, DIM, anchor="end"))
    return "".join(o)