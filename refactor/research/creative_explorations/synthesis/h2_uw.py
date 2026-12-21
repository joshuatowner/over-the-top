#!/usr/bin/env python3
"""Hybrid 2 (C11) — ultrawide 2400x600: command deck re-shelved, horizontal
stratigraphic storage horizons."""
from h1_lib import (BG, INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, RED, FILLDK, WELL,
                    OKHEX, line, rect, text, brackets, bezel, tag_rule, hex_glyph,
                    lcd, hatch_defs, sheet_frame, lattice)
from h2_lib import (AMBER, idx_plate, coord_rails, led_bar2, h2_ramp)
from h1_widgets import dial, ghz_window, dotflow, lane_guides, ann_bar
from h2_widgets import vtape, strat_bar, probe_bank, events_compact
from h2_std import CORES, BAYS, PROCS

W, H = 2400, 600


def build():
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
         f'viewBox="0 0 {W} {H}">',
         f'<rect width="{W}" height="{H}" fill="{BG}"/>', hatch_defs(),
         lattice(40, 40, 2360, 560)]

    o.append(coord_rails(40, 63, 2360, 588,
                         [(40, 270, "A"), (280, 660, "B"), (670, 1560, "C"),
                          (1570, 2000, "D"), (2010, 2360, "E")],
                         [(112, 440, "1"), (448, 566, "2"), (570, 588, "3")]))

    # ---- header (inline, slim)
    o.append(text(40, 40, "OVER-THE-TOP", 18, INK, 700, ls=1))
    o.append(text(196, 40, "v2", 18, RED, 700))
    o.append(text(224, 40, "HYBRID 2 · BOLD COUNTER-PROPOSAL — COMMAND DECK · "
                           "WIDE SHELF", 8.5, DIM, 400, ls=1))
    o.append(text(2360, 36, "LIVE · 60S WINDOW", 9.5, SUB, 500, anchor="end"))
    o.append(text(2360, 50, "2026-12-21 14:32:07 UTC", 8.5, DIM, 400, anchor="end"))

    # ---- annunciator
    o.append(ann_bar(40, 2360, 68, 40, [
        dict(hex=RED, label="PING 8.8.8.8", value="NO RESPONSE", vfill=RED),
        dict(hex=OKHEX, label="WEB google.com", value="53 MS"),
        dict(label="NET eth0", value="^ 829 kB/s · v 3.34 MB/s"),
        dict(label="SWAP", value="2.4 / 8.0 GiB"),
        dict(label="THM", value="61 C"),
        dict(label="LOAD", value="66% · 16T"),
        dict(label="UTC", value="14:32:07", note="UP 12D 07:41"),
    ]))

    # ---- A: stacked MEM + SWAP tapes
    o.append(text(60, 134, "MEM · 9.01 / 16.0 GiB", 8, SUB, 600, ls=0.5))
    o.append(vtape(60, 140, 296, 48, 16, 9.01, peak=0.62, banks=4))
    o.append(text(60, 312, "SWAP · 2.4 / 8.0 GiB", 8, SUB, 600, ls=0.5))
    o.append(vtape(60, 318, 410, 48, 8, 2.4, peak=0.35, banks=2))

    # ---- B: hero dial + core bank + LCDs
    o.append(idx_plate(288, 122, "03", "B1 · CPU HERO"))
    o.append(dial(400, 268, 110, seed=7, core_loads=CORES))
    o.append(ghz_window(320, 388, 160))
    o.append(text(540, 156, "CORE LOAD · PEAK HOLD", 7.5, AMBER, 700, ls=1))
    for i, c in enumerate(CORES):
        x = 540 + i * 20
        o.append(led_bar2(x, 164, 360, 8, c, peak=min(1.0, c + 0.14)))
        o.append(text(x + 4, 372, f"c{i}", 7, DIM, 400, anchor="middle"))
    o.append(lcd(540, 384, 120, 24, "LOAD 1M", "0.66"))
    o.append(lcd(540, 412, 120, 24, "IO", "3.1k↓ 12.4k↑"))

    # ---- C: wide dotflow
    o.append(tag_rule(700, 1560, 140, "NETWORK", sub="eth0",
                      right="^ UP 829 kB/s · v DN 3.34 MB/s"))
    o.append(lane_guides(700, 1560, 148, 440))
    o.append(dotflow(700, 1560, 268, True, 76, seed=31))
    o.append(line(700, 272.5, 1560, 272.5, HAIR))
    o.append(line(700, 290.5, 1560, 290.5, HAIR))
    o.append(text(1130, 285, "eth0 · 1000BASE-T · FULL DUPLEX · RX ERRORS 0",
                  8, DIM, 400, anchor="middle"))
    o.append(dotflow(700, 1560, 296, False, 76, seed=37))
    o.append(text(1560, 388, "DOTFLOW · 6PX COLUMNS · DENSITY FLOOR · 60S WINDOW",
                  7.5, DIM, 400, anchor="end"))

    # ---- D: probes + process ledger
    o.append(idx_plate(1578, 122, "04", "D1 · LINK"))
    o.append(probe_bank(1570, 2000, 190))
    o.append(tag_rule(1570, 2000, 292, "PROCESS", right="TOP 6"))
    o.append(text(1570, 306, "NAME", 8, DIM, 700, ls=1))
    o.append(text(1750, 306, "CPU %", 8, DIM, 700, ls=1))
    o.append(text(1836, 306, "MEM", 8, DIM, 700, ls=1))
    o.append(text(2000, 306, "PID", 8, DIM, 700, ls=1, anchor="end"))
    y = 320
    for nm, cpu, mem, pid in PROCS:
        o.append(text(1570, y, nm, 10, INK, 500))
        o.append(text(1750, y, cpu, 9.5, SUB, 500))
        o.append(rect(1790, y - 7, 40, 4, stroke=HAIR2))
        o.append(rect(1791, y - 6, 38 * float(cpu) / 100, 2, fill=INK2))
        o.append(text(1836, y, mem, 9.5, DIM, 400))
        o.append(text(2000, y, pid, 8, DIM, 400, anchor="end"))
        y += 20

    # ---- E: advisories + events + LCD stack
    o.append(text(2010, 134, "ADVISORIES", 10, INK, 700, ls=1.5))
    o.append(text(2360, 134, "1 ACTIVE", 8.5, RED, 400, anchor="end"))
    o.append(line(2010, 139.5, 2360, 139.5, HAIR2))
    adv = [(True, "SDB1+SDB2 ≥90% — SCHEDULE PURGE"),
           (False, "SWAP 2.4/8.0 GiB — NOMINAL"),
           (False, "THERM 61 C · ETH 1000M FULL — NOMINAL")]
    ay = 156
    for sev, msg in adv:
        col = RED if sev else SUB
        o.append(hex_glyph(2017, ay - 3, 6.5, col, None, 1.8))
        o.append(text(2030, ay, msg, 8.5, col, 500 if sev else 400))
        ay += 18
    o.append(events_compact(2010, 2360, 214, 240,
                            [(0.133, RED), (0.5, SUB), (0.7, RED)],
                            [("14:31", "PING TIMEOUT — 8.8.8.8", RED),
                             ("14:14", "SDB1/SDB2 ≥90% CAP", RED),
                             ("14:02", "SWAP CHURN 0.9 → 2.4 GiB", SUB)]))
    o.append(text(2010, 316, "BUFFER 120 · DROPPED 0 · AUTO-SCROLL", 7.5, DIM, 400))
    o.append(lcd(2010, 330, 170, 26, "PROCS", "312"))
    o.append(lcd(2010, 360, 170, 26, "UPTIME", "12D 07:41"))
    o.append(lcd(2010, 390, 170, 26, "TEMP", "61.0 C"))

    # ---- storage: horizontal stratigraphic horizons (C7)
    o.append(tag_rule(40, 2360, 456, "STORAGE",
                      sub="3 PHYSICAL · 3.2 TiB POOL · HORIZONTAL HORIZONS",
                      right="2 CRITICAL — SDB", rfill=RED))
    for i, bay in enumerate(BAYS):
        by = 464 + i * 34
        pct = sum(p["cap"] * p["pct"] for p in bay["parts"]) / bay["cap"]
        crit = pct >= 90
        o.append(text(40, by + 12, bay["name"], 10, INK, 700, ls=0.5))
        o.append(text(40, by + 23, f'{bay["type"]} · {bay["cap"]:.1f} GiB', 7, DIM, 400))
        o.append(strat_bar(128, by, 26, 1352, bay))
        o.append(text(1492, by + 17, f"{pct:.1f}%", 10, RED if crit else INK, 700))
        if crit:
            from h1_lib import chip
            o.append(chip(1544, by + 6, "CRIT"))
        o.append(text(1600, by + 17, bay["ledger1"], 8,
                      RED if crit else DIM, 400))
        o.append(text(1980, by + 17, bay["ledger2"], 8, DIM, 400))

    # ---- footer
    o.append(line(40, 566.5, 2360, 566.5, HAIR))
    o.append(h2_ramp(40, 570))
    o.append(text(720, 578, "NOTES · AMBER = INDEX/PEAK-HOLD ONLY · HEX 2.5PX · "
                            "RING FULL CONTRAST · DOTFLOW 6PX · NAMES UNCLIPPED",
                  7, DIM, 400, anchor="middle"))
    o.append(text(2360, 578, "SHEET 2400×600 · REV H2 · 2026-12-21", 7, DIM, 400,
                  anchor="end"))

    o.append(sheet_frame(W, H))
    o.append("</svg>")
    return "".join(o)


if __name__ == "__main__":
    import sys
    out = sys.argv[1] if len(sys.argv) > 1 else "hybrid_2_ultrawide.svg"
    with open(out, "w") as f:
        f.write(build())
    print("wrote", out)