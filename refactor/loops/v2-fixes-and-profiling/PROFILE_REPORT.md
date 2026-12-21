# PROFILE_REPORT — Over-the-Top v2 Deep Resource Profiling Baseline (F1)

Measured on **2026-12-21** against the release build of `refactor/poc/` (task F1, report-only —
no production code was modified; all harnesses live outside the repo in `/tmp/opencode/ott-prof/`).

## 0. Host, build & method

| Item | Value |
| :--- | :--- |
| Host | AMD Ryzen 9 7950X3D (16C/32T), 63 GB RAM, NVIDIA RTX 5090 (GB202) + AMD Raphael iGPU |
| Display stack | Xorg + i3 4.25.1 (tiling), NVIDIA driver 620.85.02, no compositor |
| Build | `cargo build --release -p ott-ui`; eframe/egui **0.38.1**, sysinfo **0.40.5**, winit **0.30.13**, wgpu **30.0.2** |
| Renderer | **wgpu → Vulkan** (`libvulkan.so.1` confirmed in `/proc/<pid>/maps`). `glow` is NOT compiled in: eframe 0.38 default features include `wgpu`, exclude `glow`, and `ott-ui` enables neither explicitly (`crates/ott-ui/Cargo.toml`). A glow-vs-wgpu idle comparison is therefore not measurable on this build. |
| Window | 1280×800 (binary default, `main.rs`) |
| Tools | `/proc` 1-s sampling (utime+stime deltas, CLK_TCK=100), per-thread `stat` diffs, `nvidia-smi pmon`, `RUST_LOG=eframe=trace`, `i3-msg` window control (scratchpad ≈ minimize). `/usr/bin/time -v`, `pidstat`, `strace`, `perf` are not installed on this host. |
| Harnesses | `framecount.rs` — wraps `OverTheTopApp`, counts `ui()` invocations (= rendered frames) + in-process RSS; `microbench.rs` — provider-call timings, `CpuAnims::animating()` duty cycle, Voronoi pipeline; `sample.sh` / `focus_test.sh` / `v1_tree.sh` — /proc + i3 sequencing. |

## 1. Headline numbers — v2 live mode (healthy instances)

| Metric | Focused | Unfocused | Minimized (i3 scratchpad) | `--demo` | Headless 1×1 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| CPU (% of 1 core) | **~11.0 avg, peak 13.9** | ~5–7 steady (+16–26 spikes at 3-s process refresh / Voronoi rebuild) | **0.0–1.0** | 0–1 | ~10–12 |
| Repaint Hz (`ui()` calls/s) | **30–44** (33 ms timer floor + immediate poller/probe repaints) | 30–40 — **no unfocused throttling** | ≈0 (eframe invisible-window trickle) | **1.00** (exact) | 30–33 |
| RSS | **~284 MB** steady (277→284 MB over first minute, growth decelerating; ~223 MB baseline while frame-starved) | 284.6 MB | 284.6 MB | **209 MB** | 231 MB |
| Threads | **14** | 14 | 14 | **10** | 14 |

Thread inventory (live, 14): main/winit event loop + render, `ott-telemetry` (poller), `ott-probes`,
tokio-rt-worker / reqwest-interna / blocking-1 / async-io (probe HTTP stack), 3× Vulkan driver
(`[vkrt] Analysis`, `[vkps] Update`, `[vkcf] Analysis`), plus 4 worker threads inheriting the binary name.

**Derived per-frame CPU:** ~11% of one core at ~37 Hz ⇒ **~3.0 ms CPU/frame** (main thread ~9.5–12% ⇒ ~3 ms).
Crucially, the **headless 1×1 floor is also ~10–12% at 30 Hz (~3.5 ms/frame)** — i.e. per-frame cost is
dominated by *viewport-independent* work (the 490-group process list: full deep-clone + sort + row
layout + per-character ellipsis measuring every frame), not by the dial/matrix tessellation.

## 2. The always-on repaint loop (the primary burn)

**Measured `CpuAnims::animating()` duty cycle at the live 1 s poll cadence: 100.0%**
(304/304 and 1819/1819 frames at 33 ms resolution over 10 s and 60 s virtual windows). All three
permanent contributors are structural:

