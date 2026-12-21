#!/usr/bin/env python3
"""Hybrid 1 (C10) — standard 1440x900 assembly."""
from h1_lib import (BG, INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, RED, FILLDK, WELL,
                    OKHEX, line, rect, text, brackets, bezel, tag_rule, hex_glyph,
                    hatch_defs, ink_ramp, lcd, led_bar)
from h1_widgets import (dial, ghz_window, matrix, used_bar, swap_tier, dotflow,
                        lane_guides, ann_bar, cartridge_bank, advisories, events)

W, H = 1440, 900

CORES = [0.72, 0.45, 0.61, 0.38, 0.52, 0.29, 0.44, 0.31]

BAYS = [
    dict(name="nvme0n1", type="NVMe SSD", cap=953.9, parts=[
        dict(cap=1.0, pct=40), dict(cap=100.0, pct=66), dict(cap=800.0, pct=64),
        dict(cap=52.9, pct=0, unalloc=True)],
        ledger1="p1 /boot 40%  ·  p2 / 66%  ·  p3 /home 64%",
        ledger2="ext4 · free 52.9 GiB · SMART PASS · 0 RELOC"),
    dict(name="sdb", type="HDD", cap=1863.0, parts=[
        dict(cap=465.8, pct=94), dict(cap=1397.2, pct=94)],
        ledger1="sdb1 /data 94%  ·  sdb2 /media 94%",
        ledger2="fuseblk · 1751/1863 GiB used · SMART PASS · 0 RELOC"),
    dict(name="sda", type="SATA SSD", cap=465.8, parts=[
        dict(cap=445.3, pct=48), dict(cap=20.5, pct=0, unalloc=True)],
        ledger1="sda1 /vault 48%",
        ledger2="xfs · free 20.5 GiB · SMART PASS · 0 RELOC"),
]

PROCS = [("cargo", "88.00", "320 MiB", "4102"),
         ("ott-ui", "31.25", "148 MiB", "4096"),
         ("chrome", "28.50", "1.01 GiB", "7211"),
         ("rust-analyzer", "24.50", "512 MiB", "9033"),
         ("node", "15.50", "275 MiB", "5120"),
         ("webstorm", "12.75", "980 MiB", "8811")]


