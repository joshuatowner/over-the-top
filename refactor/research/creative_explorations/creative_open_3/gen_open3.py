#!/usr/bin/env python3
"""C9 — Hydrographic Chart Console: emits + renders standard/ultrawide sheets."""
import os
import subprocess
import sys
from open3_lib import (BG, defs_svg, lattice, frame_and_graticule, contours,
                       rose, soundings)
from open3_widgets import (dial, mem_profile, swap_band, dotflow, nav_buoys,
                           traffic, berths, chart_footer)

OUT = os.path.dirname(os.path.abspath(__file__))
FONTCONF = "/tmp/opencode/fonts.conf"

STD_CONTOURS = [
    "M 36 520 C 240 470, 420 560, 640 520 S 980 460, 1200 510 S 1360 540, 1404 520",
    "M 36 640 C 300 600, 520 680, 760 640 S 1100 590, 1404 650",
    "M 1010 320 C 1060 360, 1040 420, 1010 470",
    "M 36 150 C 90 120, 150 180, 210 150",
]
UW_CONTOURS = [
    "M 36 500 C 300 470, 500 530, 760 500 S 1200 460, 1500 500 S 2000 530, 2364 495",
    "M 36 90 C 90 70, 140 110, 200 90 S 300 70, 340 95",
]

def sheet(W, H, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" '
            f'viewBox="0 0 {W} {H}">{defs_svg()}'
            f'<rect width="{W}" height="{H}" fill="{BG}"/>'
            f'{lattice(W, H)}{contours(body["contours"])}'
            f'{frame_and_graticule(W, H)}{body["zones"]}</svg>')

def build_standard():
    z = []
    z.append(rose(150, 520, 46))
    z.append(soundings([(250, 500, "12"), (320, 545, "8"), (390, 505, "17"),
                        (240, 562, "23"), (70, 470, "31")]))
    z.append(dial(250, 300, 150, tag=("OWN SHIP · CPU", 100)))
    z.append(mem_profile(440, 70, 1000, 300))
    z.append(swap_band(440, 312, 1000, h=52))
    z.append(dotflow(440, 404, 1000, 560))
    z.append(nav_buoys(1030, 70, 1400, 300))
    z.append(traffic(1030, 318, 1400, 560))
    z.append(berths(40, 590, 1400, 830))
    z.append(chart_footer(40, 856, 1400, "ED. 2026-W51"))
    return sheet(1440, 900, {"contours": STD_CONTOURS, "zones": "".join(z)})

def build_ultrawide():
    z = []
    z.append(rose(190, 500, 40))
    z.append(soundings([(70, 470, "12"), (300, 480, "8"), (80, 545, "17"),
                        (292, 545, "23")]))
    z.append(dial(190, 300, 130, tag=("OWN SHIP · CPU", 140)))
    z.append(mem_profile(360, 60, 880, 280))
    z.append(swap_band(360, 296, 880, h=44))
    z.append(dotflow(360, 380, 880, 540))
    z.append(nav_buoys(900, 60, 1240, 300))
    z.append(traffic(900, 318, 1240, 540, pitch=24))
    z.append(berths(1260, 60, 2360, 540))
    z.append(chart_footer(40, 560, 2360, "ED. 2026-W51 · STRIP SHEET"))
    return sheet(2400, 600, {"contours": UW_CONTOURS, "zones": "".join(z)})

def render(svg_path, png_path, w, h):
    env = dict(os.environ, FONTCONFIG_FILE=FONTCONF)
    subprocess.run(["rsvg-convert", "-w", str(w), "-h", str(h), svg_path,
                    "-o", png_path], check=True, env=env)

def main():
    jobs = [
        ("standard_1440x900.svg", build_standard(), 1440, 900),
        ("ultrawide_2400x600.svg", build_ultrawide(), 2400, 600),
    ]
    for name, svg, w, h in jobs:
        p = os.path.join(OUT, name)
        with open(p, "w") as f:
            f.write(svg)
        render(p, p.replace(".svg", ".png"), w, h)
        print("rendered", p)

if __name__ == "__main__":
    sys.exit(main())