1. **Speed `LinearInterpolator`** — v1's lagged walk spans the whole poll period
   (`is_settled` only at `new_t + period`), so with 1 s polls it is unsettled for the *entire*
   interval, every interval. (Intentional v1 fidelity — F3 ties it to `poll_interval_ms`.)
2. **`hist_fades`** — each push starts a 5 s `FadeOut`; at 1 push/s, **5–6 slots are always active**.
3. **`temp_fades`** — same arithmetic over 12 slots.

Consequence: `ui()` re-arms `request_repaint_after(33ms)` on every frame, forever — the dashboard
renders at 30–44 Hz even on a completely idle system, and `animating()` can never return false in
steady state. This is the single largest CPU/GPU item and the top F7 target.

Secondary observations:
- **Unfocused ≠ idle:** measured 30–40 Hz and ~50% of focused CPU while unfocused (eframe throttles
  only *invisible/minimized* windows, never unfocused ones). The steady unfocused CPU drop
  (11→~6%) at unchanged Hz was not root-caused (X11 present pacing candidate).
- **Minimized IS idle:** i3 scratchpad (unmapped window) → **0.0–1.0% CPU**, RSS unchanged. Safe.
- **`--demo`** repaints at exactly **1.00 Hz** (`request_repaint_after(poll_interval)`, no anim
  re-arm in direct mode), 0–1% CPU, 209 MB, 10 threads (no telemetry/probe threads).
- **wgpu/Vulkan floor:** even a 1×1 viewport burns ~10–12% CPU at 30 Hz (event loop + command
  submission + per-frame logic). Per-process GPU utilization is not observable via `nvidia-smi pmon`
  for this Vulkan app (process not listed); device-wide GPU sm% during runs was 1–22% but noisy
  (a 28 GB `llama-server` workload shares the card). GPU-side idle cost: unmeasured; the constant
  30–44 Hz submit/present cadence is nonetheless continuous GPU wakeup pressure.

## 3. Telemetry refresh inventory (measured microbench, this 32-thread host)

| Call | Thread | Cadence (gated) | Measured cost | Notes |
| :--- | :--- | :--- | :--- | :--- |
| `SysinfoProvider::sample()` | poller `ott-telemetry` | 1 s | **0.459 ms avg** (×30) | ~0.05% of 1 core — cheap |
| `sample_processes()` refresh-all | **UI thread** | 3 s | **16.9 ms** (490 groups) | periodic UI hitch at 30 fps |
| `sample_processes()` cached | **UI thread** | **every frame** | 0.036 ms/frame | deep `Vec<ProcessGroup>` clone ×30 fps ≈ 1.1 ms/s alloc churn |
| `sample_network()` | UI thread | 2 s | 1.5–1.8 ms | `Networks::refresh(true)` reads all ifaces |
| `sample_disks()` | UI thread | 5 s | 0.21–0.33 ms | 11 partitions + per-mount `statvfs` |
| `sample_gpu()` | UI thread | 4 s | — | **off by default** (`gpu_enabled=false`; host has NVML GPU but config gates it) |
| ping probe | `ott-probes` | 2.5 s | — | `SurgePingProbe` (raw ICMP) w/ mock fallback; result → immediate `request_repaint()` |
| web probe | `ott-probes` | 10 s | — | real HTTPS (reqwest blocking + tokio); result → immediate `request_repaint()` |

**Voronoi disk-blob pipeline:** `DiskBlobsState::ensure_chart` caches by fingerprint
`(label, capacity, usage_percent bits)` — but `usage_percent` drifts on every 5 s disk poll, so the
full pipeline (1000 sites → Lloyd ×5 → clip → adjacency → 3-run optimizer → analyzer) reruns on the
UI thread whenever any partition's usage changes: **cold 26.6 ms / drift-rebuild 26.3 ms /
warm-unchanged 0.00003 ms** (measured). The code comment "only reruns when partitions change"
understates reality — usage drift is part of the fingerprint.

## 4. Per-frame tessellation / text budget (derived from code @1280×800)

egui re-lays-out and re-tessellates **every shape every frame** (font *glyph atlas* is cached;
galleys and meshes are not):