def build():
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
         f'viewBox="0 0 {W} {H}">',
         f'<rect width="{W}" height="{H}" fill="{BG}"/>', hatch_defs(),
         lattice_wrap(40, 40, 1400, 860)]

    # ---- header band (C4 slim title block)
    o.append(text(40, 46, "OVER-THE-TOP", 20, INK, 700, ls=1))
    o.append(text(208, 46, "v2", 20, RED, 700))
    o.append(text(40, 62, "HYBRID 1 · EVOLUTIONARY BEST-OF-BREED · "
                          "PRECISION HUD ON #242424 50PX LATTICE", 8.5, DIM, 400, ls=1))
    o.append(text(1400, 44, "LIVE · 60S WINDOW", 10, SUB, 500, anchor="end"))
    o.append(text(1400, 60, "2026-12-21 14:32:07 UTC", 9, DIM, 400, anchor="end"))
    o.append(line(40, 76.5, 1400, 76.5, HAIR))

    # ---- annunciator bar (C5)
    o.append(ann_bar(40, 1400, 84, 44, [
        dict(hex=RED, label="PING 8.8.8.8", value="NO RESPONSE", vfill=RED),
        dict(hex=OKHEX, label="WEB google.com", value="53 MS"),
        dict(label="NET eth0", value="^ 829 kB/s · v 3.34 MB/s"),
        dict(label="SWAP", value="2.4 / 8.0 GiB"),
        dict(label="THM", value="61 C"),
        dict(label="LOAD", value="66% · 16T"),
        dict(label="UTC", value="14:32:07", note="UP 12D 07:41"),
    ]))

    # ---- LEFT column: CPU zone (C2 brackets) + probes (C2 bezel)
    o.append(brackets(40, 140, 380, 500))
    o.append(text(52, 158, "01 · CPU", 9, DIM, 700, ls=1.5))
    o.append(dial(155, 300, 108, seed=7, core_loads=CORES))
    o.append(ghz_window(62, 424, 186))
    for i, c in enumerate(CORES):
        x = 282 + i * 11
        o.append(led_bar(x, 210, 390, 7, c, None, peak=min(1.0, c + 0.14)))
        o.append(text(x + 3.5, 402, f"c{i}", 7, DIM, 400, anchor="middle"))
    o.append(lcd(52, 450, 156, 24, "LOAD 1M", "0.66"))
    o.append(lcd(216, 450, 156, 24, "TEMP", "61.0 C"))
    o.append(lcd(52, 476, 156, 24, "PROCS", "312"))
    o.append(lcd(216, 476, 156, 24, "IO", "3.1k↓ 12.4k↑"))

    o.append(bezel(40, 512, 380, 708))
    o.append(text(52, 530, "02 · PROBES", 9, DIM, 700, ls=1.5))
    o.append(text(110, 562, "PING · 8.8.8.8", 8.5, SUB, 500, anchor="middle"))
    o.append(text(250, 562, "WEB google.com", 8.5, SUB, 500, anchor="middle"))
    o.append(hex_glyph(110, 596, 26, RED, "ERR"))
    o.append(hex_glyph(250, 596, 26, OKHEX, "53"))
    o.append(text(110, 638, "LOSS 3/4", 8, RED, 500, anchor="middle"))
    o.append(text(250, 638, "TLS 1.3 · H2", 8, DIM, 400, anchor="middle"))
    minis = [("gw", "0.4", OKHEX), ("1.1.1.1", "1.2", OKHEX),
             ("8.8.8.8", "LOST", RED), ("cloudflare", "21", OKHEX)]
    for i, (nm, ms, col) in enumerate(minis):
        mx = 70 + i * 80
        o.append(hex_glyph(mx, 664, 9, col, None, 1.8))
        o.append(text(mx, 686, f"{nm} {ms}", 7, DIM if col == OKHEX else RED,
                      400, anchor="middle"))

    # ---- MIDDLE column: MEMORY brackets + refined swap tier (C3) + NET (C7)
    o.append(brackets(400, 140, 940, 378))
    o.append(text(400, 158, "MEMORY", 10.5, INK, 700, ls=1.5))
    o.append(text(940, 158, "9.01 / 16.0 GiB", 9.5, SUB, 400, anchor="end"))
    o.append(matrix(400, 168, 45, 16, 12, seed=11))
    o.append(used_bar(400, 372, 540, 0.56, "USED 56%", "AVAIL 7.0 GiB"))
    o.append(swap_tier(400, 940, 400, 388.5, 45, 12, seed=23))
    o.append(tag_rule(400, 940, 452, "NETWORK", sub="eth0",
                      right="^ UP 829 kB/s · v DN 3.34 MB/s"))
    o.append(lane_guides(400, 940, 460, 680))
    o.append(dotflow(400, 940, 560, True, 88, seed=31))
    o.append(line(400, 564.5, 940, 564.5, HAIR))
    o.append(line(400, 584.5, 940, 584.5, HAIR))
    o.append(text(670, 578, "eth0 · 1000BASE-T · FULL DUPLEX · RX ERRORS 0",
                  8, DIM, 400, anchor="middle"))
    o.append(dotflow(400, 940, 590, False, 88, seed=37))
    o.append(text(940, 700, "DOTFLOW · 6PX COLUMNS · DENSITY FLOOR · 60S WINDOW",
                  7.5, DIM, 400, anchor="end"))

    # ---- RIGHT column: PROCESS ledger + advisories + events (C2 tag, C5, C6)
    o.append(tag_rule(960, 1400, 164, "PROCESS", right="TOP 6 BY CPU"))
    o.append(text(960, 180, "NAME", 8, DIM, 700, ls=1))
    o.append(text(1160, 180, "CPU %", 8, DIM, 700, ls=1))
    o.append(text(1256, 180, "MEM", 8, DIM, 700, ls=1))
    o.append(text(1400, 180, "PID", 8, DIM, 700, ls=1, anchor="end"))
    y = 196
    for nm, cpu, mem, pid in PROCS:
        o.append(text(960, y, nm, 11, INK, 500))
        o.append(text(1160, y, cpu, 10, SUB, 500))
        o.append(rect(1200, y - 8, 46, 4, stroke=HAIR2))
        o.append(rect(1201, y - 7, 44 * float(cpu) / 100, 2, fill=INK2))
        o.append(text(1256, y, mem, 10, DIM, 400))
        o.append(text(1400, y, pid, 8, DIM, 400, anchor="end"))
        y += 26
    o.append(text(960, y + 4, "6 OF 312 PROCESSES · SORT CPU DESC · "
                              "ROW CLICK → DETAIL MODAL", 8, DIM, 400))
    o.append(advisories(960, 1400, 388, [
        (True, "SDB1+SDB2 ≥90% — SCHEDULE PURGE"),
        (False, "SWAP 2.4/8.0 GiB — NOMINAL"),
        (False, "THERM 61 C · ETH 1000M FULL — NOMINAL"),
    ]))
    o.append(events(960, 1400, 476, 528,
                    [(0.133, RED), (0.5, SUB), (0.7, RED), (0.9, SUB)],
                    [("14:31", "PING TIMEOUT — 8.8.8.8 UNREACHABLE", RED),
                     ("14:14", "SDB1/SDB2 ≥90% CAP — PURGE ADVISED", RED),
                     ("14:02", "SWAP CHURN 0.9 → 2.4 GiB", SUB),
                     ("13:48", "ETH LINK UP · 1000M FULL DUPLEX", SUB)]))
    o.append(text(960, 692, "BUFFER 120 · DROPPED 0 · AUTO-SCROLL", 7.5, DIM, 400))

    # ---- STORAGE bank (C1 Alt 1 cartridges, full width)
    o.append(tag_rule(40, 1400, 736, "STORAGE", sub="3 PHYSICAL · 3.2 TiB POOL",
                      right="2 CRITICAL — SDB", rfill=RED))
    o.append(cartridge_bank(40, 1400, 764, 824, BAYS))

    # ---- footer
    o.append(line(40, 868.5, 1400, 868.5, HAIR))
    o.append(ink_ramp(40, 873))
    o.append(text(720, 881, "HEX 2.5PX STROKE · DIAL RING FULL CONTRAST · "
                            "DOTFLOW 6PX COLUMNS · NAMES UNCLIPPED", 7.5, DIM, 400,
                  anchor="middle"))
    o.append(text(1400, 881, "SHEET 1440×900 · REV H1 · 2026-12-21", 7.5, DIM, 400,
                  anchor="end"))

    o.append(frame_wrap())
    o.append("</svg>")
    return "".join(o)


def lattice_wrap(x0, y0, x1, y1):
    from h1_lib import lattice
    return lattice(x0, y0, x1, y1)


def frame_wrap():
    from h1_lib import sheet_frame
    return sheet_frame(W, H)


if __name__ == "__main__":
    import sys
    out = sys.argv[1] if len(sys.argv) > 1 else "hybrid_1_refined_hud.svg"
    with open(out, "w") as f:
        f.write(build())
    print("wrote", out)
