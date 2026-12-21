#!/usr/bin/env python3
"""C5 — Avionics / Flight Deck HUD: assembles both sheets."""
from avio_lib import *
from avio_widgets_a import hero_dial, ghz_window, vtape, dotflow
from avio_widgets_b import (proc_ledger, cas_rows, core_rows, ann_cells,
                            disk_bay, reticle, DISKS)

CORES = [72, 66, 58, 81, 64, 47, 90, 55, 38, 62, 71, 49, 66, 58, 44, 63]

def cells_std():
    return [("PING", "NO RESP", RED, RED), ("WEB", "53 MS", INK, "#e8e8e8"),
            ("NET ETH0", "UP 829 kB/s · DN 3.34 MB/s", SUB, None),
            ("SWAP", "0.9 / 8.0 GiB", SUB, None), ("THM", "61 C", SUB, None),
            ("LOAD", "66% · 16T", SUB, None)]

def standard():
    s = reticle(14, 14, 1426, 886)
    s += R(24.5, 24.5, 1391, 53, stroke=BEZEL, sw=1)
    s += T(40, 46, "OTT·PFD", 13, INK, 700, ls=2)
    s += T(40, 63, "PRIMARY FLIGHT DECK · SYSTEMS MONITOR", 7.5, DIM, ls=1.2)
    s += T(1400, 46, "14:32:07 UTC", 11, INK, 600, anchor="end")
    s += T(1400, 63, "UPTIME 12D 07:41", 8, DIM, anchor="end")
    s += ann_cells(cells_std(), 280, 24, 54, 1030)
    # left telemetry tapes
    s += T(24, 104, "MEM", 10, INK, 600, ls=1.6)
    s += T(204, 104, "9.01 / 16.0 GiB", 9, SUB, anchor="end")
    s += L(24, 110.5, 204, 110.5, stroke=HAIR, sw=1)
    s += vtape(24, 116, 180, 300, 16, 9.01 / 16, 4, 1, "9.01")
    s += T(24, 440, "SWAP", 10, INK, 600, ls=1.6)
    s += T(204, 440, "0.9 / 8.0 GiB", 9, SUB, anchor="end")
    s += L(24, 446.5, 204, 446.5, stroke=HAIR, sw=1)
    s += vtape(24, 452, 180, 226, 8, 0.9 / 8, 4, 1, "0.9")
    # hero dial + dotflow
    s += hero_dial(576, 272, 168)
    s += ghz_window(576, 462, 170, 22, "1.97 / 3.60 GHz")
    s += T(216, 492, "NETWORK · ETH0", 9.5, INK, 600, ls=1.4)
    s += T(936, 492, "RX 829 kB/s · TX 3.34 MB/s", 8.5, DIM, anchor="end")
    s += L(216, 498.5, 936, 498.5, stroke=HAIR, sw=1)
    s += dotflow(216, 504, 720, 78, 11)
    s += T(216, 596, "^ UP 829 kB/s", 8.5, SUB, ls=0.5)
    s += T(936, 596, "v DN 3.34 MB/s", 8.5, SUB, anchor="end")
    s += L(216, 600.5, 936, 600.5, stroke=HAIR2, sw=1)
    s += dotflow(216, 606, 720, 72, 23)
    # right: processes + CAS + event timeline
    s += T(948, 104, "PROCESS", 10, INK, 600, ls=1.6)
    s += T(1352, 104, "CPU", 9.5, DIM, 600, anchor="end", ls=1)
    s += T(1406, 104, "MEM", 9.5, DIM, 600, anchor="end", ls=1)
    s += L(948, 110.5, 1416, 110.5, stroke=HAIR, sw=1)
    s += proc_ledger(948, 116, 468)
    s += T(948, 336, "CAS · CREW ALERT SYS", 10, INK, 600, ls=1.6)
    s += T(1416, 336, "6 ACTIVE", 8.5, DIM, anchor="end")
    s += L(948, 342.5, 1416, 342.5, stroke=HAIR, sw=1)
    s += cas_rows(948, 348, 468)
    s += T(948, 556, "EVENTS · LAST 60 MIN", 8.5, DIM, ls=1.2)
    s += L(948, 584.5, 1416, 584.5, stroke=HAIR2, sw=1)
    for m in range(0, 61, 5):
        xx = 948 + (60 - m) / 60 * 468
        mj = m % 15 == 0
        s += L(xx, 584.5, xx, 584.5 - (7 if mj else 4), stroke=(HAIR2 if mj else HAIR), sw=1)
        if mj:
            s += T(xx, 596, "NOW" if m == 0 else f"-{m}", 7, DIM, anchor="middle")
    for m, col in [(52, RED), (31, "#e8e8e8"), (9, "#e8e8e8")]:
        xx = 948 + (60 - m) / 60 * 468
        s += L(xx, 584.5, xx, 573.5, stroke=col, sw=2)
    s += T(948, 620, "BUFFER 12D · DROPPED 0 · AUTO-SCROLL", 7.5, DIM)
    # disk bank strip
    s += T(24, 706, "DISK BANK", 10, INK, 600, ls=1.6)
    s += T(120, 706, "3 BAYS · NO RAID", 8.5, DIM)
    raw = "RAW 3.3 TB · USED 2.4 TB"
    s += T(1416, 706, raw, 8.5, DIM, anchor="end")
    s += T(1416 - tw(raw, 8.5) - 14, 706, "2 CRITICAL", 8.5, RED, 600, anchor="end")
    s += disk_bay(24, 716, 552, DISKS[0], "std")
    s += disk_bay(592, 716, 512, DISKS[1], "std")
    s += disk_bay(1120, 716, 296, DISKS[2], "std")
    s += L(24, 884.5, 1416, 884.5, stroke=HAIR, sw=1)
    s += T(24, 896, "C5 · AVIONICS FLIGHT DECK — STANDARD 1440 x 900", 8, DIM, ls=1)
    s += T(1416, 896, "2.5PX STROKED HEX · FULL-CONTRAST DIAL RING · "
           "DENSE VERTICAL DOTFLOW · #C40606 ALERT", 8, DIM, anchor="end", ls=0.5)
    return sheet(1440, 900, s)

