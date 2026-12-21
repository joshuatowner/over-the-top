# REDRAW_AUDIT — Per-Frame Redraw Cost Audit (O1)

Task **O1** of the `config-and-redraw-opt` loop — report-only, no production code changed.
Measured **2026-12-21** against the current working tree of `refactor/poc/` (release build,
eframe/egui 0.38.1, wgpu 30.0.2 → Vulkan, winit 0.30.13, NVIDIA driver 620.85.02, Xorg + i3).
Builds on F1 (`refactor/loops/v2-fixes-and-profiling/PROFILE_REPORT.md`) — F1's work is cited,
not repeated. All harnesses live outside the repo (F1 precedent).

**Core question:** why did ~30 Hz of simple 2D HUD redraws take ~11% of 1 core (pre-F1/F7),
and ~3.6% at ~20 Hz (post-F7) — and where does the remaining budget go?

---

## 0. Method & harnesses

| Harness | What it measures | Location |
| :--- | :--- | :--- |
| `widget_bench` | Per-widget frame cost: production widget fns driven through a bare `egui::Context` via `run_ui` → `tessellate` (eframe's UI-thread path minus backend submit/present). Phases: A/B differential + shape census, C microbenchmarks (C0–C9 + degradation probe), D provider costs. Synthetic 490-group dataset (= F1's live host count) + real host dataset (493 groups). | `/tmp/opencode/ott-redraw-audit/widget_bench/` |
| `present_bench` | Standalone wgpu/Vulkan submit+present floor (`get_current_texture` → encode → `submit` → `present`, no egui), `PresentMode::Immediate`. | `/tmp/opencode/ott-redraw-audit/present_bench/` |
| `ott-cmp` | Trivial eframe app (BG + 50 rects + 400 dots + 1 galley) at fixed ~30 Hz via `request_repaint_after(33ms)` — built twice (wgpu vs glow backend, identical feature sets) to isolate fixed backend cost. | `/tmp/opencode/ott-cmp/` |
| F1 `framecount` + `sample.sh` | Fresh live CPU%/Hz/RSS of the real app (reused, not modified). | `/tmp/opencode/ott-prof/` |

Raw outputs: `/tmp/opencode/ott-redraw-audit/widget_bench_out{,2,3,4}.txt`,
`present_bench_out.txt`; `/tmp/opencode/ott-cmp/*.log` (+ `gdb_run.txt` backtrace);
`/tmp/opencode/ott-prof/o1_live.log` / `o1_live_cpu.csv`.

**Method caveats (measured, not assumed):**

