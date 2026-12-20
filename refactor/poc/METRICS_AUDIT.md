# METRICS_AUDIT — T38: Live Metrics vs Authoritative OS Sources

Date: 2026-12-20 · Host: AMD Ryzen 9 7950X3D (32 CPUs), 61.85 GiB RAM, RTX 5090,
kernel hwmon `k10temp`, NVMe root ext4 + fuseblk `sdb2` + vfat `sdc1`.

Method: `crates/ott-core/examples/metrics_audit.rs` (new T38 harness) prints live
`SysinfoProvider` readings; authoritative tools (`/proc/stat`, `free -b`,
`/proc/meminfo`, `ps -eo comm,pcpu,rss`, `/proc/net/dev`, `/proc/net/route`,
`df -B1 -T`, `sensors`, `lscpu`, sysfs `cpufreq`/`hwmon`, `nvidia-smi`,
`ping -c 2`, `curl -sL -w`) were captured in aligned windows from the same run
(idle pass + a 4-busy-loop load pass). All harness output is reproducible with:

```
cargo run -p ott-core --example metrics_audit --features nvml
```

## 1. CPU

| Metric | ott harness | Authoritative | Verdict |
| --- | --- | --- | --- |
| overall % (idle) | 3.42 | `/proc/stat` 1s delta 3.97 | ✅ window skew (≈1s offset, background jitter) |
| overall % (4 spinners) | 13.31 | `/proc/stat` delta 14.58 | ✅ ≈ 4/32 cores = 12.5 |
| per-core % (load) | top4 `[72, 75, 80, 93]`, sum 320 | `/proc/stat` per-core delta top4 `[72.3, 81.0, 99.0, 100.0]` (+2 partial cores) | ✅ same 4-spinner signature; per-core = % of one core, 32 entries |
| process CPU of spinners | `sh` group 398.22 % | 4 × busy loop | ✅ ≈ 400 = 4 cores × 100 (per-core % scale) |
| avg GHz | 3.621 | mean of per-core `scaling_cur_freq` (sysinfo source; v1 averages `/proc/cpuinfo` "cpu MHz" the same way) | ✅ |
| max GHz | **5.763** | `lscpu` "CPU max MHz" 5763.3560 = sysfs `cpuinfo_max_freq` 5763356 kHz | ✅ **after fix** (was max-of-current ≈ 5.0) |
| temp | 55.75 °C | `sensors` k10temp `Tctl` +53.6 °C (captured ≈7s later; +58.1 earlier) | ✅ same sensor (hwmon `k10temp`, `Tctl` label preferred); load drift |

v1's reference dial reads `4.86 GHz / 5.76 GHz` — the rated max — confirming the
`avg / rated-max` convention the fix restores (see §7).

## 2. Memory & Swap

Harness t=1 vs `free -b` + `/proc/meminfo` captured ≈9s later (drift shown):

| Field | ott (bytes) | Authoritative | Verdict |
| --- | --- | --- | --- |
| total | 66408869888 | `MemTotal` = `free` total = 66408869888 | ✅ exact |
| used | 34813337600 | `free` used = 34741358592 = `total − MemAvailable` | ✅ (drift 0.07 GiB) |
| available | 31595532288 | `MemAvailable` = `free` available | ✅ (drift 0.07 GiB) |
| active | 21434060800 | `Active(anon) + Active(file)` = 21392490496 | ✅ (drift 0.04 GiB) |
| buffcache | 29486391296 | `Buffers + Cached` = 29486469120 | ✅ (drift 0.0008 GiB); see §6 note vs `free`'s buff/cache |
| swap total/used | 0 / 0 | `SwapTotal`/`SwapFree` = 0 / 0 | ✅ |

## 3. Processes

RSS (grouped bytes) matches `ps -eo comm,pcpu,rss` summed per comm:

