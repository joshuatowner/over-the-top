# Over-the-Top v2 — Phase 1 POC

A native, GPU-accelerated desktop system monitor in Rust: a UI-agnostic
telemetry core (`crates/ott-core`, zero UI dependencies) plus an
`egui`/`eframe` dashboard (`crates/ott-ui`) porting the monochrome
v1 HUD (charcoal `#242424` + white, 50px dot lattice, concentric CPU
dial, 2D memory block-matrix, dotflow network lanes, hex status badges,
process/disk lists, disk Voronoi blobs).

See `SPEC.md` for the full design contract and `TASKS.md` for the build
queue.

## Build

Requires a stable Rust toolchain (edition 2021).

```bash
cargo build --release --workspace
```

Optional real NVIDIA GPU/VRAM telemetry (off by default): build with the
`nvml` feature and enable it in config — the strip only appears when an
NVML GPU is present at boot.

```bash
cargo build --release --workspace --features ott-ui/nvml
```

## Run

Live system telemetry (background `sysinfo` polling thread):

```bash
cargo run --release -p ott-ui
# or: ./target/release/ott-ui
```

Deterministic demo mode (animated `MockTelemetryProvider`, no real
telemetry):

```bash
cargo run --release -p ott-ui -- --demo
```

Headless/CI smoke run (1×1 viewport, no window system needed):

```bash
OTT_HEADLESS=1 cargo run --release -p ott-ui -- --demo
```

### Configuration

Optional TOML config at `~/.config/over-the-top/config.toml` (missing or
malformed files fall back to defaults):

```toml
poll_interval_ms = 1000          # CPU telemetry cadence
memory_poll_interval_ms = 5000   # calmer memory-grid cadence
history_samples = 60             # rolling ring-buffer capacity
gpu_enabled = false              # VRAM strip toggle (ultra-wide row)
gpu_poll_interval_ms = 4000
```

## Test & verification gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace            # unit + egui_kittest snapshot suites
./scripts/check_file_len.sh       # 500-line non-test source gate
```

The `egui_kittest` snapshot suite renders the dashboard headlessly and
exports PNGs to `artifacts/` (`dashboard_standard.png` 1440×900,
`dashboard_ultrawide.png` 2400×600, plus tall/GPU/modal captures), with
geometry, non-overlap, monochrome-enforcement and pixel probes asserted
in `crates/ott-ui/tests/ui_snapshots.rs`.

## Layout

```text
crates/ott-core   telemetry engine (sysinfo/mock providers, processes,
                  network, disks, GPU, Voronoi math) — zero UI deps
crates/ott-ui     egui/eframe dashboard (layout, widgets, app wiring)
reference/        v1 screenshots used as the visual acceptance target
artifacts/        headless-rendered PNG snapshots (gitignored)
```
