#!/usr/bin/env python3
"""D3 — Settings Page UX mock generator.

Renders two 1440x900 SVG mockups proposing Settings UI alternatives for
Over-the-Top v2, faithful to the ott-ui POC visual language:

* ``settings_alt1.svg`` — categorized sidebar modal overlay: process-detail
  chrome (dim backdrop, BG panel + 1px #444 stroke, bold title, usage run +
  close X, feedback banner, button band) extended with a category sidebar
  (selected row = v1 ``.selected-row`` white-alpha-10 band) and one compact
  column of HUD form controls (steppers, toggle, dropdown, text fields,
  preset chips). Shown in the *invalid edit* state: CPU poll = 0 with a
  #c40606 field border, red banner, hot-reload status PAUSED.
* ``settings_alt2.svg`` — lattice-aligned full-screen HUD settings sheet:
  dashboard replaced, header band + hairline, red validation banner strip
  (external TOML error), two 650px lattice columns of roomier controls,
  a config.toml draft preview ledger, footer key hint + SAVE/RESET band.

The dashboard backdrop is a 1:1 reuse of the D1 mock base
(``../swap/gen_mocks.py``: lattice, CPU dial, plain Memory matrix, network
dotflow, ping/web hexagons, processes list, disk list).

Usage:  python3 gen_mocks.py   (writes settings_alt1.svg / settings_alt2.svg)
Render: FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 <in.svg> -o <out.png>
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "swap"))
import gen_mocks as d1  # noqa: E402  (D1 dashboard base + palette + helpers)

# ------------------------------------------------------------ local palette ---
LABEL = d1.CPU_DIVIDER  # #808080 — field labels / secondary text
RULE = "#AAAAAA"  # section rule (process_detail HEAD_RULE)
HINT = d1.GUIDE_PRIMARY  # #4D4D4D — footer key hints
SELECTED = "#3A3A3A"  # processes::over(BG, 0.1) — selected-row band
ERROR = d1.ERROR  # #c40606 — validation banner / invalid fields
DIM_CTRL = d1.GUIDE_SECONDARY  # #333 — disabled control strokes

SIDEBAR = ["TELEMETRY", "GPU", "NETWORK", "THEME", "FILE"]
THEME_PRESETS = ["MONO", "CONTRAST", "DIM"]

TOML_PREVIEW = [
    ("poll_interval_ms", "1000"),
    ("memory_poll_interval_ms", "5000"),
    ("history_samples", "60"),
    ("gpu_enabled", "false"),
    ("gpu_poll_interval_ms", "4000"),
]
TOML_COMMENT = "# pending: network + probes + theme keys"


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


def header_run(svg, right, cy, label, value, size=14.0, value_fill=d1.PRIMARY):
    """process_detail-style right run: bold label + regular value with a
    #444 divider between them; ``right`` is the value's right edge."""
    svg.text_cy(right, cy, value, size=size, weight=400, anchor="end",
                fill=value_fill)
    vw = (7.4 / 14.0) * size * len(value)  # Exo advance estimate
    div_x = right - vw - 10.0
    svg.line(div_x, cy - 10.0, div_x, cy + 10.0, d1.SECONDARY, 1.0)
    svg.text_cy(div_x - 10.0, cy, label, size=size, weight=700, anchor="end")


def section(svg, x, w, top, title, size):
    """Bold title over a #AAA rule (ledger/table-head language); returns the
    y of the first row's center-line start (rows are placed by the caller)."""
    svg.text_cy(x, top + size / 2.0 + 2.0, title, size=size, weight=700)
    rule_y = top + size + 8.5
    svg.line(x, rule_y, x + w, rule_y, RULE, 1.0)
    return rule_y + 15.0


# --------------------------------------------------------- form controls ----
def stepper(svg, right, cy, text, invalid=False, dim=False):
    """[-] [ value ] [+] number stepper; right edge at ``right``."""
    stroke = ERROR if invalid else (DIM_CTRL if dim else d1.SECONDARY)
    tcol = d1.CPU_DIVIDER if dim else d1.PRIMARY
    bw, box_w, gap, h = 26.0, 110.0, 6.0, 26.0
    px0 = right - bw
    stroked_rect(svg, px0, cy - h / 2, bw, h, stroke)
    svg.line(px0 + 8, cy, px0 + 18, cy, tcol, 1.5)
    svg.line(px0 + 13, cy - 5, px0 + 13, cy + 5, tcol, 1.5)
    bx = px0 - gap - box_w
    stroked_rect(svg, bx, cy - h / 2, box_w, h, stroke)
    svg.text_cy(bx + box_w / 2, cy, text, size=13.0, weight=400, fill=tcol,
                anchor="middle")
    mx = bx - gap - bw
    stroked_rect(svg, mx, cy - h / 2, bw, h, stroke)
    svg.line(mx + 8, cy, mx + 18, cy, tcol, 1.5)


