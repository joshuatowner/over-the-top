#!/usr/bin/env python3
"""Hybrid 1 (C10) — ultrawide 2400x600 assembly (re-shelved, not cropped)."""
from h1_lib import (BG, INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, RED, OKHEX,
                    line, rect, text, tag_rule, hex_glyph, hatch_defs,
                    sheet_frame, lattice, led_bar)
from h1_widgets import (dial, ghz_window, matrix, used_bar, swap_tier, dotflow,
                        lane_guides, ann_bar, cartridge_bank, advisories, events)
from h1_std import CORES, BAYS, PROCS

W, H = 2400, 600


def build():
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
         f'viewBox="0 0 {W} {H}">',
         f'<rect width="{W}" height="{H}" fill="{BG}"/>', hatch_defs(),
         lattice(40, 20, 2360, 580)]

    # ---- header + annunciator
    o.append(text(40, 36, "OVER-THE-TOP", 16, INK, 700, ls=1))
    o.append(text(168, 36, "v2", 16, RED, 700))
    o.append(text(200, 36, "HYBRID 1 · EVOLUTIONARY BEST-OF-BREED · WIDE SHELF",
                  8.5, DIM, 400, ls=1))
    o.append(text(2360, 36, "LIVE · 60S WINDOW · 2026-12-21 14:32:07 UTC", 9, DIM,
                  400, anchor="end"))
    o.append(line(40, 48.5, 2360, 48.5, HAIR))
    o.append(ann_bar(40, 2360, 56, 40, [
        dict(hex=RED, label="PING 8.8.8.8", value="NO RESPONSE", vfill=RED),
        dict(hex=OKHEX, label="WEB google.com", value="53 MS"),
        dict(label="NET eth0", value="^ 829 kB/s · v 3.34 MB/s"),
        dict(label="SWAP", value="2.4 / 8.0 GiB"),
        dict(label="THM", value="61 C"),
        dict(label="LOAD", value="66% · 16T"),
        dict(label="UTC", value="14:32:07", note="UP 12D 07:41"),
    ]))

    # ---- col 1: CPU (40..300)
    o.append(text(40, 118, "01 · CPU", 9, DIM, 700, ls=1.5))
    o.append(dial(140, 232, 88, seed=7, core_loads=CORES))
    for i, c in enumerate(CORES):
        x = 240 + i * 8
        o.append(led_bar(x, 150, 320, 5, c, None, peak=min(1.0, c + 0.14)))
        o.append(text(x + 2.5, 332, f"c{i}", 7, DIM, 400, anchor="middle"))
    o.append(ghz_window(52, 344, 176))
    o.append(text(52, 392, "LOAD1M 0.66 · 5M 0.62 · 15M 0.58", 8, DIM, 400))
    o.append(text(52, 408, "TEMP 61.0 C · PROCS 312", 8, DIM, 400))

    # ---- col 2: MEMORY + refined swap tier (320..700)
    o.append(text(320, 118, "MEMORY", 10.5, INK, 700, ls=1.5))
    o.append(text(700, 118, "9.01 / 16.0 GiB", 9.5, SUB, 400, anchor="end"))
    o.append(matrix(320, 126, 38, 16, 10, seed=11))
    o.append(used_bar(320, 296, 380, 0.56, "USED 56%", "AVAIL 7.0 GiB"))
    o.append(swap_tier(320, 700, 316, 308.5, 38, 10, seed=23))
    o.append(text(320, 366, "AVAIL 7.0 GiB · CACHE 2.1 GiB · SWAP 2.4/8.0",
                  8, DIM, 400))

    # ---- col 3: NETWORK (720..1360)
    o.append(tag_rule(720, 1360, 120, "NETWORK", sub="eth0",
                      right="^ UP 829 kB/s · v DN 3.34 MB/s"))
    o.append(lane_guides(720, 1360, 128, 376))
    o.append(dotflow(720, 1360, 240, True, 100, seed=31))
    o.append(line(720, 246.5, 1360, 246.5, HAIR))
    o.append(line(720, 266.5, 1360, 266.5, HAIR))
    o.append(text(1040, 260, "eth0 · 1000BASE-T · FULL DUPLEX · RX ERRORS 0",
                  8, DIM, 400, anchor="middle"))
    o.append(dotflow(720, 1360, 272, False, 100, seed=37))
    o.append(text(1360, 392, "DOTFLOW · 6PX COLUMNS · DENSITY FLOOR", 7.5, DIM,
                  400, anchor="end"))

    # ---- col 4: PROBES + PROCESS (1380..1860)
    o.append(text(1500, 122, "PING · 8.8.8.8", 8.5, SUB, 500, anchor="middle"))
    o.append(text(1640, 122, "WEB google.com", 8.5, SUB, 500, anchor="middle"))
    o.append(hex_glyph(1500, 156, 22, RED, "ERR", lab_size=9))
    o.append(hex_glyph(1640, 156, 22, OKHEX, "53", lab_size=9))
    o.append(text(1500, 190, "LOSS 3/4", 8, RED, 500, anchor="middle"))
    o.append(text(1640, 190, "TLS 1.3 · H2", 8, DIM, 400, anchor="middle"))
    o.append(tag_rule(1380, 1860, 216, "PROCESS", right="TOP 6 BY CPU"))
    o.append(text(1380, 234, "NAME", 8, DIM, 700, ls=1))
    o.append(text(1580, 234, "CPU %", 8, DIM, 700, ls=1))
    o.append(text(1664, 234, "MEM", 8, DIM, 700, ls=1))
    o.append(text(1860, 234, "PID", 8, DIM, 700, ls=1, anchor="end"))
    y = 250
    for nm, cpu, mem, pid in PROCS:
        o.append(text(1380, y, nm, 11, INK, 500))
        o.append(text(1580, y, cpu, 10, SUB, 500))
        o.append(rect(1620, y - 8, 36, 4, stroke=HAIR2))
        o.append(rect(1621, y - 7, 34 * float(cpu) / 100, 2, fill=INK2))
        o.append(text(1664, y, mem, 10, DIM, 400))
        o.append(text(1860, y, pid, 8, DIM, 400, anchor="end"))
        y += 26
    o.append(text(1380, y + 4, "6 OF 312 · SORT CPU DESC · ROW CLICK → DETAIL",
                  8, DIM, 400))

    # ---- col 5: ADVISORIES + EVENTS (1880..2360)
    o.append(advisories(1880, 2360, 116, [
        (True, "SDB1+SDB2 ≥90% — SCHEDULE PURGE"),
        (False, "SWAP 2.4/8.0 GiB — NOMINAL"),
        (False, "THERM 61 C · ETH 1000M FULL — NOMINAL"),
    ]))
    o.append(events(1880, 2360, 208, 256,
                    [(0.133, RED), (0.5, SUB), (0.7, RED), (0.9, SUB)],
                    [("14:31", "PING TIMEOUT — 8.8.8.8 UNREACHABLE", RED),
                     ("14:14", "SDB1/SDB2 ≥90% CAP — PURGE ADVISED", RED),
                     ("14:02", "SWAP CHURN 0.9 → 2.4 GiB", SUB),
                     ("13:48", "ETH LINK UP · 1000M FULL DUPLEX", SUB)]))
    o.append(text(1880, 400, "BUFFER 120 · DROPPED 0 · AUTO-SCROLL", 7.5, DIM, 400))

    # ---- full-width STORAGE bank (C1 Alt 1)
    o.append(tag_rule(40, 2360, 452, "STORAGE", sub="3 PHYSICAL · 3.2 TiB POOL",
                      right="2 CRITICAL — SDB", rfill=RED))
    o.append(cartridge_bank(40, 2360, 478, 526, BAYS))

    # ---- footer
    o.append(line(40, 566.5, 2360, 566.5, HAIR))
    o.append(text(40, 579, "SHEET 2400×600 · REV H1 · 2026-12-21", 7.5, DIM, 400))
    o.append(text(1200, 579, "HEX 2.5PX STROKE · DIAL RING FULL CONTRAST · "
                             "DOTFLOW 6PX COLUMNS · NAMES UNCLIPPED", 7.5, DIM, 400,
                  anchor="middle"))
    o.append(text(2360, 579, "PARTITION LEDGER DRILLS DOWN FROM ANY BAY SEGMENT",
                  7.5, DIM, 400, anchor="end"))

    o.append(sheet_frame(W, H))
    o.append("</svg>")
    return "".join(o)


if __name__ == "__main__":
    import sys
    out = sys.argv[1] if len(sys.argv) > 1 else "hybrid_1_ultrawide.svg"
    with open(out, "w") as f:
        f.write(build())
    print("wrote", out)
