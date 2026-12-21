"""Generate the aspect-ratio comparison sheet SVG from layout_sim.

Usage: python3 generate_matrix.py   (writes aspect_ratios_matrix.svg)
Render: rsvg-convert -w 2240 -h 2080 aspect_ratios_matrix.svg -o aspect_ratios_matrix.png
"""

import math

from layout_sim import compute_layout, rect_size, utilization

SHEET_W, SHEET_H = 2240, 2160
BG = "#141414"
CARD = "#1e1e1e"
VIEW = "#242424"
DOT = "#4d4d4d"
FRAME = "#666666"
PRIMARY = "#ffffff"
DIM = "#999999"
FAINT = "#777777"
HAIRLINE = "#333333"
ERROR = "#c40606"

FONT = "Exo, sans-serif"

PANEL_FILL = {
    "Cpu": 0.85,
    "Memory": 0.45,
    "Network": 0.30,
    "PingWeb": 0.30,
    "Processes": 0.18,
    "Disk": 0.18,
    "Gpu": 0.65,
}
PANEL_LABEL = {
    "Cpu": "CPU",
    "Memory": "Memory",
    "Network": "Net",
    "PingWeb": "Ping/Web",
    "Processes": "Processes",
    "Disk": "Disk",
    "Gpu": "GPU",
}
EXPECTED = {
    "Standard": ["Cpu", "Memory", "Network", "PingWeb", "Processes", "Disk"],
    "UltraWide": ["Cpu", "Memory", "Network", "PingWeb", "Processes"],
}

RESOLUTIONS = [
    (1280, 720, ""),
    (1440, 900, "SPEC §4.2 reference"),
    (1920, 1080, ""),
    (2560, 1440, ""),
    (3440, 1440, "21:9 — still ≤3:1, so Standard!"),
    (2400, 600, "SPEC §4.3 reference (4:1)"),
    (1024, 768, "4:3 legacy"),
    (900, 1400, "portrait rotation"),
    (1800, 1600, "tall window"),
]


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def fmt_ratio(w, h):
    g = math.gcd(w, h)
    return f"{w // g}:{h // g}" if g else f"{w / h:.2f}:1"


