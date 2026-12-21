#!/usr/bin/env python3
"""D5 — UX Reviewer #1 visual refresh POC ("Etched Luminance Hierarchy").

Renders the two refresh mockups for Over-the-Top v2:

* ``design_refresh_standard.svg`` — 1440x900
* ``design_refresh_ultrawide.svg`` — 2400x600

The refresh keeps the precision-instrument HUD (dot lattice, radial CPU
dial, memory block matrix, network dotflow, hexagon status badges, list
ledgers) but applies a luminance hierarchy: pure white is reserved for
live primary data; chrome/guides/keys step down a 6-stop ramp; the memory
matrix sits on a restrained recessed plate so unlit cells read as a
coherent field; semantic red is confined to small status glyphs.

Telemetry is ported 1:1 from ``ott-core/src/mock_provider`` (seed 0x0DEAD)
via the same pre-seed sequence the D1 swap mocks use, so the data is
identical across explorations and only the *design language* differs.
Panel rects follow ``ott-ui/src/layout`` (see aspect_ratios/REPORT.md §2).

Usage:  python3 gen_refresh.py
Render: FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w <W> -h <H> <in.svg> -o <out.png>
"""

import math
import os

M64 = (1 << 64) - 1
OUT_DIR = os.path.dirname(os.path.abspath(__file__))

# ------------------------------------------------------- refresh tokens ----
# Luminance ramp: T0 = live primary data ... T4 = guides/hairlines.
BG = "#242424"          # window / body (unchanged v1 $background)
T0 = "#FFFFFF"          # live primary data (values, lit cells, names)
T1 = "#C9C9C9"          # secondary data (history bars, down dots, rows)
T2 = "#8F8F8F"          # widget titles / keys / column headers
T3 = "#5C5C5C"          # tertiary text (targets, units, micro labels)
T4 = "#3A3A3A"          # guides, major ticks, hairlines, tick combs
LANE = "#2B2B2B"        # network dashed lane guides (faintest)
PLATE = "#282828"       # memory matrix recessed plate fill
PLATE_LINE = "#3C3C3C"  # plate 1px stroke (restrained elevation)
FREE_T = "#353535"      # memory free-cell tile (visible on the plate)
CACHE_T = "#9A9A9A"     # memory buff/cache tier (mid-gray)
LATTICE = "#383838"     # dot-lattice dots (dimmed so widgets pop)
ERROR = "#C40606"       # status glyph stroke / bar only, never a fill mass
FONT = "Exo, sans-serif"

RAM_ACTIVE_GIB = 9.01
RAM_TOTAL_GIB = 16.0
RAM_CACHE_GIB = 2.0


# ------------------------------------------------------------ RNG (port) ---
class Rng:
    """Exact port of ``ott_core::mock_provider::Rng`` (xorshift64*)."""

    def __init__(self, seed):
        self.x = seed & M64

    def next_u64(self):
        x = self.x
        x ^= x >> 12
        x &= M64
        x ^= (x << 25) & M64
        x ^= x >> 27
        self.x = x
        return (x * 0x2545F4914F6CDD1D) & M64

    def next_f32(self):
        return (self.next_u64() >> 40) / 16777216.0


def preseed_sequence():
    """Port of ``preseed_sequence()`` — same seed, same draw order."""
    rng = Rng(0x0DEAD)
    snaps = []
    for i in range(60):
        fi = float(i)
        smooth = 0.5 + 0.5 * (math.sin(fi * 0.31 + 1.3) * 0.6
                              + math.cos(fi * 0.11) * 0.4)
        overall = min(0.70, max(0.20, 0.20 + 0.50 * smooth
                                + 0.06 * (rng.next_f32() - 0.5)))
        if i in (17, 41):
            overall = 0.90 + 0.09 * rng.next_f32()
        per_core = []
        for _ in range(8):
            base = 0.10 + 0.90 * rng.next_f32()
            per_core.append(min(1.0, max(0.0, 0.55 * base + 0.45 * overall)))
        speed = 2.2 + 0.6 * (rng.next_f32() - 0.5)
        temp = (80.0 + 15.0 * rng.next_f32()) if i + 6 >= 60 \
            else (45.0 + 30.0 * rng.next_f32())
        rng.next_f32()
        rng.next_f32()
        rng.next_f32()
        snaps.append(dict(overall=overall, per_core=per_core,
                          speed=speed, temp=temp))
    return snaps


