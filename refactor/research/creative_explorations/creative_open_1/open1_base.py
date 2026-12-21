#!/usr/bin/env python3
"""C7 'Monoscope Tape' — primitives: tokens, text/rect/line helpers, defs,
tape perforation, CPU drum dial, per-core load tape."""
import math

BG = "#242424"; INK = "#FFFFFF"; SUB = "#444444"; FEAT = "#333333"
DIV = "#808080"; GP = "#4D4D4D"; GS = "#333333"; GT = "#2B2B2B"
ERR = "#c40606"; FREE = "#323232"; LAT = "#2A2A2A"; DIM = "#9A9A9A"


def esc(s):
    return str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def txt(x, y, s, size=12, fill=INK, weight=400, anchor="start", ls=None, op=None):
    a = f' text-anchor="{anchor}"' if anchor != "start" else ""
    l = f' letter-spacing="{ls}"' if ls else ""
    o = f' opacity="{op}"' if op is not None else ""
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-family="Exo" font-weight="{weight}" '
            f'font-size="{size}" fill="{fill}"{a}{l}{o}>{esc(s)}</text>')


def rect(x, y, w, h, fill="none", stroke="none", sw=1, op=None, dash=None, rx=0):
    s = f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" fill="{fill}"'
    if stroke != "none":
        s += f' stroke="{stroke}" stroke-width="{sw}"'
    if dash:
        s += f' stroke-dasharray="{dash}"'
    if op is not None:
        s += f' opacity="{op}"'
    if rx:
        s += f' rx="{rx}"'
    return s + "/>"


def line(x1, y1, x2, y2, stroke=SUB, sw=1, dash=None, op=None):
    s = (f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
         f'stroke="{stroke}" stroke-width="{sw}"')
    if dash:
        s += f' stroke-dasharray="{dash}"'
    if op is not None:
        s += f' opacity="{op}"'
    return s + "/>"


def hair(y, x1, x2):
    """Double-hairline chart separator: 1px #444 over 1px #2B2B2B."""
    return line(x1, y + 0.5, x2, y + 0.5, SUB, 1) + line(x1, y + 3.5, x2, y + 3.5, GT, 1)


def defs():
    return ('<defs>'
            f'<pattern id="lat" width="50" height="50" patternUnits="userSpaceOnUse">'
            f'<circle cx="25" cy="25" r="1" fill="{LAT}"/></pattern>'
            f'<pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse">'
            f'<path d="M0,6 L6,0" stroke="{GP}" stroke-width="1"/></pattern>'
            '</defs>')


def perf(W, H):
    """Perforated paper-tape slots down both margins."""
    s = ""
    y = 34
    while y < H - 24:
        s += rect(16, y - 5, 3, 10, fill=GT, rx=1.5)
        s += rect(W - 19, y - 5, 3, 10, fill=GT, rx=1.5)
        y += 26
    return s


def dial(cx, cy, R, label="66", ghz="1.97 GHz / 3.60 GHz", cores=None):
    """CPU drum gauge. Outer history ring stays full white contrast; grey
    every 5th tick mirrors the as-is instrument. GHz label is a horizontal
    windowed caption (no textPath)."""
    s = ""
    n = 60
    for i in range(n):
        a = 2 * math.pi * i / n - math.pi / 2
        col = GP if i % 5 == 0 else INK
        s += line(cx + math.cos(a) * (R + 3), cy + math.sin(a) * (R + 3),
                  cx + math.cos(a) * (R + 15), cy + math.sin(a) * (R + 15), col, 4)
    for i in range(72):
        a = 2 * math.pi * i / 72
        maj = i % 6 == 0
        r1 = R - 6
        r2 = r1 - (8 if maj else 4)
        s += line(cx + math.cos(a) * r1, cy + math.sin(a) * r1,
                  cx + math.cos(a) * r2, cy + math.sin(a) * r2,
                  DIV if maj else GS, 1)
    for k in range(4):
        a0 = 2 * math.pi * k / 4 + 0.18
        a1 = a0 + 2 * math.pi / 4 - 0.55
        pts = []
        for i in range(41):
            a = a0 + (a1 - a0) * i / 40
            pts.append(f"{cx + math.cos(a) * (R - 26):.1f},{cy + math.sin(a) * (R - 26):.1f}")
        s += (f'<polyline points="{" ".join(pts)}" fill="none" '
              f'stroke="{INK}" stroke-width="6"/>')
    s += (f'<circle cx="{cx}" cy="{cy}" r="{R - 40}" fill="none" stroke="{GS}" '
          f'stroke-width="1" stroke-dasharray="4 3"/>')
    if cores:
        for i, ld in enumerate(cores):
            if i == 4:
                continue  # keep the bottom arc clear for the GHz window
            a = 2 * math.pi * i / len(cores) - math.pi / 2
            col = INK if ld >= 70 else GP
            s += (f'<circle cx="{cx + math.cos(a) * (R - 52):.1f}" '
                  f'cy="{cy + math.sin(a) * (R - 52):.1f}" r="2.2" fill="{col}"/>')
    big = R * 0.62
    s += txt(cx, cy + big * 0.22, label, big, INK, 300, "middle")
    s += txt(cx, cy + big * 0.55, "CPU", 14, INK, 700, "middle", ls=3)
    wy = cy + R * 0.62
    s += rect(cx - 74, wy - 12, 148, 17, fill=BG)
    s += txt(cx, wy, ghz, 13, DIM, 400, "middle", ls=1)
    return s


def core_tape(x, y, w, cores, pitch=30):
    s = ""
    for i, ld in enumerate(cores):
        yy = y + i * pitch
        s += txt(x, yy + 8, f"c{i}", 10, DIV, 500)
        bx = x + 26
        bw = w - 26 - 44
        s += rect(bx, yy, bw, 7, fill=GT)
        s += rect(bx, yy, bw * ld / 100, 7, fill=INK)
        pk = min(99.0, ld * 1.13)
        s += line(bx + bw * pk / 100, yy - 2, bx + bw * pk / 100, yy + 9, GP, 1)
        s += txt(x + w, yy + 8, f"{ld}%", 11, DIM, 400, "end")
    return s