- Dot lattice: **400 circles** (25×16 points, 50 px pitch).
- CPU dial: **~270 shapes** (60 history bars + 72 compass ticks + 75 speed segments + 76 speed ticks
  + 32 core wedges + 12 temp dots + guides) + curved GHz label (per-glyph `TextShape`s) + readout.
- Memory matrix: rows×cols 8 px cells at 12 px pitch — order **1–2 k rects/frame**, gradient color
  recomputed per cell per frame.
- Processes: **all 490 groups** deep-cloned (`sorted_rows`), re-sorted, and fully laid out per frame
  inside a viewport-clipped `ScrollArea`; `ellipsize` re-measures the name **character-by-character**
  (`measure()` per char) for every row every frame — the dominant viewport-independent cost
  (see §1: 1×1 floor ≈ full-scene cost).
- Network dotflow: ≤ 2×⌊w/6⌋×15 dots + 40 tick lines + guides; disk: cached Voronoi cells
  (≤1000 polys) + 11 partition rows; 2 hexagon badges.

Total: order **3–6 k shapes/frame** ⇒ the measured ~3 ms/frame CPU. The fancy dial is *not* the
hotspot; the process list and the 30 Hz cadence are.

## 5. Reliability finding — intermittently frozen instances (7 of 13 launches)

In 7 of 13 classifiable windowed live launches, the instance rendered **0 (or a single burst of)
frames over 12–20 s** despite being mapped
and focused (verified via `i3-msg -t get_tree`), with the main thread parked in `do_epoll_wait`:

- eframe `trace` logs prove the healthy chain fires early (`UserEvent::RequestRepaint` →
  `RepaintAt(+33ms)` → `request_redraw` ×259), then **all event-loop wakes stop** (~10 s in) while
  `ctx.request_repaint` callbacks keep arriving (poller alive) — the `UserEvent`s never reach the loop.
- eframe **swallows the send error**: `event_loop_proxy…send_event(…).ok()`
  (`eframe-0.38.1/src/native/wgpu_integration.rs:305`), so a broken waker pipe fails silently.
- Not reproducible on demand; healthy runs verified at 30–44 Hz with the full trace chain
  (eframe `MISSED_REDRAW_TIMEOUT=250ms` overdue-logic fallback and the 100 ms invisible-window
  throttle never engaged in the frozen runs).

**Implication:** app liveness is 100% dependent on the eframe/winit wake chain — a frozen instance
shows a stale dashboard forever while telemetry threads keep sampling. This validates F2's premise
(history/telemetry must not stall when frames are skipped) and motivates a watchdog or an
event-loop-independent catch-up drain in F7.

## 6. Electron v1 baseline — measured live on this host

The v1 app (`/home/joshua/over-the-top-linux-x64/over-the-top`) was **running during profiling**;
all 8 processes were matched by exe path and sampled:

| Metric | v1 Electron (measured) | v2 Rust/egui (measured, healthy live) |
| :--- | :--- | :--- |
| Processes | **8** (main, renderer, GPU, network utility, 4 zygotes) | **1** |
| Threads | **132** (main 41, renderer 37, GPU 40, …) | **14** |
| CPU | **35.4%** of 1 core (12 s window) + GPU sm 1–22% | **~11%** of 1 core + unmeasured GPU |
| Memory | **947 MB** ΣVmRSS / **683 MB** ΣPSS (renderer 324 PSS, GPU 127, main 155, net 45, zygotes 28) | **~284 MB** RSS |
| Repaint model | React/SVG animations (continuous while animating) | 30–44 Hz canvas re-tessellation, **never idle by design** |

Documented feasibility estimates for comparison: v1 "~150–250 MB RSS" (underestimated — the live
renderer alone is 365 MB RSS); egui "typically ~80–150 MB RSS" (v2 measured 284 MB live steady —
above typical; wgpu/Vulkan device + 4 Exo font atlases + per-frame allocation churn; RSS grew
223→284 MB during ~1 min of rendering and decelerated — no unbounded leak observed in-window).

