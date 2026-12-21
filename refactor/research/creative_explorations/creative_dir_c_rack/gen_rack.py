#!/usr/bin/env python3
"""C6 — "Modular Hardware Rack / Telemetry Console" sheet generator.

Renders two SVG sheets (1440x900 standard, 2400x600 ultrawide) that reimagine
Over-the-Top as a precision studio/lab instrument rack: horizontal module
rails with rack ears + screws, engraved label plates, tactile LED-bar /
segmented meters, vent slots, and one restrained brass-amber technical accent
alongside the #c40606 alert red on the dark #242424 dot lattice.

Non-negotiables held:
  * precision-instrument density (never a generic card grid)
  * CPU dial ring contrast as-is (full-brightness history tick ring)
  * dense vertical-column network dotflow (TX/RX scopes, column guides)
  * crisp 2.5px stroked Ping/Web hexagons (red ERR / white OK)
  * unclipped process names (chrome, rust-analyzer legible)
"""
import math
import random

# ---------------------------------------------------------------- tokens ----
BG      = "#242424"   # chassis / lattice background (v1 $background)
DOT     = "#3a3a3a"   # lattice dots (between #242424 and #444 secondary)
FRAME   = "#3a3a3a"   # chassis frame hairline
HAIR    = "#333333"   # module frame hairlines / guides (v1 $secondary-ish)
EAR     = "#2a2a2a"   # rack ear plates (slightly raised)
SCREW   = "#303030"
SCREW_S = "#454545"
INK     = "#e8e8e8"   # primary ink (near-white, matches v1 PRIMARY tier)
WHITE   = "#ffffff"
SUB     = "#a6a6a6"
DIM     = "#7a7a7a"
GUIDE   = "#4d4d4d"   # inactive guides (v1 GUIDE_PRIMARY)
GUIDE2  = "#2b2b2b"   # tertiary guide
RED     = "#c40606"   # alert red (v1 $error)
ACCENT  = "#d9a441"   # brass-amber technical accent (rack identity)
SEG_OFF = "#2e2e2e"   # unlit LED segment