def card_svg(x, y, w_res, h_res, note):
    L = compute_layout(w_res, h_res)
    mode = L["mode"]
    gw, gh = L["grid_cells"]
    rects = dict(L["rects"])
    placed = [p for p, _ in L["rects"]]
    hidden = [p for p in EXPECTED[mode] if p not in placed]
    util = utilization(w_res, h_res, L["rects"])

    parts = []
    # card frame + title
    parts.append(
        f'<rect x="{x}" y="{y}" width="680" height="560" rx="8" fill="{CARD}" stroke="{HAIRLINE}"/>'
    )
    parts.append(
        f'<text x="{x + 20}" y="{y + 36}" font-family="{FONT}" font-size="24" '
        f'font-weight="600" fill="{PRIMARY}">{w_res} × {h_res}</text>'
    )
    badge_fill = PRIMARY if mode == "UltraWide" else "none"
    badge_stroke = PRIMARY
    badge_text = VIEW if mode == "UltraWide" else DIM
    bw = 108 if mode == "UltraWide" else 92
    parts.append(
        f'<rect x="{x + 660 - bw}" y="{y + 18}" width="{bw}" height="24" rx="12" '
        f'fill="{badge_fill}" stroke="{badge_stroke}" stroke-width="1"/>'
    )
    parts.append(
        f'<text x="{x + 660 - bw / 2}" y="{y + 35}" font-family="{FONT}" font-size="12" '
        f'font-weight="600" fill="{badge_text}" text-anchor="middle">{mode.upper()}</text>'
    )
    parts.append(
        f'<text x="{x + 20}" y="{y + 56}" font-family="{FONT}" font-size="13" '
        f'fill="{FAINT}">ratio {fmt_ratio(w_res, h_res)} · grid {gw}×{gh} cells</text>'
    )

    # thumbnail
    tx, ty, tw, th = x + 20, y + 70, 640, 340
    s = min(tw / w_res, th / h_res)
    vw, vh = w_res * s, h_res * s
    ox, oy = tx + (tw - vw) / 2, ty + (th - vh) / 2
    parts.append(
        f'<rect x="{ox:.1f}" y="{oy:.1f}" width="{vw:.1f}" height="{vh:.1f}" '
        f'fill="{VIEW}" stroke="{FRAME}" stroke-width="1"/>'
    )
    # lattice dots
    mx = ((w_res - 50) % 50) / 2 if w_res >= 50 else 0
    my = ((h_res - 50) % 50) / 2 if h_res >= 50 else 0
    p = 0
    while 25 + mx + 50 * p <= w_res - 25 + 1e-6:
        q = 0
        while 25 + my + 50 * q <= h_res - 25 + 1e-6:
            parts.append(
                f'<circle cx="{ox + (25 + mx + 50 * p) * s:.1f}" '
                f'cy="{oy + (25 + my + 50 * q) * s:.1f}" r="1.4" fill="{DOT}"/>'
            )
            q += 1
        p += 1
    # panel rects
    for panel, r in L["rects"]:
        px, py = ox + r[0] * s, oy + r[1] * s
        pw, ph = (r[2] - r[0]) * s, (r[3] - r[1]) * s
        op = PANEL_FILL[panel]
        parts.append(
            f'<rect x="{px:.1f}" y="{py:.1f}" width="{pw:.1f}" height="{ph:.1f}" '
            f'fill="{PRIMARY}" fill-opacity="{op}" stroke="{PRIMARY}" '
            f'stroke-opacity="0.9" stroke-width="1"/>'
        )
        if pw >= 64 and ph >= 20:
            dark = op > 0.5
            color = VIEW if dark else PRIMARY
            cw = r[2] - r[0]
            ch = r[3] - r[1]
            cells = f"{cw // 50:g}×{ch // 50:g}"
            label = PANEL_LABEL[panel]
            if pw >= 130 and ph >= 34:
                parts.append(
                    f'<text x="{px + pw / 2:.1f}" y="{py + ph / 2 - 2:.1f}" '
                    f'font-family="{FONT}" font-size="13" font-weight="600" '
                    f'fill="{color}" text-anchor="middle">{esc(label)}</text>'
                )
                parts.append(
                    f'<text x="{px + pw / 2:.1f}" y="{py + ph / 2 + 13:.1f}" '
                    f'font-family="{FONT}" font-size="11" fill="{color}" '
                    f'fill-opacity="0.75" text-anchor="middle">{cells}</text>'
                )
            else:
                parts.append(
                    f'<text x="{px + pw / 2:.1f}" y="{py + ph / 2 + 4:.1f}" '
                    f'font-family="{FONT}" font-size="11" font-weight="600" '
                    f'fill="{color}" text-anchor="middle">{esc(label)}</text>'
                )

    # metadata rows
    my0 = ty + th + 26
    cpu_cells = int(rect_size(rects["Cpu"])[0]) // 50 if "Cpu" in rects else 0
    parts.append(
        f'<text x="{x + 20}" y="{my0}" font-family="{FONT}" font-size="14" '
        f'fill="{PRIMARY}">CPU {cpu_cells}×{cpu_cells} cells · '
        f"{len(placed)}/{len(EXPECTED[mode])} panels placed</text>"
    )
    # utilization bar
    bar_y = my0 + 12
    parts.append(
        f'<text x="{x + 20}" y="{bar_y + 14}" font-family="{FONT}" '
        f'font-size="13" fill="{DIM}">utilization</text>'
    )
    parts.append(
        f'<rect x="{x + 120}" y="{bar_y + 4}" width="400" height="10" rx="5" fill="{HAIRLINE}"/>'
    )
    parts.append(
        f'<rect x="{x + 120}" y="{bar_y + 4}" width="{400 * util:.1f}" height="10" '
        f'rx="5" fill="{PRIMARY}"/>'
    )
    parts.append(
        f'<text x="{x + 532}" y="{bar_y + 14}" font-family="{FONT}" font-size="13" '
        f'fill="{PRIMARY}">{util * 100:.1f}%</text>'
    )
    # hidden / note row
    ny = bar_y + 40
    if hidden:
        parts.append(
            f'<text x="{x + 20}" y="{ny}" font-family="{FONT}" font-size="13" '
            f'fill="{ERROR}">hidden by v1 minimums: '
            f"{', '.join(PANEL_LABEL[h] for h in hidden)}</text>"
        )
    else:
        parts.append(
            f'<text x="{x + 20}" y="{ny}" font-family="{FONT}" font-size="13" '
            f'fill="{FAINT}">all expected panels placed</text>'
        )
    if note:
        parts.append(
            f'<text x="{x + 20}" y="{ny + 22}" font-family="{FONT}" font-size="13" '
            f'font-style="italic" fill="{DIM}">{esc(note)}</text>'
        )
    return "\n".join(parts), (mode, gw, gh, cpu_cells, len(placed), len(EXPECTED[mode]), hidden, util)


