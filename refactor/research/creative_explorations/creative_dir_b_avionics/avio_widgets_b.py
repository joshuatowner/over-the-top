#!/usr/bin/env python3
"""C5 widgets B — process ledger, CAS panel, annunciator bar, disk bank, reticle."""
from avio_lib import *
from avio_widgets_a import hex_glyph

PROC_ROWS = [("cargo", "88.00", "320.0 MiB"), ("chrome", "28.50", "1.01 GiB"),
             ("rust-analyzer", "24.50", "512.0 MiB"), ("node", "15.50", "275.0 MiB"),
             ("webstorm", "12.75", "980.0 MiB"), ("Xorg", "8.25", "180.0 MiB")]

def proc_ledger(x, y, w, pitch=32, name_sz=10):
    s = ""
    for i, (nm, c, m) in enumerate(PROC_ROWS):
        yy = y + i * pitch
        s += T(x, yy + 10, nm, name_sz, INK)
        s += T(x + w - 64, yy + 10, c, name_sz, SUB, anchor="end")
        s += T(x + w - 10, yy + 10, m, name_sz, DIM, anchor="end")
        s += L(x, yy + pitch - 6.5, x + w, yy + pitch - 6.5, stroke=ROWLN, sw=1)
    return s

CAS_ROWS = [("ERR", "PING 8.8.8.8 NO RESPONSE · 12S"),
            ("CAUT", "SDB2 CAP 91% · OFFLOAD ADVISED"),
            ("CAUT", "SDB1 CAP 94% · OFFLOAD ADVISED"),
            ("INFO", "SWAP 0.9 / 8.0 GiB · NOMINAL"),
            ("INFO", "ETH0 LINK UP · 1000M FULL"),
            ("INFO", "THERM 61 C · NOMINAL")]

def cas_rows(x, y, w, pitch=32, msg_sz=9):
    s = ""
    for i, (code, msg) in enumerate(CAS_ROWS):
        yy = y + i * pitch
        col = RED if code == "ERR" else (INK if code == "CAUT" else DIM)
        s += hex_glyph(x + 9, yy + 6, 6.5, col, 2.5)
        s += T(x + 24, yy + 9, code, 8, col, 700, ls=1.2)
        s += T(x + 24 + tw(code, 8, 1.2) + 10, yy + 9, msg, msg_sz, SUB)
    return s

def core_rows(x, y, w, h, vals):
    p = h / len(vals); s = ""
    bw = w - 26 - 34
    for i, v in enumerate(vals):
        yy = y + i * p + p / 2
        s += T(x, yy + 2.5, f"C{i+1:02d}", 7, DIM)
        s += R(x + 26.5, yy - 2.5, bw, 5, fill=WELL)
        fw = bw * v / 100.0
        s += R(x + 26.5, yy - 2.5, fw, 5, fill=(RED if v >= 85 else INK))
        for k in range(4, int(fw), 4):
            s += L(x + 26.5 + k, yy - 2.5, x + 26.5 + k, yy + 2.5, stroke=BG, sw=1)
        s += T(x + w, yy + 2.5, str(v), 7, SUB, anchor="end")
    return s

def ann_cells(cells, x, y, h, avail):
    need = [(34 if c[3] else 0) + max(tw(c[0], 7.5, 1.2), tw(c[1], 10 if c[3] else 9)) + 26 for c in cells]
    tot = sum(need); slack = max(avail - tot, 0)
    ws = [n + slack * n / tot for n in need]
    s = ""; cx = x
    for (lab, val, vcol, hstr), cw in zip(cells, ws):
        s += R(cx + 0.5, y + 0.5, cw - 1, h - 1, stroke=BEZEL, sw=1)
        if hstr:
            s += hex_glyph(cx + 20, y + h / 2, 11.5, hstr, 2.5)
            s += T(cx + 36, y + h / 2 - 3, lab, 7.5, DIM, 600, ls=1.2)
            s += T(cx + 36, y + h / 2 + 13, val, 10, vcol, 600)
        else:
            s += T(cx + 10, y + 19, lab, 7.5, DIM, 600, ls=1.2)
            s += T(cx + 10, y + h - 13, val, 9, vcol)
        cx += cw
    return s