def toggle(svg, right, cy, on):
    """Square-knob switch + ON/OFF state word (monochrome, no color)."""
    tw, th, k = 46.0, 22.0, 14.0
    x = right - tw
    stroked_rect(svg, x, cy - th / 2, tw, th, d1.SECONDARY)
    if on:
        svg.rect(x + tw - 4.0 - k, cy - k / 2, k, k, d1.PRIMARY)
    else:
        svg.rect(x + 4.0, cy - k / 2, k, k, d1.CPU_DIVIDER)
    svg.text_cy(x - 10.0, cy, "ON" if on else "OFF", size=13.0, weight=400,
                fill=d1.PRIMARY if on else d1.CPU_DIVIDER, anchor="end")


def dropdown(svg, right, cy, text, w=200.0):
    """Select field: stroked box, left value, right caret (two strokes)."""
    h = 26.0
    x = right - w
    stroked_rect(svg, x, cy - h / 2, w, h, d1.SECONDARY)
    svg.text_cy(x + 10.0, cy, text, size=13.0)
    cx = right - 14.0
    svg.line(cx - 4, cy - 2, cx, cy + 2, d1.PRIMARY, 1.2)
    svg.line(cx + 4, cy - 2, cx, cy + 2, d1.PRIMARY, 1.2)


def textfield(svg, right, cy, text, w, size=13.0):
    h = 26.0
    x = right - w
    stroked_rect(svg, x, cy - h / 2, w, h, d1.SECONDARY)
    svg.text_cy(x + 10.0, cy, text, size=size)


def chips(svg, right, cy, items, active=0):
    """Preset selector: swatch square + label chips, active = #AAA border."""
    cw, chh, gap = 110.0, 28.0, 8.0
    x = right - (len(items) * cw + (len(items) - 1) * gap)
    for i, label in enumerate(items):
        sel = i == active
        stroked_rect(svg, x, cy - chh / 2, cw, chh, RULE if sel else d1.SECONDARY)
        svg.rect(x + 10.0, cy - 4.0, 8.0, 8.0,
                 d1.PRIMARY if sel else d1.GUIDE_PRIMARY)
        svg.text_cy(x + 26.0, cy, label, size=12.0, weight=700 if sel else 400,
                    fill=d1.PRIMARY if sel else d1.CPU_DIVIDER)
        x += cw + gap


def button(svg, right, cy, label, primary=False, size=14.0):
    """v1 .process-action-buttons band: 38px, #444 stroke; SAVE inverts
    (white fill / BG text) for primary-vs-secondary hierarchy."""
    h = 38.0
    w = max(120.0, len(label) * (7.4 / 14.0) * size + 32.0)
    x = right - w
    if primary:
        svg.rect(x, cy - h / 2, w, h, d1.PRIMARY)
        svg.text_cy(x + w / 2, cy, label, size=size, weight=700, fill=d1.BG,
                    anchor="middle")
    else:
        stroked_rect(svg, x, cy - h / 2, w, h, d1.SECONDARY)
        svg.text_cy(x + w / 2, cy, label, size=size, weight=400, anchor="middle")
    return w


def sidebar(svg, x, w, top, items, active):
    """Category nav: selected row = white-alpha-10 band + bold white text."""
    h, gap = 38.0, 6.0
    for i, label in enumerate(items):
        cy = top + i * (h + gap) + h / 2
        if i == active:
            svg.rect(x, cy - h / 2, w, h, SELECTED)
            svg.text_cy(x + 12.0, cy, label, size=13.0, weight=700)
        else:
            svg.text_cy(x + 12.0, cy, label, size=13.0, weight=400, fill=LABEL)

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


