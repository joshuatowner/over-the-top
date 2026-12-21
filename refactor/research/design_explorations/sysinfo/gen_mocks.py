#!/usr/bin/env python3
"""D2 — System Info Detail UX mock generator.

Renders two 1440x900 full-dashboard-context SVG mockups proposing System Info
Detail UX alternatives for Over-the-Top v2:

* ``sysinfo_alt1.svg`` — centered modal overlay in the exact language of the
  Process Detail modal (``ott-ui/src/widgets/process_detail/mod.rs``): dim
  backdrop, BG panel + 1px #444 stroke, bold title + right usage run + close
  X, #AAA section rules, two-column key/value ledger, ESC hint footer.
* ``sysinfo_alt2.svg`` — full-viewport HUD "SYSTEM" view (dashboard replaced):
  lattice background, header band + hairline, two lattice-aligned ledger
  columns (650px = 13 cells each, 1-cell gutter), roomier 40px row pitch,
  footer key hint.

The dashboard backdrop is a 1:1 reuse of the D1 mock base
(``../swap/gen_mocks.py``: lattice, CPU dial, plain Memory matrix, network
dotflow, ping/web hexagons, processes list, disk list).

Usage:  python3 gen_mocks.py   (writes sysinfo_alt1.svg / sysinfo_alt2.svg)
Render: FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 <in.svg> -o <out.png>
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "swap"))
import gen_mocks as d1  # noqa: E402  (D1 dashboard base + palette + helpers)

# ------------------------------------------------------------ local palette ---
LABEL = d1.CPU_DIVIDER  # #808080 — ledger key labels (secondary hierarchy)
RULE = "#AAAAAA"  # table-head / legend rule (process_detail HEAD_RULE)
ROW_SEP_MODAL = d1.GUIDE_SECONDARY  # #333 — modal row separators (pid rows)
ROW_SEP_VIEW = d1.GUIDE_SECONDARY  # #333 — full-view row separators
HINT = d1.GUIDE_PRIMARY  # #4D4D4D — footer key hints

# ------------------------------------------- illustrative system-info values ---
SYS_ROWS = [
    ("OS", "UBUNTU 24.04.1 LTS"),
    ("KERNEL", "6.8.0-45-generic"),
    ("HOSTNAME", "orbit"),
    ("UPTIME", "14D 06:22:41"),
]
MEM_ROWS = [
    ("RAM TOTAL", "16.0 GiB"),
    ("SWAP TOTAL", "8.00 GiB"),
]
CPU_ROWS = [
    ("CPU MODEL", "AMD RYZEN 7 2700X"),
    ("ARCH", "x86_64"),
    ("CORES", "8 / 16 THREADS"),
    ("MAX FREQUENCY", "3.60 GHz"),
    ("CACHE", "L2 512 KiB · L3 16 MiB"),
]
GPU_ROWS = [("GPU MODEL", "NVIDIA GEFORCE RTX 5090")]
BOARD_ROWS = [
    ("BOARD", "ASUS ROG CROSSHAIR VIII"),
    ("FIRMWARE", "UEFI · AMD AM4"),
]
DISPLAY_ROWS = [
    ("RESOLUTION", "2560x1440"),
    ("REFRESH RATE", "144 HZ"),
]
DISK_ROWS = [
    ("NVME0N1P6", "SAMSUNG 970 EVO · NVMe"),
    ("SDB2", "SEAGATE BARRAUDA · USB"),
]


# ------------------------------------------------------------- svg helpers ---
def write_svg(svg, name):
    path = os.path.join(HERE, name)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("\n".join(svg.parts) + "\n</svg>\n")
    return path


def stroked_rect(svg, x, y, w, h, stroke):
    """1px crisp stroke rect (half-pixel edges, see D1 env notes)."""
    svg.line(x + 0.5, y + 0.5, x + w - 0.5, y + 0.5, stroke, 1.0)  # top
    svg.line(x + 0.5, y + h - 0.5, x + w - 0.5, y + h - 0.5, stroke, 1.0)  # bottom
    svg.line(x + 0.5, y + 0.5, x + 0.5, y + h - 0.5, stroke, 1.0)  # left
    svg.line(x + w - 0.5, y + 0.5, x + w - 0.5, y + h - 0.5, stroke, 1.0)  # right


def close_x(svg, cx, cy):
    """process_detail paint_close: two 1.5px strokes, font-glyph independent."""
    d = 7.0
    svg.line(cx - d, cy - d, cx + d, cy + d, d1.PRIMARY, 1.5)
    svg.line(cx + d, cy - d, cx - d, cy + d, d1.PRIMARY, 1.5)


def header_run(svg, right, cy, label, value, size=14.0):
    """process_detail-style right usage run: bold label + regular value with a
    #444 divider between them; ``right`` is the value's right edge."""
    svg.text_cy(right, cy, value, size=size, weight=400, anchor="end")
    vw = (7.4 / 14.0) * size * len(value)  # Exo advance estimate
    div_x = right - vw - 10.0
    svg.line(div_x, cy - 10.0, div_x, cy + 10.0, d1.SECONDARY, 1.0)
    svg.text_cy(div_x - 10.0, cy, label, size=size, weight=700, anchor="end")


