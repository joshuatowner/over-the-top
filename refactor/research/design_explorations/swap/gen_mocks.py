#!/usr/bin/env python3
"""D1 — Swap UX mock generator.

Renders two 1440x900 full-dashboard-context SVG mockups proposing Swap UX
alternatives for Over-the-Top v2, faithful to the ott-ui POC geometry:

* ``swap_alt1.svg`` — swap integrated *inside* the Memory widget as a second
  tier (RAM matrix + ``SWAP`` sub-header + 2-row swap band, same 8px cell
  language, shuffled scatter fill).
* ``swap_alt2.svg`` — dedicated slim ``SWAP`` strip as its own lattice panel
  (1 cell tall, directly under a 4-cell Memory widget) with a sequential
  block ladder + 50%/75% pressure threshold ticks + state word.

Everything else (dot lattice, CPU dial, network dotflow, ping/web hexagons,
processes list, disk list) mirrors ``artifacts/dashboard_standard.png``:
lattice math from ``layout/mod.rs``, dial geometry from ``widgets/cpu``,
mock telemetry ported 1:1 from ``ott-core/src/mock_provider`` (seed 0x0DEAD).

Usage:  python3 gen_mocks.py   (writes swap_alt1.svg / swap_alt2.svg)
Render: FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 <in.svg> -o <out.png>
"""

import math
import os

M64 = (1 << 64) - 1
OUT_DIR = os.path.dirname(os.path.abspath(__file__))

# ---------------------------------------------------------------- palette ---
BG = "#242424"
PRIMARY = "#FFFFFF"
SECONDARY = "#444444"
CPU_DIVIDER = "#808080"
GUIDE_PRIMARY = "#4D4D4D"
GUIDE_SECONDARY = "#333333"
GUIDE_TERTIARY = "#2B2B2B"
FREE_CELL = "#323232"  # rgb(50,50,50)
LATTICE_DOT = "#404040"
ERROR = "#c40606"
FONT = "Exo, sans-serif"

GIB = 1024 ** 3
W, H = 1440, 900

# Task-mandated realistic values.
RAM_ACTIVE_GIB = 9.31
RAM_TOTAL_GIB = 16.0
SWAP_USED_GIB = 2.40
SWAP_TOTAL_GIB = 8.00


# ------------------------------------------------------------ RNG (port) ---
class Rng:
    """Exact port of ``ott_core::mock_provider::Rng`` (xorshift64*)."""

    def __init__(self, seed: int):
        self.x = seed & M64

    def next_u64(self) -> int:
        x = self.x
        x ^= x >> 12
        x &= M64
        x ^= (x << 25) & M64
        x ^= x >> 27
        self.x = x
        return (x * 0x2545F4914F6CDD1D) & M64

    def next_f32(self) -> float:
        return (self.next_u64() >> 40) / 16777216.0


def preseed_sequence():
    """Port of ``preseed_sequence()`` — same seed, same draw order."""
    rng = Rng(0x0DEAD)
    snaps = []
    for i in range(60):
        fi = float(i)
        smooth = 0.5 + 0.5 * (math.sin(fi * 0.31 + 1.3) * 0.6 + math.cos(fi * 0.11) * 0.4)
        overall = min(0.70, max(0.20, 0.20 + 0.50 * smooth + 0.06 * (rng.next_f32() - 0.5)))
        if i in (17, 41):
            overall = 0.90 + 0.09 * rng.next_f32()
        per_core = []
        for _ in range(8):
            base = 0.10 + 0.90 * rng.next_f32()
            per_core.append(min(1.0, max(0.0, 0.55 * base + 0.45 * overall)))
        speed = 2.2 + 0.6 * (rng.next_f32() - 0.5)
        temp = (80.0 + 15.0 * rng.next_f32()) if i + 6 >= 60 else (45.0 + 30.0 * rng.next_f32())
        rng.next_f32()  # active jitter draw (kept for stream alignment)
        rng.next_f32()  # buffcache jitter draw
        rng.next_f32()  # swap draw
        snaps.append(
            dict(overall=overall, per_core=per_core, speed=speed, temp=temp)
        )
    return snaps


SNAPS = preseed_sequence()
LAST = SNAPS[-1]