# --------------------------------------- ALT 1: sidebar modal overlay ---------
def build_alt1():
    svg = d1.Svg()
    draw_backdrop(svg)

    # Backdrop dim: process_detail uses Color32::from_black_alpha(140).
    svg.rect(0, 0, d1.W, d1.H, "#000000", opacity=140.0 / 255.0)

    # Panel: wider than Process Detail to carry sidebar + form column.
    pw, ph = 1160.0, 700.0
    px, py = (d1.W - pw) / 2.0, (d1.H - ph) / 2.0  # 140, 100
    svg.rect(px, py, pw, ph, d1.BG)
    stroked_rect(svg, px, py, pw, ph, d1.SECONDARY)

    # Header: bold title left, HOT RELOAD run + close X right, #444 rule.
    pad = 20.0
    head_cy = py + pad + 9.0
    svg.text_cy(px + pad + 10.0, head_cy, "SETTINGS", size=14.0, weight=700)
    close_cx, close_cy = px + pw - pad - 12.0, py + pad + 12.0
    header_run(svg, close_cx - 22.0, head_cy, "HOT RELOAD", "PAUSED",
               value_fill=ERROR)
    close_x(svg, close_cx, close_cy)
    rule_y = py + pad + 18.0 + 10.0  # 158
    svg.line(px + pad, rule_y + 0.5, px + pw - pad, rule_y + 0.5,
             d1.SECONDARY, 1.0)

    # Category sidebar (scroll-spy anchor = first category).
    sx, sw = px + pad, 210.0
    body_top = rule_y + 20.0  # 178
    sidebar(svg, sx, sw, body_top, SIDEBAR, 0)

    # Single form column: label left (#808080), control right.
    cx0 = sx + sw + 40.0  # 410
    cw = px + pw - pad - cx0  # 850
    row, sgap, tsize = 28.0, 10.0, 12.0

    def row_cy(top, i):
        return top + row * i + row / 2

    y = section(svg, cx0, cw, body_top, "TELEMETRY", tsize)
    for i, (lab, val, inv) in enumerate((
        ("CPU POLL INTERVAL", "0 ms", True),
        ("MEMORY POLL INTERVAL", "5000 ms", False),
        ("HISTORY SAMPLES", "60", False),
    )):
        cy = row_cy(y, i)
        svg.text_cy(cx0, cy, lab, size=13.0, weight=400, fill=LABEL)
        stepper(svg, cx0 + cw, cy, val, invalid=inv)
    y = y + row * 3 + sgap

    y = section(svg, cx0, cw, y, "GPU", tsize)
    cy = row_cy(y, 0)
    svg.text_cy(cx0, cy, "GPU STRIP", size=13.0, weight=400, fill=LABEL)
    toggle(svg, cx0 + cw, cy, on=False)
    cy = row_cy(y, 1)
    svg.text_cy(cx0, cy, "GPU POLL INTERVAL", size=13.0, weight=400, fill=LABEL)
    stepper(svg, cx0 + cw, cy, "4000 ms", dim=True)
    y = y + row * 2 + sgap

    y = section(svg, cx0, cw, y, "NETWORK", tsize)
    for i, (lab, kind, arg) in enumerate((
        ("INTERFACE", "dd", ("eth0", 200.0)),
        ("PING TARGET", "tf", ("8.8.8.8", 200.0)),
        ("WEB URL TARGET", "tf", ("google.com", 240.0)),
    )):
        cy = row_cy(y, i)
        svg.text_cy(cx0, cy, lab, size=13.0, weight=400, fill=LABEL)
        if kind == "dd":
            dropdown(svg, cx0 + cw, cy, arg[0], arg[1])
        else:
            textfield(svg, cx0 + cw, cy, arg[0], arg[1])
    y = y + row * 3 + sgap

    y = section(svg, cx0, cw, y, "THEME", tsize)
    cy = row_cy(y, 0)
    svg.text_cy(cx0, cy, "PRESET", size=13.0, weight=400, fill=LABEL)
    chips(svg, cx0 + cw, cy, THEME_PRESETS, active=0)
    y = y + row + sgap

    y = section(svg, cx0, cw, y, "FILE", tsize)
    cy = row_cy(y, 0)
    svg.text_cy(cx0, cy, "CONFIG PATH", size=13.0, weight=400, fill=LABEL)
    textfield(svg, cx0 + cw, cy, "~/.config/over-the-top/config.toml", 460.0)
    cy = row_cy(y, 1)
    svg.text_cy(cx0, cy, "WATCHER", size=13.0, weight=400, fill=LABEL)
    svg.text_cy(cx0 + cw, cy, "PAUSED (1 INVALID FIELD)", size=13.0,
                weight=400, fill=ERROR, anchor="end")

    # Feedback banner (process_detail BANNER_H band) + button band.
    banner_cy = py + ph - pad - 38.0 - 10.0 - 12.0  # 720
    svg.text_cy(px + pw / 2.0, banner_cy,
                "poll_interval_ms = 0 must be 100-10000 ms; "
                "last valid value kept", size=14.0, weight=400, fill=ERROR,
                anchor="middle")
    btn_cy = py + ph - pad - 19.0  # 761
    bw = button(svg, px + pw - pad, btn_cy, "SAVE", primary=True)
    button(svg, px + pw - pad - bw - 10.0, btn_cy, "RESET DEFAULTS")
    return write_svg(svg, "settings_alt1.svg")