def ledger(svg, x, w, value_dx, top, title, rows, row_h, sep, title_size,
           row_size):
    """One ledger section: bold title + #AAA rule + key/value rows with
    hairline separators (process-list / disk-legend language)."""
    svg.text_cy(x, top + title_size / 2.0 + 4.0, title, size=title_size,
                weight=700)
    rule_y = top + title_size + 10.5
    svg.line(x, rule_y, x + w, rule_y, RULE, 1.0)
    rows_top = top + title_size + 16.0
    for i, (key, value) in enumerate(rows):
        cy = rows_top + row_h * i + row_h / 2.0
        svg.text_cy(x, cy, key, size=row_size, weight=400, fill=LABEL)
        svg.text_cy(x + value_dx, cy, value, size=row_size, weight=400)
        if i < len(rows) - 1:
            sy = rows_top + row_h * (i + 1) - 0.5
            svg.line(x, sy, x + w, sy, sep, 1.0)
    return rows_top + row_h * len(rows)


def section_height(title_size, n, row_h):
    return title_size + 16.0 + row_h * n


# --------------------------------------------- backdrop: the D1 dashboard -----
def draw_dashboard_plain_memory(svg):
    """Plain (swap-free) Memory matrix, 1:1 with the D1 alt1 RAM tier."""
    content_x, content_y, cw = 405.0, 37.0, 980.0
    ram_value = f"{d1.RAM_ACTIVE_GIB:.2f} GiB / {d1.RAM_TOTAL_GIB:.1f} GiB"
    d1.draw_memory_header(svg, content_x, content_x + cw, content_y + 10.0,
                          "MEMORY", ram_value)
    rows, cols = 18, 81
    grid_h = rows * 12.0 - 4.0
    oy = content_y + 20.0 + (220.0 - grid_h) / 2.0
    ox = content_x + (cw - (cols * 12.0 - 4.0)) / 2.0
    frac = d1.RAM_ACTIVE_GIB / d1.RAM_TOTAL_GIB
    d1.draw_cell_grid(svg, ox, oy, rows, cols,
                      d1.cell_states(rows * cols, frac),
                      d1.shuffled_accessors(rows * cols))


def draw_backdrop(svg):
    d1.draw_lattice(svg)
    d1.draw_cpu_dial(svg)
    draw_dashboard_plain_memory(svg)
    d1.draw_network(svg)
    d1.draw_pingweb(svg)
    d1.draw_processes(svg)
    d1.draw_disk(svg)