def shuffled_accessors(cells: int, seed: int = 0x5EED):
    """Port of ``memory.rs::shuffled_accessors`` (Fisher-Yates, xorshift64)."""
    perm = list(range(cells))
    rng = Rng(seed)
    for i in range(cells - 1, 0, -1):
        j = rng.next_u64() % (i + 1)
        perm[i], perm[j] = perm[j], perm[i]
    return perm


def active_count(cells: int, frac: float) -> int:
    """Rust ``round()`` (half away from zero) of cells * frac."""
    return int(cells * frac + 0.5)


# ------------------------------------------------------------ svg basics ---
def f(v: float) -> str:
    """Format a coordinate with at most 2 decimals, no trailing zeros."""
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return s if s not in ("", "-0") else "0"


class Svg:
    def __init__(self):
        self.parts = [
            f'<svg xmlns="http://www.w3.org/2000/svg" '
            f'xmlns:xlink="http://www.w3.org/1999/xlink" '
            f'width="{W}" height="{H}" viewBox="0 0 {W} {H}">',
            f'<rect x="0" y="0" width="{W}" height="{H}" fill="{BG}"/>',
        ]

    def add(self, s: str):
        self.parts.append(s)

    def line(self, x1, y1, x2, y2, stroke, width=1.0, opacity=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        self.add(
            f'<line x1="{f(x1)}" y1="{f(y1)}" x2="{f(x2)}" y2="{f(y2)}" '
            f'stroke="{stroke}" stroke-width="{f(width)}"{o}/>'
        )

    def circle(self, cx, cy, r, fill="none", stroke=None, width=1.0, opacity=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        fill_s = fill if fill else "none"
        stroke_s = f' stroke="{stroke}" stroke-width="{f(width)}"' if stroke else ""
        self.add(
            f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(r)}" fill="{fill_s}"{stroke_s}{o}/>'
        )

    def rect(self, x, y, w, h, fill, opacity=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        self.add(
            f'<rect x="{f(x)}" y="{f(y)}" width="{f(w)}" height="{f(h)}" '
            f'fill="{fill}"{o}/>'
        )

    def path(self, d, fill="none", stroke=None, width=1.0, opacity=None,
             fillrule=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        stroke_s = f' stroke="{stroke}" stroke-width="{f(width)}"' if stroke else ""
        fr = f' fill-rule="{fillrule}"' if fillrule else ""
        self.add(f'<path d="{d}" fill="{fill}"{fr}{stroke_s}{o}/>')

    def text(self, x, y, s, size=15.0, weight=400, fill=PRIMARY, anchor="start",
             opacity=None, letter_spacing=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        ls = (
            f' letter-spacing="{f(letter_spacing)}"'
            if letter_spacing is not None
            else ""
        )
        self.add(
            f'<text x="{f(x)}" y="{f(y)}" font-family="{FONT}" '
            f'font-size="{f(size)}" font-weight="{weight}" fill="{fill}" '
            f'text-anchor="{anchor}"{o}{ls}>{s}</text>'
        )

    def text_cy(self, x, cy, s, size=15.0, weight=400, fill=PRIMARY, anchor="start",
                opacity=None):
        """Text vertically centered on ``cy`` via a manual baseline offset."""
        self.text(x, cy + 0.355 * size, s, size, weight, fill, anchor, opacity)

    def write(self, name):
        path = os.path.join(OUT_DIR, name)
        with open(path, "w", encoding="utf-8") as fh:
            fh.write("\n".join(self.parts) + "\n</svg>\n")
        return path


def polar(cx, cy, r, ang_deg):
    a = math.radians(ang_deg)
    return cx + r * math.cos(a), cy + r * math.sin(a)


# Exo-Regular advance widths measured at 11px via PIL
# (refactor/poc/crates/ott-ui/fonts/Exo-Regular.ttf); fallback 6.0.
EXO_11_ADVANCE = {
    "0": 7.20, "1": 3.98, "3": 6.44, "6": 6.86, "7": 5.97, "9": 6.86,
    ".": 2.20, "/": 4.42, " ": 2.97, "G": 7.19, "H": 7.50, "z": 5.44,
}


def draw_arc_label(svg: Svg, cx, cy, rho, text):
    """Center ``text`` on the bottom semicircle of radius ``rho`` around
    (cx, cy): each glyph's baseline sits on the arc, rotated to the local
    tangent (glyph tops toward the center). Angles: 180 deg at the left
    point decreasing to 0 deg at the right point (screen coords, y down)."""
    total = sum(EXO_11_ADVANCE.get(ch, 6.0) for ch in text)
    length = math.pi * rho
    s = (length - total) / 2.0
    for ch in text:
        w = EXO_11_ADVANCE.get(ch, 6.0)
        s_center = s + w / 2.0
        s += w
        if ch == " ":
            continue
        theta = math.radians(180.0 - (s_center / length) * 180.0)
        px, py = polar(cx, cy, rho, math.degrees(theta))
        phi = math.degrees(math.atan2(-math.cos(theta), math.sin(theta)))
        svg.add(
            f'<text x="0" y="0" transform="translate({f(px)} {f(py)}) '
            f'rotate({f(phi)})" font-family="{FONT}" font-size="11" '
            f'font-weight="400" fill="{PRIMARY}" text-anchor="middle">'
            f"{ch}</text>"
        )


def hex_path(cx, cy, r):
    """Pointy-top hexagon path (v1 hexagon.tsx: first vertex straight up)."""
    pts = []
    for i in range(6):
        a = math.tau / 6.0 * i - math.pi / 2.0
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return "M " + " L ".join(f"{f(x)} {f(y)}" for x, y in pts) + " Z"


def annular_sector(cx, cy, r0, r1, a0, a1):
    """Filled annulus sector a0->a1 (degrees, screen coords, y down)."""
    large = 1 if (a1 - a0) > 180.0 else 0
    ox0, oy0 = polar(cx, cy, r1, a0)
    ox1, oy1 = polar(cx, cy, r1, a1)
    ix1, iy1 = polar(cx, cy, r0, a1)
    ix0, iy0 = polar(cx, cy, r0, a0)
    return (
        f"M {f(ox0)} {f(oy0)} A {f(r1)} {f(r1)} 0 {large} 1 {f(ox1)} {f(oy1)} "
        f"L {f(ix1)} {f(iy1)} A {f(r0)} {f(r0)} 0 {large} 0 {f(ix0)} {f(iy0)} Z"
    )


# ------------------------------------------------------------- lattice ------
def draw_lattice(svg: Svg):
    """50px lattice, 25px pad, centered margins (20, 0) at 1440x900.

    Dots are 2x2 blocks (egui's rasterization lands pure #404040 on the
    lattice pixel; an rsvg circle would antialias to ~#3A3A3A).
    """
    for p in range(28):  # x = 45 + 50p, p = 0..27
        for q in range(18):  # y = 25 + 50q, q = 0..17
            svg.rect(44 + 50 * p, 24 + 50 * q, 2.0, 2.0, LATTICE_DOT)


# ------------------------------------------------------------- CPU dial -----
def draw_cpu_dial(svg: Svg):
    cx, cy = 195.0, 175.0
    R = 133.4  # 276 * 145 / 300 (dial_geometry)
    h_in, h_out = 0.8 * R, R
    h_band = h_out - h_in
    s_in, s_out = 0.65 * R, 0.75 * R
    c_in, c_out = 0.4 * R, 0.6 * R
    c_band = c_out - c_in
    temp_r = 0.3 * R
    label_r = 0.7 * R

    # -- history tick backdrop: 72 ticks every 5 deg, 24 major
    for i in range(72):
        ang = i * 5.0
        x1, y1 = polar(cx, cy, h_out, ang)
        if i % 3 == 0:  # major: inner end at 3/4 of band
            x2, y2 = polar(cx, cy, h_in + 0.75 * h_band, ang)
            svg.line(x1, y1, x2, y2, GUIDE_PRIMARY, 1.0)
        else:  # minor: inner end at 7/8 of band
            x2, y2 = polar(cx, cy, h_in + 0.875 * h_band, ang)
            svg.line(x1, y1, x2, y2, GUIDE_SECONDARY, 1.0)
    # guide circles + boundary circles
    svg.circle(cx, cy, h_in + 0.25 * h_band, stroke=GUIDE_SECONDARY)
    svg.circle(cx, cy, h_in + 0.50 * h_band, stroke=GUIDE_SECONDARY)
    svg.circle(cx, cy, h_in, stroke=CPU_DIVIDER)
    svg.circle(cx, cy, h_out, stroke=GUIDE_PRIMARY)

    # -- 60 history bars (usage from the ported pre-seed sequence)
    for i, snap in enumerate(SNAPS):
        usage = snap["overall"]
        a0 = i * 6.0 + 0.143
        a1 = (i + 1) * 6.0 - 0.143
        r1 = h_in + h_band * usage
        opacity = 1.0 if i >= 15 else 0.45 + 0.5 * (i / 14.0)
        svg.path(annular_sector(cx, cy, h_in, r1, a0, a1), fill=PRIMARY,
                 opacity=opacity)

    # -- speed arc: 76 ticks over 270 deg (135 -> 405 deg), 1.97/3.60 GHz
    speed = LAST["speed"]
    frac = speed / 3.6
    for i in range(76):
        ang = 135.0 + i * (270.0 / 75.0)
        x1, y1 = polar(cx, cy, s_in, ang)
        x2, y2 = polar(cx, cy, s_out, ang)
        active = (i / 75.0) <= frac
        svg.line(x1, y1, x2, y2, PRIMARY if active else GUIDE_PRIMARY, 1.0)

    # -- curved GHz label on the bottom semicircle: per-glyph manual
    # placement (SPEC §5.1 default; this rsvg build does not render
    # <textPath>). Baseline rides the 0.7r circle, glyph tops face the
    # dial center, exactly like v1's textPath at 50% offset.
    label = f"{speed:.2f} GHz / 3.60 GHz"
    draw_arc_label(svg, cx, cy, label_r, label)

    # -- per-core annulus: 8 wedges, 45 deg each from 3 o'clock
    for k, usage in enumerate(LAST["per_core"]):
        a0, a1 = k * 45.0, (k + 1) * 45.0
        r1 = c_in + c_band * usage
        svg.path(annular_sector(cx, cy, c_in, r1, a0, a1), fill=PRIMARY)
    # 4px negative-space frame segments between wedges
    for k in range(8):
        ang = k * 45.0
        x1, y1 = polar(cx, cy, c_in - 3.0, ang)
        x2, y2 = polar(cx, cy, c_out + 3.0, ang)
        svg.line(x1, y1, x2, y2, BG, 4.0)
    # core guide + boundary circles
    svg.circle(cx, cy, (c_in + c_out) / 2.0, stroke=GUIDE_SECONDARY)
    svg.circle(cx, cy, c_in, stroke=GUIDE_SECONDARY)
    svg.circle(cx, cy, c_out, stroke=GUIDE_PRIMARY)

    # -- temp orbit: 12 dots on the 0.3r circle (last 12 pre-seed temps,
    # cpu/temp.rs). Fixed slots: s=53 at 150.5 deg, +30 deg per newer
    # sample (write head at s=59). Color = v1 WHITE_RED_GRADIENT over
    # 80-100 degC, each channel floored (temp_gradient_color). Alpha = the
    # per-slot fade clocks: newest half-orbit (s=54..59) solid, the older
    # cool dots ramp linearly at (s-39)/15 — values measured off
    # dashboard_standard.png (e.g. s=53 peak (240,240,240), s=48 (167,...)).
    cool_alpha = {48: 0.60, 49: 2 / 3, 50: 11 / 15, 51: 0.80,
                  52: 13 / 15, 53: 14 / 15}
    for s in range(48, 60):
        temp = SNAPS[s]["temp"]
        ang = 150.5 + 30.0 * (s - 53)
        x, y = polar(cx, cy, temp_r, ang)
        if temp < 80.0:
            color = (255, 255, 255)
            opacity = cool_alpha[s]
        else:
            t = min(1.0, max(0.0, (temp - 80.0) / 20.0))
            cool = int(255.0 * (1.0 - t))  # v1 floors each channel
            color = (255, cool, cool)
            opacity = 1.0
        # v1 dot radius 2 viewBox units scaled by r/145 (2 * 133.4/145).
        svg.circle(x, y, 1.84,
                   fill=f"rgb({color[0]},{color[1]},{color[2]})",
                   opacity=opacity)

    # -- center readout: overall % (27.6px light) + CPU (11px bold)
    overall = LAST["overall"]
    svg.text_cy(cx, cy - 4.6, f"{overall * 100:.0f}", size=27.6, weight=300,
                anchor="middle")
    svg.text_cy(cx, cy + 18.4, "CPU", size=11.0, weight=700, anchor="middle")


# ------------------------------------------------------- memory matrix ------
def draw_cell_grid(svg: Svg, ox, oy, rows, cols, states, perm):
    """8px cells on a 12px pitch, v1 column-major draw through the shuffle."""
    for col in range(cols):
        for row in range(rows):
            state = states[perm[col * rows + row]]
            svg.rect(ox + col * 12.0, oy + row * 12.0, 8.0, 8.0,
                     PRIMARY if state else FREE_CELL)


def cell_states(cells: int, frac: float):
    n = min(cells, active_count(cells, frac))
    return [True] * n + [False] * (cells - n)


def draw_memory_header(svg: Svg, x0, x1, cy, title, value, size=15.0):
    svg.text_cy(x0 + 6.0, cy, title, size=size, weight=700)
    svg.text_cy(x1 - 6.0, cy, value, size=size, weight=400, anchor="end")


# ------------------------------- ALT 1: integrated swap tier in Memory ------
def draw_memory_alt1(svg: Svg):
    """Memory widget (395,25,1000,300): RAM header+matrix, SWAP tier below.

    Vertical budget inside the 980x276 content box: 20px RAM header +
    220px RAM body (18-row matrix, 212px grid) + 16px SWAP sub-header +
    20px swap band (2 rows).
    """
    rx, ry = 395.0, 25.0
    content_x, content_y = rx + 10.0, ry + 12.0  # 405, 37
    cw = 980.0

    # RAM header row (20px): MEMORY / 9.31 GiB / 16.0 GiB
    ram_value = f"{RAM_ACTIVE_GIB:.2f} GiB / {RAM_TOTAL_GIB:.1f} GiB"
    draw_memory_header(svg, content_x, content_x + cw, content_y + 10.0,
                       "MEMORY", ram_value)

    # RAM matrix: 18 rows x 81 cols, grid 968x212 centered in the 220px body
    rows, cols = 18, 81
    grid_h = rows * 12.0 - 4.0
    body_y = content_y + 20.0
    oy = body_y + (220.0 - grid_h) / 2.0  # 61
    ox = content_x + (cw - (cols * 12.0 - 4.0)) / 2.0  # 411
    frac = RAM_ACTIVE_GIB / RAM_TOTAL_GIB
    draw_cell_grid(svg, ox, oy, rows, cols,
                   cell_states(rows * cols, frac),
                   shuffled_accessors(rows * cols))

    # SWAP sub-header (16px band, 12px type -> clear subordination)
    swap_y = body_y + 220.0  # 277
    swap_value = f"{SWAP_USED_GIB:.2f} GiB / {SWAP_TOTAL_GIB:.2f} GiB"
    draw_memory_header(svg, content_x, content_x + cw, swap_y + 8.0,
                       "SWAP", swap_value, size=12.0)

    # Swap band: 2 rows x 81 cols, same cell language + shuffled scatter
    srows, scols = 2, 81
    sox = content_x + (cw - (scols * 12.0 - 4.0)) / 2.0
    soy = swap_y + 16.0  # 293
    sfrac = SWAP_USED_GIB / SWAP_TOTAL_GIB
    draw_cell_grid(svg, sox, soy, srows, scols,
                   cell_states(srows * scols, sfrac),
                   shuffled_accessors(srows * scols))


# ------------------------- ALT 2: dedicated slim swap strip panel -----------
def draw_memory_alt2(svg: Svg):
    """Memory shrinks to 4 lattice cells (395,25,1000,200); the swap strip
    takes a full 1-cell lattice panel (395,275,1000,50) directly below it —
    both inside the original 6-cell top-row envelope, so the second band
    (network/ping/processes/disk) never shifts."""
    rx, ry = 395.0, 25.0
    content_x, content_y = rx + 10.0, ry + 12.0
    cw = 980.0

    # RAM header (unchanged) + 13-row matrix in the 176px content box
    ram_value = f"{RAM_ACTIVE_GIB:.2f} GiB / {RAM_TOTAL_GIB:.1f} GiB"
    draw_memory_header(svg, content_x, content_x + cw, content_y + 10.0,
                       "MEMORY", ram_value)
    rows, cols = 13, 81
    grid_h = rows * 12.0 - 4.0  # 152
    body_y = content_y + 20.0  # 57; body 156px tall
    oy = body_y + (156.0 - grid_h) / 2.0  # 59
    ox = content_x + (cw - (cols * 12.0 - 4.0)) / 2.0  # 411
    frac = RAM_ACTIVE_GIB / RAM_TOTAL_GIB
    draw_cell_grid(svg, ox, oy, rows, cols,
                   cell_states(rows * cols, frac),
                   shuffled_accessors(rows * cols))

    # ---- dedicated SWAP strip: 1 lattice cell (1000x50) at y 275..325 ----
    sx, sy = 395.0, 275.0
    # Strip content: 980x34 (custom 10px/8px inset — a 24px vertical inset
    # would not fit a header + cell row in 50px).
    scx, scy = sx + 10.0, sy + 8.0  # 405, 283
    swap_value = f"{SWAP_USED_GIB:.2f} GiB / {SWAP_TOTAL_GIB:.2f} GiB"
    svg.text_cy(scx + 6.0, scy + 7.0, "SWAP", size=12.0, weight=700)
    # Right group: pressure state at the content right edge (dimmed to
    # CPU_DIVIDER gray), value to its left with a 14px gap. "LOW" is 26.3px
    # wide at 12px (Exo advance), so the value ends at 1379 - 40 = 1339.
    svg.text_cy(scx + cw - 6.0, scy + 7.0, "LOW", size=12.0,
                weight=400, fill=CPU_DIVIDER, anchor="end")
    svg.text_cy(scx + cw - 6.0 - 40.0, scy + 7.0, swap_value,
                size=12.0, weight=400, anchor="end")

    # Sequential block ladder: 81 cells, used fraction fills left-to-right
    # with a fractional edge cell (GPU-strip language, T34).
    ladder_y = scy + 18.0  # 301
    ladder_ox = scx + (cw - (81 * 12.0 - 4.0)) / 2.0  # 411
    sfrac = SWAP_USED_GIB / SWAP_TOTAL_GIB
    full = int(81 * sfrac)  # 24
    edge = 81 * sfrac - full  # 0.30
    for i in range(81):
        x = ladder_ox + i * 12.0
        if i < full:
            svg.rect(x, ladder_y, 8.0, 8.0, PRIMARY)
        elif i == full and edge > 0.01:
            svg.rect(x, ladder_y, 8.0 * edge, 8.0, PRIMARY)
        else:
            svg.rect(x, ladder_y, 8.0, 8.0, FREE_CELL)

    # Pressure threshold ticks: 50% warn / 75% critical rails under the
    # ladder (instrument character; no labels — the LOW/MED/HIGH state word
    # carries the reading).
    ladder_w = 81 * 12.0 - 4.0
    for pct, color in ((0.50, GUIDE_PRIMARY), (0.75, GUIDE_PRIMARY)):
        # +0.5 x: a 1px line at integer coords straddles two pixel columns
        # (antialiases to ~#393939); at half-pixel it lands crisp #4D4D4D.
        tx = ladder_ox + ladder_w * pct + 0.5
        svg.line(tx, ladder_y + 10.0, tx, ladder_y + 14.0, color, 1.0)


# ------------------------------------------------------------ network -------
def _wave(c: int, salt: int) -> float:
    """Smooth deterministic 0..1 wave for per-column history variation."""
    v = math.sin((c + salt) * 0.37) * 0.5 + math.cos((c + salt) * 0.113) * 0.5
    return (v + 1.0) / 2.0


def draw_network(svg: Svg):
    """Network dotflow (45,375,700,300): up band / legend / down band."""
    cx0, cy0 = 55.0, 387.0  # content origin
    cw = 680.0
    up_y, leg_y, dn_y = 387.0, 505.0, 545.0
    lane_h = 118.0
    eff = lane_h - 10.0

    def lane_y(base, i):
        return base + eff * (i + 1) / 16.0

    # dashed guide rows (#2B2B2B), 15 rows x 10 segments per band
    for base, reverse in ((up_y, True), (dn_y, False)):
        origin = base + (0.0 if reverse else 10.0)
        for i in range(15):
            y = origin + eff * (i + 1) / 16.0
            seg = cw / 10.0
            gap = cw / 80.0
            d = []
            for j in range(10):
                x1 = cx0 + seg * j + gap
                x2 = cx0 + seg * (j + 1) - gap
                d.append(f"M {f(x1)} {f(y)} L {f(x2)} {f(y)}")
            svg.path(" ".join(d), stroke=GUIDE_TERTIARY, width=1.0)

    # legend ticks: 39 per band (every 4th primary, 10px; minor 5px)
    for i in range(1, 40):
        x = cx0 + cw * i / 40.0
        primary = i % 4 == 0
        # up band (reverse): ticks hang down from y 495..505
        if primary:
            svg.line(x, 495.0, x, 505.0, GUIDE_SECONDARY, 1.0)
        else:
            svg.line(x, 500.0, x, 505.0, GUIDE_SECONDARY, 1.0)
        # down band: ticks hang down from y 545..555
        if primary:
            svg.line(x, 545.0, x, 555.0, GUIDE_SECONDARY, 1.0)
        else:
            svg.line(x, 545.0, x, 550.0, GUIDE_SECONDARY, 1.0)

    # dot columns: 6px pitch, r=2; UP fills from the bottom lane up,
    # DN from the top lane down (both toward the legend baseline).
    up_norm, dn_norm = 0.186, 0.299
    n_cols = 113
    for c in range(n_cols):
        x = cx0 + 3.0 + 6.0 * c
        up_v = up_norm * (0.7 + 0.6 * _wave(c, 11))
        dn_v = dn_norm * (0.7 + 0.6 * _wave(c, 47))
        up_n = max(0, min(15, round(up_v * 15)))
        dn_n = max(0, min(15, round(dn_v * 15)))
        for j in range(up_n):
            y = lane_y(up_y, 14 - j)
            svg.circle(x, y, 2.0, fill=PRIMARY)
        for j in range(dn_n):
            y = lane_y(dn_y, j)
            svg.circle(x, y, 2.0, fill=PRIMARY)

    # legend row: NETWORK eth0 + UP/DN rate badges (140px each, right side),
    # framed by #4D4D4D rules at the content edges and badge separators.
    for rx in (56.0, 734.0):  # edge rules span the row + 5px bleed
        svg.line(rx, 500.0, rx, 550.0, GUIDE_PRIMARY, 1.0)
    for bx in (455.0, 595.0):  # badge left separator rules
        svg.line(bx, 505.0, bx, 545.0, GUIDE_PRIMARY, 1.0)
    svg.text_cy(66.0, leg_y + 20.0, "NETWORK", size=15.0, weight=700)
    svg.text_cy(145.0, leg_y + 20.0, "eth0", size=15.0, weight=400)
    # UP badge (arrow apex up + rate)
    svg.path("M 476 528 L 480 522 L 484 528", stroke=PRIMARY, width=1.5)
    svg.text_cy(490.0, leg_y + 20.0, "UP 912 kB/s", size=15.0, weight=400)
    # DN badge (arrow apex down + rate)
    svg.path("M 616 522 L 620 528 L 624 522", stroke=PRIMARY, width=1.5)
    svg.text_cy(630.0, leg_y + 20.0, "DN 3.58 MB/s", size=15.0, weight=400)


# ------------------------------------------------------- ping / web ---------
def draw_pingweb(svg: Svg):
    """Ping/Web hexagon badges (795,425,300,200), matching the current
    dashboard state: the PING probe is in the mock error state — a solid
    filled hexagonal annulus (outer r=50, inner 0.7r, evenodd) in the
    artifact's composited red rgb(172,10,10) with a white ERR label — while
    the WEB outer ring has faded out (post-update 5s fade), leaving only
    its white latency label."""
    # 1px #4D4D4D divider between the two columns
    svg.line(945.0, 437.0, 945.0, 613.0, GUIDE_PRIMARY, 1.0)

    for center_x, title, target, label, is_err in (
        (875.0, "PING", "8.8.8.8", "ERR", True),
        (1015.0, "WEB", "google.com", "48", False),
    ):
        svg.text_cy(center_x, 464.0, title, size=20.0, weight=700,
                    anchor="middle")
        svg.text_cy(center_x, 483.0, target, size=15.0, weight=400,
                    anchor="middle")
        if is_err:
            ring = hex_path(center_x, 554.0, 50.0) + " " + \
                hex_path(center_x, 554.0, 35.0)
            svg.path(ring, fill="rgb(172,10,10)", fillrule="evenodd")
        svg.text_cy(center_x, 554.0, label, size=20.0, weight=700,
                    anchor="middle", fill=PRIMARY)


# ------------------------------------------------------------ processes -----
def draw_processes(svg: Svg):
    """Processes list (1145,375,250,500): PROCESS/CPU/MEM legend + rows."""
    svg.text_cy(1161.0, 383.0, "PROCESS", size=15.0, weight=700)
    svg.text_cy(1296.0, 383.0, "CPU", size=15.0, weight=700, anchor="end")
    svg.text_cy(1381.0, 383.0, "MEM", size=15.0, weight=700, anchor="end")

    rows = [
        ("cargo", "88.00%", "320 MiB"),
        ("ott-ui", "31.25%", "148 MiB"),
        ("chrome", "28.50%", "1.01 GiB"),
        ("rust-an…", "24.50%", "512 MiB"),
        ("node", "15.50%", "275 MiB"),
    ]
    for k, (name, cpu, mem) in enumerate(rows):
        top = 410.0 + 35.0 * k
        cy = top + 9.0
        svg.text_cy(1161.0, cy, name, size=15.0, weight=400)
        svg.text_cy(1296.0, cy, cpu, size=15.0, weight=400, anchor="end")
        svg.text_cy(1381.0, cy, mem, size=15.0, weight=400, anchor="end")
        if k < len(rows) - 1:
            svg.line(1155.0, top + 34.5, 1385.0, top + 34.5,
                     GUIDE_TERTIARY, 1.0)


# ---------------------------------------------------------------- disk ------
def draw_disk(svg: Svg):
    """Disk list (45,725,1050,150), geometry ported 1:1 from
    ott-ui/src/widgets/disk.rs (v1 SCSS grid): bold 15px legend at cy 742,
    #AAA rule at y 759.5, rows on a 35px pitch (text cy 777.5 / 812.5) with
    #444 separators at row.max.y - 0.5; names left at x 49 (4px pad),
    USAGE/CAPACITY/TYPE right-aligned to the grid column edges 885/995/1085
    (VALUE_PAD_X 10 + 120/100/80px columns)."""
    svg.text_cy(49.0, 742.0, "DISK", size=15.0, weight=700)
    for x, t in ((885.0, "USAGE"), (995.0, "CAPACITY"), (1085.0, "TYPE")):
        svg.text_cy(x, 742.0, t, size=15.0, weight=700, anchor="end")
    svg.line(45.0, 759.5, 1095.0, 759.5, "#AAAAAA", 1.0)

    # v1 sortDisks: capacity desc — sdb2 (1.8 TB) above nvme0n1p6 (745.6
    # GB); labels strip the /dev/ prefix (build_partitions), values via
    # format::format_disk_percent / format_disk_bytes ("1.8 TB", "745.6 GB").
    rows = [
        ("sdb2", "93.9%", "1.8 TB", "fuseblk"),
        ("nvme0n1p6", "64.1%", "745.6 GB", "ext4"),
    ]
    for k, (name, usage, cap, ftype) in enumerate(rows):
        cy = 777.5 + 35.0 * k
        svg.line(45.0, cy + 17.0, 1095.0, cy + 17.0, SECONDARY, 1.0)
        svg.text_cy(49.0, cy, name, size=15.0, weight=400)
        svg.text_cy(885.0, cy, usage, size=15.0, weight=400, anchor="end")
        svg.text_cy(995.0, cy, cap, size=15.0, weight=400, anchor="end")
        svg.text_cy(1085.0, cy, ftype, size=15.0, weight=400, anchor="end")


# ---------------------------------------------------------------- main ------
def build(name: str, memory_fn) -> str:
    svg = Svg()
    draw_lattice(svg)
    draw_cpu_dial(svg)
    memory_fn(svg)
    draw_network(svg)
    draw_pingweb(svg)
    draw_processes(svg)
    draw_disk(svg)
    return svg.write(name)


if __name__ == "__main__":
    p1 = build("swap_alt1.svg", draw_memory_alt1)
    p2 = build("swap_alt2.svg", draw_memory_alt2)
    print("wrote", p1)
    print("wrote", p2)
    print(f"snapshot[59]: overall={LAST['overall']:.3f} speed={LAST['speed']:.3f}")
    print(f"per_core={[round(u, 2) for u in LAST['per_core']]}")
    print(f"temps[48:60]={[round(SNAPS[s]['temp'], 1) for s in range(48, 60)]}")
