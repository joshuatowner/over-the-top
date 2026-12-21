# Over-the-Top v2 — Real UI Refresh Preview POC (`poc/ui-refresh-preview`)

Complete **exactly ONE unchecked task per fresh-context iteration**, strictly in order, on branch `poc/ui-refresh-preview` (never commit to `master`). Keep all existing features working, zero regressions, all tests + clippy + fmt + 500-line gates passing. Append 2–4 concise bullets to `refactor/loops/real-ui-refresh-poc/PROGRESS.md` and mark `- [x]` before exiting.

---

- [ ] **R1: Ink Luminance Hierarchy & 2.5px Stroked Ping/Web Hexagons**
  * In `refactor/poc/crates/ott-ui/src/theme.rs`, add clean luminance hierarchy tokens (`INK_PRIMARY = #FFFFFF`, `INK_SUB = #9A9A9A` / `#808080`, `INK_DIM = #5C5C5C`) and step section headers, column headers, and unit labels across widgets (`memory.rs`, `processes.rs`, `network/`, `net_status.rs`, `disk.rs`) down to `INK_SUB` while keeping live data values `#FFFFFF`.
  * **Do NOT change CPU dial ring contrast** (keep outer history ring + core wedges as-is).
  * In `widgets/net_status.rs`, replace the heavy solid-filled outer hexagon with a crisp **2.5px stroked pointy-top hexagon** (`#c40606` outline for `ERR`, `#FFFFFF`/`INK_SUB` outline for `OK`, fading cleanly with the existing refresh-tied fade).
  * Update affected unit/snapshot tests (`tests/ui_snapshots.rs` error-pixel probe if needed) and verify with VLM.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **R2: Section Framing Grammar (Drafting Brackets + Top Hairline Tag)**
  * Create a tiny shared helper `refactor/poc/crates/ott-ui/src/widgets/framing.rs` (zero rounded cards, preserves 50px dot lattice):
    * `paint_corner_brackets(painter, rect)` — crisp 2px drafting corner brackets (`┌ ┐ └ ┘`) for hero instruments (`CPU`, `PING/WEB`).
    * `paint_top_tag_rule(painter, rect, title, right_text)` — crisp 1px top hairline with inline `INK_SUB` micro-caps title left and live stat right for grid/ledger panels (`MEMORY`, `NETWORK`, `PROCESS`, `DISK`).
  * Wire into `app/panels.rs` / widget headers cleanly (no duplicate titles!) and add unit tests for framing geometry + VLM check.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **R3: Integrated Refined Swap Tier (`Swap Alt 1`) Inside Memory Widget**
  * Reference `refactor/research/creative_explorations/swap_windowing/swap_alt1_refined.png` and `PROGRESS.md` (C3).
  * Update `widgets/memory.rs` to render `MemorySnapshot.swap_total` / `swap_used` as a clean 2-row swap block band at the bottom of the Memory content rect, separated by a crisp 1px `#333333` hairline and a `SWAP` / `used / total` sub-header (with balanced breathing room above/below).
  * When `swap_total == 0`, omit the swap band gracefully and give full height to RAM.
  * Add unit tests for swap-present vs. zero-swap grid math + update `ui_snapshots.rs` semantic checks + VLM check.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **R4: Process List Polish (Unclipped Names + Inline CPU Micro-Bars)**
  * Inspect `widgets/processes.rs`. Tighten numeric column spacing (`CPU`, `MEM`) so process names (`chrome`, `rust-analyzer`, etc.) have generous width and don't awkwardly clip to `chr...` / `rus...`.
  * Add a crisp inline horizontal **CPU micro-bar** per row (proportional to normalized 0–100% CPU, `#FFFFFF` fill on `#333333` track) echoing C6/C10, keeping row virtualization and click-to-open Process Detail modal intact.
  * Update unit tests + `ui_snapshots.rs` + VLM check.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **R5: C4 3-Column + Bottom-Band Standard Layout & Disk Cartridge Bank**
  * Update `layout/mod.rs` standard layout (`1440×900` / `1800×1000`) to the C4 3-column + bottom-band topology snapped to the 50px dot lattice:
    * Left column: `CPU` dial (top) + `PING/WEB` (below CPU).
    * Center column: `MEMORY+SWAP` (top) + true scatter `NETWORK` dotflow (below Memory).
    * Right column (full height above Disk): `PROCESS` ledger.
    * Bottom full-width band: `DISK` Storage Bank.
    * Keep ultra-wide (`>3:1`, `2400×600`) clean and non-overlapping.
  * Implement a clean horizontal **Disk Cartridge Bank** widget (`widgets/disk_cartridges.rs`, wired into `Panel::Disk`): groups partitions by physical disk prefix (e.g. `nvme0n1p*` → `nvme0n1`, `sdb*` → `sdb`), shows proportional capacity bays subdivided by partition with usage fill, `#c40606` + `CRIT` badge at ≥90%, and compact per-disk partition caption below. Works cleanly at both shallow (`1440×900`) and tall (`1800×1600`) heights! (Keep existing `disk_blobs.rs` module intact/compiling so nothing is lost.)
  * Update layout & snapshot tests (strict non-overlap + in-bounds + monochrome/red checks) + VLM check on standard, ultrawide, and tall PNGs.
  * **Self-Verification Gate:** `./scripts/check_file_len.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

- [ ] **R6: Full Before/After Capture, Side-by-Side Comparison & Release Build**
  * Run full gate + `cargo build --release --workspace` + `cargo test --workspace` to refresh `refactor/poc/artifacts/dashboard_standard.png` and `dashboard_ultrawide.png`.
  * Copy refreshed PNGs into `refactor/research/ui_refresh_preview/after/`.
  * Using `magick`/`convert`, generate labeled side-by-side comparison PNGs in `refactor/research/ui_refresh_preview/`:
    * `before_vs_after_standard.png` (`before/dashboard_standard.png` vs `after/dashboard_standard.png`)
    * `before_vs_after_ultrawide.png` (`before/dashboard_ultrawide.png` vs `after/dashboard_ultrawide.png`)
  * Visually inspect both comparison sheets with your vision tool to confirm zero clipping, zero overlap, true scatter network dotflow, intact CPU dial contrast, stroked hexes, refined Swap, unclipped Processes, and crisp Disk Cartridge Bank.
  * Write `refactor/research/ui_refresh_preview/PREVIEW_SUMMARY.md` documenting changes, how to run live (`cargo run --release -p ott-ui -- --demo` or live), and how to revert (`git checkout master`).
