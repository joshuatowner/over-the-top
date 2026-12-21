#!/usr/bin/env python3
"""C7 'Monoscope Tape' — sheet assembly. Renders standard_1440x900.svg and
ultrawide_2400x600.svg next to this file."""
import os
from open1_base import (BG, INK, SUB, GP, GS, GT, ERR, DIM, DIV, defs, txt,
                        rect, line, hair, perf, dial, core_tape)
from open1_widgets import (CORES, DISKS, memory, dotflow, swap_band,
                           disk_cores, processes, status, header, footer)

OUT = os.path.dirname(os.path.abspath(__file__))


def sheet(W, H, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
            f'viewBox="0 0 {W} {H}">' + defs()
            + rect(0, 0, W, H, fill=BG)
            + rect(0, 0, W, H, fill="url(#lat)") + perf(W, H) + body + "</svg>")


def vhair(x):
    return line(x + 0.5, 66, x + 0.5, 560, SUB, 1) + line(x + 3.5, 66, x + 3.5, 560, GT, 1)


def disk_bars(x, y, w):
    """Ultrawide re-shelf: horizontal stratigraphic horizons, label row above
    each bar, hatched unallocated cap, red stroke at >=90%."""
    s = ""
    for d in DISKS:
        total = d["un"] + sum(p[1] for p in d["parts"])
        s += txt(x, y + 11, d["name"], 11, INK, 700, ls=1)
        s += txt(x + w, y + 11, d["sub"], 10, DIV, 400, "end")
        yy = y + 18
        xx = x
        for label, size, use, fs in d["parts"]:
            seg = w * size / total
            crit = use >= 0.9
            s += rect(xx, yy, seg, 30, fill="#2E2E2E",
                      stroke=ERR if crit else SUB, sw=1.5 if crit else 1)
            s += rect(xx, yy, seg * use, 30, fill=INK)
            if seg > 46:
                s += txt(xx + seg / 2, yy + 19, f"{int(use * 100)}%", 10,
                         BG if use > 0.5 else DIV, 700, "middle")
            xx += seg
        if d["un"]:
            s += rect(xx, yy, w * d["un"] / total, 30,
                      fill="url(#hatch)", stroke=GS, sw=1)
        y += 88
    s += txt(x, y + 4, "HATCH = UNALLOCATED · RED = ≥90%", 9, GP, 500, ls=1)
    return s


def standard():
    W, H = 1440, 900
    s = header(W, "TAPE ROLL 042 · 60 s/TAP · 14:32:07")
    s += txt(40, 80, "01 · CPU DRUM + PER-CORE TAPE", 10, GP, 500, ls=2)
    s += txt(730, 80, "MEMORY", 13, INK, 700, ls=2)
    s += txt(1400, 80, "9.01 / 16.0 GiB", 12, DIM, 400, "end")
    s += dial(170, 208, 105, cores=CORES)
    s += core_tape(330, 112, 360, CORES, pitch=26)
    s += memory(730, 96, 670, 212)
    s += hair(330, 40, 1400)
    s += txt(40, 354, "02 · NETWORK CHANNEL eth0", 10, GP, 500, ls=2)
    s += dotflow(40, 364, 1360, 102, seed=3)
    s += hair(470, 40, 1400)
    s += txt(40, 492, "NETWORK", 13, INK, 700, ls=2)
    s += txt(126, 492, "eth0", 12, DIV, 400)
    s += txt(1400, 492, "^ UP 829 kB/s", 12, INK, 700, "end")
    s += txt(1240, 492, "v DN 3.34 MB/s", 12, INK, 700, "end")
    s += hair(502, 40, 1400)
    s += dotflow(40, 508, 1360, 96, seed=11)
    s += hair(610, 40, 1400)
    s += txt(40, 634, "03 · LINK / LEDGER / STORAGE CORES", 10, GP, 500, ls=2)
    s += status(40, 646, 380)
    s += swap_band(40, 786, 380)
    s += processes(470, 646, 440)
    s += disk_cores(950, 646, 430, 140)
    s += footer(W, 846, "OTT MONOSCOPE · SHEET STD 1440×900 · ROLL 042",
                "INK #FFFFFF ON #242424 · FRAME 2618")
    return sheet(W, H, s)


def ultrawide():
    W, H = 2400, 600
    s = header(W, "TAPE ROLL 042 · 60 s/TAP · 14:32:07")
    for x in (520, 1000, 1560, 1840, 2100):
        s += vhair(x)
    s += txt(60, 84, "01 · CPU DRUM + CORES", 10, GP, 500, ls=2)
    s += dial(150, 330, 88, cores=CORES)
    s += core_tape(270, 130, 230, CORES, pitch=44)
    s += txt(540, 84, "MEMORY", 13, INK, 700, ls=2)
    s += txt(980, 84, "9.01 / 16.0 GiB", 11, DIM, 400, "end")
    s += memory(540, 100, 440, 440)
    s += txt(1020, 84, "02 · NETWORK eth0", 10, GP, 500, ls=2)
    s += dotflow(1020, 100, 520, 168, seed=3)
    s += hair(272, 1020, 1540)
    s += txt(1020, 294, "RX eth0", 11, INK, 700)
    s += txt(1540, 294, "^ UP 829 kB/s", 11, INK, 700, "end")
    s += hair(304, 1020, 1540)
    s += txt(1020, 326, "TX eth0", 11, INK, 700)
    s += txt(1540, 326, "v DN 3.34 MB/s", 11, INK, 700, "end")
    s += dotflow(1020, 336, 520, 168, seed=11)
    s += txt(1580, 84, "03 · LINK", 10, GP, 500, ls=2)
    s += status(1580, 100, 240)
    s += swap_band(1580, 250, 240)
    s += txt(1580, 300, "UPTIME 41d 06:12", 11, DIM, 400)
    s += txt(1580, 322, "CORE MAX 74°C", 11, DIM, 400)
    s += txt(1860, 84, "04 · PROC", 10, GP, 500, ls=2)
    s += processes(1860, 100, 220, pitch=44, name_size=13, rank=False)
    s += txt(2120, 84, "05 · STORAGE HORIZONS", 10, GP, 500, ls=2)
    s += disk_bars(2120, 104, 220)
    s += footer(W, 566, "OTT MONOSCOPE · SHEET UW 2400×600 · ROLL 042",
                "INK #FFFFFF ON #242424 · FRAME 2618")
    return sheet(W, H, s)


if __name__ == "__main__":
    open(os.path.join(OUT, "standard_1440x900.svg"), "w").write(standard())
    open(os.path.join(OUT, "ultrawide_2400x600.svg"), "w").write(ultrawide())
    print("wrote standard_1440x900.svg + ultrawide_2400x600.svg")