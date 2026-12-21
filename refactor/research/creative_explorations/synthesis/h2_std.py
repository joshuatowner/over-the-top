#!/usr/bin/env python3
"""Hybrid 2 (C11) — standard 1440x900: COMMAND DECK, hero-centered topology."""
from h1_lib import (BG, INK, INK2, SUB, DIM, HAIR, HAIR2, BEZEL, RED, FILLDK, WELL,
                    OKHEX, line, rect, text, brackets, bezel, tag_rule, hex_glyph,
                    lcd, hatch_defs, sheet_frame, lattice, chip)
from h2_lib import (AMBER, PLATE, idx_plate, leader, coord_rails, title_block,
                    led_bar2, h2_ramp, reticle)
from h1_widgets import dial, ghz_window, dotflow, lane_guides, ann_bar
from h2_widgets import vtape, strat_core, probe_bank, events_compact

W, H = 1440, 900

CORES = [0.72, 0.45, 0.61, 0.38, 0.52, 0.29, 0.44, 0.31]

BAYS = [
    dict(name="nvme0n1", type="NVMe SSD", cap=953.9, parts=[
        dict(cap=1.0, pct=40), dict(cap=100.0, pct=66), dict(cap=800.0, pct=64),
        dict(cap=52.9, pct=0, unalloc=True)],
        ledger1="p1 /boot 40% · p2 / 66% · p3 /home 64%",
        ledger2="ext4 · free 52.9 GiB · SMART PASS · 0 RELOC"),
    dict(name="sdb", type="HDD", cap=1863.0, parts=[
        dict(cap=465.8, pct=94), dict(cap=1397.2, pct=94)],
        ledger1="sdb1 /data 94% · sdb2 /media 94%",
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
         lattice(40, 40, 1400, 860)]

    # ---- C4 coordinate rails (drawn early, chrome sits under content edges)
    o.append(coord_rails(40, 40, 1400, 888,
                         [(40, 210, "A"), (220, 1000, "B"), (1012, 1400, "C")],
                         [(140, 450, "1"), (450, 660, "2"),
                          (668, 834, "3"), (838, 888, "4")]))

    # ---- header band
    o.append(text(40, 50, "OVER-THE-TOP", 20, INK, 700, ls=1))
    o.append(text(208, 50, "v2", 20, RED, 700))
    o.append(text(40, 64, "HYBRID 2 · BOLD COUNTER-PROPOSAL — COMMAND DECK · "
                          "ISSUED INSTRUMENT SHEET", 8.5, DIM, 400, ls=1))
    o.append(text(1400, 48, "LIVE · 60S WINDOW", 10, SUB, 500, anchor="end"))
    o.append(text(1400, 62, "2026-12-21 14:32:07 UTC", 9, DIM, 400, anchor="end"))
    o.append(line(40, 78.5, 1400, 78.5, HAIR))

    # ---- annunciator (C5, richer 48px framed cells)
    o.append(ann_bar(40, 1400, 86, 48, [
        dict(hex=RED, label="PING 8.8.8.8", value="NO RESPONSE", vfill=RED),
        dict(hex=OKHEX, label="WEB google.com", value="53 MS"),
        dict(label="NET eth0", value="^ 829 kB/s · v 3.34 MB/s"),
        dict(label="SWAP", value="2.4 / 8.0 GiB"),
        dict(label="THM", value="61 C"),
        dict(label="LOAD", value="66% · 16T"),
        dict(label="UTC", value="14:32:07", note="UP 12D 07:41"),
    ]))

    # ---- A column: MEM + SWAP vertical telemetry tapes (C5/C6)
    o.append(idx_plate(48, 142, "01", "A1 · MEM TAPE"))
    o.append(vtape(96, 170, 430, 56, 16, 9.01, peak=0.62, banks=4,
                   box=True, box_x=44))
    o.append(idx_plate(48, 452, "02", "A2 · SWAP TAPE"))
    o.append(vtape(96, 470, 590, 56, 8, 2.4, peak=0.35, banks=2,
                   box=True, box_x=44))
    o.append(lcd(48, 600, 76, 26, "LOAD 1M", "0.66"))
    o.append(lcd(130, 600, 76, 26, "TEMP", "61.0 C"))
    o.append(lcd(48, 628, 76, 26, "PROCS", "312"))
    o.append(lcd(130, 628, 76, 26, "IO", "3.1k↓ 12.4k↑"))

    # ---- B column: HERO dial centered (C5) + per-core bank + LCD stack
    o.append(idx_plate(228, 142, "03", "B1-B2 · CPU HERO"))
    o.append(leader(245, 157, 352, 214))
    o.append(dial(460, 320, 160, seed=7, core_loads=CORES))
    o.append(reticle(460, 320, 160))
    o.append(ghz_window(340, 494, 240))
    o.append(text(680, 196, "CORE LOAD · PEAK HOLD", 7.5, AMBER, 700, ls=1))
    for i, c in enumerate(CORES):
        x = 680 + i * 26
        o.append(led_bar2(x, 204, 444, 10, c, peak=min(1.0, c + 0.14)))
        o.append(text(x + 5, 456, f"c{i}", 7, DIM, 400, anchor="middle"))
    o.append(lcd(890, 170, 110, 26, "LOAD 1M", "0.66"))
    o.append(lcd(890, 200, 110, 26, "PROCS", "312"))
    o.append(lcd(890, 230, 110, 26, "IO", "3.1k↓ 12.4k↑"))
    o.append(lcd(890, 260, 110, 26, "UPTIME", "12D 07:41"))
    o.append(text(890, 306, "TEMP TREND · 60 MIN", 7, DIM, 700, ls=1))
    o.append(vtape(902, 314, 470, 40, 80, 61, peak=68 / 80, banks=2, scale=False))
    o.append(text(922, 484, "61 C · PEAK 68", 7, SUB, 400, anchor="middle"))

    # ---- B column lower: NETWORK dotflow (non-negotiable #3)
    o.append(tag_rule(220, 1000, 520, "NETWORK", sub="eth0",
                      right="^ UP 829 kB/s · v DN 3.34 MB/s"))
    o.append(lane_guides(220, 1000, 526, 664))
    o.append(dotflow(220, 1000, 580, True, 52, seed=31))
    o.append(line(220, 584.5, 1000, 584.5, HAIR))
    o.append(line(220, 602.5, 1000, 602.5, HAIR))
    o.append(text(610, 597, "eth0 · 1000BASE-T · FULL DUPLEX · RX ERRORS 0",
                  8, DIM, 400, anchor="middle"))
    o.append(dotflow(220, 1000, 608, False, 52, seed=37))
    o.append(text(1000, 672, "DOTFLOW · 6PX COLUMNS · DENSITY FLOOR · 60S WINDOW",
                  7.5, DIM, 400, anchor="end"))

    # ---- C column: probes + process + advisories + events
    o.append(idx_plate(1020, 142, "04", "C1 · LINK"))
    o.append(probe_bank(1012, 1400, 210))
    o.append(tag_rule(1012, 1400, 320, "PROCESS", right="TOP 6 BY CPU"))
    o.append(text(1012, 336, "NAME", 8, DIM, 700, ls=1))
    o.append(text(1212, 336, "CPU %", 8, DIM, 700, ls=1))
    o.append(text(1304, 336, "MEM", 8, DIM, 700, ls=1))
    o.append(text(1400, 336, "PID", 8, DIM, 700, ls=1, anchor="end"))
    y = 352
    for nm, cpu, mem, pid in PROCS:
        o.append(text(1012, y, nm, 11, INK, 500))
        o.append(text(1212, y, cpu, 10, SUB, 500))
        o.append(rect(1252, y - 8, 46, 4, stroke=HAIR2))
        o.append(rect(1253, y - 7, 44 * float(cpu) / 100, 2, fill=INK2))
        o.append(text(1304, y, mem, 10, DIM, 400))
        o.append(text(1400, y, pid, 8, DIM, 400, anchor="end"))
        y += 24
    o.append(text(1012, y + 4, "6 OF 312 PROCESSES · SORT CPU DESC · "
                               "ROW CLICK → DETAIL MODAL", 8, DIM, 400))
    # advisories (compact)
    o.append(text(1012, 506, "ADVISORIES", 10, INK, 700, ls=1.5))
    o.append(text(1400, 506, "1 ACTIVE", 8.5, RED, 400, anchor="end"))
    o.append(line(1012, 511.5, 1400, 511.5, HAIR2))
    adv = [(True, "SDB1+SDB2 ≥90% — SCHEDULE PURGE"),
           (False, "SWAP 2.4/8.0 GiB — NOMINAL"),
           (False, "THERM 61 C · ETH 1000M FULL — NOMINAL")]
    ay = 528
    for sev, msg in adv:
        col = RED if sev else SUB
        o.append(hex_glyph(1019, ay - 3, 6.5, col, None, 1.8))
        o.append(text(1032, ay, msg, 9, col, 500 if sev else 400))
        ay += 18
    o.append(events_compact(1012, 1400, 584, 610,
                            [(0.133, RED), (0.5, SUB), (0.7, RED)],
                            [("14:31", "PING TIMEOUT — 8.8.8.8 UNREACHABLE", RED),
                             ("14:14", "SDB1/SDB2 ≥90% CAP — PURGE ADVISED", RED),
                             ("14:02", "SWAP CHURN 0.9 → 2.4 GiB", SUB)]))

    # ---- storage band: stratigraphic cores (C7)
    o.append(tag_rule(40, 1400, 684, "STORAGE",
                      sub="3 PHYSICAL · 3.2 TiB POOL · STRATIGRAPHIC CORES",
                      right="2 CRITICAL — SDB", rfill=RED))
    for (bx, bay) in ((48, BAYS[0]), (512, BAYS[1]), (976, BAYS[2])):
        o.append(strat_core(bx, 708, 110, bay, w=96))
        lx = bx + 96 + 16
        o.append(text(lx, 728, f'{bay["type"]} · {bay["cap"]:.1f} GiB', 8, DIM, 400))
        o.append(text(lx, 744, bay["ledger1"], 8,
                      RED if bay["name"] == "sdb" else DIM, 400))
        o.append(text(lx, 760, bay["ledger2"], 8, DIM, 400))

    # ---- footer: notes + amber-aware ramp + C4 title block
    o.append(line(40, 834.5, 1400, 834.5, HAIR))
    o.append(text(40, 848, "NOTES 1 · AMBER #d9a441 = INDEX / PEAK-HOLD "
                           "SEMANTICS ONLY — NEVER ALERT.", 7.5, DIM, 400))
    o.append(text(40, 860, "NOTES 2 · HEX 2.5PX STROKE · DIAL RING FULL "
                           "CONTRAST · DOTFLOW 6PX COLUMNS · NAMES UNCLIPPED.",
                  7.5, DIM, 400))
    o.append(h2_ramp(40, 872))
    o.append(title_block(1176, 840, 224, 46, [
        ("OVER-THE-TOP v2 · COMMAND DECK", INK, 700, 7.5),
        ("SHEET 1440×900 · SCALE 1:1 · REV H2", DIM, 400, 7),
        ("DRAWN OTT · CHK — · ISSUED 2026-12-21", DIM, 400, 7),
    ]))

    o.append(sheet_frame(W, H))
    o.append("</svg>")
    return "".join(o)


if __name__ == "__main__":
    import sys
    out = sys.argv[1] if len(sys.argv) > 1 else "hybrid_2_bold_rethink.svg"
    with open(out, "w") as f:
        f.write(build())
    print("wrote", out)