# D2 — System Info Detail UX: Two Alternatives

Two 1440×900 full-dashboard-context mockups proposing how Over-the-Top v2
should expose a **System Info Detail** view (OS/version, kernel, hostname,
uptime, CPU model/arch/cores/max freq/cache, RAM+swap totals, GPU model,
board/firmware, display, disk models/interfaces).

| File | Alternative | Pattern |
| :--- | :--- | :--- |
| `sysinfo_alt1.svg` → `.png` | Centered modal overlay | 1:1 chrome of the Process Detail modal (`ott-ui/src/widgets/process_detail/mod.rs`) |
| `sysinfo_alt2.svg` → `.png` | Full-viewport HUD view | Dashboard replaced by a lattice-aligned two-column ledger |

Regenerate: `python3 gen_mocks.py` (imports the D1 base from `../swap/gen_mocks.py`
for the dashboard backdrop — lattice, dial, plain Memory matrix, network
dotflow, ping/web, processes, disk). Render:
`FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 <in.svg> -o <out.png>`.
Both PNGs verified `1440x900` via `identify`.

## Shared ledger language

Both alternatives use one key/value ledger grammar so the two are the same
*idea* at two *surfaces*:

- **Row:** key in `#808080` (`CPU_DIVIDER`) regular Exo, value in `#FFFFFF`
  regular Exo at a fixed value column (`value_dx` 180px modal / 240px view) —
  secondary/primary hierarchy without adding bold noise; row hairline
  `#333333` between rows only (process-list language), never above the first
  or below the last.
- **Section:** bold white Exo title (13px modal / 15px view) over a `#AAAAAA`
  rule — the exact legend/table-head rule used by the DISK widget and the
  process table head.
- **Meta run:** bold label + regular value + `#444` vline divider, right-aligned
  against the close ✕ (modal) or the column edge (view) — copied from
  `process_detail::paint_header`'s `CPU x% | MEM y` run.
- **Key hint:** centered 12px `#4D4D4D` footer (`ESC · CLOSE` /
  `ESC · RETURN TO DASHBOARD`) standing in for the Process Detail button band
  (a read-only view has no actions).
- Nothing else changes: monochrome palette, Exo weights 400/700, no widget
  frames, dot lattice untouched (SPEC §3).

## Alt 1 — Centered modal overlay

- **Geometry:** backdrop `#000` @ alpha 140/255 over the live dashboard
  (same dim as `process_detail::paint`); panel **960×560 centered at
  (240, 170)**, `#242424` fill + 1px `#444444` stroke (half-pixel crisp);
  header 20px pad + 18px text + 10px pad → `#444` rule at y=218.5; body top
  238; two 440px columns with a 20px gutter; row pitch 30px, section gap 18px;
  columns end y≈648 (left) / 631 (right); ✕ hit area 24×24 at the panel
  top-right; footer hint at y=706.
- **Content split:** left HOST / MEMORY / GPU / DISPLAY, right CPU / STORAGE /
  BOARD — balanced column heights without a third column.
- **Trigger:** proposed `i` key (or a future header click target) opens the
  modal over the live dashboard; the dashboard keeps polling behind the dim.
- **Keyboard:** `Esc` or ✕ closes (matches `process_detail::paint`'s Escape
  return); modal is the top hit-test layer, backdrop absorbs clicks; no inner
  focus order needed (read-only ledger).
- **Pros:** zero layout disruption — the dashboard stays legible behind the
  dim; reuses the single most-reviewed modal chrome in the codebase; works at
  any window size (panel is size-capped + centered like `modal_geometry`).
- **Cons:** occludes ~53% of the screen; 960px wide needs ≥1060px viewports
  (below that it must shrink to the `SCREEN_MARGIN` cap and clip sections);
  read-only content in an action-modal chrome reads slightly odd (hence the
  ESC hint instead of buttons).

## Alt 2 — Full-viewport HUD view