| Group | ott mem | ps rss | Δ |
| --- | --- | --- | --- |
| chrome (51 inst) | 13356.1 MiB | 13353.9 MiB | +2.1 (sampling drift) |
| llama-server | 18636.7 MiB | 18636.7 MiB | 0 |
| webstorm | 4066.5 MiB | 4066.5 MiB | 0 |

CPU: ott reports a **windowed** per-core % (sysinfo delta over the 3s refresh);
`ps %CPU` is a **lifetime** average. Same scale, different windows — expected
skew, not a unit bug: chrome 11.78 vs 14.50, Xorg 5.58 vs 5.50, webstorm 3.10 vs
4.70, opencode 0.62 vs 4.20, `sh` under load 398.22 ≈ 4 cores. Group sums and
the `memRss`→bytes conversion are pinned by `ott-core` unit tests.

## 4. Network

- Interface: ott resolved `enp11s0` = the `/proc/net/route` default route
  (`Destination 00000000`); the parser's unit test also proves zero-*gateway*
  routes (`wg0`) are not mistaken for the default.
- Rates are cumulative-counter deltas (`/proc/net/dev`), the same source v1's
  systeminformation reads. With `ping -c 10 -i 0.2` active in both capture
  windows: ott `up 1475 / down 5560 B/s` vs `/proc/net/dev` Δ ≈ `tx 1020 /
  rx 2778 B/s` over ~1.85s — same order; residual spread is window offset plus
  background traffic (window-based metric, sampling skew documented per T38).
- Ping probe: ott 6.47 ms vs `ping -c 2` rtt avg 6.644 ms ✅.
- Web probe: ott `status 200 / 150.08 ms` vs `curl -sL` `200 / 187 ms` ✅ — both
  follow redirects to a 200 (the app probes `https://google.com/` like reqwest).

## 5. Disk

After the reserved-block fix (see §7), every row matches `df -B1 -T` byte-exact:

| Partition | df (tot/used/avail, Use%) | ott capacity / usage / % | v1 formula `used/(used+avail)` |
| --- | --- | --- | --- |
| nvme0n1p6 ext4 | 800560340992 / 496582291456 / 263236575232, 66% | exact / exact / 65.36 | 65.36 ✅ |
| sdb2 fuseblk | 2000381014016 / 1878094053376 / 122286960640, 94% | exact / exact / 93.89 | 93.89 ✅ |
| sdc1 vfat | 535805952 / 414932992 / 120872960, 78% | exact / exact / 77.44 | 77.44 ✅ |

`df`'s `Use%` column is `ceil(used/(used+available))` (verified across all 12
filesystems: 66=⌈65.05⌉, 2=⌈1.18, 1=⌈0.025⌉, 52=⌈51.88⌉ …); v1 and ott keep the
un-ceiled value, rendered at 1 decimal by `format_disk_percent`. The v1 reference
list (`94.0?%` on sdb2) agrees with 93.89→94 rounding at capture time.

Units: `format_disk_bytes` is 1024-based (`1.8 TB` / `745.6 GB` style, v1
`formatBytes` port) while `df -B1` is raw bytes — the audit compares bytes
before formatting, so the decimal/binary split is a display choice only, and it
matches v1.

## 6. GPU (nvml feature)

ott `30090.3 / 32607.0 MiB` vram used/total, `usage 0.0 %` vs `nvidia-smi`
`30091 / 32607 MiB, 0 %`: total exact, used within 0.7 MiB of NVML-vs-smi
sampling drift. Capability-gated off by default (`gpu_enabled = false`).

Notes on fields that are *not* rendered or where sources legitimately differ
(documented, no code change):