def legend_svg(x, y):
    parts = []
    names = list(PANEL_LABEL.values())
    panels = list(PANEL_FILL.keys())
    cx = x
    parts.append(
        f'<text x="{x}" y="{y - 8}" font-family="{FONT}" font-size="13" '
        f'font-weight="600" fill="{DIM}">LEGEND</text>'
    )
    for panel, name in zip(panels, names):
        op = PANEL_FILL[panel]
        parts.append(
            f'<rect x="{cx}" y="{y}" width="16" height="16" fill="{PRIMARY}" '
            f'fill-opacity="{op}" stroke="{PRIMARY}" stroke-opacity="0.9"/>'
        )
        parts.append(
            f'<text x="{cx + 24}" y="{y + 13}" font-family="{FONT}" font-size="13" '
            f'fill="{DIM}">{esc(name)}</text>'
        )
        cx += 24 + 8 * len(name) + 46
    parts.append(
        f'<text x="{cx + 20}" y="{y + 13}" font-family="{FONT}" font-size="13" '
        f'fill="{FAINT}">•  = 50px lattice point · bars = panel share of viewport area</text>'
    )
    return "\n".join(parts)


def main():
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{SHEET_W}" height="{SHEET_H}" '
        f'viewBox="0 0 {SHEET_W} {SHEET_H}">',
        f'<rect width="{SHEET_W}" height="{SHEET_H}" fill="{BG}"/>',
        f'<text x="60" y="88" font-family="{FONT}" font-size="40" font-weight="600" '
        f'fill="{PRIMARY}">Over-the-Top v2 — Dot-Lattice Aspect Ratio Audit</text>',
        f'<text x="60" y="122" font-family="{FONT}" font-size="17" fill="{DIM}">'
        "layout_sim replica of ott-ui/src/layout/mod.rs (v1 points.ts + engine/default.tsx + "
        "engine/row.tsx) across 9 viewport shapes</text>",
    ]
    xs = [60, 60 + 680 + 40, 60 + 2 * (680 + 40)]
    ys = [170, 170 + 560 + 36, 170 + 2 * (560 + 36)]
    results = []
    for i, (w, h, note) in enumerate(RESOLUTIONS):
        col, row = i % 3, i // 3
        svg, info = card_svg(xs[col], ys[row], w, h, note)
        out.append(svg)
        results.append((w, h, info))

    out.append(legend_svg(60, ys[2] + 560 + 46))
    findings = [
        "UltraWide (single-row row engine) triggers only above 3:1 — 3440×1440 (2.39:1) stays Standard; 2400×600 (4:1) is the only UltraWide here.",
        "Hiding rules bite at common sizes: 1280×720 loses Processes+Disk, 1024×768 loses PingWeb+Disk, 900×1400 loses PingWeb+Processes — each strands 2–3 empty lattice columns beside the Net band.",
        "CPU dial caps at 6 cells (300px) unless it is &lt;30% of grid height, where it raises — 2560×1440 &amp; 3440×1440 raise to 9 cells, 1800×1600 to 10.",
        "Utilization spans 66.7% (1280×720) to 85.2% (1800×1600); SPEC §4.3 still documents a CPU+Memory-only 2400×600 row while the Rust engine places 5 panels — see REPORT.md.",
    ]
    fy = ys[2] + 560 + 96
    for line in findings:
        out.append(
            f'<text x="60" y="{fy}" font-family="{FONT}" font-size="15" fill="{DIM}">▸ '
            f"{line}</text>"
        )
        fy += 26
    out.append("</svg>")

    with open("aspect_ratios_matrix.svg", "w") as f:
        f.write("\n".join(out))

    # stdout summary for the report
    for w, h, (mode, gw, gh, cpu, placed, total, hidden, util) in results:
        print(
            f"{w}×{h}: {mode} grid {gw}×{gh} cpu {cpu} placed {placed}/{total} "
            f"util {util * 100:.1f}% hidden: {', '.join(hidden) or '—'}"
        )


if __name__ == "__main__":
    main()