def ultrawide():
    s = reticle(14, 14, 2386, 586)
    s += R(24.5, 16.5, 2351, 47, stroke=BEZEL, sw=1)
    s += T(40, 36, "OTT·PFD", 12, INK, 700, ls=2)
    s += T(40, 52, "FLIGHT DECK", 7, DIM, ls=1.2)
    s += T(2360, 36, "14:32:07 UTC", 10.5, INK, 600, anchor="end")
    s += T(2360, 52, "UPTIME 12D 07:41", 7.5, DIM, anchor="end")
    s += ann_cells(cells_std(), 140, 16, 48, 2134)
    # left tapes
    s += T(24, 90, "MEM", 9.5, INK, 600, ls=1.6)
    s += T(196, 90, "9.01 / 16.0 GiB", 8.5, SUB, anchor="end")
    s += L(24, 96.5, 196, 96.5, stroke=HAIR, sw=1)
    s += vtape(24, 102, 172, 196, 16, 9.01 / 16, 4, 1, "9.01")
    s += T(24, 318, "SWAP", 9.5, INK, 600, ls=1.6)
    s += T(196, 318, "0.9 / 8.0 GiB", 8.5, SUB, anchor="end")
    s += L(24, 324.5, 196, 324.5, stroke=HAIR, sw=1)
    s += vtape(24, 330, 172, 138, 8, 0.9 / 8, 4, 1, "0.9")
    # hero dial
    s += hero_dial(384, 238, 146)
    s += ghz_window(384, 410, 150, 20, "1.97 / 3.60 GHz")
    s += T(384, 442, "MODE NAV · SYNC LOCK", 7.5, DIM, anchor="middle", ls=1)
    # dotflow column
    s += T(572, 90, "NETWORK · ETH0", 9.5, INK, 600, ls=1.4)
    s += T(1296, 90, "RX 829 kB/s · TX 3.34 MB/s", 8.5, DIM, anchor="end")
    s += L(572, 96.5, 1296, 96.5, stroke=HAIR, sw=1)
    s += dotflow(572, 102, 724, 138, 11)
    s += T(572, 254, "^ UP 829 kB/s", 8.5, SUB, ls=0.5)
    s += T(1296, 254, "v DN 3.34 MB/s", 8.5, SUB, anchor="end")
    s += L(572, 258.5, 1296, 258.5, stroke=HAIR2, sw=1)
    s += dotflow(572, 264, 724, 138, 23)
    s += T(572, 424, "ETH0 1000M FULL-DUPLEX · RX ERRORS 0 · TX DROPS 0", 8, DIM)
    s += T(572, 442, "DOTFLOW · 60S WINDOW · 1S SMOOTHING", 7.5, DIM)
    # processes + load
    s += T(1308, 90, "PROCESS", 9.5, INK, 600, ls=1.6)
    s += T(1708, 90, "CPU", 9, DIM, 600, anchor="end", ls=1)
    s += T(1762, 90, "MEM", 9, DIM, 600, anchor="end", ls=1)
    s += L(1308, 96.5, 1772, 96.5, stroke=HAIR, sw=1)
    s += proc_ledger(1308, 102, 464, pitch=30, name_sz=9.5)
    s += T(1308, 306, "LOAD 1 · 5 · 15 MIN", 9, INK, 600, ls=1.2)
    s += L(1308, 312.5, 1772, 312.5, stroke=HAIR, sw=1)
    for i, (lab, v) in enumerate([("1M", 4.2), ("5M", 3.8), ("15M", 3.1)]):
        yy = 326 + i * 24
        s += T(1308, yy + 5, lab, 8, DIM)
        s += R(1340.5, yy + 0.5, 120, 5, fill=WELL)
        fw = 120 * v / 16
        s += R(1340.5, yy + 0.5, fw, 5, fill=INK)
        for k in range(4, int(fw), 4):
            s += L(1340.5 + k, yy + 0.5, 1340.5 + k, yy + 5.5, stroke=BG, sw=1)
        s += T(1470, yy + 5, f"{v:.1f}", 8, SUB)
    s += T(1308, 404, "16 THREADS · 66% BUSY · CS 0.2", 7.5, DIM)
    # cores tape
    s += T(1784, 90, "CORES 16T", 9.5, INK, 600, ls=1.4)
    s += T(2040, 90, "AVG 66", 8.5, DIM, anchor="end")
    s += L(1784, 96.5, 2040, 96.5, stroke=HAIR, sw=1)
    s += core_rows(1784, 102, 256, 344, CORES)
    # CAS + events
    s += T(2052, 90, "CAS", 9.5, INK, 600, ls=1.6)
    s += T(2376, 90, "6 ACTIVE", 8.5, DIM, anchor="end")
    s += L(2052, 96.5, 2376, 96.5, stroke=HAIR, sw=1)
    s += cas_rows(2052, 102, 324, pitch=30, msg_sz=8)
    s += T(2052, 300, "EVENTS", 8.5, DIM, ls=1.2)
    s += L(2052, 306.5, 2376, 306.5, stroke=HAIR, sw=1)
    for i, (tm, msg, col) in enumerate([("14:31:52", "PING TIMEOUT", RED),
                                        ("14:29:10", "SDB1 94% CAP", SUB),
                                        ("14:12:44", "SDB2 91% CAP", SUB),
                                        ("13:58:02", "ETH0 LINK UP", SUB),
                                        ("13:41:19", "SWAP CHURN", DIM)]):
        yy = 322 + i * 22
        s += T(2052, yy, tm, 8, DIM)
        s += T(2130, yy, msg, 8, col)
    s += T(2052, 440, "OLDEST 12D · BUFFER 64K", 7.5, DIM)
    # disk strip
    s += T(24, 492, "DISK BANK", 9.5, INK, 600, ls=1.6)
    raw = "RAW 3.3 TB · USED 2.4 TB"
    s += T(2376, 492, raw, 8.5, DIM, anchor="end")
    s += T(2376 - tw(raw, 8.5) - 12, 492, "2 CRITICAL", 8.5, RED, 600, anchor="end")
    s += disk_bay(24, 500, 900, DISKS[0], "uw")
    s += disk_bay(940, 500, 850, DISKS[1], "uw")
    s += disk_bay(1806, 500, 570, DISKS[2], "uw")
    s += L(24, 574.5, 2376, 574.5, stroke=HAIR, sw=1)
    s += T(24, 588, "C5 · AVIONICS FLIGHT DECK — ULTRAWIDE 2400 x 600", 8, DIM, ls=1)
    s += T(2376, 588, "2.5PX STROKED HEX · FULL-CONTRAST DIAL RING · "
           "DENSE VERTICAL DOTFLOW · #C40606 ALERT", 8, DIM, anchor="end", ls=0.5)
    return sheet(2400, 600, s)

if __name__ == "__main__":
    with open("standard_1440x900.svg", "w") as f:
        f.write(standard())
    with open("ultrawide_2400x600.svg", "w") as f:
        f.write(ultrawide())
    print("wrote standard_1440x900.svg + ultrawide_2400x600.svg")
