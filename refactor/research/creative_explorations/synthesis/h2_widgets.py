#!/usr/bin/env python3
"""Hybrid 2 (C11) — counter-proposal instruments: vertical telemetry tapes
(C5/C6), stratigraphic disk cores (C7), compact event ruler (C5), probe bank.
"""
import math

from h1_lib import (INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, BRK, RED, FILLHI,
                    FILLDK, WELL, OKHEX, line, rect, text, hex_glyph, poly)
from h2_lib import AMBER, PLATE


# ------------------------------------------------------------------ vertical tape
def vtape(x, y_top, y_bot, w, vmax, used, peak=None, banks=4, box=False,
          box_x=None, scale=True, seg=4, gap=2):
    """C5/C6 vertical telemetry tape: LED segment fill bottom-up on a 0..vmax
    scale, bank-group hairlines, amber peak-hold tick, pointer chevron +
    optional framed value box, right-hand scale ticks + labels."""
    frac = max(0.0, min(1.0, used / vmax))
    h = y_bot - y_top
    n = int(h // (seg + gap))
    lit = int(round(frac * n))
    o = [rect(x + 0.5, y_top + 0.5, w - 1, h - 1, fill=FILLDK, stroke=HAIR2)]
    for i in range(n):                                   # LED segments, bottom-up
        yy = y_bot - (i + 1) * (seg + gap) + gap
        o.append(rect(x + 3, yy, w - 6, seg, fill=INK2 if i < lit else "#262626"))
    for k in range(1, banks):                           # bank-group hairlines
        yy = y_bot - h * k / banks
        o.append(line(x + 1, yy + 0.5, x + w - 1, yy + 0.5, BEZEL))
    if peak is not None:                                # amber peak-hold tick
        pk = max(0.0, min(1.0, peak))
        py = y_bot - h * pk
        o.append(rect(x - 2, py - 0.75, w + 4, 1.5, fill=AMBER))
    if scale:                                           # right scale: major+minor
        sx = x + w + 2
        for k in range(banks + 1):
            v = vmax * k / banks
            yy = y_bot - h * k / banks
            o.append(line(sx, yy + 0.5, sx + 5, yy + 0.5, SUB))
            o.append(text(sx + 8, yy + 3, f"{v:g}", 7, DIM, 400))
        for k in range(banks * 4):                      # minor ticks
            if k % 4 == 0:
                continue
            yy = y_bot - h * k / (banks * 4)
            o.append(line(sx, yy + 0.5, sx + 3, yy + 0.5, HAIR2))
    yu = y_bot - h * frac                               # pointer chevron
    o.append(poly([(x - 7, yu), (x - 1, yu - 4.5), (x - 1, yu + 4.5)], AMBER, 0, AMBER))
    if box and box_x is not None:
        o.append(rect(box_x + 0.5, yu - 9.5, 46, 19, fill=WELL, stroke=HAIR2))
        o.append(text(box_x + 23, yu + 4, f"{used:g}", 10, INK, 600, anchor="middle"))
    return "".join(o)


# ------------------------------------------------------------------ strat cores
def _strata(x, y_top, h, w, bay, horizontal=False):
    """Shared strata painter. Vertical: bands stacked bottom-up (core).
    Horizontal: slices left-to-right, usage filled left->right (horizon)."""
    total = sum(p["cap"] for p in bay["parts"])
    o = []
    if not horizontal:
        y = y_top + h
        for p in bay["parts"]:
            bh = h * p["cap"] / total
            y0 = y - bh
            if p.get("unalloc"):
                o.append(rect(x + 1, y0 + 0.5, w - 2, bh - 1, fill="url(#hatch)"))
            else:
                fh = (bh - 2) * p["pct"] / 100.0
                col = RED if p["pct"] >= 90 else FILLHI
                o.append(rect(x + 1, y0 + 0.5, w - 2, bh - 1, fill="#262626"))
                o.append(rect(x + 1, y0 + bh - 1 - fh, w - 2, fh, fill=col))
                if p["pct"] >= 90:
                    o.append(rect(x + 1.5, y0 + 1, w - 3, bh - 2, stroke=RED, sw=1.0))
            if bh >= 13:
                lab = "FREE" if p.get("unalloc") else f'{p["pct"]}%'
                # label sits at band center: dark ink when on the lit fill,
                # light ink on the dark unlit region (contrast-safe both ways)
                col = DIM if p.get("unalloc") else ("#1f1f1f" if p["pct"] > 50 else SUB)
                o.append(text(x + w - 5, y0 + bh / 2 + 2.5, lab, 7, col,
                              600, anchor="end"))
            o.append(line(x, y + 0.5, x + w, y + 0.5, HAIR))
            y = y0
        o.append(rect(x + 0.5, y_top + 0.5, w - 1, h - 1, stroke=HAIR2))
    else:
        sx = x
        for p in bay["parts"]:
            pw = w * p["cap"] / total
            if p.get("unalloc"):
                o.append(rect(sx + 0.5, y_top + 0.5, pw - 1, h - 1, fill="url(#hatch)"))
            else:
                fw = (pw - 2) * p["pct"] / 100.0
                col = RED if p["pct"] >= 90 else FILLHI
                o.append(rect(sx + 0.5, y_top + 0.5, pw - 1, h - 1, fill="#262626"))
                o.append(rect(sx + 1, y_top + 1, fw, h - 2, fill=col))
                if p["pct"] >= 90:
                    o.append(rect(sx + 1.5, y_top + 1.5, pw - 3, h - 3, stroke=RED, sw=1.0))
            if pw >= 34:
                lab = "FREE" if p.get("unalloc") else f'{p["pct"]}%'
                col = DIM if p.get("unalloc") else ("#1f1f1f" if p["pct"] > 50 else SUB)
                o.append(text(sx + pw / 2, y_top + h / 2 + 3, lab, 7, col,
                              600, anchor="middle"))
            o.append(line(sx + pw + 0.5, y_top, sx + pw + 0.5, y_top + h, HAIR))
            sx += pw
        o.append(rect(x + 0.5, y_top + 0.5, w - 1, h - 1, stroke=HAIR2))
    return "".join(o)


def strat_core(x, y_top, h, bay, w=96):
    """C7 stratigraphic disk core: vertical column, strata = partitions
    (band height = capacity share), bottom-up usage fill, hatched unalloc cap."""
    pct = sum(p["cap"] * p["pct"] for p in bay["parts"]) / bay["cap"]
    crit = pct >= 90
    o = [text(x, y_top - 8, bay["name"], 10.5, INK, 700, ls=0.5)]
    o.append(text(x + w, y_top - 8, f"{pct:.1f}%", 10, RED if crit else INK, 700,
                  anchor="end"))
    if crit:
        from h1_lib import chip
        o.append(chip(x + w + 4, y_top - 21, "CRIT"))
    o.append(_strata(x, y_top, h, w, bay))
    return "".join(o)


def strat_bar(x, y, h, w, bay):
    """C7 ultrawide horizon: horizontal stratigraphic bar of one physical disk."""
    return _strata(x, y, h, w, bay, horizontal=True)


# ------------------------------------------------------------------ probes
def probe_bank(x0, x1, y_hex, cy_main=None):
    """Main 2.5px stroked hexes (ERR red / OK white) + mini probe ledger."""
    cx1, cx2 = x0 + 62, x0 + 210
    o = [text(cx1, y_hex - 34, "PING · 8.8.8.8", 8.5, SUB, 500, anchor="middle"),
         text(cx2, y_hex - 34, "WEB google.com", 8.5, SUB, 500, anchor="middle"),
         hex_glyph(cx1, y_hex, 24, RED, "ERR", 2.5),
         hex_glyph(cx2, y_hex, 24, OKHEX, "53", 2.5),
         text(cx1, y_hex + 38, "LOSS 3/4", 8, RED, 500, anchor="middle"),
         text(cx2, y_hex + 38, "TLS 1.3 · H2", 8, DIM, 400, anchor="middle")]
    minis = [("gw", "0.4", OKHEX), ("1.1.1.1", "1.2", OKHEX),
             ("8.8.8.8", "LOST", RED), ("cloudflare", "21", OKHEX)]
    for i, (nm, ms, col) in enumerate(minis):
        mx = x0 + 30 + i * 92
        o.append(hex_glyph(mx, y_hex + 66, 9, col, None, 1.8))
        o.append(text(mx + 14, y_hex + 69, f"{nm} {ms}", 7.5,
                      DIM if col == OKHEX else RED, 400))
    return "".join(o)


# ------------------------------------------------------------------ compact events
def events_compact(x0, x1, y_tag, ruler_y, marks, rows, pitch=16):
    """C5 60-min event ruler, compacted for the hybrid-2 right column."""
    o = [text(x0, y_tag, "EVENTS · LAST 60 MIN", 10, INK, 700, ls=1.5),
         line(x0, y_tag + 5.5, x1, y_tag + 5.5, HAIR2),
         line(x0, ruler_y + 0.5, x1, ruler_y + 0.5, HAIR2)]
    w = x1 - x0
    for m in range(13):
        xx = x0 + w * m / 12
        o.append(line(xx, ruler_y - (5 if m % 3 == 0 else 3), xx, ruler_y, DIM))
        if m % 3 == 0:
            o.append(text(xx, ruler_y + 10, f"{m * 5 - 60}", 7, DIM, 400,
                          anchor="middle"))
    for frac, col in marks:
        xx = x0 + w * frac
        o.append(line(xx, ruler_y - 9, xx, ruler_y, col, 2.0))
    y = ruler_y + 10 + pitch
    for t, msg, col in rows:
        o.append(text(x0, y, t, 7.5, DIM, 400))
        o.append(text(x0 + 38, y, msg, 8.5, col, 400))
        y += pitch
    return "".join(o)