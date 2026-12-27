# Over-the-Top

A native, GPU-accelerated monochrome HUD system monitor written in Rust (`egui`/`eframe`).

Replaces the legacy Electron app (preserved on tag `v1-legacy` and branch `backup/pre-ui-refresh`).

## Architecture

- **`crates/ott-core`** — strictly UI-free telemetry engine (CPU, memory, disks, processes, GPU, network, socket ownership, diagnostics, GeoIP, alerts).
- **`crates/ott-ui`** — `egui`/`eframe` `0.38` dashboard rendered on a charcoal `#242424` monochrome palette with `#c40606` reserved for critical/firing states.
- **`packaging/`** — Linux desktop entry, icons (`.svg`/`.ico`/`.icns`), AppStream metainfo, and `package_linux.sh`.

## Features

- **Concentric CPU dial** with live per-core bars, history ring, and optical speed readout.
- **Memory block-matrix** and responsive ultrawide (`2560×733`) layouts.
- **GPU strip** via runtime-loaded NVIDIA NVML (default-on, auto-hides if absent) plus Linux AMD `sysfs`/`hwmon` fallback.
- **Disk Voronoi + Deep-Dive** with live `/proc/self/mounts` partitions, `hwmon` NVMe temp, and honest no-SMART status.
- **File Usage analyzer** (`SUNBURST │ TREEMAP`) launched from any mounted partition.
- **Unified Network Hub** (`GLOBAL │ PORTS │ DIAG`, auto-hides `WI-FI` when no radio exists) with one-click offline **DB-IP Lite** GeoIP download (CC BY 4.0, hot-reload).
- **System Info panel** with authentic monochrome OS identity icons.
- **Toggleable Alerts bar & drawer** (`Alt+A`), rules engine, and lightweight Settings view.

## Build & Run

```bash
cargo build --release -p ott-ui
./target/release/ott-ui          # live telemetry
./target/release/ott-ui --demo   # deterministic animated demo
```

### Optional Cargo Features (`ott-ui`)

- `nvml` *(default on)* — runtime-loaded NVIDIA telemetry via `libnvidia-ml.so.1`.
- `desktop-notify` *(off by default)* — XDG D-Bus desktop notifications via `notify-rust`.
- `gpu-shaders` *(off by default)* — experimental instanced WGSL SDF shader POC for dense dot layers.

### Verify

```bash
./scripts/check_file_len.sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Linux Packaging

```bash
./packaging/package_linux.sh   # outputs .tar.gz, .deb, and SHA256SUMS.txt in packaging/dist/
```

## License

MIT — see [LICENSE](LICENSE). Third-party OS icon attributions and the GeoIP
credit (**IP Geolocation by DB-IP** (https://db-ip.com) · CC BY 4.0) are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