1. **The host is not idle**: `llama-server` (the agent's own model inference) runs at ~160% CPU
   and roams the 32 logical CPUs. Benchmarks were pinned (`taskset -c 2-7`, later `-c 4,20`).
2. **Individual-rect memory emission is bimodal**: the *individual* memory-matrix frame measures
   either ~215 µs or ~380–430 µs @1280×800 depending on the run/measurement block — flipping
   randomly, in both directions, within a single run. It is **not** CPU frequency (the ALU-bound
   *batched* variant never flips: 20.7–21.2 µs across all 4 runs; processes never flips either).
   @1440×900 the standalone number is stable (~246–258 µs); the *differential* (FULL −memory)
   swings 397–681 µs with the same bimodality. All audit conclusions below are invariant to this
   variance; where it matters, ranges are given.
3. **Degradation control**: 5 back-to-back identical 100-frame blocks (memory) and 3 (processes)
   showed <±1% spread *within* a run (mem 218.0/218.6/218.1/217.7/217.5; proc 740.0/738.7/737.1)
   — no per-frame degradation / unbounded state growth in the widget or Context paths.
4. `present_bench` windows were tiled by i3 to 1914×2096 despite smaller requests; the CPU-side
   submit/present costs measured there are resolution-insensitive, but `get_current_texture`
   (105 µs) likely includes X11/i3 swapchain overhead specific to this WM.
5. The eframe stack guesses a **1.5× scale factor** on this X display ("Calculated physical
   dimensions: 1920x1200" for a 1280×800 logical window). Layout/shape counts are in logical
   points (bench-equivalent); GPU rasterization cost is 2.25× logical (not CPU).
6. `widget_bench` links the **working tree** (including the uncommitted T35 process-modal and
   related changes, last edited 2026-12-20 23:40); the live `framecount` binary was built
   23:40:55 against the same tree.

---

## 1. Headline numbers — current working tree, live + micro

**Fresh live run** (F1 `framecount` harness + `sample.sh`, release build, live mode, 1280×800,
15 s sample after 12 s settle):

| Metric | Value | F7 after (2026-12-20) |
| :--- | :--- | :--- |
| CPU (% of 1 core) | **3.9 avg (2–5)** | 3.6 avg (peak 6.9) |
| Repaint Hz | **21.0–22.0** | 18.6–22.4 |
| RSS | **~224 MB (flat)** | 220–228 MB |
| Threads | 14 | 14 |
| Main-thread split | main 3.0% + `ott-telemetry` 1.0% | main ~3% + telemetry ~0.5% |

Derived per-frame CPU: 3.9% ÷ 21.7 Hz ≈ **1.8 ms/frame** total; main thread alone ≈ **1.4 ms/frame**.
The baseline F7 established is confirmed at current HEAD — nothing regressed, nothing improved
since. **This ~1.6–1.8 ms/frame is the budget O2 must cut.**

**Per-widget frame cost** (`widget_bench`, run_ui + tessellate, mean µs; ranges = 4 runs):

| Widget / stage | @1280×800 (default window) | @1440×900 | Notes |
| :--- | :--- | :--- | :--- |
| **FULL frame** | **584–732** | **1702–1776** | 25,428 / 29,374 verts |
| — run_ui only (no tessellate) | 151–163 | 965–991 | widget emission + layout |
| — tessellate stage | **433–569 (74–78%)** | **737–785 (44–45%)** | `Context::tessellate` |
| EMPTY floor (no widgets) | 1.9–2.1 | 2.0 | run_ui plumbing is negligible |
| **processes** (490 rows) | *hidden by layout* (2.0 µs, 0 shapes) | **866–903** (real data: 946) | 52–58% of FULL @1440 |
| — 20-row slice | 39–41 | 50–51 | per-row marginal 1.5–1.8 µs |
| **memory** (1449 / 1701 cells) | 215–432 *(bimodal, caveat 2)* | 246–258 | individual `rect_filled` |
| — batched 2-mesh | **20.7–21.2** | **24.1–24.9** | 10–18× cheaper, never flips |
| **cpu dial** | 66 | 67–69 | 60 bars+72 compass+76+75 ticks/segs+wedges+dots+curved text |
| **network** | 71 | 72–73 | 303 circles + 384 lines |
| **dot_grid** (400 / 504 dots) | 25–26 | 30–33 | batched: 22.0–22.4 / 27.5–28.3 (only ~1.1×) |
| **disk** (warm) | 20–22 | 22 | cold Voronoi 0.09–0.10 ms (F7 trigger fix holds) |
| **pingweb** | 4.5 | 4.8–4.9 | hexagon badges |

**Two regimes matter** (layout-engine gated, `layout/mod.rs`):

- **@1280×800 — the app's default window: the Processes panel is hidden** (needs ≥3×3 free
  cells; panels present = Cpu, Memory, Network, PingWeb, Disk). F1's pre-fix "1×1 floor ≈ process
  list" was *UI-thread sampling/data-prep* (removed by F7 fix #2), **not** the widget's paint —
  the widget paints nothing below the threshold. In this regime **memory dominates (~60–70% of
  the frame)**.
- **@1440×900+ (and ultrawide): Processes visible = 866–1060 µs marginal = 52–60% of the frame.**
  This is where O2's virtualization pays.

---

## 2. Answer to the core question

**Why ~11% @30–44 Hz pre-fix (≈3.0 ms/frame, F1 §1):** three multipliers stacked:

1. **An always-on repaint loop.** `CpuAnims::animating()` was 100% duty by construction (v1-fidelity
   speed walk + 5 s fades), so `ui()` re-armed `request_repaint_after(33ms)` forever — 30–44 Hz
   on an idle system (F1 §2). Every per-frame cost below was paid 30–44×/s.
2. **UI-thread data prep per frame.** `sample_processes()` cached deep-clone every frame
   (0.036 ms), refresh-all 16.4 ms/3 s, `sample_network()` 1.5–1.8 ms/2 s, Voronoi drift-rebuild
   26.3 ms/5 s — all on the UI thread (F1 §3). This is the viewport-independent work that made the
   1×1 headless floor ≈ the full-scene cost.
3. **Full-scene re-tessellation.** 3–6k shapes/frame (memory 1–2k individual rects, 400–500
   individual circles, ~270 dial shapes, all 490 process rows laid out + per-char ellipsized when
   visible) re-laid-out and re-tessellated every frame; plus the ~0.15–0.45 ms backend floor (§3.5).

**Why ~3.6% @~20 Hz post-F7 (≈1.6 ms/frame):** F7 killed multiplier 1 (change-driven repaint
scheduling → 18.6–22.4 Hz; settled state schedules *zero* frames) and multiplier 2 (process
sampling moved to `ott-telemetry`; UI-side cost 0.035 ms clone → 0.00001 ms slot take; Voronoi
usage-drift 26.3 ms → 0.008 ms recolor). What remains per frame (§1 tables):

| Residual component | @1280×800 | @1440×900 |
| :--- | :--- | :--- |
| Widget paint + layout (run_ui) | 151–163 µs | 965–991 µs |
| Tessellation | 433–569 µs | 737–785 µs |
| eframe event loop + texture upload + submit/present | ~150–450 µs (§3.5) | same |
| App plumbing not in bare-Context bench (input, accesskit, poller drain, repaint scheduling) | ~200–600 µs (residual vs live 1.4 ms main-thread) | same |
| **≈ live main thread** | **~1.4 ms** | ~1.7–2.0 ms (est.) |

So the honest answer: **the 11% was never the "simple 2D HUD" being inherently expensive — it was
(always-on 30–44 Hz) × (UI-thread telemetry prep + unbatched shape emission + full 490-row list
work + backend floor). F7 removed the cadence and the prep; the remaining 3.6% is unbatched
per-frame shape emission (memory/dial/network/dots), the unvirtualized process list at ≥1440×900,
and a non-negotiable ~0.15–0.45 ms backend floor per frame.** O2 attacks the first two.

---

## 3. The five areas, measured

### 3.1 `widgets/processes.rs` — the ≥1440×900 hotspot

Isolated widget frames (`C0`/`C5`/degradation-probe; synthetic 490 rows, real-host 493 rows in
parentheses; name column 184 px @1280-rect / 39 px @1440-rect):

| Measurement | @1280-rect (395×435) | @1440 (250×500) |
| :--- | :--- | :--- |
| Full widget frame, 490 rows | 753–768 µs (861 µs real) | 868–903 µs (946 µs real) |
| 20-row slice | 39–41 µs | 50–51 µs |
| Per-row marginal cost | 1.52–1.54 µs | 1.74–1.81 µs |
| `sorted_rows()` clone + sort (490 groups) | 12.2–12.9 µs | 12.2 µs |
| `truncate()` × 490 rows (per-char `measure()`) | 135.8 µs (159.5 µs real @200 px) | 245.2 µs (160.3 µs real) |
| Single galley `measure()` | 0.105–0.108 µs | — |
| Shapes emitted (census) | — | **2951** (Text 1473, Rect 983, LineSegment 493) = 48% of the FULL frame's 6173 shapes |

The widget is **fully unvirtualized**: all 490 groups are deep-cloned, re-sorted, laid out, and
name-ellipsized (per-character `measure()`) every frame inside a clipped `ScrollArea`, although the
viewport shows only ~12–14 rows (500 px / 35 px row height). The 20-row slice proves the shape:
**~94% of the widget's cost is off-screen work**. Within the FULL @1440 frame the marginal cost is
985–1060 µs (52–60%) — larger than the isolated cost because its 1473 Text shapes also drive the
tessellation/text stages.

Note the regime split (§1): at the **default 1280×800 window the panel is hidden** and this widget
costs ~0 — virtualization pays at ≥1440×900 and ultrawide. It is still O2's top item because
(a) it is the single largest per-frame cost wherever the panel exists, (b) F1 §7.4 explicitly
scoped it as the remaining floor, and (c) the fix (visible-rows-only layout) is self-contained.

### 3.2 `widgets/memory.rs` — batchable, 10–18× win

Emits **1449 (1280×800) / 1701 (1440×900) individual `rect_filled` shapes** per frame (21-row grid,
12 px pitch), plus 2 Text shapes and 2 accesskit label nodes:

| Variant | @1280×800 | @1440×900 |
| :--- | :--- | :--- |
| Individual rects (`C6`/`ONLY`) | 215–432 µs *(bimodal — caveat 2)* | 246–258 µs |
| **Batched into 2 `epaint::Mesh`es** (free/active) | **20.7–21.2 µs** | **24.1–24.9 µs** |
| Speedup | **10–18×** | **10.5×** |

The batched variant (`Mesh::add_colored_rect`, verified rendering-identical geometry in `C6`) is
the cheapest of all measurements in this audit and never varies. The win comes from collapsing
~1.5k Shape enum allocations + per-shape tessellator callbacks into two pre-built vertex/index
buffers. Per-cell cost: ~145–150 ns (individual, stable mode) vs **~14–15 ns (batched)**.

Differential check: removing memory from FULL saves 190–410 µs @1280 and 397–681 µs @1440
(bimodal, caveat 2) — i.e. batching recovers essentially the whole widget cost in both regimes.
This applies to **both** regimes and is the highest certainty-per-effort item in the plan.

### 3.3 `widgets/dot_grid.rs` — cheap; batching is NOT the win

400 (1280×800) / 504 (1440×900) individual `circle_filled` shapes (r=1, 50 px pitch):

| Variant | @1280×800 | @1440×900 |
| :--- | :--- | :--- |
| Individual circles | 24.8–25.9 µs | 30.8–32.7 µs |
| Batched 1-mesh (pre-tessellated fans) | 22.0–22.4 µs | 27.5–28.3 µs |
| Speedup | **1.1×** | **1.1×** |

Circle tessellation is already cheap (12-segment fans, batched by the tessellator into few meshes —
the census shows the tessellator merges them: FULL @1280 has only 9 Mesh primitives total for
719 circles + 1453 rects + 545 lines + 63 paths). **Batching the dot grid is not worth doing
alone** (~3–4 µs). Its real value would be as part of a cached static layer (invalidated on
resize) — which also removes it from the per-frame tessellator entirely. Low priority.

### 3.4 `widgets/cpu/` — moderate; static guides cacheable

The composed dial (60 history bars + 72 compass ticks + 76 speed ticks + 75 speed segments +
core wedges + 12 temp dots + curved GHz label + readouts) costs **66–69 µs** standalone
(`C8`; 246 shapes: 148 LineSegment, 57 Path, 17 Text, 16 Circle, 8 Mesh), and 91–128 µs
marginal within FULL. The compass ticks, speed ticks, and guide geometry are **static per
viewport size** — a size-keyed cached mesh/texture would remove ~150 of the 246 shapes' per-frame
tessellation. Expected saving ~30–50 µs/frame. Real but second-order next to §3.1/§3.2; do it if
O2's top items land cleanly.

### 3.5 `egui_wgpu` / Vulkan / `eframe` fixed overhead vs `glow`

**Standalone wgpu floor** (`present_bench`, no egui, `PresentMode::Immediate`, 600 frames after
60 warmup, @1914×2096 tiled surface — caveat 4):

| Stage | Mean | p50 |
| :--- | :--- | :--- |
| `get_current_texture` | **104.9 µs** | 107.2 µs |
| render-pass encode + `CommandBuffer` | 4.7 µs | 4.3 µs |
| `queue.submit` | 7.2 µs | 6.8 µs |
| `queue.present` | 28.0 µs | 26.8 µs |
| **Full get→present cycle** | **144.8 µs** | 145.6 µs |

`get_current_texture` dominates (X11/i3 swapchain acquisition under the tiling WM — likely
inflated vs. a floating-window setup); encode+submit+present ≈ 40 µs is the pure driver cost.
This floor is paid **per rendered frame**, on the UI thread, and is not reducible from app code —
the only lever is rendering fewer frames (F7's scheduling; O4 continues).

**End-to-end trivial eframe app** (`ott-cmp`: BG + 50 rects + 400 dots + 1 galley @ ~30 Hz):

| Build | Hz | CPU | Derived per-frame |
| :--- | :--- | :--- | :--- |
| **wgpu** (repo's default features) | 27.9–30.4 | **1.0–1.3%** | **~0.34–0.45 ms** (event loop + scene + texture upload + submit/present) |
| **glow** (same features minus wgpu) | **1.0–1.4** | **0.0%** | *pathological — see below* |

**The glow backend is broken on this host — not a viable optimization.** The glow build renders
~1 frame/second at 0% CPU. gdb backtrace of the blocked main thread (app run under gdb as child;
`/tmp/opencode/ott-cmp/gdb_run.txt`):

```
#0/#1/#2  clock_nanosleep / nanosleep            (libc)
#3/#4     libnvidia-glcore.so.620.85.02          (driver-internal wait)
#5/#6     libGLX_nvidia.so.0
#7/#8     glutin::api::glx … Surface::swap_buffers
#9        eframe::native::glow_integration::…::run_ui_and_paint
```

i.e. `glXSwapBuffers` blocks **inside the NVIDIA proprietary GLX driver** (~1 s per swap under
this Xorg+i3+NVIDIA-620.85.02 stack), with the driver polling via `nanosleep`. Verified *not* a
feature-set confound (rebuilt glow with full `eframe/default` parity minus wgpu — identical 1 Hz),
*not* vsync-at-refresh-rate (1 Hz ≪ 60+ Hz), and *not* app logic (same `ui()` code path as the
healthy wgpu build). The wgpu/Vulkan path on the same window stack is healthy (30 Hz, §above;
F1 confirmed `libvulkan.so.1` in `/proc/<pid>/maps`). **Verdict: stay on wgpu; do not pursue a
glow fallback.** (F1 §0 already noted glow isn't compiled into the default build; this audit shows
why enabling it would be a pessimization on this hardware.)

---

## 4. Shape census & tessellation share (one FULL frame)

| | @1280×800 | @1440×900 |
| :--- | :--- | :--- |
| Total shapes | **2866** | **6173** |
| Circle | 719 (dots 400 + network 303 + cpu 16) | 823 |
| Rect | 1453 (memory 1449 + disk 3 + …) | 2688 (memory 1701 + processes 983 + …) |
| LineSegment | 545 (network 384 + cpu 148 + …) | 1038 |
| Path | 63 (cpu 57 + …) | 64 |
| Text | 77 | **1550** (processes 1473) |
| Mesh | 9 | 10 |
| Verts | 25,428 | 29,374 |
| Tessellate stage | **433–569 µs (74–78% of frame)** | **737–785 µs (44–45%)** |

Two structural facts fall out:

1. **Tessellation is the single largest stage in both regimes** — egui re-lays-out and re-tessellates
   every shape every frame (font *glyph atlas* is cached; galleys/meshes are not). Anything that
   reduces *shape count or per-shape callback work* (batching, caching, virtualization) converts
   near-directly into frame-cost savings.
2. At @1440×900 the process list alone contributes **48% of all shapes** (2951/6173) and its 1473
   Text shapes are the reason the Text census explodes — virtualization removes them from both the
   emission and tessellation stages.

## 5. Provider costs (off the UI thread since F7 — context, not per-frame budget)

| Call | Thread (post-F7) | Measured | Cadence |
| :--- | :--- | :--- | :--- |
| `sample_processes()` full refresh | `ott-telemetry` | **15.94 ms** → 491 groups | 3 s |
| `sample_processes()` cached tick | `ott-telemetry` | 0.040 ms | per poll |
| `SysinfoProvider::sample()` | `ott-telemetry` | 0.453 ms | 1 s |
| `sample_disks()` | `ott-telemetry` | 0.215 ms | 5 s |

UI-side per-frame cost of process data is now an O(1) `ProcessSlot` take (~0.00001 ms, F7 §9).
The 15.9 ms refresh shows up on the telemetry thread (live split: main 3.0% + telemetry 1.0% ✓).
**No further provider work is needed for O2** — the remaining cost is all in paint/tessellate.

---

## 6. Ranked optimization plan for O2

Ranked by expected µs saved per frame × certainty × (inverse) effort. Savings stated for the
FULL frame; live-CPU projections assume the F7 repaint schedule (~21 Hz) is unchanged.

| # | Item | Saves (frame) | Regime | Certainty / effort |
| :--- | :--- | :--- | :--- | :--- |
| **1** | **Virtualize `processes.rs`**: lay out / ellipsize / paint only `ScrollArea`-visible rows (+ header); keep sort per data-update, not per frame | **−700 to −860 µs** (866–903 → ~40–55 µs widget cost; −52–58% of FULL) | ≥1440×900 & ultrawide only | High (20-row slice proves the curve) / Medium (scroll + selection + sort-state care; zero-visual-regression gate via snapshot tests) |
| **2** | **Batch `memory.rs` into 2 `epaint::Mesh`es** (free/active, `add_colored_rect`; permutation + gradient logic unchanged) | **−190 to −410 µs** @1280; **−225 µs** @1440 (246–258 → 24–25) | **Both** (memory is 60–70% of the default-window frame) | Very high (`C6` prototype verified identical geometry, 10–18×) / **Low** |
| **3** | **Cache static CPU-dial layers** (compass ticks, speed ticks, guides — ~150 of 246 shapes) in a size-keyed mesh/texture, invalidated on resize | −30 to −50 µs | Both | Medium / Medium (cache invalidation correctness) |
| 4 | Network dotflow batching (303 circles + 384 lines → meshes) | −30 to −70 µs (untested ratio; dots suggest ≤1.5×… but 687 shapes is real tessellator work) | Both | Low-medium / Low |
| 5 | Dot-grid batching / static-layer cache | −3 to −25 µs | Both | High that batching alone ≈ nothing (1.1×) / Low |
| — | Backend floor (~145 µs submit/present + ~0.2–0.3 ms eframe plumbing) | **not reducible in app code** | — | Only lever = fewer frames (F7 done; O4 continues) |
| — | Glow backend migration | **rejected** — blocks ~1 s/swap in NVIDIA GLX driver on this host (§3.5) | — | — |

**Projected outcome** (items 1+2, the task's "top 2–4"):

- @1440×900: FULL 1702–1776 → **~850–950 µs** (−45–50%); with item 3, ~800–900 µs.
- @1280×800 (default window): FULL 584–732 → **~400–520 µs** (item 2 dominates; item 1 inert).
- Live CPU @~21 Hz with the processes panel visible: ~3.9% → **~2.2–2.7%**; default-window live
  run: ~3.9% → **~3.0–3.4%** (item 2 only). O4's cadence work multiplies whatever per-frame
  savings land.

**Explicitly out of scope for O2** (evidence-backed): provider/poller changes (§5 — already
optimal), glow (§3.5 — broken), dot-grid batching as a standalone item (1.1×), any change to the
F7 repaint schedule (O4 owns it).

**Verification notes for O2:** the repo gate (`check_file_len.sh`, fmt, clippy `-D warnings`,
`cargo test --workspace`) plus the existing snapshot/VLM checks cover visual regression; `C6`-style
A/B (individual vs batched, back-to-back) and the `widget_bench` harness in §7 are available to
quantify the win before/after. Remember the bimodality caveat when benchmarking memory (§0.2) —
always compare back-to-back in one process.

---

## 7. Reproduction notes

```bash
export PATH="$HOME/.cargo/bin:$PATH"
REPO_TARGET=/home/joshua/Documents/Projects/over-the-top/refactor/poc/target

# Widget microbenchmarks (both sizes; ~40 s; pin away from llama-server cores)
cd /tmp/opencode/ott-redraw-audit && \
  CARGO_TARGET_DIR=$REPO_TARGET cargo build --release -p widget_bench && \
  taskset -c 4,20 $REPO_TARGET/release/widget_bench            # args: [1280x800 1440x900]

# Standalone wgpu submit/present floor (~10 s; creates windows — i3 will tile them)
CARGO_TARGET_DIR=$REPO_TARGET cargo build --release -p present_bench && \
  $REPO_TARGET/release/present_bench

# Trivial-app backend comparison (wgpu healthy @~30 Hz; glow pathological @~1 Hz)
cd /tmp/opencode/ott-cmp
OTT_TITLE=OTT-CMP-WGPU ./bins/ott-cmp-wgpu      # + /tmp/opencode/ott-prof/sample.sh PID 15
OTT_LOG=trace OTT_TITLE=OTT-CMP-GLOW ./bins/ott-cmp-glow   # trace: repaint wake chain

# Fresh live numbers (F1 harnesses, reused unmodified)
cd /tmp/opencode/ott-prof && OTT_TITLE=OTT-O1-LIVE ./target/release/framecount &
./sample.sh <pid> 15 o1-live
```

Diagnosis aids used this iteration (for future loops): `/proc/<pid>/task/*/wchan` (spotted the
glow stall: `hrtimer_nanosleep` vs wgpu's `do_epoll_wait`); gdb-as-parent backtrace (yama blocks
attaching to unrelated processes: `ptrace_scope=1`); `Id::unique` is value-hashed (no per-frame
growth) — accesskit nodes are *not* a leak vector; egui 0.38 `Shape::Mesh` takes `Arc<Mesh>`;
wgpu 30 API: `CurrentSurfaceTexture` enum, `RequestAdapterOptions{compatible_surface,
apply_limit_buckets}`, `RenderPassDescriptor.multiview_mask`.

*O1 is report-only: no files under `refactor/poc/` were modified; per TASKS.md the verification
gate is scoped to O2–O4 and was not run.*

---

## 8. O2 Before/After (2026-12-21)

### 8.0 Method

- **Host WM reshapes windows ~2 s after map** (discovered during O2): a requested 1440×900 window
  settles at 508–1276×1397 logical regardless of request. All O2 live measurements therefore use
  a **forced stable geometry**: post-map `i3-msg '[title=…] floating enable, border none, resize
  set 2160 1350, move absolute position 100 100'` (2160×1350 physical = 1440×900 @ ppp 1.5),
  verified per-run from an in-app viewport log. Before and After series both use this protocol
  (`/tmp/opencode/ott-prof/o2_before2.sh` / `o2_after.sh`; 10 s settle + 15 s `sample.sh` each).
  **Unforced runs (incl. O1's 3.9% headline) are at WM-chosen sizes — do not mix protocols.**
- 20 Hz / 30 Hz regimes = `--demo` with a temp `~/.config/over-the-top/config.toml`
  `poll_interval_ms = 50` / `33` (deleted after); the demo mock list has **6 process groups**
  (`ott_core::mock_process_rows`), so §6 item 1 is inert there by construction.
- Micro = `widget_bench` (§7), pinned `taskset -c 4,20`; After = same harness rebuilt against the
  O2 tree. C6 individual-vs-batched comparisons are back-to-back in one process (bimodality-safe).

### 8.1 Live CPU% (forced 1440×900, processes panel visible, ~490 rows live)

| Regime | Before (pre-O2 tree) | After (O2) | Δ |
| :--- | :--- | :--- | :--- |
| Live, natural Hz (~22) | **5.1%** @ 21.6–22.6 Hz, RSS 231 MB | **3.4%** @ 22.0–22.4 Hz, RSS 228 MB | **−1.7 pts (−33%)** ≈ −0.8 ms/frame |
| Demo ~30 Hz (`poll 33`) | 3.2% @ 28.0–29.0 Hz, RSS 215 MB | 3.1% @ 28.9–29.1 Hz, RSS 216 MB | flat (noise) |
| Demo ~20 Hz (`poll 50`) | 2.2% @ 18.5–19.2 Hz, RSS 215 MB | 2.3% @ 18.6–19.3 Hz, RSS 214 MB | flat (noise) |

Read: −1.7 pts @ ~22 Hz ≈ **−0.8 ms/frame**, in line with the §6 item-1 projection (−700 to
−860 µs). The demo regimes are flat *by construction* (6-row mock list ⇒ virtualization inert;
the memory-batching saving, ~90–135 µs/frame of widget work, is below `top`'s 0.5-pt quantization
at 19–29 Hz) — the reliable batching measurement is the micro A/B in §8.2.

### 8.2 Micro (`widget_bench`; Before = §1/§3 ranges, After = O2 tree)

| Metric | Before | After |
| :--- | :--- | :--- |
| processes widget frame, 490 rows @1440 | 868–903 µs (real data 946) | **52.7 µs** (real 91.2) |
| processes widget frame @1280 (forced rect) | 753–768 µs (real 861) | 43.4 µs (real 83.7) |
| — 20-row slice @1440 / per-row marginal | 50–51 µs / 1.74–1.81 µs | 38.5 µs / **0.03 µs** |
| — shapes emitted @1440 (census) | 2951 (Text 1473, Rect 983, LineSeg 493) | **95** (Text 45, Rect 31, LineSeg 17) |
| memory C6 paint: individual → batched | 215–432 *(bimodal)* → 20.7–21.2 @1280; 246–258 → 24.1–24.9 @1440 | **135.0 → 20.4** @1280; **159.8 → 23.1** @1440 |
| memory widget frame (`ONLY`) | 215–432 @1280; 246–258 @1440 | **135.4** @1280; **159.7** @1440 |
| FULL frame @1280 | 584–732 µs | **320.6 µs** |
| FULL frame @1440 | 1702–1776 µs | **604.5 µs** |
| FULL shapes @1440 | 6173 | 1618 |

Both sizes beat the §6 projection (@1440 predicted ~850–950 → **604.5**; @1280 predicted
~400–520 → **320.6**): virtualization removes per-row tessellator work as well as paint, which
the 20-row-slice extrapolation under-counted.

### 8.3 Implementation & verification

- **`processes.rs` → `processes/{mod,tests}.rs`** (500-line gate): `visible_row_window()` (pure,
  unit-tested) derives the row range from `ui.clip_rect()` vs the scroll-shifted content origin;
  `ui.skip_ahead_auto_ids(first)` keeps auto-ids index-stable (the `ScrollArea::show_rows` trick);
  the full-content-height `allocate_rect` reserve is kept so the scroll range is unchanged;
  off-screen `accesskit` label nodes are skipped too (same semantics as `show_rows`).
- **`memory.rs`**: `push_cell()` replicates the `Tessellator`'s rect path through epaint's public
  `Path` API (`round_to_pixels` → `add_line_loop` → `fill`), i.e. pixel-identical by construction —
  unlike the §3.2 `add_colored_rect` prototype, the feathering AA skirt is preserved exactly.
  Cells split into free/active meshes; 8 px cells on a 12 px pitch never overlap, so the split is
  render-safe. Pinned by `batched_cells_are_tessellation_identical` (exact vertex+index equality
  vs `Context::tessellate` at ppp 1.0 and 1.5).
- **Gates**: `check_file_len.sh` (mod.rs 395 / tests.rs 156 / memory.rs 468), `fmt --check`,
  `clippy -D warnings`, `cargo test --workspace` all green — 269 tests (ott-ui lib 145 → 148:
  +equivalence, +window-math, +visible-only-paint headless census test).
- **Zero visual regressions**: all six artifact PNGs **byte-identical** to the pre-O2 md5s
  (standard `1e4e8dc6…`, ultrawide `f446da9a…`, tall `ebf21af7…`, ultrawide_gpu `16943b66…`,
  xvfb `3990a51c…`, modal `36c38632…`); VLM inspection of standard + ultrawide confirms dial,
  full memory matrix, lanes, hexes and process rows intact. The modal snapshot (clicks a process
  row) proves interaction survives virtualization.
- **§6 item 3 (CPU-dial static cache) deferred**: Medium certainty/effort, −30 to −50 µs
  second-order, and cache-invalidation risk against the zero-regression gate. Documented decision.

---

## 9. O4 — Smart frequent-update scheduling & final live re-profile (2026-12-21)

### 9.1 Design: visual-delta dirty gating for the 600ms cadence

O3 dropped the CPU poll 1s → 600ms (v1 parity). Under F7's tiers every arrival re-armed the
full stack — the 250ms ease at 33ms frames **plus** the 600ms walk at 66ms frames — whether or
not anything *visibly* changed: `EaseValue` retargets unconditionally (a stable core gets a δ=0
ease that still armed 250ms of 33ms frames), and the speed walk armed on any differing GHz
endpoints even when the boundary moved less than one of the arc's 76 quantization ticks. O4 adds
two dirty gates to `CpuAnims`' scheduling path (`widgets/cpu/mod.rs`):

1. **Ease delta gate** — the 33ms ease tier (and its end-event snap) arms only while some core
   ease has `|to − from| ≥ EASE_VISUAL_DELTA` (0.01 = 1% of the usage scale → ≤ ~0.45px of
   wedge-fill motion across the `0.4r → 0.6r` band at any dial size, inside the anti-aliased
   edge; `EaseValue::delta`).
2. **Walk tick gate** — the 66ms walk tier arms only while the walk's fraction delta
   `|Δ GHz| / max GHz ≥ 1/75` (`SPEED_TICK_FRACTION` — the arc's own quantization;
   `LinearInterpolator::delta` + the per-push `max_freq_ghz`). An unknown/invalid max stays
   conservative (tier armed, F7 behavior).
3. **Kept**: the 66ms walk FPS cap (~15 Hz, a quarter of the ease tier — F7's "cap walk FPS"),
   the 250ms fade tier (the only always-on visual motion; a 5s fade needs its 20 steps),
   event snapping, and every calm subsystem cadence (temp 1s provider-side, memory 5s,
   process 3s, disk 5s, GPU 4s — the `UpdateCadence`s are untouched).

Rendering at any `now_ms` stays a pure function of `(history, anims, now_ms)` — the gates change
only *when* live frames are requested (`repaint_delay_ms` on the poller path), never *what* a
frame draws; headless snapshots never touch scheduling → **zero visual regression by
construction** (verified §9.4). `animating()` keeps its coarse meaning; the gates layer on top.

### 9.2 Deterministic frame budget (unit-pinned)

`steady_state_frame_budget_collapses_when_nothing_visually_moves`
(`app/f7_tests.rs::simulate_repaint_frames`) walks the armed repaint chain the way the live loop
does — one poller-woken frame per sample arrival, then each `repaint_step_ms` re-arm snapped
against the next arrival — over 6s at the 600ms cadence:

| 6s scenario | Frames | ≈ Hz |
| :--- | :--- | :--- |
| stable data (constant cores + frequency) | **37** (10 arrivals + warmup ease burst + ~2/cycle fade trickle) | **6.2** |
| moving data (alternating cores 0.5↔0.8, 2.0↔3.2 GHz) | **139** (full ease+walk stack every cycle) | **23.2** |

A **3.8× cut** when nothing visibly moves; the smooth stack is kept in full when it does. The
moving case (23.2 Hz) matches the live under-load measurement below — the simulation is faithful
to the live scheduler. Companion pins: `stable_cores_do_not_arm_the_ease_tier` (δ=0 mid-window →
fade tier only, next event = first fade end; δ at the floor → 33ms tier snapped to the ease end),
`sub_tick_speed_walk_schedules_no_walk_frames` (0.01 of the arc < 1/75 → fade tier; 0.015 ≥ 1/75
→ 66ms tier snapped to completion), `unknown_max_freq_keeps_the_walk_tier_conservative`. The F7
tier test is updated: constant cores no longer arm the ease tier — the visible 2.0→3.0 GHz walk
(δ/max = 0.25) drives from the arrival instant.

### 9.3 Final live re-profile (release build, default 600ms / 100-segment config)

Protocol identical to §8.0 (forced stable 1440×900 via post-map i3 resize, verified per-run from
the in-app viewport log; 7s settle + 15s `sample.sh`; **no** config override — defaults only).
Two runs (`/tmp/opencode/ott-prof/o4_live.sh`):

| Run | CPU (avg, range) | Hz (5s windows) | RSS | Threads | Split |
| :--- | :--- | :--- | :--- | :--- | :--- |
| L1 | **3.7%** (2–6) | 24.9–26.6 | 223.5 MB flat | 14 | main 3.0% + telemetry 0.5% |
| L2 | **3.8%** (2–5) | 23.3–26.2 | 226.8 MB flat | 14 | main 2.5% + `[vkps]` 0.5% |

Baseline context (different conditions — read as bands, not deltas): F7 post **3.6%** @
18.6–22.4 Hz (1s cadence); O1 fresh **3.9%** @ 21–22 Hz (1s, unforced WM size); O2 After
**3.4%** @ 22.0–22.4 Hz (1s, forced 1440×900). O4 lands inside the historical 3.6–3.9% band
**despite 60% faster polling**: the ~22 → ~25 Hz is the 600ms cadence's legitimate
arrival+animation rate under this host's constant workload churn (llama-server inference keeps
per-core usage and frequency deltas above the visual floor on nearly every sample — exactly the
regime where the gates must *not* skip). The gates' payoff is workload-dependent and unit-pinned
(§9.2): a calm host at the same cadence runs ~6 Hz instead of ~25 Hz. RSS flat, 14 threads, and
the F7 main+telemetry thread split all hold.

`--demo` is intentionally unchanged: it re-arms at the configured poll rate *by design* (the
timed-repaint animation benchmark), so the §8.1 20/30 Hz demo regimes are untouched by O4.

### 9.4 Verification

`./scripts/check_file_len.sh` ✅ (`anim.rs` split to impl 295 + `anim/tests.rs` 222 per the
gate's own guidance; `cpu/mod.rs` 463; `f7_tests.rs` 402), `fmt --check` ✅, `clippy -D warnings`
✅, `cargo test --workspace` ✅ **279** (ott-core 103 + ott-ui lib 155, +4 O4 + snapshots 21),
`cargo build --release --workspace` ✅, ott-core UI-free (`cargo tree -p ott-core` grep → 0) ✅,
zero shell-spawning ✅. All six artifact PNGs byte-identical across the O4 test runs (standard
`b2610597…`, ultrawide `f9726c04…`, tall `503d157e…`, ultrawide_gpu `d14ae852…`, xvfb `3990a51c…`,
modal `3d7b9485…`); VLM inspection of standard + ultrawide confirms the dial (100-segment ring +
fade tail, per-core annulus, speed arc + curved label, temp orbit), memory matrix, lanes, hexes
and lists intact — monochrome + spec'd red only.