**Verdict:** v2 already uses ~0.42× v1's PSS memory, ~0.3× its CPU, 1/9 the threads, in 1 process
instead of 8. The remaining gap to close is that v1's pipelines settle when their animations settle
while v2's `animating()` is 100% duty forever — F7 should make v2 genuinely idle-capable.

## 7. Prioritized fixes for F7 (top 5, highest impact first)

1. **Kill the always-on 30 fps loop** (biggest lever; §2). `animating()` is 100% duty by
   construction, so repaints are time-driven, not change-driven. Options, in order of fidelity risk:
   (a) compute the *next* repaint instant from animation state (speed-walk end `new_t + period`,
   next fade rewrite = push cadence) instead of a fixed 33 ms re-arm; (b) cap animation repaints at
   ~10–15 Hz during walks (verify smoothness of the 1 s speed-arc sweep visually — F3 owns the
   interpolation feel); (c) cache static layers (dot lattice + compass ticks + guides + legend
   chrome) in an offscreen texture invalidated on resize, removing ~550 static shapes/frame from
   tessellation. Do NOT remove animations (F7 constraint) — make frames rare and cheap.
2. **Move process sampling off the UI thread** (§3). The 16.9 ms refresh-all fires on the UI thread
   every 3 s (visible hitch); the per-frame cached clone (0.036 ms × 30 fps) is pure churn. Sample
   inside the existing poller thread (it already locks the provider at 1 Hz), deliver groups over
   the channel, and hand the app an `Arc`/drain instead of a deep clone.
3. **Fix the Voronoi rebuild trigger** (§3). Drop `usage_percent` from the rebuild fingerprint
   (rebuild only when the partition *set* changes) and recolor cells from the cached diagram — or
   move `build_cluster` (26.6 ms) off the UI thread. Today every usage drift on the 5 s disk poll
   hitches the dashboard.
4. **Virtualize the process list** (§4). 490 groups are deep-cloned, re-sorted, fully laid out and
   text-measured per frame though only ~20 are visible: lay out visible rows only, sort once per
   3 s update, and cache ellipsized names per group (kills the per-char `measure()` loop). This is
   the main contributor to the ~3.5 ms/frame viewport-independent floor.
