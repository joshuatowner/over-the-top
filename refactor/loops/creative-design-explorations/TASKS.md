# Over-the-Top v2 — Creative Design Explorations & Synthesis Queue

Complete **exactly ONE unchecked task per fresh-context iteration**, strictly in order. Do **NOT** modify any existing Rust source files under `refactor/poc/crates/`. All outputs go under `refactor/research/creative_explorations/`. Render every SVG to PNG with `rsvg-convert` (using `FONTCONFIG_FILE=/tmp/opencode/fonts.conf` pointing at `refactor/poc/crates/ott-ui/fonts/`, creating `/tmp/opencode/fonts.conf` if absent) and verify exact dimensions before marking `- [x]`. Append 2–4 concise bullets to `refactor/loops/creative-design-explorations/PROGRESS.md` after each task.

---

## Stage 1 — Focused Component & Architecture Studies

- [x] **C1: Disk & Partition Visualization Research & 4 Geometric Alternatives (vs. Voronoi Baseline)**
  * **Research:** Use web search (`searxng` / `parallel.web_search`) to survey effective storage/disk visualizations across system monitors & data viz (e.g., Marimekko/proportional stacked blocks, drive-bay/cartridge wafers, treemaps, sunburst/icicle, segmented capacity bars, radial storage rings) for answering three questions at a glance: **(1) how many physical disks exist, (2) how partitions are grouped inside each physical disk (incl. mount point / FS type / unallocated space), and (3) how full each disk & partition is relative to capacity**.
  * **Baseline:** Inspect `refactor/poc/reference/disk_voronoi.png`, `refactor/poc/reference/disk_list.png`, and `refactor/poc/artifacts/dashboard_standard.png` (shallow disk strip) + `dashboard_tall.png` (Voronoi + list).
  * **Mockups (`refactor/research/creative_explorations/disks/`):** Create 4 genuinely distinct HUD-native geometric alternatives rendered as a clean comparison sheet (showing each alternative at **both** a shallow `950×170` strip and a taller `950×400` panel, with 3 realistic physical disks containing multiple partitions—e.g. `nvme0n1` (`p1 /boot`, `p2 /`, `p3 /home`), `sdb` (`sdb1`, `sdb2` ≥90% critical), `sda` (single partition)—plus unallocated sliver):
    * `disk_alt1_cartridges.svg|png` (`1440×900`) — Proportional horizontal drive cartridges/blocks (physical disk container subdivided into proportional partition segments, filled by usage).
    * `disk_alt2_wafers.svg|png` (`1440×900`) — Geometric drive-bay wafer tiles (fixed-grid mini-matrices echoing the Memory block-matrix, one wafer per physical disk with partition regions/bands).
    * `disk_alt3_mekko.svg|png` (`1440×900`) — Marimekko / split-capacity block bar (disk width = share of total storage, subdivided by partitions, height = % full, crisp grouped tabular ledger alongside).
    * `disk_alt4_radial_rings.svg|png` (`1440×900`) — Concentric/side-by-side segmented arc gauges per physical disk (outer/inner arcs for partitions, echoing the CPU dial's instrument grammar).
  * Write `refactor/research/creative_explorations/disks/REPORT.md` comparing all 4 + the existing Voronoi baseline on scannability, physical-disk → partition grouping clarity, hover/drill-down interaction (toward a future partition manager/detail view), multi-disk scalability (1 vs 2 vs 6 disks), shallow-height viability, and implementation cost in `egui`.

- [x] **C2: Section Framing Grammar Study (5 Distinct Approaches on the 50px Lattice)**
  * Goal: Explore how to visually identify each dashboard section on the `#242424` 50px dot lattice **without** turning the HUD into generic rounded SaaS cards.
  * Inspect `refactor/research/design_explorations/ux_refresh_3/design_refresh_standard.png` (Drafting Table brackets) and `refactor/poc/artifacts/dashboard_standard.png`.
  * Create a crisp side-by-side showcase (`1800×1200`) + detail notes in `refactor/research/creative_explorations/framing/`:
    * `framing_comparison.svg` → `framing_comparison.png` (`1800×1200`) showing **5 distinct framing grammars** applied to identical mini-clusters (CPU/Memory/Ping-Web/Processes):
      1. **Drafting Corner Brackets** (refined, tighter anchor to content)
      2. **Top Hairline + Inline Tag** (`── MEMORY ────────────── 9.01 / 16.0 GiB ──`)
      3. **Left Coordinate Index Rail** (vertical 2px accent bar + rotated/micro-caps index label `01/CPU`, `02/MEM`)
      4. **Blueprint Crosshairs & Ticks** (lattice-registered `+` intersection marks + subtle dashed sector rules)
      5. **Micro-Bezel Hairline** (ultra-thin 1px `#333` square frame with zero fill, keeping dot lattice visible inside)
  * Write `refactor/research/creative_explorations/framing/README.md` evaluating each on visual calm, dot-lattice preservation, scalability across aspect ratios, and pairing with monochrome ink hierarchy.

- [x] **C3: Swap Alt 1 Margin Polish + Inline vs. Native WM Window Architecture**
  * **Swap Alt 1 polish:** Inspect `refactor/research/design_explorations/swap/swap_alt1.png` and `gen_mocks.py`. Produce a cleaned-up `refactor/research/creative_explorations/swap_windowing/swap_alt1_refined.svg|png` (`1440×900`) fixing margin/breathing-room balance between the Memory matrix, Swap sub-header, and Swap band.
  * **Inline vs. Native WM Windows research:** Inspect `refactor/poc/Cargo.toml` (`eframe`/`egui` 0.38) and use web search to check `egui` 0.38 `show_viewport_deferred` / `show_viewport_immediate` maturity, quirks on Linux Wayland/X11, macOS, Windows, and memory/GPU swapchain overhead.
  * Write `refactor/research/creative_explorations/swap_windowing/ARCHITECTURE.md` specifying:
    1. Pure content functions (`render_sysinfo(ui, ...)`, `render_settings(ui, ...)`) decoupled from container shell.
    2. Config option `detail_window_mode = "auto" | "inline_modal" | "inline_full" | "native_window"` (defaulting to `auto`: Alt 1 modal on large displays, Alt 2 full-screen on compact displays, trivially switchable to default full-screen or native WM window).
    3. Concrete pros/cons, platform caveats, and implementation complexity of enabling native WM windows as an option.

---

## Stage 2 — 6 Maximally Divergent Creative Redesigns (Strict Isolation Between C4–C9)

*Non-negotiables across ALL of C4–C9: (1) preserve intentional complex precision-instrument density; (2) keep the **CPU dial ring contrast as-is**; (3) keep the **dense vertical-column network dotflow**; (4) use **crisp 2–3px stroked Ping/Web hexagons** (red outline for ERR, white/gray outline for OK); (5) ensure Process names are NOT painfully truncated (`chrome`, `rust-analyzer` readable).*
*Constraint: Each of C4–C9 MUST **break away** from the current 6-box layout topology and MUST NOT read other `creative_dir_*` or `creative_open_*` folders.*

### Steered Directions (C4–C6)

- [x] **C4: Steered Direction A — "Technical Drafting Sheet"**
  * **Brief:** Reimagine Over-the-Top as a Swiss/Japanese precision architectural drafting sheet on the dark `#242424` dot lattice. Experiment with asymmetrical editorial columns, coordinate grid indices (`A1..D4`), hairline leader lines, refined drafting brackets/rules, and an integrated multi-disk overview.
  * Output to `refactor/research/creative_explorations/creative_dir_a_drafting/`:
    * `standard_1440x900.svg` → `standard_1440x900.png` (`1440×900`)
    * `ultrawide_2400x600.svg` → `ultrawide_2400x600.png` (`2400×600`)
    * `CONCEPT.md` (philosophy, layout topology, tokens, what changed & why).

- [x] **C5: Steered Direction B — "Avionics / Flight Deck HUD"**
  * **Brief:** Reimagine Over-the-Top as a high-craft monochrome avionics / spacecraft primary flight display. Experiment with a **centered or hero-anchored** instrument layout (e.g. CPU dial as primary centerpiece flanked by vertical/horizontal telemetry tapes, crisp top/bottom annunciator bar for Ping/Web/Swap/System status, reticle framing, and a compact precision disk-bank indicator).
  * Output to `refactor/research/creative_explorations/creative_dir_b_avionics/`:
    * `standard_1440x900.svg` → `standard_1440x900.png` (`1440×900`)
    * `ultrawide_2400x600.svg` → `ultrawide_2400x600.png` (`2400×600`)
    * `CONCEPT.md` (philosophy, layout topology, tokens, what changed & why).

- [x] **C6: Steered Direction C — "Modular Hardware Rack / Telemetry Console"**
  * **Brief:** Reimagine Over-the-Top as a precision studio/lab hardware instrument rack (think Teenage Engineering / Braun / oscilloscope bench): crisp horizontal/vertical module rails, subtle corner registration dots/screws, tactile LED-bar / segmented-meter visual language, restrained single technical accent alongside `#c40606` alert while staying unmistakably dark HUD.
  * Output to `refactor/research/creative_explorations/creative_dir_c_rack/`:
    * `standard_1440x900.svg` → `standard_1440x900.png` (`1440×900`)
    * `ultrawide_2400x600.svg` → `ultrawide_2400x600.png` (`2400×600`)
    * `CONCEPT.md` (philosophy, layout topology, tokens, what changed & why).

### Open-Ended Directions — Guidelines Only, No Prescribed Aesthetic (C7–C9)

- [x] **C7: Open-Ended Creative Redesign #1**
  * **Brief:** No aesthetic direction prescribed — invent your own bold, cohesive redesign of Over-the-Top v2! You MUST break away from the current 6-box layout topology and push well beyond a minor polish pass, while respecting the 5 non-negotiables above (intentional complex instrument density, CPU dial contrast as-is, dense network dotflow, 2–3px stroked Ping/Web hexagons, unclipped process names) and delivering a clear at-a-glance multi-disk overview.
  * Output to `refactor/research/creative_explorations/creative_open_1/`:
    * `standard_1440x900.svg` → `standard_1440x900.png` (`1440×900`)
    * `ultrawide_2400x600.svg` → `ultrawide_2400x600.png` (`2400×600`)
    * `CONCEPT.md` (philosophy, layout topology, tokens, what changed & why).

- [x] **C8: Open-Ended Creative Redesign #2**
  * **Brief:** No aesthetic direction prescribed — invent your own bold, cohesive redesign of Over-the-Top v2! You MUST break away from the current 6-box layout topology and push well beyond a minor polish pass, while respecting the 5 non-negotiables above (intentional complex instrument density, CPU dial contrast as-is, dense network dotflow, 2–3px stroked Ping/Web hexagons, unclipped process names) and delivering a clear at-a-glance multi-disk overview.
  * Output to `refactor/research/creative_explorations/creative_open_2/`:
    * `standard_1440x900.svg` → `standard_1440x900.png` (`1440×900`)
    * `ultrawide_2400x600.svg` → `ultrawide_2400x600.png` (`2400×600`)
    * `CONCEPT.md` (philosophy, layout topology, tokens, what changed & why).

- [x] **C9: Open-Ended Creative Redesign #3**
  * **Brief:** No aesthetic direction prescribed — invent your own bold, cohesive redesign of Over-the-Top v2! You MUST break away from the current 6-box layout topology and push well beyond a minor polish pass, while respecting the 5 non-negotiables above (intentional complex instrument density, CPU dial contrast as-is, dense network dotflow, 2–3px stroked Ping/Web hexagons, unclipped process names) and delivering a clear at-a-glance multi-disk overview.
  * Output to `refactor/research/creative_explorations/creative_open_3/`:
    * `standard_1440x900.svg` → `standard_1440x900.png` (`1440×900`)
    * `ultrawide_2400x600.svg` → `ultrawide_2400x600.png` (`2400×600`)
    * `CONCEPT.md` (philosophy, layout topology, tokens, what changed & why).

---

## Stage 3 — Cross-Exploration Synthesis (Sequential Pair)

- [x] **C10: Master Synthesis #1 — Evolutionary Best-of-Breed (`hybrid_1`)**
  * Read the reports AND visually inspect the generated PNGs from **C1 (Disks)**, **C2 (Framing)**, **C3 (Swap Alt 1 refined)**, and **C4–C9 (3 Steered + 3 Open-Ended Creative Redesigns)** plus the earlier `ux_refresh_1..3` notes.
  * Synthesize the strongest, most complementary elements into a cohesive, production-viable **Evolutionary Best-of-Breed** concept (closest to Over-the-Top's core DNA, incorporating best framing, best disk visual, refined Swap Alt 1, stroked hexes, dense network dotflow, unclipped processes) in `refactor/research/creative_explorations/synthesis/`:
    * `hybrid_1_refined_hud.svg` → `hybrid_1_refined_hud.png` (`1440×900`)
    * `hybrid_1_ultrawide.svg` → `hybrid_1_ultrawide.png` (`2400×600`)
    * `SYNTHESIS_1.md` mapping which elements came from C1–C9, exact tokens, and rationale.

- [x] **C11: Master Synthesis #2 — Alternative Counter-Proposal (`hybrid_2`)**
  * Read **C1–C9 AND C10** (`SYNTHESIS_1.md` + inspect `hybrid_1_refined_hud.png` and `hybrid_1_ultrawide.png`).
  * Critique where Hybrid 1 played it safe or left compelling ideas from C4–C9 on the table, then synthesize a **genuinely distinct, bolder Alternative Best-of-Breed** concept (still respecting all 5 non-negotiables) in `refactor/research/creative_explorations/synthesis/`:
    * `hybrid_2_bold_rethink.svg` → `hybrid_2_bold_rethink.png` (`1440×900`)
    * `hybrid_2_ultrawide.svg` → `hybrid_2_ultrawide.png` (`2400×600`)
    * `SYNTHESIS_2.md` comparing Hybrid 1 vs. Hybrid 2 side-by-side (decision matrix mapping C1–C9 sources) plus a concrete phased implementation roadmap for `ott-ui`.