DISKS = [("NVME0N1", "NVMe", "1.0 TB", [("P1", "/BOOT", "EXT4", 1, 38), ("P2", "/", "EXT4", 240, 64),
         ("P3", "/HOME", "EXT4", 500, 71)], 283, "SMART PASS · 0 RELOC"),
         ("SDB", "HDD", "1.8 TB", [("SDB1", "/MNT/DATA", "NTFS", 400, 94),
         ("SDB2", "/MNT/BKUP", "NTFS", 1400, 91)], 0, "SMART PASS · 0 RELOC"),
         ("SDA", "SSD", "500 GB", [("SDA1", "/SRV", "XFS", 465, 58)], 35, "SMART PASS · 0 RELOC")]

def disk_bay(x, y, w, d, mode):
    name, typ, cap, parts, unalloc, smart = d
    s = T(x, y + 12, name, 10, INK, 600, ls=1.2)
    s += T(x + tw(name, 10, 1.2) + 10, y + 12, f"{typ} · {cap}", 8, DIM)
    s += T(x + w, y + 12, "USAGE", 7.5, DIM, 600, anchor="end", ls=1)
    my, mh = y + 20, 18
    entries = [(p[0], p[3], p[4], False, p[1]) for p in parts]
    if unalloc: entries.append(("", unalloc, -1, True, ""))
    tot = sum(e[1] for e in entries); n = len(entries); av = w - 2 * (n - 1)
    px = [18 + (av - 18 * n) * e[1] / tot for e in entries]
    cx = x
    for (tag, size, pct, un, mount), pw_ in zip(entries, px):
        s += R(cx + 0.5, my + 0.5, pw_, mh, fill=WELL, stroke="#3a3a3a", sw=1)
        if un:
            s += f'<rect x="{cx+1.5:.1f}" y="{my+1.5:.1f}" width="{pw_-1:.1f}" height="{mh-1:.1f}" fill="url(#hatch)"/>'
        else:
            fw = pw_ * pct / 100.0
            s += R(cx + 1, my + 1, fw, mh - 2, fill=(RED if pct >= 90 else (INK if pct >= 70 else SUB)))
            for k in range(4, int(fw), 4):
                s += L(cx + 1 + k, my + 1, cx + 1 + k, my + mh - 1, stroke=BG, sw=1)
        if mode == "uw" and pw_ >= 64:
            lab = "UNALLOC" if un else mount
            s += T(cx + pw_ / 2, my + mh + 12, lab, 7, SUB, anchor="middle", ls=0.5)
            s += T(cx + pw_ / 2, my + mh + 22, "--" if un else f"{pct}%", 7,
                   (DIM if un else (RED if pct >= 90 else SUB)), anchor="middle")
        cx += pw_ + 2
    if mode == "std":
        yy = my + mh + 16
        for p in parts:
            s += T(x, yy, f"{p[0]} · {p[1]} · {p[2]} · {p[3]} GiB", 8.5, SUB)
            s += T(x + w, yy, f"{p[4]}%", 8.5, RED if p[4] >= 90 else SUB, anchor="end")
            yy += 18
        if unalloc:
            s += T(x, yy, f"-- UNALLOCATED · {unalloc} GiB", 8.5, DIM); yy += 18
        s += T(x, yy, smart, 8, DIM)
    return s

def reticle(x0, y0, x1, y1):
    a = 16; s = ""
    for px, py, dx, dy in [(x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1), (x1, y1, -1, -1)]:
        s += L(px, py, px + dx * a, py, stroke=BRK, sw=2)
        s += L(px, py, px, py + dy * a, stroke=BRK, sw=2)
    mx = (x0 + x1) / 2
    s += L(mx + 0.5, y0, mx + 0.5, y0 + 6, stroke=BRK, sw=1)
    s += L(mx + 0.5, y1 - 6, mx + 0.5, y1, stroke=BRK, sw=1)
    my = (y0 + y1) / 2
    s += L(x0, my + 0.5, x0 + 6, my + 0.5, stroke=BRK, sw=1)
    s += L(x1 - 6, my + 0.5, x1, my + 0.5, stroke=BRK, sw=1)
    return s
