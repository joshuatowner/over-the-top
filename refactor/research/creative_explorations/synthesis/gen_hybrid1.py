#!/usr/bin/env python3
"""Hybrid 1 (C10) — emit both SVG sheets.

Render with:
  FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 \
      hybrid_1_refined_hud.svg -o hybrid_1_refined_hud.png
  FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 2400 -h 600 \
      hybrid_1_ultrawide.svg -o hybrid_1_ultrawide.png
"""
import h1_std
import h1_uw

if __name__ == "__main__":
    with open("hybrid_1_refined_hud.svg", "w") as f:
        f.write(h1_std.build())
    with open("hybrid_1_ultrawide.svg", "w") as f:
        f.write(h1_uw.build())
    print("wrote hybrid_1_refined_hud.svg + hybrid_1_ultrawide.svg")