# ------------------------------------------------- ALT 1: centered modal ------
def build_alt1():
    svg = d1.Svg()
    draw_backdrop(svg)

    # Backdrop dim: process_detail uses Color32::from_black_alpha(140).
    svg.rect(0, 0, d1.W, d1.H, "#000000", opacity=140.0 / 255.0)

    # Panel: centered, same chrome as the Process Detail modal.
    pw, ph = 960.0, 560.0
    px, py = (d1.W - pw) / 2.0, (d1.H - ph) / 2.0  # 240, 170
    svg.rect(px, py, pw, ph, d1.BG)
    stroked_rect(svg, px, py, pw, ph, d1.SECONDARY)

    # Header: bold title left, UPTIME usage run + close X right, #444 rule.
    pad, text_h, head_pad = 20.0, 18.0, 10.0
    head_cy = py + pad + text_h / 2.0
    svg.text_cy(px + pad + 10.0, head_cy, "SYSTEM", size=14.0, weight=700)
    close_cx, close_cy = px + pw - pad - 12.0, py + pad + 12.0
    # process_detail: usage run right edge = close.min.x - CLOSE_GAP (10).
    header_run(svg, close_cx - 22.0, head_cy, "UPTIME", SYS_ROWS[3][1])
    close_x(svg, close_cx, close_cy)
    rule_y = py + pad + text_h + head_pad
    svg.line(px + pad, rule_y + 0.5, px + pw - pad, rule_y + 0.5,
             d1.SECONDARY, 1.0)

    # Two-column ledger body.
    body_top = rule_y + 20.0
    col_w, gap = 440.0, 20.0
    lx, rx = px + pad, px + pad + col_w + gap
    value_dx = 180.0
    row_h, sec_gap = 30.0, 18.0

    y = body_top
    y = ledger(svg, lx, col_w, value_dx, y, "HOST", SYS_ROWS[:3], row_h,
               ROW_SEP_MODAL, 13.0, 13.0) + sec_gap
    y = ledger(svg, lx, col_w, value_dx, y, "MEMORY", MEM_ROWS, row_h,
               ROW_SEP_MODAL, 13.0, 13.0) + sec_gap
    y = ledger(svg, lx, col_w, value_dx, y, "GPU", GPU_ROWS, row_h,
               ROW_SEP_MODAL, 13.0, 13.0) + sec_gap
    ledger(svg, lx, col_w, value_dx, y, "DISPLAY", DISPLAY_ROWS, row_h,
           ROW_SEP_MODAL, 13.0, 13.0)

    y = body_top
    y = ledger(svg, rx, col_w, value_dx, y, "CPU", CPU_ROWS, row_h,
               ROW_SEP_MODAL, 13.0, 13.0) + sec_gap
    y = ledger(svg, rx, col_w, value_dx, y, "STORAGE", DISK_ROWS, row_h,
               ROW_SEP_MODAL, 13.0, 13.0) + sec_gap
    ledger(svg, rx, col_w, value_dx, y, "BOARD", BOARD_ROWS, row_h,
           ROW_SEP_MODAL, 13.0, 13.0)

    # Footer key hint (no actions in a read-only view).
    svg.text_cy(px + pw / 2.0, py + ph - 24.0, "ESC · CLOSE", size=12.0,
                weight=400, fill=HINT, anchor="middle")
    return write_svg(svg, "sysinfo_alt1.svg")


# --------------------------------------- ALT 2: full-viewport HUD view --------
def build_alt2():
    svg = d1.Svg()
    d1.draw_lattice(svg)

    # Header band: bold title left, uptime run right, lattice hairline below.
    svg.text_cy(45.0, 50.0, "SYSTEM", size=20.0, weight=700)
    header_run(svg, 1395.0, 50.0, "UPTIME", SYS_ROWS[3][1], size=15.0)
    svg.line(45.0, 75.5, 1395.0, 75.5, d1.SECONDARY, 1.0)

    # Two lattice-aligned ledger columns (650px = 13 cells + 1-cell gutter).
    col_w, value_dx = 650.0, 240.0
    row_h, sec_gap = 44.0, 64.0

    y = 110.0
    y = ledger(svg, 45.0, col_w, value_dx, y, "HOST", SYS_ROWS[:3], row_h,
               ROW_SEP_VIEW, 15.0, 15.0) + sec_gap
    y = ledger(svg, 45.0, col_w, value_dx, y, "MEMORY", MEM_ROWS, row_h,
               ROW_SEP_VIEW, 15.0, 15.0) + sec_gap
    y = ledger(svg, 45.0, col_w, value_dx, y, "GPU", GPU_ROWS, row_h,
               ROW_SEP_VIEW, 15.0, 15.0) + sec_gap
    ledger(svg, 45.0, col_w, value_dx, y, "BOARD", BOARD_ROWS, row_h,
           ROW_SEP_VIEW, 15.0, 15.0)

    y = 110.0
    y = ledger(svg, 745.0, col_w, value_dx, y, "CPU", CPU_ROWS, row_h,
               ROW_SEP_VIEW, 15.0, 15.0) + sec_gap
    y = ledger(svg, 745.0, col_w, value_dx, y, "DISPLAY", DISPLAY_ROWS, row_h,
               ROW_SEP_VIEW, 15.0, 15.0) + sec_gap
    ledger(svg, 745.0, col_w, value_dx, y, "STORAGE", DISK_ROWS, row_h,
           ROW_SEP_VIEW, 15.0, 15.0)

    # Footer key hint.
    svg.text_cy(720.0, 850.0, "ESC · RETURN TO DASHBOARD", size=12.0,
                weight=400, fill=HINT, anchor="middle")
    return write_svg(svg, "sysinfo_alt2.svg")


if __name__ == "__main__":
    print("wrote", build_alt1())
    print("wrote", build_alt2())