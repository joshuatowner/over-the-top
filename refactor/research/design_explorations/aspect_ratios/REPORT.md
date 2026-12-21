# D4 — Aspect Ratio Audit & Layout Suggestions

**Scope:** faithful replica of `refactor/poc/crates/ott-ui/src/layout/mod.rs`
(v1 `points.ts` + `engine/default.tsx` + `engine/row.tsx` math) audited across
9 viewport shapes, per `SPEC.md` §4.

**Artifacts**

| File | Purpose |
| :--- | :--- |
| `layout_sim.py` | Python replica of the lattice engine (identical constants & rules) |
| `self_check.py` | Replays every vector from `layout/tests.rs` — **all pass**, so the replica is trustworthy |
| `generate_matrix.py` | Builds the comparison sheet from the replica |
| `aspect_ratios_matrix.svg` / `.png` | Visual matrix, 2240×2160 (`rsvg-convert -w 2240 -h 2160`) |

---

## 1. Results matrix

Utilization = widget area / viewport area. "Hidden" = expected panels the
v1 conditional-hiding rules drop at that size.

| Viewport | Ratio | Mode | Grid (cells) | CPU cells | Panels | Utilization | Hidden |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| 1280×720 | 16:9 | Standard | 24×13 | 6 | 4/6 | 66.7% | **Processes, Disk** |
| 1440×900 | 8:5 | Standard | 27×17 | 6 | 6/6 | 72.7% | — |
| 1920×1080 | 16:9 | Standard | 37×20 | 6 | 6/6 | 77.8% | — |
| 2560×1440 | 16:9 | Standard | 50×27 | **9** (raised) | 6/6 | 83.8% | — |
| 3440×1440 | 43:18 | Standard | 67×27 | **9** (raised) | 6/6 | 84.6% | — |
| 2400×600 | 4:1 | **UltraWide** | 47×11 | 11 | 5/5 | 81.8% | — |
| 1024×768 | 4:3 | Standard | 19×14 | 6 | 4/6 | 69.9% | **PingWeb, Disk** |
| 900×1400 | 9:14 | Standard | 17×27 | **9** (raised) | 4/6 | 79.0% | **PingWeb, Processes** |
| 1800×1600 | 9:8 | Standard | 35×31 | **10** (raised) | 6/6 | 85.2% | — |

Key observations:

- **UltraWide triggers only above 3:1.** 3440×1440 (2.39:1, a 21:9-class
  monitor) stays in the Standard 2-D grid; 2400×600 is the only row-layout
  viewport in the sweep. The 3:1 boundary is a hard cliff (`w > h*3`), so a
  resize from 3441×1147 → 3440×1147 flips the entire dashboard topology.
- **The CPU raise rule fires often on large viewports.** `ceil(0.3·gridH)`
  grows the dial to 9 cells (450px) at 2560×1440 / 3440×1440 and 10 cells
  (500px) at 1800×1600, while the classic 1080p look is 6 cells (300px).
- **Every layout stays in bounds** (≥15px margin) and non-overlapping
  (≥40px separation) in all 9 cases — the §6.3 contract holds at audited sizes.

## 2. Exact panel rects (px, lattice-centered)

`x[a,b] y[c,d]` are pixel extents from the viewport top-left.

### 1280×720 — Standard, grid 24×13, margins (15,10)
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[40,340] y[35,335] | 300×300 |
| Memory | x[390,1240] y[35,335] | 850×300 |
| Network | x[40,740] y[385,685] | 700×300 |
| PingWeb | x[790,1090] y[435,635] | 300×200 |
| Processes / Disk | **hidden** | — |

### 1440×900 — Standard, grid 27×17, margins (20,0)
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[45,345] y[25,325] | 300×300 |
| Memory | x[395,1395] y[25,325] | 1000×300 |
| Network | x[45,745] y[375,675] | 700×300 |
| PingWeb | x[795,1095] y[425,625] | 300×200 |
| Processes | x[1145,1395] y[375,875] | 250×500 |
| Disk | x[45,1095] y[725,875] | 1050×150 |