FAM  = "Exo, sans-serif"
FAMB = "Exo, sans-serif"      # bold via font-weight 700
FAML = "Exo Light, Exo, sans-serif"
FAMM = "Exo Medium, Exo, sans-serif"


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def f(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


class Sheet:
    def __init__(self, w, h, seed=7):
        self.w, self.h = w, h
        self.p = []
        self.rnd = random.Random(seed)

    # ------------------------------------------------------------- prim ----
    def raw(self, s):
        self.p.append(s)

    def rect(self, x, y, w, h, fill="none", stroke=None, sw=1, rx=0, op=1.0):
        s = f'<rect x="{f(x)}" y="{f(y)}" width="{f(w)}" height="{f(h)}"'
        if rx:
            s += f' rx="{f(rx)}"'
        s += f' fill="{fill}"'
        if stroke:
            s += f' stroke="{stroke}" stroke-width="{f(sw)}"'
        if op != 1.0:
            s += f' opacity="{f(op)}"'
        self.p.append(s + "/>")

    def line(self, x1, y1, x2, y2, stroke, sw=1, dash=None, op=1.0):
        s = (f'<line x1="{f(x1)}" y1="{f(y1)}" x2="{f(x2)}" y2="{f(y2)}"'
             f' stroke="{stroke}" stroke-width="{f(sw)}"')
        if dash:
            s += f' stroke-dasharray="{dash}"'
        if op != 1.0:
            s += f' opacity="{f(op)}"'
        self.p.append(s + "/>")

    def circle(self, cx, cy, r, fill, stroke=None, sw=1, op=1.0):
        s = f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(r)}" fill="{fill}"'
        if stroke:
            s += f' stroke="{stroke}" stroke-width="{f(sw)}"'
        if op != 1.0:
            s += f' opacity="{f(op)}"'
        self.p.append(s + "/>")

    def text(self, x, y, s, size, fill, anchor="start", fam=FAM, weight="400",
             ls=None, op=1.0):
        a = f' letter-spacing="{f(ls)}"' if ls else ""
        o = f' opacity="{f(op)}"' if op != 1.0 else ""
        self.p.append(
            f'<text x="{f(x)}" y="{f(y)}" font-family="{fam}" font-size="{f(size)}"'
            f' font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{a}{o}>'
            f'{esc(s)}</text>')

    def path(self, d, fill="none", stroke=None, sw=1):
        s = f'<path d="{d}" fill="{fill}"'
        if stroke:
            s += f' stroke="{stroke}" stroke-width="{f(sw)}"'
        self.p.append(s + "/>")

    # ---------------------------------------------------- rack furniture ----
    def lattice(self):
        self.rect(0, 0, self.w, self.h, fill=BG)
        x = (self.w - 50) % 50 / 2 + 25
        while x < self.w:
            y = (self.h - 50) % 50 / 2 + 25
            while y < self.h:
                self.circle(x, y, 1, DOT)
                y += 50
            x += 50

    def screw(self, cx, cy):
        self.circle(cx, cy, 4.5, SCREW, SCREW_S, 1)
        a = math.radians(45)
        dx, dy = 2.6 * math.cos(a), 2.6 * math.sin(a)
        self.line(cx - dx, cy - dy, cx + dx, cy + dy, SCREW_S, 1)
        self.circle(cx, cy, 0.8, "#1d1d1d")

    def cross(self, cx, cy, r=5):
        self.line(cx - r, cy + 0.5, cx + r, cy + 0.5, GUIDE, 1)
        self.line(cx + 0.5, cy - r, cx + 0.5, cy + r, GUIDE, 1)

    def chassis(self):
        self.rect(16.5, 16.5, self.w - 32, self.h - 32, "none", FRAME, 1)
        for cx, cy in [(16, 16), (self.w - 16, 16), (16, self.h - 16),
                       (self.w - 16, self.h - 16)]:
            self.cross(cx, cy)

    def ear(self, x, y, h):
        self.rect(x + 0.5, y + 0.5, 21, h - 1, EAR, HAIR, 1)
        self.screw(x + 11, y + 13)
        self.screw(x + 11, y + h - 13)

    def plate(self, x, y, idx, name, accent=ACCENT):
        """Engraved module label plate: amber index + bold name."""
        w = 34 + len(name) * 7.6 + 14
        self.rect(x + 0.5, y + 0.5, w, 19, "#2c2c2c", HAIR, 1)
        self.rect(x + 0.5, y + 18.5, w, 1, HAIR)  # engraved underline
        self.text(x + 9, y + 14, idx, 10, accent, fam=FAMB, weight="700", ls=1)
        self.text(x + 30, y + 14, name, 10.5, INK, fam=FAMB, weight="700", ls=1.6)
        return x + w

    def module(self, x, y, w, h, idx, name):
        self.rect(x + 0.5, y + 0.5, w - 1, h - 1, "none", HAIR, 1)
        self.ear(x, y, h)
        self.ear(x + w - 22, y, h)
        self.plate(x + 32, y + 8, idx, name)
        return x + 32, y + 34, w - 64, h - 42   # content box (cx0, cy0, cw, chh)

    def vents(self, x, y, n, sw=3, gap=7, ln=14, color="#2e2e2e"):
        for i in range(n):
            self.rect(x + i * (sw + gap), y, sw, ln, color, rx=sw / 2)

    # ------------------------------------------------------- instruments ----
    def led_h(self, x, y, w, h, n, frac, on=INK, peak=None, peak_col=ACCENT):
        gap = 2
        seg = (w - gap * (n - 1)) / n
        lit = int(round(frac * n))
        for i in range(n):
            sx = x + i * (seg + gap)
            if i < lit:
                self.rect(sx, y, seg, h, on, rx=1)
            else:
                self.rect(sx + 0.5, y + 0.5, seg - 1, h - 1, "none",
                          SEG_OFF, 1, rx=1)
        if peak is not None:
            pi = min(n - 1, int(peak * n))
            self.rect(x + pi * (seg + gap), y - 3, seg, 3, peak_col)

    def led_strip(self, x, y, w, h, n, vals, on=INK, peak_col=ACCENT):
        gap = 2
        seg = (w - gap * (n - 1)) / n
        pk = max(range(n), key=lambda i: vals[i])
        for i in range(n):
            sx = x + i * (seg + gap)
            if vals[i] > 0.5:
                self.rect(sx, y, seg, h, on, rx=1)
            else:
                self.rect(sx + 0.5, y + 0.5, seg - 1, h - 1, "none", SEG_OFF,
                          1, rx=1)
        self.rect(x + pk * (seg + gap), y - 3, seg, 3, peak_col)

    def led_v(self, x, y, w, h, frac, on=INK, peak_col=ACCENT):
        gap = 2
        seg = (h - gap * 15) / 16
        lit = int(round(frac * 16))
        for i in range(16):
            sy = y + h - (i + 1) * (seg + gap) + gap
            if i < lit:
                self.rect(x, sy, w, seg, on, rx=1)
            else:
                self.rect(x + 0.5, sy + 0.5, w - 1, seg - 1, "none", SEG_OFF, 1, rx=1)

    def hexagon(self, cx, cy, r, stroke, label):
        pts = []
        for k in range(6):
            a = math.radians(60 * k - 90)
            pts.append(f"{cx + r * math.cos(a):.2f},{cy + r * math.sin(a):.2f}")
        self.path("M" + " L".join(pts) + " Z", "none", stroke, 2.5)
        # inner hairline echo (instrument bezel)
        pts2 = []
        for k in range(6):
            a = math.radians(60 * k - 90)
            pts2.append(f"{cx + (r - 7) * math.cos(a):.2f},{cy + (r - 7) * math.sin(a):.2f}")
        self.path("M" + " L".join(pts2) + " Z", "none", stroke, 1, )
        self.p[-1] = self.p[-1].replace('stroke-width="1"', 'stroke-width="1" opacity="0.35"')
        self.text(cx, cy + 5, label, 14, INK, "middle", FAMB, "700", ls=1)

    # ------------------------------------------------------------ CPU dial --
    def dial(self, cx, cy, R, core_pct=0.66):
        # outer sparse compass ticks (faint guides)
        for k in range(12):
            a = math.radians(k * 30)
            r1, r2 = 0.965 * R, 1.0 * R
            self.line(cx + r1 * math.cos(a), cy + r1 * math.sin(a),
                      cx + r2 * math.cos(a), cy + r2 * math.sin(a), GUIDE, 1)
        # HISTORY RING — full brightness, never dimmed (non-negotiable)
        for i in range(60):
            a = math.radians(i * 6 - 90)
            cardinal = i % 15 == 0
            r2 = 0.94 * R
            r1 = (0.76 if cardinal else 0.80) * R
            self.line(cx + r1 * math.cos(a), cy + r1 * math.sin(a),
                      cx + r2 * math.cos(a), cy + r2 * math.sin(a),
                      WHITE if cardinal else INK, 3 if cardinal else 2)
        # speed tick ring (76 ticks, active = white)
        n = 76
        for i in range(n):
            a = math.radians(i * (360 / n) - 90)
            r1, r2 = 0.63 * R, 0.72 * R
            c = INK if i / n <= core_pct else GUIDE
            self.line(cx + r1 * math.cos(a), cy + r1 * math.sin(a),
                      cx + r2 * math.cos(a), cy + r2 * math.sin(a), c, 1)
        # guide circle + orbit dots
        self.circle(cx, cy, 0.575 * R, "none", HAIR, 1)
        for k in range(8):
            a = math.radians(k * 45 + 22)
            self.circle(cx + 0.50 * R * math.cos(a), cy + 0.50 * R * math.sin(a),
                        1.2, GUIDE)
        for adeg in (20, 110, 200, 290):
            a = math.radians(adeg)
            self.circle(cx + 0.46 * R * math.cos(a), cy + 0.46 * R * math.sin(a),
                        1.8, RED)
        # inner white segmented arc ring (4 brackets)
        for k in range(4):
            a0 = math.radians(k * 90 + 12)
            a1 = math.radians(k * 90 + 78)
            r1, r2 = 0.40 * R, 0.50 * R
            x0, y0 = cx + r1 * math.cos(a0), cy + r1 * math.sin(a0)
            x1, y1 = cx + r2 * math.cos(a0), cy + r2 * math.sin(a0)
            x2, y2 = cx + r2 * math.cos(a1), cy + r2 * math.sin(a1)
            x3, y3 = cx + r1 * math.cos(a1), cy + r1 * math.sin(a1)
            d = (f"M{x0:.2f} {y0:.2f} L{x1:.2f} {y1:.2f} "
                 f"A{r2:.2f} {r2:.2f} 0 0 1 {x2:.2f} {y2:.2f} "
                 f"L{x3:.2f} {y3:.2f} A{r1:.2f} {r1:.2f} 0 0 0 {x0:.2f} {y0:.2f} Z")
            self.path(d, WHITE)
        # hub
        self.circle(cx, cy, 0.335 * R, BG, HAIR, 1)
        self.text(cx, cy + 4, "66", 0.40 * R, WHITE, "middle", FAML, "300")
        self.text(cx, cy + 0.17 * R, "CPU", 0.115 * R, INK, "middle", FAMB,
                  "700", ls=2)
        # index knob on history ring (lower-left, like the baseline dial)
        a = math.radians(215)
        kx, ky = cx + 0.87 * R * math.cos(a), cy + 0.87 * R * math.sin(a)
        self.rect(kx - 4, ky - 4, 8, 8, WHITE)

    # --------------------------------------------------------- dotflow -----
    def dotflow(self, x, y, w, h, seed, spike_at=0.10):
        rnd = random.Random(seed)
        # oscilloscope ruling: horizontal scanlines + vertical column guides
        yy = y + 4
        while yy < y + h:
            self.line(x + 0.5, yy + 0.5, x + w - 0.5, yy + 0.5, "#282828", 1)
            yy += 7
        xx = x + 0.5
        while xx < x + w:
            self.line(xx, y + 0.5, xx, y + h - 0.5, "#2a2a2a", 1)
            xx += 36
        # edge ticks
        xx = x
        while xx <= x + w:
            self.line(xx + 0.5, y, xx + 0.5, y + 4, GUIDE, 1)
            self.line(xx + 0.5, y + h - 4, xx + 0.5, y + h, GUIDE, 1)
            xx += 18
        # dense vertical-column dotflow
        rows = int((h - 10) / 4)
        i = 0
        px = x + 4
        while px < x + w - 3:
            t = (px - x) / w
            env = (math.exp(-((t - spike_at) ** 2) / 0.004) * 1.0 +
                   math.exp(-((t - (spike_at + 0.16)) ** 2) / 0.02) * 0.65 +
                   math.exp(-((t - (spike_at + 0.42)) ** 2) / 0.06) * 0.35 +
                   math.exp(-((t - 0.78) ** 2) / 0.05) * 0.22)
            inten = min(1.0, env + rnd.uniform(0, 0.18) + 0.08)
            if rnd.random() < 0.22 + 0.78 * inten:
                n = 1 + int(inten * 3 * rnd.random() + (1 if rnd.random() < inten else 0))
                for _ in range(min(4, n)):
                    row = rnd.randrange(rows)
                    dy = y + 6 + row * 4
                    self.circle(px, dy, 1.3, WHITE, op=0.45 + 0.55 * inten)
            px += 6
            i += 1

    # ---------------------------------------------------------- disk bay ----
    def disk_bay(self, x, y, w, h, d, hatch_id):
        self.rect(x + 0.5, y + 0.5, w - 1, h - 1, "none", HAIR, 1)
        crit = any(p[2] >= 0.90 for p in d["parts"])
        self.text(x + 10, y + 15, d["name"], 12, INK, fam=FAMM, weight="500")
        self.text(x + 10 + len(d["name"]) * 7.2 + 10, y + 15, d["meta"], 9, DIM)
        used = sum(p[1] * p[2] for p in d["parts"])
        self.text(x + w - 10, y + 15, f"{used * 100:.0f}%", 12,
                  RED if crit else INK, "end", FAMB, "700")
        if crit:
            cw = 34
            self.rect(x + w - 10 - 46 - cw, y + 5, cw, 13, "none", RED, 1)
            self.text(x + w - 10 - 46 - cw / 2, y + 15, "CRIT", 8, RED,
                      "middle", FAMB, "700", ls=1)
        # partition bar
        bx, by, bw, bh = x + 10, y + 24, w - 20, 18
        cx = bx
        for (lab, frac, pct, fst) in d["parts"]:
            pw = max(8, frac * bw)
            self.rect(cx + 0.5, by + 0.5, pw - 2, bh - 1, "none", GUIDE, 1)
            col = RED if pct >= 0.90 else INK
            self.rect(cx + 2, by + 2, (pw - 4) * pct, bh - 4, col)
            # LED segment teeth inside filled part (tactile meter texture)
            tx = cx + 2
            while tx < cx + 2 + (pw - 4) * pct:
                self.line(tx + 0.5, by + 2, tx + 0.5, by + bh - 2, "#1d1d1d", 1)
                tx += 5
            cx += pw
        uw = d["unalloc"] * bw
        if uw > 2:
            self.rect(cx + 0.5, by + 0.5, uw - 1, bh - 1, "none", GUIDE, 1)
            self.rect(cx + 1, by + 1, uw - 2, bh - 1, f"url(#{hatch_id})")
        # legend
        lx = bx
        for (lab, frac, pct, fst) in d["parts"]:
            pw = max(8, frac * bw)
            if pw >= 64:
                col = RED if pct >= 0.90 else SUB
                self.text(lx, y + 58, f"{lab} {pct * 100:.0f}%", 8.5, col,
                          fam=FAMM)
            lx += pw
        if uw >= 64:
            self.text(lx, y + 58, f"free {d['free']}", 8.5, DIM, fam=FAMM)

    # =============================================================== sheets ==
    def top_plate(self, y, h, title_sub):
        self.rect(16.5, y + 0.5, self.w - 33, h, "none", FRAME, 1)
        self.line(16.5, y + h + 0.5, self.w - 16.5, y + h + 0.5, FRAME, 1)
        ty = y + h / 2 + 5
        self.text(36, ty, "OVER·THE·TOP", 15, WHITE, fam=FAMB, weight="700", ls=2)
        self.rect(36, ty + 5, 46, 2, ACCENT)
        self.text(36 + 150, ty, title_sub, 9, SUB, fam=FAMM, ls=1.5)
        # vent slots, centered
        n = 26
        vw = n * 10 - 7
        vx = (self.w - vw) / 2
        self.vents(vx, y + h / 2 - 7, n)
        # status LEDs right
        rx = self.w - 36
        for lab, col, lit in [("SYNC", WHITE, True), ("LINK", RED, True),
                              ("PWR", ACCENT, True)]:
            rx -= 78
            self.circle(rx, y + h / 2, 3, col if lit else SEG_OFF,
                        col if lit else GUIDE, 1)
            self.text(rx + 8, y + h / 2 + 3, lab, 8, SUB, fam=FAMM, ls=1)
        self.text(rx - 96, y + h / 2 + 3, "14:32:07", 10, SUB, "start",
                  FAMM, ls=1)

    def win(self, x, y, w, h, key, val, vsize=12, accent=False):
        self.rect(x + 0.5, y + 0.5, w, h, "#202020", ACCENT if accent else HAIR, 1)
        self.text(x + 8, y + 12, key, 8, ACCENT if accent else DIM, fam=FAMB,
                  weight="700", ls=1)
        self.text(x + 8, y + h - 6, val, vsize, INK, fam=FAMM, weight="500")

    def cpu_module(self, x, y, w, h, compact=False):
        cx0, cy0, cw, chh = self.module(x, y, w, h, "01", "CPU CORE")
        right = x + w - 32
        if not compact:
            R = 98
            dcx, dcy = cx0 + R + 8, y + 8 + h / 2 + 6
            self.dial(dcx, dcy, R)
            zx = dcx + R + 18
            # per-core LED column bank
            self.text(zx, cy0 + 4, "PER-CORE LOAD", 9, ACCENT, fam=FAMB,
                      weight="700", ls=1.5)
            cores = [0.82, 0.64, 0.91, 0.45, 0.72, 0.58, 0.87, 0.39]
            bx = zx
            by = cy0 + 12
            vbh = h - 96
            for i, c in enumerate(cores):
                self.led_v(bx, by, 15, vbh, c)
                self.text(bx + 7.5, by + vbh + 12, f"C{i}", 8, DIM, "middle",
                          FAMM)
                bx += 25
            zx = bx + 20
            gx = zx
            # readout grid 3 cols x 2 rows
            colw = 140
            rows = [("LOAD 1m", "0.66"), ("TEMP", "62.0°C"), ("PROCS", "312"),
                    ("UPTIME", "14d 06:12"), ("IRQ", "3.1k/s"),
                    ("CTX", "12.4k/s")]
            for i, (k, v) in enumerate(rows):
                rx = zx + (i % 3) * (colw + 12)
                ry2 = cy0 + (i // 3) * 40
                self.win(rx, ry2, colw, 30, k, v)
            # right block: freq window + speed meter + load avg
            zx = zx + 3 * (colw + 12) + 8
            zw = right - zx
            self.win(zx, cy0, zw, 30, "FREQ", "1.97 GHz / 3.60 GHz", 11,
                     accent=True)
            sy = cy0 + 40
            self.text(zx, sy + 8, "SPEED", 8, DIM, fam=FAMB, weight="700", ls=1)
            self.led_h(zx + 48, sy, zw - 130, 10, 40, 1.97 / 3.60, peak=0.58)
            self.text(zx + zw, sy + 9, "55%", 9, SUB, "end", FAMM)
            sy += 22
            self.text(zx, sy + 8, "AVG", 8, DIM, fam=FAMB, weight="700", ls=1)
            self.led_h(zx + 48, sy, zw - 130, 10, 40, 0.66, peak=0.72)
            self.text(zx + zw, sy + 9, "0.66", 9, SUB, "end", FAMM)
            self.text(zx, sy + 26, "GOV performance · 1m 0.66 / 5m 0.62 / "
                      "15m 0.58", 8, DIM, fam=FAMM)
            # load-history band + stat chips fill the lower instrument zone
            hx, hw = gx, right - gx
            hy2 = cy0 + 104
            self.text(hx, hy2 + 10, "LOAD HISTORY · 60 MIN", 8, ACCENT,
                      fam=FAMB, weight="700", ls=1.5)
            rnd = random.Random(41)
            vals, lv = [], 0.5
            for i in range(120):
                lv = min(1.0, max(0.1, lv + rnd.uniform(-0.14, 0.14)))
                vals.append(lv)
            for i in (96, 97, 98):
                vals[i] = 0.95
            self.led_strip(hx + 158, hy2, hw - 158, 14, 120, vals)
            chips = [("SWAIT", "0.4%"), ("STEAL", "0.0%"),
                     ("SOFTIRQ", "1.2%"), ("CACHE", "24.1 MB")]
            chw = (hw - 3 * 10) / 4
            for i, (k, v) in enumerate(chips):
                self.win(hx + i * (chw + 10), hy2 + 26, chw, 26, k, v, 10)
        else:
            R = 80
            dcx, dcy = cx0 + R + 6, y + 8 + h / 2 - 2
            self.dial(dcx, dcy, R)
            zx = dcx + R + 14
            cores = [0.82, 0.64, 0.91, 0.45, 0.72, 0.58, 0.87, 0.39]
            bx = zx
            by = cy0 - 2
            vbh = h - 104
            for i, c in enumerate(cores):
                self.led_v(bx, by, 9, vbh, c)
                bx += 14
            zx = bx + 12
            zw = right - zx
            rows = [("LOAD", "0.66"), ("TEMP", "62.0°C"), ("PROCS", "312"),
                    ("UPTIME", "14d")]
            for i, (k, v) in enumerate(rows):
                self.win(zx, cy0 + i * 30, zw, 26, k, v, 10)
            self.text(dcx, dcy + R + 14, "1.97 / 3.60 GHz", 9, SUB, "middle",
                      FAMM, "500")

    def mem_module(self, x, y, w, h, tall=False):
        cx0, cy0, cw, chh = self.module(x, y, w, h, "02", "MEMORY")
        self.text(x + w - 32, y + 21, "9.01 GiB / 16.0 GiB", 10, SUB, "end",
                  FAMM, "500")
        by = cy0 + 2
        self.led_h(cx0, by, cw, 22, 64, 9.01 / 16.0, peak=0.62)
        ty = by + 34
        banks = [("BANK 0", 0.71), ("BANK 1", 0.62), ("BANK 2", 0.55),
                 ("BANK 3", 0.68)]
        bw = (cw - 3 * 10) / 4
        for i, (lab, fr) in enumerate(banks):
            bx = cx0 + i * (bw + 10)
            self.text(bx, ty, lab, 8, DIM, fam=FAMM, ls=1)
            self.led_h(bx, ty + 5, bw, 10, 24, fr, on=SUB if i % 2 == 0 else INK)
            self.text(bx + bw, ty, f"{fr * 100:.0f}%", 8, SUB, "end", FAMM)
        if tall:
            sy = ty + 26
            self.line(cx0 + 0.5, sy - 6.5, cx0 + cw - 0.5, sy - 6.5, HAIR, 1)
            self.text(cx0, sy + 8, "SWAP", 8, DIM, fam=FAMM, ls=1)
            self.led_h(cx0 + 44, sy, cw - 44 - 90, 10, 48, 0.0, on=INK)
            self.text(cx0 + cw, sy + 8, "0.0 / 8.0 GiB", 8.5, SUB, "end", FAMM)

    def net_module(self, x, y, w, h):
        cx0, cy0, cw, chh = self.module(x, y, w, h, "03", "NETWORK")
        scope_h = (chh - 28 - 8) / 2
        self.dotflow(cx0, cy0, cw, scope_h, 11, 0.08)
        by = cy0 + scope_h
        self.rect(cx0 + 0.5, by + 0.5, cw - 1, 27, "#202020", HAIR, 1)
        self.text(cx0 + 10, by + 18, "eth0", 11, SUB, fam=FAMM, weight="500")
        self.text(cx0 + 52, by + 18, "· 1000baseT", 8.5, DIM, fam=FAMM)
        rx = cx0 + cw - 10
        self.text(rx, by + 18, "DN 3.34 MB/s", 10, INK, "end", FAMM, "500")
        self.line(rx - 118.5, by + 6.5, rx - 118.5, by + 21.5, HAIR, 1)
        self.text(rx - 130, by + 18, "UP 829 kB/s", 10, INK, "end", FAMM, "500")
        self.line(rx - 240.5, by + 6.5, rx - 240.5, by + 21.5, HAIR, 1)
        self.text(rx - 252, by + 18, "TX ▸ RX  full duplex", 8.5, DIM, "end", FAMM)
        self.dotflow(cx0, by + 28, cw, scope_h, 23, 0.08)
        # scope edge tags (outside the ruling, inside the module)
        self.text(cx0 + cw - 4, cy0 + 10, "TX", 8, DIM, "end", FAMB, "700", ls=1)
        self.text(cx0 + cw - 4, by + 28 + scope_h - 6, "RX", 8, DIM, "end",
                  FAMB, "700", ls=1)

    def link_module(self, x, y, w, h, big=False):
        cx0, cy0, cw, chh = self.module(x, y, w, h, "04", "LINK STATUS")
        R = 46 if big else 40
        hy = cy0 + chh / 2 + 8
        g1 = cx0 + cw * 0.28
        g2 = cx0 + cw * 0.74
        self.text(g1, hy - R - 22, "PING", 12, INK, "middle", FAMB, "700", ls=1.5)
        self.text(g1, hy - R - 9, "8.8.8.8", 8.5, DIM, "middle", FAMM)
        self.hexagon(g1, hy, R, RED, "ERR")
        self.text(g1, hy + R + 16, "RTT 8.8 ms · loss 100%", 8.5, RED, "middle",
                  FAMM)
        self.text(g2, hy - R - 22, "WEB", 12, INK, "middle", FAMB, "700", ls=1.5)
        self.text(g2, hy - R - 9, "google.com", 8.5, DIM, "middle", FAMM)
        self.hexagon(g2, hy, R, INK, "53")
        self.text(g2, hy + R + 16, "TLS 1.3 · h2", 8.5, DIM, "middle", FAMM)
        self.line(g1 + R + 20.5, cy0 + 6.5, g1 + R + 20.5, cy0 + chh - 6.5,
                  HAIR, 1)

    def proc_module(self, x, y, w, h, tall=False):
        cx0, cy0, cw, chh = self.module(x, y, w, h, "05", "PROCESS REGISTRY")
        procs = [("cargo", 88.00, "320.0 MiB"), ("ott-ui", 31.25, "148.0 MiB"),
                 ("chrome", 28.50, "1.01 GiB"),
                 ("rust-analyzer", 24.50, "512.0 MiB"),
                 ("node", 15.50, "275.0 MiB")]
        wide = cw > 700
        name_w = 150 if not wide else 190
        cpu_w = 64
        bar_w = min(240 if wide else 120,
                    cw - name_w - cpu_w - (230 if wide else 110))
        mem_w = 90
        pid_x = cx0 + cw - 120
        state_x = cx0 + cw - 8
        hy = cy0 + 8
        self.text(cx0, hy, "NAME", 8, DIM, fam=FAMB, weight="700", ls=1)
        self.text(cx0 + name_w + cpu_w, hy, "CPU", 8, DIM, "end", FAMB, "700", ls=1)
        self.text(cx0 + name_w + cpu_w + bar_w + 14 + mem_w, hy, "MEM", 8, DIM,
                  "end", FAMB, "700", ls=1)
        if wide:
            self.text(pid_x + 56, hy, "PID", 8, DIM, "end", FAMB, "700", ls=1)
            self.text(state_x, hy, "STATE", 8, DIM, "end", FAMB, "700", ls=1)
        self.line(cx0 + 0.5, hy + 5.5, cx0 + cw - 0.5, hy + 5.5, HAIR, 1)
        pitch = 26 if tall else 22
        ry = hy + 8
        pids = ["4102", "4096", "7211", "9033", "5120"]
        states = ["run", "run", "run", "run", "sleep"]
        for i, (nm, cpu, mem) in enumerate(procs):
            self.text(cx0, ry + 11, nm, 11.5, INK, fam=FAMM, weight="500")
            self.text(cx0 + name_w + cpu_w, ry + 11, f"{cpu:.2f}", 10.5, SUB,
                      "end", FAMM)
            self.led_h(cx0 + name_w + cpu_w + 12, ry + 3, bar_w, 8,
                       int(bar_w / 6), cpu / 100, on=INK)
            self.text(cx0 + name_w + cpu_w + bar_w + 14 + mem_w, ry + 11, mem,
                      10.5, SUB, "end", FAMM)
            if wide:
                self.text(pid_x + 56, ry + 11, pids[i], 10, DIM, "end", FAMM)
                self.text(state_x, ry + 11, states[i], 10,
                          INK if states[i] == "run" else DIM, "end", FAMM)
            ry += pitch
        if tall:
            self.text(cx0, ry + 14, "F1 · detail modal   ·   sort: CPU ▾", 8.5,
                      DIM, fam=FAMM)

    def disk_module(self, x, y, w, h, hatch_id, wide=False):
        cx0, cy0, cw, chh = self.module(x, y, w, h, "06", "STORAGE BANK")
        disks = [
            dict(name="nvme0n1", meta="NVMe · 2.0 TiB", free="296 GiB",
                 parts=[("/boot", 0.02, 0.35, "ext4"), ("/", 0.36, 0.641, "ext4"),
                        ("/home", 0.44, 0.41, "ext4")], unalloc=0.18),
            dict(name="sdb", meta="HDD · 1.8 TiB", free="449 GiB",
                 parts=[("sdb1", 0.25, 0.939, "fuseblk"),
                        ("sdb2", 0.50, 0.912, "fuseblk")], unalloc=0.25),
            dict(name="sda", meta="SATA SSD · 931 GiB", free="121 GiB",
                 parts=[("sda1", 0.87, 0.57, "xfs")], unalloc=0.13),
        ]
        gap = 8
        bw = (cw - 2 * gap) / 3
        by = cy0
        bh = chh - 2
        for i, d in enumerate(disks):
            self.disk_bay(cx0 + i * (bw + gap), by, bw, bh, d, hatch_id)
        if wide:
            self.text(cx0 + cw, by + bh + 0, "", 8, DIM)

    # ============================================================== render ==
    def render(self, path):
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.w}" '
                f'height="{self.h}" viewBox="0 0 {self.w} {self.h}">')
        defs = (f'<defs><pattern id="hatch" width="6" height="6" '
                f'patternUnits="userSpaceOnUse" patternTransform="rotate(45)">'
                f'<line x1="0" y1="0" x2="0" y2="6" stroke="#3d3d3d" '
                f'stroke-width="2"/></pattern></defs>')
        self.p.insert(0, head + defs)
        self.p.append("</svg>")
        with open(path, "w") as fh:
            fh.write("\n".join(self.p))