SNAPS = preseed_sequence()
LAST = SNAPS[-1]


def shuffled_accessors(cells, seed=0x5EED):
    """Port of ``memory.rs::shuffled_accessors`` (Fisher-Yates, xorshift64)."""
    perm = list(range(cells))
    rng = Rng(seed)
    for i in range(cells - 1, 0, -1):
        j = rng.next_u64() % (i + 1)
        perm[i], perm[j] = perm[j], perm[i]
    return perm


# ------------------------------------------------------------ svg basics ---
def f(v):
    """Format a coordinate with at most 2 decimals, no trailing zeros."""
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return s if s not in ("", "-0") else "0"


class Svg:
    def __init__(self, w, h):
        self.parts = [
            f'<svg xmlns="http://www.w3.org/2000/svg" '
            f'width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
            f'<rect x="0" y="0" width="{w}" height="{h}" fill="{BG}"/>',
        ]

    def add(self, s):
        self.parts.append(s)

    def line(self, x1, y1, x2, y2, stroke, width=1.0, opacity=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        self.add(
            f'<line x1="{f(x1)}" y1="{f(y1)}" x2="{f(x2)}" y2="{f(y2)}" '
            f'stroke="{stroke}" stroke-width="{f(width)}"{o}/>'
        )

    def circle(self, cx, cy, r, fill="none", stroke=None, width=1.0,
               opacity=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        fill_s = fill if fill else "none"
        stroke_s = (f' stroke="{stroke}" stroke-width="{f(width)}"'
                    if stroke else "")
        self.add(
            f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(r)}" '
            f'fill="{fill_s}"{stroke_s}{o}/>'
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
        stroke_s = (f' stroke="{stroke}" stroke-width="{f(width)}"'
                    if stroke else "")
        fr = f' fill-rule="{fillrule}"' if fillrule else ""
        self.add(f'<path d="{d}" fill="{fill}"{fr}{stroke_s}{o}/>')

    def text(self, x, y, s, size=13.0, weight=400, fill=T0, anchor="start",
             opacity=None, letter_spacing=None):
        o = f' opacity="{f(opacity)}"' if opacity is not None else ""
        ls = (f' letter-spacing="{f(letter_spacing)}"'
              if letter_spacing is not None else "")
        self.add(
            f'<text x="{f(x)}" y="{f(y)}" font-family="{FONT}" '
            f'font-size="{f(size)}" font-weight="{weight}" fill="{fill}" '
            f'text-anchor="{anchor}"{o}{ls}>{s}</text>'
        )

    def text_cy(self, x, cy, s, size=13.0, weight=400, fill=T0, anchor="start",
                opacity=None, letter_spacing=None):
        """Text vertically centered on ``cy`` via a manual baseline offset."""
        self.text(x, cy + 0.355 * size, s, size, weight, fill, anchor,
                  opacity, letter_spacing)

    def write(self, name):
        path = os.path.join(OUT_DIR, name)
        with open(path, "w", encoding="utf-8") as fh:
            fh.write("\n".join(self.parts) + "\n</svg>\n")
        return path


def polar(cx, cy, r, ang_deg):
    a = math.radians(ang_deg)
    return cx + r * math.cos(a), cy + r * math.sin(a)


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


# Exo-Regular advance widths measured at 11px via PIL (see D1 gen_mocks);
# fallback 6.0 for glyphs outside the table.
EXO_11_ADVANCE = {
    "0": 7.20, "1": 3.98, "3": 6.44, "6": 6.86, "7": 5.97, "9": 6.86,
    ".": 2.20, "/": 4.42, " ": 2.97, "G": 7.19, "H": 7.50, "z": 5.44,
}

_FONTS = {}


def _font(size, bold):
    try:
        from PIL import ImageFont
        key = (round(size * 2), bold)
        if key not in _FONTS:
            name = "Exo-Bold.ttf" if bold else "Exo-Regular.ttf"
            root = os.path.normpath(os.path.join(
                OUT_DIR, "..", "..", "..", "poc", "crates", "ott-ui", "fonts"))
            _FONTS[key] = ImageFont.truetype(os.path.join(root, name),
                                             int(round(size)))
        return _FONTS[key]
    except Exception:
        return None


def measure(s, size, bold=False, letter_spacing=None):
    """Pixel width of ``s`` in the bundled Exo face (PIL, else estimate)."""
    fnt = _font(size, bold)
    if fnt is not None:
        w = fnt.getlength(s)
    else:
        w = len(s) * size * 0.58
    if letter_spacing:
        w += letter_spacing * max(0, len(s) - 1)
    return w


def draw_arc_label(svg, cx, cy, rho, text, size=11.0):
    """Center ``text`` on the bottom semicircle of radius ``rho``: each
    glyph's baseline rides the arc, rotated to the local tangent (glyph
    tops toward the center), like v1's textPath at 50% offset."""
    scale = size / 11.0
    total = sum(EXO_11_ADVANCE.get(ch, 6.0) * scale for ch in text)
    length = math.pi * rho
    s = (length - total) / 2.0
    for ch in text:
        w = EXO_11_ADVANCE.get(ch, 6.0) * scale
        s_center = s + w / 2.0
        s += w
        if ch == " ":
            continue
        theta = math.radians(180.0 - (s_center / length) * 180.0)
        px, py = polar(cx, cy, rho, math.degrees(theta))
        phi = math.degrees(math.atan2(-math.cos(theta), math.sin(theta)))
        svg.add(
            f'<text x="0" y="0" transform="translate({f(px)} {f(py)}) '
            f'rotate({f(phi)})" font-family="{FONT}" font-size="{f(size)}" '
            f'font-weight="400" fill="{T1}" text-anchor="middle">{ch}</text>'
        )


# ------------------------------------------------------------- lattice ------
def draw_lattice(svg, w, h):
    """50px lattice, 25px pad, centered margins; 2px dots (egui raster)."""
    mx = ((w - 50) % 50) / 2.0
    my = ((h - 50) % 50) / 2.0
    nx = (w - 50) // 50 + 1
    ny = (h - 50) // 50 + 1
    for p in range(nx):
        for q in range(ny):
            svg.rect(24 + mx + 50 * p, 24 + my + 50 * q, 2.0, 2.0, LATTICE)


# ------------------------------------------------------------- CPU dial -----
def draw_cpu_dial(svg, x, y, size):
    """Refreshed dial: history T1 / cores T0 / speed-active T2, guides
    demoted to T3/T4, interior guide circles removed, larger light center
    number with a tracked T2 CPU key."""
    cx, cy = x + size / 2.0, y + size / 2.0
    R = (size - 24) * 145.0 / 300.0
    h_in, h_out = 0.8 * R, R
    h_band = h_out - h_in
    s_in, s_out = 0.65 * R, 0.75 * R
    c_in, c_out = 0.4 * R, 0.6 * R
    c_band = c_out - c_in
    temp_r = 0.3 * R
    label_r = 0.7 * R

    # -- history tick backdrop: 72 ticks, minor T4 / major T3
    for i in range(72):
        ang = i * 5.0
        x1, y1 = polar(cx, cy, h_out, ang)
        if i % 3 == 0:
            x2, y2 = polar(cx, cy, h_in + 0.75 * h_band, ang)
            svg.line(x1, y1, x2, y2, T3, 1.0)
        else:
            x2, y2 = polar(cx, cy, h_in + 0.875 * h_band, ang)
            svg.line(x1, y1, x2, y2, T4, 1.0)
    # boundary circles only (interior guide circles removed for clarity)
    svg.circle(cx, cy, h_in, stroke=T3)
    svg.circle(cx, cy, h_out, stroke=T4)

    # -- 60 history bars in T1 (secondary data), wider angular padding
    for i, snap in enumerate(SNAPS):
        usage = snap["overall"]
        a0 = i * 6.0 + 0.35
        a1 = (i + 1) * 6.0 - 0.35
        r1 = h_in + h_band * usage
        opacity = 1.0 if i >= 15 else 0.45 + 0.5 * (i / 14.0)
        svg.path(annular_sector(cx, cy, h_in, r1, a0, a1), fill=T1,
                 opacity=opacity)

    # -- speed arc: active T2, inactive T4 (demoted from pure white)
    speed = LAST["speed"]
    frac = speed / 3.6
    for i in range(76):
        ang = 135.0 + i * (270.0 / 75.0)
        x1, y1 = polar(cx, cy, s_in, ang)
        x2, y2 = polar(cx, cy, s_out, ang)
        active = (i / 75.0) <= frac
        svg.line(x1, y1, x2, y2, T2 if active else T4, 1.0)

    # -- curved GHz label, T1, in the dial's lower half
    label = f"{speed:.2f} GHz / 3.60 GHz"
    draw_arc_label(svg, cx, cy, label_r, label, size=11.0 if size <= 300 else 13.0)

    # -- per-core annulus: 8 wedges stay T0 (the dial's primary data)
    for k, usage in enumerate(LAST["per_core"]):
        a0, a1 = k * 45.0, (k + 1) * 45.0
        r1 = c_in + c_band * usage
        svg.path(annular_sector(cx, cy, c_in, r1, a0, a1), fill=T0)
    for k in range(8):
        ang = k * 45.0
        x1, y1 = polar(cx, cy, c_in - 3.0, ang)
        x2, y2 = polar(cx, cy, c_out + 3.0, ang)
        svg.line(x1, y1, x2, y2, BG, 4.0)
    svg.circle(cx, cy, c_in, stroke=T3)
    svg.circle(cx, cy, c_out, stroke=T4)

    # -- temp orbit: 12 dots, white->red over 80-100C, slightly smaller
    dot_r = min(2.4, 1.84 * R / 133.4)
    cool_alpha = {48: 0.60, 49: 2 / 3, 50: 11 / 15, 51: 0.80,
                  52: 13 / 15, 53: 14 / 15}
    for s in range(48, 60):
        temp = SNAPS[s]["temp"]
        ang = 150.5 + 30.0 * (s - 53)
        px, py = polar(cx, cy, temp_r, ang)
        if temp < 80.0:
            color = (255, 255, 255)
            opacity = cool_alpha[s] * 0.8
        else:
            t = min(1.0, max(0.0, (temp - 80.0) / 20.0))
            cool = int(255.0 * (1.0 - t))
            color = (255, cool, cool)
            opacity = 1.0
        svg.circle(px, py, dot_r,
                   fill=f"rgb({color[0]},{color[1]},{color[2]})",
                   opacity=opacity)

    # -- center readout: big light T0 number + tracked T2 CPU key
    overall = LAST["overall"]
    num_size = 44.0 if size <= 300 else 56.0
    svg.text_cy(cx, cy - (6.0 if size <= 300 else 8.0), f"{overall * 100:.0f}",
                size=num_size, weight=300, fill=T0, anchor="middle")
    svg.text_cy(cx, cy + (24.0 if size <= 300 else 32.0), "CPU",
                size=10.0, weight=700, fill=T2, anchor="middle",
                letter_spacing=1.5)


# ------------------------------------------------------- memory matrix ------
def draw_memory(svg, x, y, w, h):
    """Refreshed memory: unified header grammar (T2 title / T0 value +
    T3 micro percent), matrix recessed on a 1px plate with three visible
    tiers (free tile / mid-gray cache / white active) so the scatter reads
    as an LED wall instead of floating static."""
    content_x, content_y = x + 10.0, y + 12.0
    cw, ch = w - 20.0, h - 24.0

    # -- header row (22px): MEMORY title left; percent micro + value right
    hdr_cy = content_y + 10.0
    svg.text_cy(content_x + 2.0, hdr_cy, "MEMORY", size=11.0, weight=700,
                fill=T2, letter_spacing=1.5)
    value = f"{RAM_ACTIVE_GIB:.2f} GiB / {RAM_TOTAL_GIB:.1f} GiB"
    vw = measure(value, 14.0)
    svg.text_cy(content_x + cw - 2.0, hdr_cy, value, size=14.0, fill=T0,
                anchor="end")
    pct = f"{100.0 * RAM_ACTIVE_GIB / RAM_TOTAL_GIB:.0f}% USED"
    svg.text_cy(content_x + cw - 2.0 - vw - 16.0, hdr_cy, pct, size=10.0,
                fill=T3, anchor="end", letter_spacing=1.0)

    # -- recessed plate (restrained elevation) below the header
    body_y = content_y + 22.0
    body_h = ch - 22.0
    svg.rect(content_x + 0.5, body_y + 0.5, cw - 1.0, body_h - 1.0, PLATE)
    # 1px plate stroke via four half-pixel hairlines (crisp, not AA-blurred)
    svg.line(content_x, body_y + 0.5, content_x + cw, body_y + 0.5, PLATE_LINE)
    svg.line(content_x, body_y + body_h - 0.5, content_x + cw,
             body_y + body_h - 0.5, PLATE_LINE)
    svg.line(content_x + 0.5, body_y, content_x + 0.5, body_y + body_h,
             PLATE_LINE)
    svg.line(content_x + cw - 0.5, body_y, content_x + cw - 0.5,
             body_y + body_h, PLATE_LINE)

    # -- 3-tier matrix centered inside the plate with 10px breathing room
    gw, gh = cw - 20.0, body_h - 20.0
    cols = int((gw + 4.0) // 12.0)
    rows = int((gh + 4.0) // 12.0)
    grid_w = cols * 12.0 - 4.0
    grid_h = rows * 12.0 - 4.0
    ox = content_x + (cw - grid_w) / 2.0
    oy = body_y + (body_h - grid_h) / 2.0
    cells = rows * cols
    n_active = int(cells * RAM_ACTIVE_GIB / RAM_TOTAL_GIB + 0.5)
    n_cache = int(cells * RAM_CACHE_GIB / RAM_TOTAL_GIB + 0.5)
    # tier sequence in shuffle order: active, then cache, then free
    seq = [0] * n_active + [1] * n_cache + [2] * (cells - n_active - n_cache)
    perm = shuffled_accessors(cells)
    tier_fill = (T0, CACHE_T, FREE_T)
    for col in range(cols):
        for row in range(rows):
            state = seq[perm[col * rows + row]]
            svg.rect(ox + col * 12.0, oy + row * 12.0, 8.0, 8.0,
                     tier_fill[state])


# ------------------------------------------------------------- network ------
def _wave(c, salt):
    """Smooth deterministic 0..1 wave for per-column history variation."""
    v = math.sin((c + salt) * 0.37) * 0.5 + math.cos((c + salt) * 0.113) * 0.5
    return (v + 1.0) / 2.0


def draw_network(svg, x, y, w, h):
    """Refreshed dotflow: header moved to the TOP (unified grammar),
    full-width lanes, UP dots T0 / DN dots T1, guides dimmed to LANE/T4."""
    content_x, content_y = x + 10.0, y + 12.0
    cw, ch = w - 20.0, h - 24.0

    # -- header row (20px): title + iface left; UP/DN badges right
    hdr_cy = content_y + 9.0
    svg.text_cy(content_x + 2.0, hdr_cy, "NETWORK", size=11.0, weight=700,
                fill=T2, letter_spacing=1.5)
    tw = measure("NETWORK", 11.0, bold=True, letter_spacing=1.5)
    svg.text_cy(content_x + 2.0 + tw + 10.0, hdr_cy, "eth0", size=11.0,
                fill=T3)

    # right badge group: [arrow][UP][rate]  gap  [arrow][DN][rate]
    up_rate, dn_rate = "829 kB/s", "3.34 MB/s"
    bw = 8.0 + 4.0 + measure("UP", 10.0, bold=True, letter_spacing=1.0) \
        + 6.0 + measure(up_rate, 13.0)
    dw = 8.0 + 4.0 + measure("DN", 10.0, bold=True, letter_spacing=1.0) \
        + 6.0 + measure(dn_rate, 13.0)
    total = bw + 24.0 + dw
    sx = content_x + cw - 2.0 - total
    svg.path(f"M {f(sx)} {f(hdr_cy + 3)} L {f(sx + 4)} {f(hdr_cy - 3)} "
             f"L {f(sx + 8)} {f(hdr_cy + 3)}", stroke=T1, width=1.5)
    svg.text_cy(sx + 12.0, hdr_cy, "UP", size=10.0, weight=700, fill=T3,
                letter_spacing=1.0)
    svg.text_cy(sx + 12.0 + measure("UP", 10.0, bold=True,
                                    letter_spacing=1.0) + 6.0,
                hdr_cy, up_rate, size=13.0, fill=T0)
    dx = sx + bw + 24.0
    svg.path(f"M {f(dx)} {f(hdr_cy - 3)} L {f(dx + 4)} {f(hdr_cy + 3)} "
             f"L {f(dx + 8)} {f(hdr_cy - 3)}", stroke=T1, width=1.5)
    svg.text_cy(dx + 12.0, hdr_cy, "DN", size=10.0, weight=700, fill=T3,
                letter_spacing=1.0)
    svg.text_cy(dx + 12.0 + measure("DN", 10.0, bold=True,
                                    letter_spacing=1.0) + 6.0,
                hdr_cy, dn_rate, size=13.0, fill=T0)

    # -- lanes: up on top, hairline, down below; 15 guide rows per lane
    lane_top = content_y + 24.0
    lane_h = (ch - 24.0 - 8.0) / 2.0
    hair_y = lane_top + lane_h + 4.0
    svg.line(content_x, hair_y, content_x + cw, hair_y, T4)
    n_cols = int((cw - 6.0) // 6.0)

    for lane, reverse, dot_color in ((0, True, T0), (1, False, T1)):
        base = lane_top + lane * (lane_h + 8.0)
        eff = lane_h - 10.0

        def lane_y(b, i, rev=reverse, e=eff, bs=base):
            return bs + e * (i + 1) / 16.0 + (0.0 if rev else 10.0)

        for i in range(15):
            gy = lane_y(base, i)
            seg = cw / 10.0
            gap = cw / 80.0
            d = []
            for j in range(10):
                x1 = content_x + seg * j + gap
                x2 = content_x + seg * (j + 1) - gap
                d.append(f"M {f(x1)} {f(gy)} L {f(x2)} {f(gy)}")
            svg.path(" ".join(d), stroke=LANE, width=1.0)
        # legend ticks: major every 4th, hanging toward the hairline
        for i in range(1, 40):
            tx = content_x + cw * i / 40.0
            primary = i % 4 == 0
            if reverse:
                if primary:
                    svg.line(tx, base + eff + 4.0, tx, base + eff + 10.0, T4)
                else:
                    svg.line(tx, base + eff + 9.0, tx, base + eff + 10.0, T4)
            else:
                if primary:
                    svg.line(tx, base + 10.0, tx, base + 16.0, T4)
                else:
                    svg.line(tx, base + 10.0, tx, base + 11.0, T4)
        # dot columns: UP fills from the lane bottom up, DN from top down
        # (denser norms than v1 so the lanes read as living fields)
        up_norm, dn_norm = 0.42, 0.55
        for c in range(n_cols):
            px = content_x + 3.0 + 6.0 * c
            if reverse:
                v = up_norm * (0.7 + 0.6 * _wave(c, 11))
                n = max(0, min(15, round(v * 15)))
                for j in range(n):
                    svg.circle(px, lane_y(base, 14 - j), 2.0, fill=dot_color)
            else:
                v = dn_norm * (0.7 + 0.6 * _wave(c, 47))
                n = max(0, min(15, round(v * 15)))
                for j in range(n):
                    svg.circle(px, lane_y(base, j), 2.0, fill=dot_color)


# ------------------------------------------------------- ping / web ---------
def draw_pingweb(svg, x, y, w, h):
    """Refreshed status badges: the solid red hexagon mass becomes a 2px
    outline hexagon (ERROR only in the failing state, T2 otherwise); the
    latency/ERR readout stays T0 inside. Titles step to the T2 grammar."""
    compact = h <= 200
    div_x = x + w / 2.0
    svg.line(div_x, y + 12.0, div_x, y + h - 12.0, T4)

    title_cy = y + (39.0 if compact else 60.0)
    hex_cy = y + h * 0.64
    hex_r = 34.0 if compact else 40.0
    for center_x, title, target, label, is_err in (
        (x + w * 0.267, "PING", "8.8.8.8", "ERR", True),
        (x + w * 0.733, "WEB", "google.com", "53", False),
    ):
        svg.text_cy(center_x, title_cy, title, size=11.0, weight=700,
                    fill=T2, anchor="middle", letter_spacing=1.5)
        svg.text_cy(center_x, title_cy + 19.0, target, size=11.0, fill=T3,
                    anchor="middle")
        svg.path(hex_path(center_x, hex_cy, hex_r), stroke=ERROR if is_err
                 else T2, width=2.0)
        svg.text_cy(center_x, hex_cy, label, size=15.0, weight=700 if is_err
                    else 500, fill=T0, anchor="middle")


# ------------------------------------------------------------ processes -----
PROC_ROWS = [
    ("cargo", "88.00", "320 MiB"),
    ("ott-ui", "31.25", "148 MiB"),
    ("chrome", "28.50", "1.01 GiB"),
    ("rust-analyzer", "24.50", "512 MiB"),
    ("node", "15.50", "275 MiB"),
    ("electron", "9.75", "386 MiB"),
    ("Xorg", "2.30", "96 MiB"),
    ("python3", "1.85", "210 MiB"),
    ("systemd", "0.60", "42 MiB"),
    ("pulseaudio", "0.45", "58 MiB"),
    ("docker", "0.30", "145 MiB"),
    ("rtkit", "0.10", "12 MiB"),
]


def draw_processes(svg, x, y, w, h, n_rows, pitch):
    """Refreshed ledger: T2 title grammar, micro column keys, T0 names /
    T1 values, T4 hairlines; the row count fills the panel (the current
    build left a void under 5 rows and clipped a row on ultrawide)."""
    rows = PROC_ROWS[:n_rows]
    hdr_cy = y + 16.0
    svg.text_cy(x + 16.0, hdr_cy, "PROCESS", size=11.0, weight=700, fill=T2,
                letter_spacing=1.5)
    tw = measure("PROCESS", 11.0, bold=True, letter_spacing=1.5)
    cx0 = x + 16.0 + tw + 8.0
    svg.path(f"M {f(cx0)} {f(hdr_cy - 2)} L {f(cx0 + 6)} {f(hdr_cy - 2)} "
             f"L {f(cx0 + 3)} {f(hdr_cy + 2)} Z", fill=T3)
    mem_right = x + w - 14.0
    cpu_right = x + w - 99.0 if w <= 300 else x + w - 140.0
    svg.text_cy(cpu_right, hdr_cy, "CPU", size=10.0, weight=700, fill=T3,
                anchor="end", letter_spacing=1.0)
    svg.text_cy(mem_right, hdr_cy, "MEM", size=10.0, weight=700, fill=T3,
                anchor="end", letter_spacing=1.0)
    top0 = y + 30.0
    svg.line(x + 10.0, top0, x + w - 10.0, top0, T4)
    for k, (name, cpu, mem) in enumerate(rows):
        top = top0 + k * pitch
        cy = top + pitch / 2.0
        svg.text_cy(x + 16.0, cy, name, size=13.0, fill=T0)
        svg.text_cy(cpu_right, cy, cpu, size=13.0, fill=T1, anchor="end")
        svg.text_cy(mem_right, cy, mem, size=13.0, fill=T1, anchor="end")
        if k < len(rows) - 1:
            svg.line(x + 10.0, top + pitch, x + w - 10.0, top + pitch, T4)


# ---------------------------------------------------------------- disk ------
DISK_ROWS = [
    ("sdb2", 93.9, "93.9%", "1.8 TB", "fuseblk"),
    ("sda", 12.4, "12.4%", "931.5 GB", "ext4"),
    ("nvme0n1p6", 64.1, "64.1%", "745.6 GB", "ext4"),
]


def draw_disk(svg, x, y, w, h):
    """Refreshed disk ledger with a 56x4 inline usage bar per row (T4
    track; T0 fill, ERROR fill at >=90% — the only place red reappears in
    the list zone). One hairline replaces the old #AAA rule."""
    hdr_cy = y + 17.0
    svg.text_cy(x + 4.0, hdr_cy, "DISK", size=11.0, weight=700, fill=T2,
                letter_spacing=1.5)
    usage_right = x + w - 210.0
    cap_right = x + w - 100.0
    type_right = x + w - 10.0
    for rx, t in ((usage_right, "USAGE"), (cap_right, "CAPACITY"),
                  (type_right, "TYPE")):
        svg.text_cy(rx, hdr_cy, t, size=10.0, weight=700, fill=T3,
                    anchor="end", letter_spacing=1.0)
    svg.line(x, y + 30.0, x + w, y + 30.0, T4)
    top0 = y + 30.0
    pitch = 35.0
    for k, (name, usage, pct, cap, ftype) in enumerate(DISK_ROWS):
        top = top0 + k * pitch
        cy = top + pitch / 2.0
        svg.text_cy(x + 4.0, cy, name, size=13.0, fill=T0)
        # inline usage bar: track T4, fill T0 (ERROR at >=90%); the bar
        # clears the right-aligned percent text by 10px (measured)
        pw = measure(pct, 13.0)
        bar_x = usage_right - pw - 10.0 - 56.0
        svg.rect(bar_x, cy - 2.0, 56.0, 4.0, T4)
        fill_w = 56.0 * usage / 100.0
        svg.rect(bar_x, cy - 2.0, fill_w, 4.0, ERROR if usage >= 90.0 else T0)
        svg.text_cy(usage_right, cy, pct, size=13.0, fill=T1, anchor="end")
        svg.text_cy(cap_right, cy, cap, size=13.0, fill=T1, anchor="end")
        svg.text_cy(type_right, cy, ftype, size=13.0, fill=T3, anchor="end")
        if k < len(DISK_ROWS) - 1:
            svg.line(x, top + pitch, x + w, top + pitch, T4)


# ---------------------------------------------------------------- main ------
def build_standard():
    svg = Svg(1440, 900)
    draw_lattice(svg, 1440, 900)
    draw_cpu_dial(svg, 45, 25, 300)
    draw_memory(svg, 395, 25, 1000, 300)
    draw_network(svg, 45, 375, 700, 300)
    draw_pingweb(svg, 795, 425, 300, 200)
    draw_processes(svg, 1145, 375, 250, 500, 12, 35.0)
    draw_disk(svg, 45, 725, 1050, 150)
    return svg.write("design_refresh_standard.svg")


def build_ultrawide():
    svg = Svg(2400, 600)
    draw_lattice(svg, 2400, 600)
    draw_cpu_dial(svg, 25, 25, 550)
    draw_memory(svg, 625, 25, 850, 550)
    draw_network(svg, 1525, 25, 500, 350)
    draw_pingweb(svg, 2075, 25, 300, 350)
    draw_processes(svg, 1525, 425, 850, 150, 4, 30.0)
    return svg.write("design_refresh_ultrawide.svg")


if __name__ == "__main__":
    p1 = build_standard()
    p2 = build_ultrawide()
    print("wrote", p1)
    print("wrote", p2)
    print(f"snapshot[59]: overall={LAST['overall']:.3f} "
          f"speed={LAST['speed']:.3f}")