# ------------------------------------- ALT 2: full-screen HUD settings sheet --
def build_alt2():
    svg = d1.Svg()
    d1.draw_lattice(svg)

    # Header band: bold title left, hot-reload run right, lattice hairline.
    svg.text_cy(45.0, 50.0, "SETTINGS", size=20.0, weight=700)
    header_run(svg, 1395.0, 50.0, "HOT RELOAD", "LIVE", size=15.0)
    svg.line(45.0, 75.5, 1395.0, 75.5, d1.SECONDARY, 1.0)

    # Validation banner strip: external TOML error (red left bar + text).
    svg.rect(45.0, 91.0, 3.0, 18.0, ERROR)
    svg.text_cy(60.0, 100.0,
                "config.toml line 3: unknown field `poll_intervall_ms` - "
                "ignored; default kept", size=14.0, weight=400, fill=ERROR)

    # Two lattice-aligned 650px columns (13 cells) with a 1-cell gutter.
    row, sgap, tsize = 44.0, 32.0, 15.0
    lx, lw = 45.0, 650.0
    rx, rw = 745.0, 650.0

    def row_cy(top, i):
        return top + row * i + row / 2

    y = 140.0
    y = section(svg, lx, lw, y, "TELEMETRY", tsize)
    for i, (lab, val) in enumerate((
        ("CPU POLL INTERVAL", "1000 ms"),
        ("MEMORY POLL INTERVAL", "5000 ms"),
        ("HISTORY SAMPLES", "60"),
    )):
        cy = row_cy(y, i)
        svg.text_cy(lx, cy, lab, size=15.0, weight=400, fill=LABEL)
        stepper(svg, lx + lw, cy, val)
    y = y + row * 3 + sgap

    y = section(svg, lx, lw, y, "GPU", tsize)
    cy = row_cy(y, 0)
    svg.text_cy(lx, cy, "GPU STRIP", size=15.0, weight=400, fill=LABEL)
    toggle(svg, lx + lw, cy, on=False)
    cy = row_cy(y, 1)
    svg.text_cy(lx, cy, "GPU POLL INTERVAL", size=15.0, weight=400, fill=LABEL)
    stepper(svg, lx + lw, cy, "4000 ms", dim=True)
    y = y + row * 2 + sgap

    y = section(svg, lx, lw, y, "NETWORK", tsize)
    for i, (lab, kind, arg) in enumerate((
        ("INTERFACE", "dd", ("eth0", 240.0)),
        ("PING TARGET", "tf", ("8.8.8.8", 240.0)),
        ("WEB URL TARGET", "tf", ("google.com", 280.0)),
    )):
        cy = row_cy(y, i)
        svg.text_cy(lx, cy, lab, size=15.0, weight=400, fill=LABEL)
        if kind == "dd":
            dropdown(svg, lx + lw, cy, arg[0], arg[1])
        else:
            textfield(svg, lx + lw, cy, arg[0], arg[1])

    # Right column: THEME chips, FILE fields, config.toml draft preview.
    y = 140.0
    y = section(svg, rx, rw, y, "THEME", tsize)
    chips(svg, rx + rw, row_cy(y, 0), THEME_PRESETS, active=0)
    y = y + row + sgap

    y = section(svg, rx, rw, y, "FILE", tsize)
    cy = row_cy(y, 0)
    svg.text_cy(rx, cy, "CONFIG PATH", size=15.0, weight=400, fill=LABEL)
    textfield(svg, rx + rw, cy, "~/.config/over-the-top/config.toml", 460.0,
              size=14.0)
    cy = row_cy(y, 1)
    svg.text_cy(rx, cy, "WATCHER", size=15.0, weight=400, fill=LABEL)
    svg.text_cy(rx + rw, cy, "LIVE", size=15.0, weight=400, anchor="end")
    y = y + row * 2 + sgap

    # config.toml draft preview ledger (key #808080 / value #FFFFFF).
    y = section(svg, rx, rw, y, "CONFIG PREVIEW", tsize)
    for i, (key, val) in enumerate(TOML_PREVIEW):
        cy = y + 30.0 * i + 15.0
        svg.text_cy(rx, cy, key, size=13.0, weight=400, fill=LABEL)
        svg.text_cy(rx + 250.0, cy, val, size=13.0, weight=400)
    cy = y + 30.0 * len(TOML_PREVIEW) + 15.0
    svg.text_cy(rx, cy, TOML_COMMENT, size=13.0, weight=400, fill=HINT)

    # Footer strip: hairline grounding the sheet, key hint left, buttons right.
    svg.line(45.0, 800.5, 1395.0, 800.5, d1.SECONDARY, 1.0)
    btn_cy = 845.0
    bw = button(svg, 1395.0, btn_cy, "SAVE", primary=True)
    button(svg, 1395.0 - bw - 10.0, btn_cy, "RESET DEFAULTS")
    svg.text_cy(45.0, btn_cy, "ESC · RETURN TO DASHBOARD", size=12.0,
                weight=400, fill=HINT)
    return write_svg(svg, "settings_alt2.svg")


if __name__ == "__main__":
    print("wrote", build_alt1())
    print("wrote", build_alt2())