5. **Robustness / F2 alignment** (§5). Frozen instances prove the repaint wake chain can die
   silently (eframe swallows `send_event` errors). Keep telemetry sampling & history on its own
   thread (already true — verify with F2's test), and add a lightweight watchdog or catch-up drain
   so a stalled event loop cannot freeze the dashboard indefinitely. Document: minimized = 0% CPU
   (good), unfocused = full burn (F2 target).

## 8. Reproduction notes

- Harnesses (outside the repo): `/tmp/opencode/ott-prof/` — `framecount.rs` (frame counter + RSS,
  `OTT_TITLE` env for i3 targeting, `OTT_HEADLESS=1` for 1×1), `microbench.rs` (provider/anim/
  Voronoi timings), `sample.sh PID SECS`, `focus_test.sh` (focused→unfocused→scratchpad sequence),
  `v1_tree.sh` (exe-matched Electron tree aggregation incl. PSS).
- Wake-chain diagnosis: `RUST_LOG=eframe=trace ./framecount` (needs the harness's env_logger init);
  grep `Woke up|scheduling repaint|request_redraw|Got outdated|overdue`.
- i3 window control: `[title="…"] move scratchpad` (≈ minimize), `scratchpad show`; `move position`
  requires `floating enable` first.
- F1 is report-only: no files under `refactor/poc/` were modified; the task's verification-gate
  exemption applies (gate not run this iteration).

## 9. F7 — Before vs. After (top-3 fixes applied, re-measured 2026-12-20)

**Fixes implemented** (top 3 of §7; all features/animations/telemetry kept):
1. **Change-driven repaint scheduling** (§7.1a+b): the fixed 33 ms re-arm is gone. `CpuAnims::repaint_step_ms`
   picks the fastest moving tier — 33 ms while a 250 ms core ease runs, 66 ms (~15 Hz) while the lagged
   speed walk sweeps, 250 ms (~4 Hz) for the slow linear fades — snapped to the next event instant
   (`next_event_ms`); a static walk (equal endpoints) schedules nothing. `NetStatusState::repaint_step_ms`
   does the same for the hexagon-badge fade clocks; the app takes the min. When nothing moves there is
   **no re-arm at all** — the poller's `request_repaint` (1 Hz) wakes the app. `--demo`/headless paths
   untouched.
2. **Process sampling off the UI thread** (§7.2): the `ott-telemetry` poller now samples
   `sample_processes()` under its existing per-tick lock (the ~16.4 ms 3 s refresh-all runs there; the
   provider's internal cache keeps cached ticks ~0.035 ms) and stores each generation in a shared
   `ProcessSlot`; the UI thread swaps it in with an O(1) `Vec` move per frame instead of a provider-mutex
   deep clone. Direct mode (tests/`--demo`) still samples synchronously.
3. **Voronoi rebuild trigger** (§7.3): the rebuild fingerprint keys on `(label, capacity)` only — the
   assignment pipeline depends on capacity alone (`target_cell_counts`), so usage-only drift now just
   **recolors** the cached cells (`mark_used_cells` with the fresh seeded shuffle), bit-identical to a
   full rebuild (asserted). Full rebuild only on a real partition-set change.

**Live measurements** (same host/build/harnesses as F1; release build, `framecount` + `sample.sh`):

| Metric (live mode) | F1 Before | F7 After | Δ |
| :--- | :--- | :--- | :--- |
| Focused CPU (% of 1 core) | ~11.0 avg, peak 13.9 | **3.6 avg, peak 6.9** | ~3.1× less |
| Focused repaint Hz | 30–44 | **18.6–22.4** | ~1.7× fewer frames |
| Unfocused CPU / Hz | ~5–7 / 30–40 | **3.6 avg, peak 5.0 / ~21** | ~1.7× less |
| Minimized (scratchpad) CPU | 0.0–1.0 | **0.8 avg, peak 2.0** (~4 Hz trickle) | still idle-tier |
| `--demo` | 1.00 Hz / 0–1% / 209 MB / 10 thr | **1.00 Hz / 0.1% / 202–207 MB / 10 thr** | unchanged |
| Headless 1×1 | ~10–12% @ 30–33 Hz | **3.5% @ 21.8 Hz** | ~3× less |
| RSS (steady, live) | ~284 MB (277→284 growth) | **220–228 MB** (flat) | ~22% less churn |
| Threads | 14 | **14** | unchanged |
| Derived per-frame CPU | ~3.0 ms | **~1.6 ms** | hitches gone + less churn |

**Microbench (same harness, extended):** `animating()` duty is still 100% by construction (v1-fidelity
walk + 5 s fades), but repaints are no longer tied to it — simulated app schedule at the 1 s cadence:
**static-freq 11.0 Hz (2.76× fewer frames), varying-freq 19.1–19.9 Hz (1.53–1.59× fewer)** vs the old
fixed 30.3 Hz; fully-settled state schedules **zero** frames. Voronoi usage-drift: **26.3 ms → 0.0083 ms**
recolor (~3,170×; warm-unchanged 0.00005 ms, cold 25.9 ms unchanged). Process delivery: UI-frame cost
**0.035 ms deep clone → 0.00001 ms slot take** (~3,500×); the 16.4 ms refresh now shows up on the
`ott-telemetry` thread (per-thread split: main 3.0% + telemetry 0.5% ≈ 16.4 ms/3 s ✓).

**Verdict vs v1** (F1 §6 baseline: 35.4% / 947 MB RSS / 132 threads): v2 is now **~0.10× v1 CPU,
~0.24× v1 RSS, 1/9 threads, 1 process** — and genuinely idle-capable: an idle system no longer burns
30–44 Hz forever; frames occur only while something actually moves (capped tiers) or new data lands.

**Not done (out of top-3 scope):** §7.4 process-list virtualization (the remaining ~1.6 ms/frame
viewport-independent floor) and §7.5 the frozen-instance watchdog (§5 — eframe wake-chain fragility;
F2's decoupling already keeps telemetry/history alive across stalls). Visual gate: both dashboard
artifacts re-rendered and inspected — zero regressions (`dashboard_standard.png` byte-identical to the
committed baseline, md5 `1e4e8dc6…`; ultrawide deterministic, md5 `f446da9a…`).