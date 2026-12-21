#!/usr/bin/env python3
"""Hybrid 2 (C11) — emit both SVG sheets.

Render with:
  FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 \
      hybrid_2_bold_rethink.svg -o hybrid_2_bold_rethink.png
  FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 2400 -h 600 \
      hybrid_2_ultrawide.svg -o hybrid_2_ultrawide.png
"""
import h2_std
import h2_uw

if __name__ == "__main__":
    with open("hybrid_2_bold_rethink.svg", "w") as f:
        f.write(h2_std.build())
    with open("hybrid_2_ultrawide.svg", "w") as f:
        f.write(h2_uw.build())
    print("wrote hybrid_2_bold_rethink.svg + hybrid_2_ultrawide.svg")