- `MemorySnapshot.buffcache` = `Buffers + Cached`; `free`'s buff/cache column
  adds `SReclaimable` (+0.8 GiB here). The 2-tier memory matrix never renders
  buff/cache (v1's graph.tsx comments the cache tier out; T19 kept 2 tiers).
- v1's memory header "active" is systeminformation's `total − MemAvailable`
  (32.4 GiB here), not the kernel's active counters. ott keeps the kernel-
  accurate `Active(anon) + Active(file)` (19.96 GiB), which is what
  `/proc/meminfo` labels "Active" and what SPEC §5.2's field docs describe.
  This is a definition difference against v1's library, not a unit bug; the
  rendered header/matrix density differs from v1 accordingly.
- Process CPU window vs `ps` lifetime average: see §3.

## 7. Fixes applied in T38

1. **Rated max CPU frequency** (`sysinfo_provider/mod.rs`): `max_freq_ghz` was
   the max of *current* per-core frequencies, contradicting its documented
   contract ("Maximum (rated)") and v1 (`si.cpu().speedMax` = `lscpu` CPU max
   MHz; reference dial `4.86 GHz / 5.76 GHz`). Now read from sysfs
   `cpuinfo_max_freq` (max across CPUs, Linux-gated, no subprocess), falling
   back to max-of-current where cpufreq sysfs is absent. Effect: speed arc
   fraction and the curved label denominator become avg/rated like v1.
2. **Reserved-block-aware disk usage** (`disk.rs` + `sysinfo_provider/mod.rs` +
   `libc` target-gated dep): `usage` was `capacity − available`, which folds
   ext4's reserved blocks into "used" (root fs: 535.0 GB vs df's 494.3 GB,
   66.8% vs 65.4%). sysinfo's `Disk` drops statvfs `f_bfree`, so the provider
   now reads it via one `statvfs` syscall per mount; `build_partitions` uses
   `capacity − free` (df/v1 `Used`) and v1's `used/(used+available)` percent,
   falling back to the old available-based values when statvfs fails. New unit
   test `reserved_blocks_follow_df_used_and_v1_percent`; existing disk tests
   and all snapshot/mock values unchanged (mock passes `free: None`).

Both fixes are Linux-only code paths behind `#[cfg(target_os = "linux")]`,
zero subprocesses, and `ott-core` stays UI-free.

## 8. Live rendered-label capture

Fresh **live** (not `--demo`) release capture: `Xvfb :99` 1800×1000,
`WINIT_X11_SCALE_FACTOR=1`, `target/release/ott-ui`, ~30s warm-up, then
`import -window root`. The app opened its default 1280×800 window inside the
framebuffer, so the conditional layout hides the Processes panel (as at v1
widths); all other labels are visible and were compared against the harness:

| Rendered label | Captured value | Consistency |
| --- | --- | --- |
| memory header | `19.4 GiB / 61.8 GiB` | active = kernel `Active(anon)+Active(file)` (harness 19.96 GiB minutes earlier); total 61.8 = `MemTotal`/2³⁰, same denominator as the v1 reference `… / 61.8 GiB` ✅ |
| speed label (curved) | `3.37 GHz / 5.76 GHz` | avg current / **rated** max — the fix; v1 reference convention `4.86 GHz / 5.76 GHz` ✅ |
| CPU readout | `2` + `CPU` | integer overall % ✅ |
| network badge | `NETWORK enp11s0`, `∧ UP 2.27 kB/s`, `∨ DN 58 kB/s` | interface = default route; v1 bit-rate formatting ✅ |
| PING / WEB hexes | `7` / `145` | live probes in the ms range of `ping`/`curl` ✅ |
| disk row | `sdb2 … 93.9% … 1.8 TB … fuseblk` | 93.89 → `93.9%` (v1/df-consistent); row clips at the 800px window bottom exactly like the v1 reference's overflow ✅ |

The memory header's left value is the one number where ott intentionally
differs from v1's rendered label (kernel active counters vs v1's
`total − available`, §6); everything else renders v1-format strings over
audit-verified values.

## 9. Gates

`./scripts/check_file_len.sh` ✅ · `cargo fmt --all -- --check` ✅ ·
`cargo clippy --workspace --all-targets -- -D warnings` ✅ ·
`cargo test --workspace` ✅ 239 passed (97 ott-core + 121 ott-ui + 21 snapshot;
baseline was 238, +1 new disk test).