def build_standard():
    s = Sheet(1440, 900)
    s.lattice()
    s.chassis()
    s.top_plate(16, 40, "MODULAR TELEMETRY RACK · UNIT 02 · 42U")
    s.cpu_module(16, 62, 1408, 250)
    s.mem_module(16, 318, 1408, 96)
    s.net_module(16, 420, 1408, 168)
    s.link_module(16, 594, 430, 168)
    s.proc_module(452, 594, 972, 168)
    s.disk_module(16, 768, 1408, 116, "hatch")
    s.render("standard_1440x900.svg")


def build_ultrawide():
    s = Sheet(2400, 600)
    s.lattice()
    s.chassis()
    s.top_plate(16, 36, "MODULAR TELEMETRY RACK · UNIT 02 · WIDE SHELF")
    # column A: CPU + tall MEM
    s.cpu_module(16, 58, 470, 250, compact=True)
    s.mem_module(16, 314, 470, 160, tall=True)
    # column B: wide network scope
    s.net_module(494, 58, 1322, 416)
    # column C: link + tall process registry
    s.link_module(1824, 58, 560, 170, big=True)
    s.proc_module(1824, 234, 560, 240, tall=True)
    # full-width storage bank
    s.disk_module(16, 480, 2368, 104, "hatch", wide=True)
    s.render("ultrawide_2400x600.svg")


if __name__ == "__main__":
    build_standard()
    build_ultrawide()
    print("wrote standard_1440x900.svg + ultrawide_2400x600.svg")