### 1920×1080 — Standard, grid 37×20, margins (10,15)
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[35,335] y[40,340] | 300×300 |
| Memory | x[385,1885] y[40,340] | 1500×300 |
| Network | x[35,735] y[390,690] | 700×300 |
| PingWeb | x[785,1085] y[440,640] | 300×200 |
| Processes | x[1135,1885] y[390,1040] | 750×650 |
| Disk | x[35,1085] y[740,1040] | 1050×300 |

### 2560×1440 — Standard, grid 50×27, margins (5,20), CPU raised to 9
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[30,480] y[45,495] | 450×450 |
| Memory | x[530,2530] y[45,495] | 2000×450 |
| Network | x[30,730] y[545,845] | 700×300 |
| PingWeb | x[780,1080] y[595,795] | 300×200 |
| Processes | x[1130,2530] y[545,1395] | 1400×850 |
| Disk | x[30,1080] y[895,1395] | 1050×500 |

### 3440×1440 — Standard, grid 67×27, margins (20,20), CPU raised to 9
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[45,495] y[45,495] | 450×450 |
| Memory | x[545,3395] y[45,495] | 2850×450 |
| Network | x[45,745] y[545,845] | 700×300 |
| PingWeb | x[795,1095] y[595,795] | 300×200 |
| Processes | x[1145,3395] y[545,1395] | 2250×850 |
| Disk | x[45,1095] y[895,1395] | 1050×500 |

### 2400×600 — UltraWide row, grid 47×11, margins (0,0)
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[25,575] y[25,575] | 550×550 |
| Memory | x[625,1475] y[25,575] | 850×550 |
| Network | x[1525,2025] y[25,375] | 500×350 |
| PingWeb | x[2075,2375] y[25,375] | 300×350 |
| Processes | x[1525,2375] y[425,575] | 850×150 |

> Note: `SPEC.md` §4.3 documents the Phase-1 row as CPU+Memory only
> (Memory 35 cells, x[625,2375]); the shipped engine implements the full v1
> row (fixed 10-cell Net lane, 6-cell Ping column, 17×3 Processes strip),
> which shrinks Memory to 17 cells. SPEC and code disagree — reconcile one way.

### 1024×768 — Standard, grid 19×14, margins (12,9)
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[37,337] y[34,334] | 300×300 |
| Memory | x[387,987] y[34,334] | 600×300 |
| Network | x[37,737] y[384,684] | 700×300 |
| Processes | x[787,987] y[384,734] | 200×350 |
| PingWeb / Disk | **hidden** | — |

### 900×1400 (portrait) — Standard, grid 17×27, margins (0,0), CPU raised to 9
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[25,475] y[25,475] | 450×450 |
| Memory | x[525,875] y[25,475] | 350×450 |
| Network | x[25,725] y[525,825] | 700×300 |
| Disk | x[25,875] y[875,1375] | 850×500 |
| PingWeb / Processes | **hidden** | — |

### 1800×1600 (tall) — Standard, grid 35×31, margins (0,0), CPU raised to 10
| Panel | Rect | Size |
| :--- | :--- | :--- |
| CPU | x[25,525] y[25,525] | 500×500 |
| Memory | x[575,1775] y[25,525] | 1200×500 |
| Network | x[25,725] y[575,875] | 700×300 |
| PingWeb | x[775,1075] y[625,825] | 300×200 |
| Processes | x[1125,1775] y[575,1575] | 650×1000 |
| Disk | x[25,1075] y[925,1575] | 1050×650 |

## 3. Failure modes & awkward gaps

1. **1280×720 loses two whole widgets.** Net(14) + gutter + Ping(6) + gutter
   consume 22 of 24 columns, leaving 2 for Processes (min 3) → hidden; the
   Disk band height collapses to `13−(7+6+1) = −1` → hidden. A 3×6-cell dead
   zone (150×300px) sits right of Ping/Web. The most common laptop resolution
   shows a dashboard with no process list and no disk.
2. **1024×768 strands Panels.** PingWeb misses its 6-cell minimum by 2
   columns; Disk has 0 rows left. Processes survives as a narrow 200×350
   column — barely usable, and the layout reads as "unfinished".