- **Geometry:** dashboard fully replaced; header band `SYSTEM` 20px bold at
  (45, 50) + uptime run right, `#444` hairline at y=75.5; two **650px
  (= 13 lattice cells) columns at x=45 / x=745 with a 1-cell gutter**; row
  pitch 44px, section gap 64px; columns end y≈778 / 771; footer hint y=850.
  Roomier rhythm than the modal because a dedicated view owns the whole frame.
- **Content split:** left HOST / MEMORY / GPU / BOARD, right CPU / DISPLAY /
  STORAGE; lattice dots stay visible in the margins (HUD stays "on").
- **Trigger:** same `i` key toggles view ↔ dashboard; the view is a sibling of
  the dashboard in the app state machine (`app/mod.rs`), not an overlay.
- **Keyboard:** `Esc` (or `i`) returns; no modal hit-test layer, so the whole
  surface is one scroll-free static page — at very small viewports sections
  would need a `ScrollArea` fallback (not drawn; 1440×900 fits exactly).
- **Pros:** maximum legibility (44px pitch, 15px type, full 650px columns for
  long model strings); the view *is* the instrument panel, so it can carry
  extra sections (DISPLAY/BOARD) without crowding; no occlusion trade-off.
- **Cons:** loses all live telemetry while open (uptime keeps ticking but the
  dial/memory are gone); biggest new layout surface to build and test; at
  ultrawide the two-column ledger would need a third column or wider gutters
  (unexplored here).

## Trigger & navigation comparison

| | Alt 1 modal | Alt 2 view |
| :--- | :--- | :--- |
| Open | `i` (proposed) | `i` (proposed) |
| Close | `Esc` / ✕ click / backdrop click | `Esc` / `i` |
| Live data behind | yes (dimmed) | no |
| New layout code | panel + ledger in overlay layer | full second screen + scroll fallback |
| Small-viewport risk | panel shrink/clip | column overflow → scroll |
| Feels like | Process Detail precedent | a mode of the instrument |

## `sysinfo` field mapping (ott-core)

Existing fields need no new collection; everything else is a **new one-shot
`SystemInfoSnapshot`** sampled on demand (not per poll) with `Option`/`Unavailable`
per field — unavailable fields hide their row/section (the temp-orbit graceful
absence precedent, SPEC §5.1).

| Mock field | Source | Status |
| :--- | :--- | :--- |
| RAM TOTAL / SWAP TOTAL | `MemorySnapshot.total` / `.swap_total` | exists |
| MAX FREQUENCY | `CpuSnapshot.max_freq_ghz` (`cpuinfo_max_freq` sysfs) | exists |
| GPU MODEL | `GpuSnapshot` name (NVML, feature-gated) | exists; hide section when absent |
| STORAGE labels/fs | `disk.rs::PartitionInfo.label/.fs_type` | exists |
| OS | `sysinfo::System::long_os_version()` (+ `os_info` pretty name) | new |
| KERNEL | `System::kernel_version()` | new |
| HOSTNAME | `System::host_name()` | new |
| UPTIME | `now - System::boot_time()` | new |
| CPU MODEL | `Cpus::get(0).brand()` (dedupe across logical CPUs) | new |
| ARCH | `std::env::consts::ARCH` | new |
| CORES | `System::physical_core_count()` + `cpus().len()` | new |
| CACHE | `/sys/devices/system/cpu/cpu0/cache/index*/size` (Linux-gated) | new probe |
| STORAGE model/interface | `/sys/block/<dev>/device/model` + `transport/rev` (Linux-gated) | new probe |
| BOARD / FIRMWARE | `/sys/class/dmi/id/{board_name,board_vendor,bios_*}` (Linux-gated) | stretch |
| DISPLAY res/refresh | egui viewport size; refresh rate platform-dependent | stretch |

Porting sketch (ott-ui, Phase 2+): `sysinfo_provider::sample_system_info()`
in ott-core; `widgets/system_info.rs` in ott-ui rendering the shared ledger
(`ledger_row`/`ledger_section` helpers mirroring `process_detail`'s painter
code + `label_node` accesskit registration); Alt 1 hooks into `app/mod.rs`
next to the existing modal state, Alt 2 adds a `ViewMode::SystemInfo` arm to
the panels switch. Neither mock modifies existing Rust sources (research-only).