3. **900×1400 portrait dead column.** PingWeb (2 cols left) and Processes
   (min 3) are hidden; 3×6 cells right of Net stay empty while Disk soaks up
   the bottom. Memory is squeezed to a 350×450 portrait slab beside a raised
   450px CPU — poor aspect for the block matrix.
4. **UltraWide degenerates below ~7 grid rows.** Reproduced (replica-verified,
   matches engine logic): at 2400×250 and 2400×200 the Net/Ping lane height
   `gridH − 4` reaches 0 → **zero-height rects are still emitted**; with
   `gpu_enabled` at gridH ≤ 4, Memory height `gridH − 3` also hits 0 and the
   GPU strip overlaps the degenerate Memory band. At 901×300 the row engine
   finds `memoryWidth < 1` and silently renders **CPU only**. The standard
   path guards with minimums; the row path does not.
5. **The 3:1 mode cliff is un-hysteresis-prone but jarring.** 3440×1440
   (2.39:1) gets the 2-D grid with a 57-cell Memory band and 45×17 Processes;
   users of 21:9 monitors never see the intended row layout, and crossing
   3:1 by one pixel re-arranges everything.
6. **CPU dial size drifts with aspect.** The 30%-raise produces 300px dials
   at ≤1080p but 450–500px at 1440p/tall windows; the dial is square, so on
   900×1400 it eats half the viewport width before Memory gets anything.
7. **Disk's phantom gutter (v1 quirk, preserved).** Disk width is
   `net + ping + 1` even when PingWeb is hidden, so a visible Disk is one
   gutter column wider than the blocks above it (harmless — Processes starts
   one column later — but visually ragged).

## 4. Prioritized layout algorithm improvements

| # | Priority | Change | Rationale |
| :- | :--- | :--- | :--- |
| 1 | **P0** | Guard the row engine: emit Net/Ping/Gpu/Memory only when their computed height ≥ 2 cells (or ≥1 with a warning), and never emit zero-area rects. | Fixes degenerate/overlapping strips at UltraWide heights < ~350px (failure mode 4); cheap, testable. |
| 2 | **P0** | Add a **compact standard tier** for grid widths 19–26: shrink Net to 10 cells and let PingWeb flow under it (or stack Net/Ping/Disk vertically in the left column) instead of hard-hiding at the 14-cell minimum. | Restores Processes+Disk visibility at 1280×720 and PingWeb at 1024×768 — the two worst regressions (modes 1–2). |
| 3 | **P1** | Replace the hard 3:1 cliff with a graded rule: row layout above 2.2:1 **or** when `gridW ≥ 40 && gridH ≤ 14`; keep 3:1 as fallback. Or expose `layout.mode` as a config override. | Gives 21:9 monitors (3440×1440) the intended single-row HUD; removes the one-pixel topology flip surprise. |
| 4 | **P1** | Cap the CPU dial at `min(raised, 8)` cells and clamp its *pixel* share (e.g. ≤ ⅓ of min(viewport) dimension). | Stops 450–500px dials on 1440p/tall windows (mode 6) while keeping the v1 30% floor for genuinely short grids. |
| 5 | **P2** | Fill stranded columns: when Processes is hidden but ≥2 empty columns remain beside the Net band, widen Net (or Disk) to consume them; when Disk is hidden and rows remain below Ping, grow Ping's height. | Eliminates the 3×6 dead zones (modes 1, 3) without inventing new widgets. |
| 6 | **P2** | Reconcile `SPEC.md` §4.3 with the shipped row engine (Memory 35 cells vs 17 + fixed lanes), and document the Disk phantom-gutter quirk in §4. | Spec/code drift erodes trust in the "exact proportions" contract. |
| 7 | **P3** | Portrait/tall heuristic: when `gridH > gridW`, consider swapping the top row (Memory left, CPU right) or capping Memory width at ~12 cells to restore a landscape-ish matrix. | 900×1400 currently renders a portrait Memory slab (mode 3). |

**Reproduce:** `python3 self_check.py && python3 generate_matrix.py && rsvg-convert -w 2240 -h 2160 aspect_ratios_matrix.svg -o aspect_ratios_matrix.png`
