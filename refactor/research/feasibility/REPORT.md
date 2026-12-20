# Over-the-Top Modernization — Feasibility Study Report

> **Status:** In Progress (populated incrementally by autonomous research loop)
> **Spec:** [SPEC.md](./SPEC.md) | **Task Queue:** [TASKS.md](./TASKS.md)

---

## 1. Existing v1 Audit & Telemetry Contract
**Ground-truth audit of over-the-top v0.8.1** (Electron ^37 + React ^19 + TypeScript ^5.8, webpack build; deps: `systeminformation` ^5.29, `fkill` ^9, `two.js` 0.8.19, `overlayscrollbars`, `react-icons`). No tests exist anywhere under `src/`.

### Architecture (backend ↔ frontend contract)

- **Main process** ([src/ts/index.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/index.ts)): single `BrowserWindow` (maximized, 1800×1000 default) + a modal child window `detail.html` for process detail. **Security-relevant flags: `nodeIntegration: true`, `contextIsolation: false`** on both windows — renderer talks to Node directly; a modernization must flip this to `contextBridge`/preload (a `preload.js` exists at repo root).
- **IPC contract** ([routes.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/data/routes.ts), [server/index.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/backend/server/index.ts), [ipc.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/backend/server/ipc.ts)): 16 string-routed `ipcMain.handle` routes; every payload is `JSON.stringify`-ed across the bridge and `JSON.parse`-ed in [serverBackend.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/serverBackend.ts) (`IpcBackend implements Backend`). Any replacement stack must reproduce this request/response surface.
- **Polling model** (frontend-driven): [IntervalObservable](file:///home/joshua/Documents/Projects/over-the-top/src/ts/data/observable/intervalObservable.ts) fires `setInterval` in the *renderer* and pulls via IPC; `memoObservable` shares one instance per widget group; `LinearInterpolatedObservable` smooths network values between polls. Timings are user-configurable ([config/default.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/backend/config/default.ts)).

### Telemetry contract (exact data points)

| Route | Backend source (`systeminformation` API) | Data returned | Default interval | UI consumer |
|---|---|---|---|---|
| `/cpu/usage` | `si.currentLoad()` | `{overallUsage: 0–1, coreUsages: number[]}` (normalized `/100`) | **250 ms** | Annulus core bars |
| `/cpu/speed` | `si.cpuCurrentSpeed()` | `{speed: avg GHz}` | 500 ms | speed arc + `two.js` dynamic text |
| `/cpu/temperature` | `si.cpuTemperature()` | `{temperature: main}` °C | 1000 ms | inner temp ring |
| `/cpu/info` | `si.cpu()` | `{cores, maxSpeed}` (once) | — | static |
| `/memory/info` | `si.mem()` | `{memoryCapacity, swapCapacity}` | — | scaling for list rows |
| `/memory/usage` | `si.mem()`; **macOS special-case** [macMem](file:///home/joshua/Documents/Projects/over-the-top/src/ts/backend/memory/mac.ts) | `{active, buffcache, swapused, totals}` (bytes + ratios) | **5000 ms** | segmented bars |
| `/network/usage` | `si.networkStats(iface)` | `{up: tx_sec, down: rx_sec}` B/s | 2000 ms | dotflow graph |
| `/network/ping` | `si.inetLatency(pingIp)` (default `8.8.8.8`) | `{latency}` ms | 2500 ms | hexagon badge |
| `/network/web` | `si.inetChecksite(url)` (default google.com) | `{latency, responseCode}`; error → `{latency: -1, responseCode: 599}` | 10000 ms | hexagon badge |
| `/process/info` | `si.processes()` | `ProcessUsageInfo[]` **grouped by name**: `{name, cpu sum, mem sum (bytes), processes: [{pid, name, command+" "+params, cpu, mem}]}`; excludes "System Idle Process" | **3000 ms** (list) / 10000 ms (detail window) | process list + detail table |
| `/disk/partition/info` | `si.fsSize()` (blockDevices path commented out) | `{label, fsType, capacity, usage, usagePercent}[]` | on-mount only | Voronoi blob widget |
| `/gpu/usage` | `si.graphics()` | first controller **with `memoryUsed !== undefined` only → effectively NVIDIA/NVML-only**; `{vramUsageBytes, vramCapacityBytes, gpuUsage}` | 4000 ms, `gpu.enabled` gate set at boot via `gpuPresent()` | VRAM bars |
| `/config`, `/config/update` | `fs` read/write `config.json` in `app.getPath('userData')` | full `Config` object | — | settings UI |
| `/process/kill` | [killer.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/backend/process/killer.ts) → `fkill(pid, {force})` | `{success}` / `{success, error}` | on-demand | Stop / Force stop buttons |

### Visual primitives to preserve

- **Dot-grid background**: SVG `<circle>` lattice, 50 px spacing, 25 px padding ([points.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/layout/points.ts), [dotBackground.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/layout/dotBackground.tsx)) — ~1 dot per 2,500 px².
- **CPU widget**: one 300×300 viewBox concentric annulus composition ([cpu/graph/index.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/cpu/graph/index.tsx)) — per-core arc segments (r 0.4–0.6), speed arc (0.65–0.75), history ring 100 segments (0.8–1.0), temperature inner ring, overall-load label. Pure SVG path math via [getArcSegment.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/shapes/getArcSegment.ts) + [annulusSegment.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/svg/annulusSegment.tsx).
- **Segmented history bars** for memory/network: dash pattern 12 px + 4 px space ([linearGraph/graph.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/common/linearGraph/graph.tsx)), 31 segments default.
- **Hexagon badges** (ping/web status) with CSS fade-out animation ([hexagonStatus.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/common/hexagonStatus.tsx)).
- **Voronoi disk blobs**: custom in-repo Voronoi implementation (1000 sites, 16 boundary sites, 5 Lloyd-relaxation iterations, circular clip) + 3-stage assigner chain `OptimizingAssigner(ErodingRiverAssigner(EdgeProportionalAssigner))`, used-cell fill = `usagePercent`, disk border tracing & centroids in [diskAnalyzer.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/util/voronoi/diskAnalyzer.ts) ([diskDisplay.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/disk/diskDisplay.tsx)). Rendered as SVG in a fixed 400 px internal resolution.
- **Dotflow network graph** (v1 + v2 duplicated trees) with linearly interpolated up/down lanes.
- **Responsive layout**: grid-of-points engine ([engine/default.tsx](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/layout/engine/default.tsx)); when `width > 3 × height` points it switches to a single-row engine; widgets drop out below size thresholds (e.g. blob chart hidden `< 400 px` wide). Resize handled by raw `window.addEventListener('resize')` + full React re-render.
- **`two.js` is barely used**: only 3 files import it ([getArcSegment.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/shapes/getArcSegment.ts), [splitHistoryBars.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/common/splitHistoryBars.ts), [dynamicText.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/common/dynamicText.ts)) — mostly for text measurement/rendering; the app is overwhelmingly SVG/DOM. `voronoijs` is a declared dep but the actual diagram code is the hand-rolled [diagramGenerator.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/util/voronoi/diagramGenerator.ts).

### User actions

1. **Process detail**: clicking a list row opens `detail.html#<name>` (modal child window, URL-hash routing); shows header (name/CPU/MEM), per-PID table (pid, name, command, cpu, mem) with row select, **Stop** (graceful) / **Force stop** buttons with `confirm()` dialogs; kills all PIDs of the group or just the selected one; refreshes detail observable after kill.
2. **Sort**: process list sortable by CPU or MEM only (buttons in header); no search/filter in v1 despite SPEC mentioning it.
3. **Config**: settings UI edits `Config` (timings, colors, ping IP, web URL, network interface) persisted to `userData/config.json`; `gpu.enabled` is force-derived at boot.

### Pain points & migration-relevant findings

- `nodeIntegration: true` / `contextIsolation: false` — must be replaced (T6 comparison point).
- All IPC payloads re-serialized as JSON strings per call; 250 ms CPU poll means ~4 JSON round-trips/sec plus 1 Hz process-list payloads.
- **GPU telemetry is effectively NVIDIA-only** (filters on `memoryUsed`); AMD/Intel/Apple Silicon are silently dropped and the widget is disabled when absent.
- Disk data fetched once on mount (no refresh); old `PartitionWidget` replaced but code paths still present; commented-out code throughout layout/engine.
- No process **search** (SPEC lists it as required), no per-core frequency, no disk I/O rates, no network multi-adapter view (single configured interface only).
- `si.cpuTemperature().main` is unreliable on Windows/most Linux VMs (depends on available sensors) and impossible on Apple Silicon without SMC access — T2 must verify per-OS feasibility.
- Duplicate network `v2` widget tree and dead widgets = cleanup target; zero test coverage anywhere; `tslint` config referenced but ESLint 9 also present.
- Window model is single-window + modal child windows — a replacement framework needs multi-window or overlay/modal support (feeds T4/T5/T7).
<!-- END SECTION: T1 -->

---

## 2. Telemetry Data Sourcing — Rust Ecosystem
<!-- SECTION: T2 -->

## Telemetry Deep Dive — Rust Ecosystem (Pure Rust, No Shell Spawning)

### Core Crate: `sysinfo` (v0.30+)

**`sysinfo`** is the foundational cross-platform crate (MIT/Apache-2.0, MSRV 1.95) that handles ~70% of the POC telemetry surface with pure Rust implementations (no shell spawning):

| Metric | API | Linux | Windows | macOS | Notes |
|--------|-----|-------|---------|-------|-------|
| **CPU overall load** | `Components::cpu_load()` | `/proc/stat` | `GetSystemTimes` | `host_processor_info()` | Returns overall + per-core usage (0.0–1.0) |
| **Per-core CPU usage** | `Components::new_all()` → `Cpu::cpu_usage()` | `/proc/stat` per-core | `GetSystemTimes` per-processor | `host_processor_info()` per-core | ~250ms update via refresh loop |
| **CPU frequency** | `Cpu::frequency()` | `/proc/cpuinfo` (MHz) | `WMIC CPU Get CurrentClockSpeed` *(WMI fallback)* | `sysctl hw.cpufrequency` | **Linux/macOS: reliable; Windows: WMI-dependent, often inaccurate or stale** |
| **CPU temperature** | `Component::Temperature` | `/sys/class/hwmon/*/temp*_input` | **Not supported** | **Not supported (Apple Silicon); Intel: SMC required (sudo)** | **Major gap**: See CPU Temp Caveats below |
| **Memory usage** | `Components::mem_available()` / `mem_total()` | `/proc/meminfo` | `GlobalMemoryStatusEx` | `host_statistics64(HOST_VM_INFO64)` | Bytes used/available, swap totals |
| **Swap usage** | `Components::swap_available()` / `swap_total()` | `/proc/meminfo` | `GetPerformanceInfo` | `xsw_sysctl` | Only if swap configured |
| **Process list** | `Components::processes()` → `Process` | `/proc/*/stat`, `/proc/*/status` | `CreateToolhelp32Snapshot` | `sysctl KERN_PROC` | Per-PID: name, pid, CPU%, mem RSS, cmdline |
| **Process CPU/mem** | `Process::cpu_usage()` / `Process::memory()` | `/proc/*/stat` utime/stime | `GetProcessTimes` | `proc_pid_rusage` | CPU% is instantaneous (refresh-dependent), mem is RSS bytes |
| **Process cmdline** | `Process::cmd()` | `/proc/*/cmdline` | `NtQueryInformationProcess` *(needs `windows-rs`)* | `proc_pidinfo(PROC_PIDLISTFDS)` | Returns `Vec<String>` (null-separated on Linux) |
| **Disk partitions** | `Components::disks()` → `Disk::total_space()` / `available_space()` | `/proc/mounts` + `statvfs` | `GetLogicalDriveStrings` + `GetDiskFreeSpaceEx` | `statfs` on mounted volumes | Returns total/available bytes per mount point |
| **Disk usage %** | Computed: `(total - available) / total` | Derived from `Disk` | Derived from `Disk` | Derived from `Disk` | |
| **Disk I/O rates** | **Not in sysinfo** | Need `/proc/diskstats` or `sysfs` | Need PDH `LogicalDisk` counters | Need `IOKit` / `IOStat` | **Gap**: Use `heim` or raw platform APIs |
| **Network interfaces** | `Components::networks()` → `NetworkData::received()` / `transmitted()` | `/proc/net/dev` | `GetIfTable2` | `getifaddrs` + `sysctl` | Bytes/sec requires delta between refreshes |
| **Network throughput** | Compute delta: `(bytes_now - bytes_prev) / interval` | Derived from `NetworkData` | Derived from `NetworkData` | Derived from `NetworkData` | Per-interface rx/tx B/s |

**Refresh model**: `sysinfo` uses a `refresh_kind(RefreshKind)` model to selectively update metrics. Call `components.refresh_cpu_specifics(RefreshKind::new().with_cpu_usage())` for CPU-only updates. For 250ms CPU polling, use `refresh_cpu()` which updates usage + load only.

---

### CPU Temperature: OS-by-OS Feasibility & Gaps

**Critical finding**: `sysinfo` does **NOT** provide CPU temperature via its cross-platform API. The v1 `si.cpuTemperature()` maps to **`systeminformation` (Node.js) which shells out** to `sensors` (Linux), `wmic` (Windows), or SMC tools (macOS). Pure Rust has **no equivalent single API**.

#### Linux: `hwmon` sysfs
- **Path**: `/sys/class/hwmon/hwmon*/temp*_input` (millidegrees Celsius)
- **Rust**: Raw file I/O or `procfs` crate (v0.16+): `procfs::hwmon::Hwmon::new()` → iterate sensors
- **Caveat**: Requires `CONFIG_HWMON` kernel support (present on all modern distros); sensor labels vary (`coretemp-isa-0000`, `k10temp-pci-00cb`, etc.); **not all CPUs expose per-core temp** (AMD often only package temp)
- **Privilege**: Unprivileged read; no sudo needed

#### Windows: **Gap — No Pure Rust Solution**
- **WMI approach**: `MSAcpi_ThermalZoneTemperature` class in `root\wmi` namespace (requires `windows-rs` + `wmi` crate)
  - Returns temperature in **kelvins × 100** (e.g., 31015 = 31.015°C)
  - **Unreliable**: Many consumer laptops/motherboards don't expose this class, or return bogus values (0K, 100°C+)
  - **No crate wrapper**: Would need raw COM via `windows-rs::WbemLocator`
- **Alternative**: No PDH counter or NT API for CPU temp; NVML doesn't cover CPU
- **Verdict**: **Treat as unsupported** on Windows (matches v1 behavior where `memoryUsed` filter drops non-NVIDIA GPUs silently)

#### macOS: Apple Silicon = **Impossible**; Intel = SMC with sudo
- **Intel Macs**: AppleSMC kext requires **`sudo`** or a signed+entitled helper binary
  - `sysctl` doesn't expose temps; need `IOKit` AppleSMC calls or `osx-cpu-temp` binary (v1 uses this via shell)
  - **Pure Rust**: `mach2` crate + `IOKit` FFI bindings (not publicly available in a stable crate)
  - **Privilege**: Root required; breaks unprivileged app model
- **Apple Silicon (M1/M2/M3)**: AppleSMC interface **removed**; thermal data only via **IOReport** framework
  - `stratorys-smi` (2026) uses `IOReportSimple` + `AppleSMC` for fans/power, but **no Rust crate exists**
  - **Verdict**: **Treat as unsupported** on macOS (no pure Rust path, privilege escalation required)

**Recommendation**: **Drop CPU temperature from POC** or make it an optional post-POC feature gated on OS + hardware detection. If kept, document clearly that it's Linux-only in v2.

---

### CPU Frequency: Per-Core vs. Average

- **`sysinfo` `Cpu::frequency()`**: Returns **average MHz** across all cores (Linux reads `/proc/cpuinfo`, macOS `sysctl hw.cpufrequency`, Windows WMI)
- **Per-core frequency**: 
  - **Linux**: `/sys/devices/system/cpu/cpu*/cpufreq/scaling_cur_freq` (kHz) — requires `cpufreq` driver (present on all modern systems)
  - **Windows/macOS**: **Not exposed** by `sysinfo`; would need raw platform APIs (e.g., `GetProcessorPerformanceState` on Windows, TSC calibration on macOS)
- **v1 behavior**: `/cpu/speed` returns **average GHz** only; per-core freq not collected
- **Recommendation**: Stick with average frequency (matches v1 contract); per-core is a stretch goal for post-POC

---

### Process Management: Kill/Terminate

**v1 uses `fkill` (Node.js)** which sends `SIGTERM` → `SIGKILL` (graceful → force).

#### Pure Rust Approach: `sysinfo` + Platform APIs

| Action | Linux/macOS | Windows | Crate |
|--------|-------------|---------|-------|
| **Graceful terminate** | `libc::kill(pid, SIGTERM)` or `Process::kill()` *(SIGKILL on Unix)* | `TerminateProcess(handle, 0)` *(no graceful equivalent)* | `nix` (Unix), `windows-rs` (Win) |
| **Force kill** | `libc::kill(pid, SIGKILL)` | `TerminateProcess(handle, 0x80000004)` | Same |
| **Process handle** | Not needed (signal-based) | `OpenProcess(PROCESS_TERMINATE, pid)` | `windows-rs` |

**Caveats**:
- **`sysinfo` `Process::kill()` sends `SIGKILL` on Unix** (not graceful); no built-in `SIGTERM` support
- **Graceful terminate**: Use `nix::sys::signal::kill(pid, Signal::SIGTERM)` on Unix; Windows has **no SIGTERM equivalent** (TerminateProcess is always abrupt)
- **Windows PID → handle**: Must call `OpenProcess` with `PROCESS_TERMINATE` access right; requires `windows` crate
- **Permissions**: Same-user processes: unprivileged; system processes: admin on Windows, root on Unix

**Recommendation**: Implement a thin wrapper:
```rust
pub fn terminate_process(pid: u32, force: bool) -> Result<(), String> {
    #[cfg(unix)] {
        let signal = if force { Signal::SIGKILL } else { Signal::SIGTERM };
        nix::sys::signal::kill(Pid::from_raw(pid as i32), signal)
            .map_err(|e| e.to_string())?;
    }
    #[cfg(windows)] {
        use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        let handle = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }
            .map_err(|e| e.to_string())?;
        unsafe { TerminateProcess(handle, 0) };
    }
    Ok(())
}
```

---

### GPU Metrics: Vendor-Specific Approaches

**v1 behavior**: `si.graphics()` filters on `memoryUsed !== undefined` → **effectively NVIDIA-only** (AMD/Intel/Apple Silicon silently dropped).

#### NVIDIA: `nvml-wrapper` (MIT/Apache-2.0)
- **Crate**: `nvml-wrapper` v0.10+ (uses `libloading` to dynamically load `libnvidia-ml.so` / `nvml.dll`)
- **API**: `Nvml::init()` → `device_by_index(0)` → `device.utilization()` / `device.memory_info()`
- **Metrics**: GPU usage %, VRAM used/total, fan speed, power draw, temperature
- **Cross-platform**: Linux (CUDA driver), Windows (NVML.dll), macOS (**NVIDIA GPUs removed in macOS 10.14+** — only Intel/AMD iGPU available)
- **Privilege**: Unprivileged; NVML library must be present (CUDA toolkit or driver)
- **Caveat**: **NVIDIA-only**; AMD/Intel require different approaches

#### AMD: `libamdgpu_top` / `sysfs` (Linux only)
- **Crate**: `libamdgpu_top` v0.11+ (MIT) wraps `amdgpu_top` C++ library
- **API**: Reads `/sys/class/drm/card*/device/gpu_busy_percent`, `mem_info_vram_used`, `mem_info_vram_total`
- **Metrics**: GPU usage %, VRAM used/total, power draw (if exposed)
- **Cross-platform**: **Linux only** (amdgpu driver); **no Windows/macOS support** in Rust ecosystem
- **Alternative**: AMD ADL (AMD Display Library) SDK for Windows — **no Rust crate**; would need C++ FFI or custom bindings
- **Privilege**: Unprivileged sysfs read on Linux

#### Intel: `gpu-intel-rs` / `sysfs` (Linux only)
- **Crate**: `gpu-intel-rs` (GPL-3.0) or raw `/sys/class/drm/card*/device/` sysfs
- **API**: Intel GPU Top uses DRM ioctl (`DRM_IOCTL_I915_GET_PERFORMANCE_REPORT`); no stable Rust crate
- **Metrics**: GPU usage %, frequency (limited on consumer CPUs)
- **Cross-platform**: **Linux only**; **Windows**: PDH `GPU Process Memory` counters (Intel-specific, complex); **macOS**: No public API for Intel iGPU metrics
- **Privilege**: Unprivileged sysfs on Linux; may require root for some i915 perf counters

#### Apple Silicon: `IOReport` (macOS only)
- **No public crate**: `stratorys-smi` (2026) uses `IOReportSimple` + `AppleSMC` via Swift/Rust FFI
- **API**: `IOServiceMatching("IOAccelerator")` → `IORegistryEntryCreateCFProperty` for GPU active residency, core frequency
- **Metrics**: GPU utilization %, power draw (if exposed), core count
- **Cross-platform**: **macOS only** (M1/M2/M3); requires entitlements for production apps
- **Privilege**: **May require sudo** or code signing with `com.apple.developer.kernel.extended-memory-limit` entitlement

**Recommendation for POC**: **NVIDIA-only** (matches v1); document clearly that AMD/Intel/Apple Silicon are post-POC stretch goals. If multi-vendor GPU is required, treat as a **major architecture decision** (3× code paths, 3× testing, vendor SDK licensing).

---

### Network: Ping & HTTP Checks

#### ICMP Ping: `surge-ping` (MIT/Apache-2.0)
- **Crate**: `surge-ping` v0.8+ (actively maintained, better than `ping-rs`)
- **API**: `Client::new()` → `client.ping(addr, seq, timeout)` → returns RTT in ms
- **Cross-platform**: Linux (raw socket or UDP), Windows (ICMP via `IcmpSendEcho`), macOS (raw socket)
- **Privilege**: **Linux**: raw socket needs `CAP_NET_RAW` or `sudo`; **workaround**: use `ping_group_range` sysctl to allow unprivileged ICMP (present on most modern distros)
- **Caveat**: Windows implementation uses Windows ICMP API (not raw sockets); macOS may require entitlements for raw sockets in sandboxed apps
- **Recommendation**: Use `surge-ping` with fallback to `ping` binary (shelling out) if raw socket fails

#### HTTP Check: `reqwest` (MIT/Apache-2.0) or `hyper`
- **Crate**: `reqwest` v0.12+ (high-level HTTP client)
- **API**: `reqwest::get(url).await?` → check status code + latency
- **Cross-platform**: All (pure Rust TLS via `rustls` or native TLS)
- **Caveat**: v1 uses `si.inetChecksite()` which returns latency + response code; `reqwest` provides equivalent via `Instant` timing

**Alternative**: `netdev` crate (v0.27+) for network interface enumeration (already covered by `sysinfo::NetworkData`)

---

### Disk I/O Rates: Gap in `sysinfo`

**`sysinfo` does NOT provide disk I/O rates** (read/write bytes/sec). Options:

1. **`heim` crate** (v0.1+, Apache-2.0): `heim::disk::Disk::new()` → `snapshot.usage.read` / `write` (bytes/sec)
   - **Linux**: `/proc/diskstats`
   - **Windows**: PDH `LogicalDisk` counters
   - **macOS**: `IOKit` `IOBlockStorageDriver` statistics
   - **Caveat**: Older crate (last updated 2022); may have maintenance gaps

2. **`procfs` crate** (Linux only): `procfs::diskstats::DiskStat::new()` → read/write counters
   - **Not cross-platform**; would need separate Windows/macOS implementations

3. **Raw platform APIs**: 
   - **Linux**: `/proc/diskstats` (fields 6/10 = sectors read/written)
   - **Windows**: `GetProcessIoCounters` or PDH
   - **macOS**: `IOServiceMatching("IOBlockStorageDriver")` + `IORegistryEntryCreateCFProperty`

**Recommendation**: Use `heim::disk` for cross-platform disk I/O; if unmaintained, fall back to raw `/proc/diskstats` on Linux + document Windows/macOS as post-POC.

---

### OS-by-OS Capability Matrix

| Metric | Linux | Windows | macOS | Crate | Caveats |
|--------|-------|---------|-------|-------|---------|
| **CPU usage (overall + per-core)** | ✅ | ✅ | ✅ | `sysinfo` | Reliable |
| **CPU frequency (avg)** | ✅ | ⚠️ | ✅ | `sysinfo` | Windows WMI unreliable |
| **CPU temperature** | ✅ | ❌ | ❌ (Apple Silicon: impossible; Intel: sudo) | Raw sysfs / **None** | **Drop from POC or Linux-only** |
| **Memory usage** | ✅ | ✅ | ✅ | `sysinfo` | Reliable |
| **Swap usage** | ✅ | ✅ | ✅ | `sysinfo` | Only if swap configured |
| **Process list** | ✅ | ✅ | ✅ | `sysinfo` | Per-PID CPU%, mem RSS, name |
| **Process cmdline** | ✅ | ⚠️ | ✅ | `sysinfo` + `windows-rs` | Windows: `NtQueryInformationProcess` |
| **Process terminate (graceful)** | ✅ | ❌ | ✅ | `nix` (Unix) | Windows: no SIGTERM equivalent |
| **Process terminate (force)** | ✅ | ✅ | ✅ | `nix` / `windows-rs` | Reliable |
| **Disk partitions** | ✅ | ✅ | ✅ | `sysinfo` | Total/available bytes |
| **Disk I/O rates** | ✅ | ⚠️ | ⚠️ | `heim` or raw | `heim` unmaintained; raw APIs complex |
| **Network interfaces** | ✅ | ✅ | ✅ | `sysinfo` | Per-interface bytes |
| **Network throughput (B/s)** | ✅ | ✅ | ✅ | `sysinfo` delta | Compute from refresh deltas |
| **ICMP ping** | ⚠️ | ✅ | ⚠️ | `surge-ping` | Linux: `CAP_NET_RAW` or `ping_group_range`; macOS: entitlements |
| **HTTP check** | ✅ | ✅ | ✅ | `reqwest` | Reliable |
| **GPU: NVIDIA** | ✅ | ✅ | ❌ | `nvml-wrapper` | macOS removed NVIDIA support (10.14+) |
| **GPU: AMD** | ✅ | ❌ | ❌ | `libamdgpu_top` (Linux) | Windows: ADL SDK (no Rust crate) |
| **GPU: Intel** | ⚠️ | ❌ | ❌ | Raw sysfs (Linux) | Complex; no stable crate |
| **GPU: Apple Silicon** | ❌ | ❌ | ⚠️ | **None** | No public crate; IOReport + entitlements |

**Legend**: ✅ = reliable, ⚠️ = caveat/privilege/complexity, ❌ = not supported

---

### Recommended Crate Stack for POC

```toml
[dependencies]
# Core telemetry
sysinfo = "0.30"          # CPU, memory, processes, disks, networks
nix = "0.27"              # Unix process signals (SIGTERM/SIGKILL)
windows = "0.52"          # Windows API (process termination, WMI fallback)

# Network checks
surge-ping = "0.8"        # ICMP ping (cross-platform)
reqwest = { version = "0.12", features = ["json", "rustls-tls"] }  # HTTP check

# GPU (NVIDIA only for POC)
nvml-wrapper = "0.10"     # NVIDIA GPU metrics

# Optional (post-POC)
# heim = "0.1"            # Disk I/O rates (maintenance risk)
# procfs = "0.16"         # Linux-only sysfs access
```

**Excluded from POC** (document as post-POC stretch goals):
- CPU temperature (Linux-only, unreliable on Win/macOS)
- AMD/Intel/Apple Silicon GPU metrics (vendor-specific, no cross-platform crate)
- Per-core CPU frequency (not in `sysinfo`, complex platform APIs)
- Process search/filter (frontend concern, not telemetry)

---

### Privilege Requirements Summary

| Feature | Linux | Windows | macOS |
|---------|-------|---------|-------|
| **CPU/mem/process list** | Unprivileged | Unprivileged | Unprivileged |
| **Process terminate (same-user)** | Unprivileged | Unprivileged | Unprivileged |
| **Process terminate (system)** | Root/sudo | Admin | Root/sudo |
| **ICMP ping** | `CAP_NET_RAW` or `ping_group_range` | Unprivileged | Entitlements (sandboxed) |
| **NVIDIA GPU** | Unprivileged (NVML lib present) | Unprivileged (NVML.dll present) | N/A (no NVIDIA on macOS 10.14+) |
| **CPU temp (Linux)** | Unprivileged (sysfs) | N/A | N/A |
| **Disk I/O rates** | Unprivileged (`/proc/diskstats`) | Unprivileged (PDH) | Unprivileged (IOKit) |

**Verdict**: POC can run **unprivileged** on all 3 OSes if CPU temp + AMD/Intel GPU are dropped.

---

### Known Failure Modes & Edge Cases

1. **`sysinfo` refresh lag**: Calling `refresh_cpu()` too frequently (<100ms) can cause CPU spike in the telemetry thread itself; benchmark on target hardware.
2. **Process list explosion**: On systems with >10k processes, `sysinfo` iteration can take 50–100ms; consider batching or caching.
3. **Network interface churn**: Hot-plug USB Ethernet adapters can cause `NetworkData` to become stale; handle `None` gracefully.
4. **Windows WMI timeouts**: WMI queries can hang for 5–10s on misconfigured systems; use timeouts or skip WMI-dependent metrics (CPU freq).
5. **NVIDIA driver missing**: `nvml-wrapper` `Nvml::init()` returns error if NVML library absent; check for this before polling.
6. **macOS sandboxing**: Sandboxed apps cannot use raw sockets for ICMP; use UDP-based ping or document limitation.
7. **Linux `ping_group_range`**: Many distros (Ubuntu, Fedora) set this to allow unprivileged ICMP; others (Arch, Alpine) require `CAP_NET_RAW`.

---

### Sources

- **sysinfo**: https://github.com/GuillaumeGomez/sysinfo | https://docs.rs/sysinfo/latest/sysinfo/
- **nvml-wrapper**: https://docs.rs/nvml-wrapper/latest/nvml_wrapper/ | https://crates.io/crates/nvml-wrapper
- **surge-ping**: https://docs.rs/surge-ping/latest/surge_ping/ | https://crates.io/crates/surge-ping
- **libamdgpu_top**: https://crates.io/crates/libamdgpu_top (AMD GPU sysfs, Linux only)
- **nix**: https://docs.rs/nix/latest/nix/ (Unix signal handling)
- **windows-rs**: https://github.com/microsoft/windows-rs (Windows API bindings)
- **heim**: https://github.com/heim-rs/heim (disk I/O, maintenance status uncertain)
- **procfs**: https://crates.io/crates/procfs (Linux sysfs/procfs access)
- **Apple Silicon IOReport**: stratorys-smi (2026) — no public Rust crate; Swift/Rust FFI required
- **v1 `systeminformation`**: https://github.com/sebhildebrandt/systeminformation (Node.js telemetry library)

<!-- END SECTION: T2 -->

---

## 3. Telemetry Data Sourcing — C++, Dart/Flutter, and Node/NAPI-RS
<!-- SECTION: T3 -->

## Telemetry Deep Dive — C++, Dart/Flutter, and Node/NAPI-RS

*All versions/dates below verified 2026-12-19 against crates.io, npm registry, pub.dev, and repo source trees.*

### A. C++ Direct OS APIs — the `btop++` / Mission Center pattern

#### Reference implementation 1: `btop++` (Apache-2.0, ~35.8k stars, last push 2026-12-16 — very active)

**Architecture** (verified from repo tree): one `collect()` interface per platform, implemented per-OS in `src/linux/btop_collect.cpp`, `src/freebsd/`, `src/openbsd/`, `src/netbsd/`, and macOS; core UI is platform-independent. Data lives in shared namespaces (`Cpu`, `Mem`, `Net`, `Proc`, `Gpu`) in `src/btop_shared.hpp`. A background "Runner" thread collects at configured intervals.

Key sourcing facts relevant to our contract:

- **Linux**: pure `/proc` + `/sys` parsing (`/proc/stat`, `/proc/meminfo`, `/proc/diskstats`, `/proc/net/dev`, `/sys/class/hwmon`) — **zero shell spawning**, which is exactly the "no shell-spawn on hot poll paths" requirement from SPEC §2.3.
- **Temperatures**: Linux via hwmon; macOS via a **bundled AppleSMC C++ implementation** (`src/macos/smc.cpp`) — btop++ ships its own SMC reader (IORpc/IOPM calls, no sudo) and Intel `msr` reads. This is the strongest counter-example to "Apple Silicon temps are impossible": they're impossible *from Rust today*, not from C/C++ — but only because btop carries ~1k LOC of hand-maintained SMC code.
- **GPU**: NVIDIA via NVML, AMD via `/sys` amdgpu + ADL, Intel via a **vendored copy of `intel_gpu_top`** (i915/xe DRM ioctls) under `src/linux/intel_gpu_top/`. Confirms T2's finding that multi-vendor GPU = vendored vendor code, but shows C++ is where that code exists.
- **Cost of this approach**: the whole cross-platform burden lands on us. btop++ has ~15 years of per-OS edge-case fixes; there is **no reusable C++ telemetry library** — we'd be writing and maintaining our own `btop_collect.cpp` equivalents for 3 OSes.

#### Reference implementation 2: Mission Center (GPL-3.0-or-later, GitLab `mission-center-devs`, v1.2.0, **Linux-only**)

Verified from its `Cargo.toml`/repo (it is **Rust + GTK4/libadwaita**, not C++ — the C++ part is the vendored **NVTOP** submodule under `gng/platform-linux/3rdparty/nvtop`):

- Telemetry: `sysinfo` 0.40 + `ash`/`drm`/`khronos-egl` (Vulkan/DRM GPU probes) + `udisks2`/D-Bus (disk) + `zbus` + vendored NVTOP (3rd-party C++) for GPU.
- **Limitations documented in its own README**: Intel GPU monitoring only Broadwell+; per-process network needs manual nethogs setup. **No Windows/macOS support exists** despite community forks — a cautionary data point that even a polished GUI monitor team couldn't justify the Win/mac porting cost.
- GPL-3.0: fine to *learn from*, but its code can't be linked into an MIT/Apache product.

**C++ verdict for our stack**: highest ceiling on capability (Apple Silicon SMC, Intel GPU ioctls) but 100% of cross-platform maintenance is self-funded. Maintenance burden: **very high**. Packaging: trivial per-OS (single static binary), cross-compilation painful (macOS needs Xcode toolchain; Windows needs MSVC/MinGW matrix). Privileges: same as Rust raw APIs (unprivileged except AppleSMC on Intel Macs where btop's IOPM trick avoids sudo).

---

### B. Dart/Flutter — platform channels vs `flutter_rust_bridge`

#### The bridge options

| Option | Status (verified 2026-12-19) | Notes |
|---|---|---|
| **`flutter_rust_bridge` v2.13.0** (MIT, crates.io & pub.dev, ~5.5k stars, pushed 2026-12-19 — very active) | Codegen bridge: arbitrary Rust types → Dart, `async fn` support, SSE codec "several times faster" for streams, Rust→Dart callbacks | The only sane way to reuse the entire T2 Rust stack (`sysinfo`, `surge-ping`, `reqwest`) from Flutter. Codegen step in CI; Rust toolchain required for desktop builds anyway. |
| **Hand-rolled platform channels** (`MethodChannel`/`EventChannel` per OS) | Built into Flutter | We'd write Kotlin/Swift/C# host code per metric per OS — effectively reimplementing `sysinfo` 3×. **Reject.** |
| Pure-Dart packages | `system_monitor_kit` 1.0.4 (4 mo old, 15 downloads, estimated values on desktop — reject); `easy_monitoring` 0.1.2 (6 days old, Rust/sysinfo+gfxinfo inside — too immature to trust, but validates the FRB pattern); classic `sysstat`/`system_info`/`systemmonitor` are **Android-only or abandoned** (last publish 2021–2023) | **No trustworthy pure-Dart desktop telemetry exists.** |

So Flutter ⇒ Rust FFI or nothing. Once `flutter_rust_bridge` is in the picture, telemetry capability is *identical to T2's pure-Rust matrix* (same `sysinfo` 0.40.5, same NVIDIA-only GPU, same CPU-temp gaps) — the deltas are all around it:

- **Cost**: extra toolchain (Flutter SDK ~1–2 GB, Dart AOT), codegen in the build loop, and per-platform plugin plumbing (Linux needs `CMake`+GTK; Windows MSVC; macOS Xcode). Bundle: Flutter desktop binaries run **~15–25 MB** minimum before app code (vs single Rust binary ~3–8 MB).
- **Idle footprint**: Flutter engine + Skia/Impeller per window; comparable to or worse than Electron for a *monitoring* app whose whole job is being invisible.
- **Privileges**: identical to the Rust stack (unchanged by the UI layer).

**Flutter verdict**: telemetry parity with pure Rust is real and easy via FRB, but we pay a full second UI stack + heaviest toolchain of any candidate to get there. Maintenance burden: **medium-high** (three toolchains: Rust, Dart, Flutter engine updates). Cross-compilation/CI: the most complex of all candidates (flutter build + cargo + codegen + 3 OS runners).

---

### C. Node/Electron — `systeminformation` vs `napi-rs` Rust addon

#### Ground truth on `systeminformation` (MIT, ~3.2k stars, pushed 2026-12-19; **v6.0.5** on npm 2026-12; v1 uses ^5.29)

v6 is a **complete TypeScript rewrite** (Node ≥ 20, promise-only, `graphics()` split into `gpu()`/`displays()`, renames like `currentLoad()`→`cpuCurrentLoad()`). Inspecting the actual v6 source tree confirms **it is a shell-command orchestrator on all three OSes**, not a native library:

| Metric (v1 route) | v6 implementation (verified in `src/{linux,darwin,windows}/*.ts`) | Shell spawns per call? |
|---|---|---|
| `/cpu/usage` (`cpuCurrentLoad`) | `/proc/stat` (Lin), `sysctl`/`exec` (Dar), PowerShell/WMI (Win) | Linux: no; **macOS/Windows: yes** |
| `/process/info` (`processes`) | Linux: **`ps -axo pid,ppid,pcpu,...` exec** (2 call sites); Windows: **PowerShell `Get-Process`/`Get-CimInstance`**; macOS: `ps` exec | **Yes on all 3** |
| `/cpu/temperature` | Linux: `sensors` binary exec + hwmon; Intel mac: `osx-temperature-sensor` native module; **Apple Silicon: optional `macos-smc` npm addon (node-gyp native build)**; Windows: PowerShell `Get-CimInstance` WMI | **Yes** (or optional native deps) |
| `/disk/partition/info` (`fsSize`) | Linux: `statfs` with **`df` exec fallback**; Windows: PowerShell `Get-CimInstance Win32_LogicalDisk` | Sometimes |
| Disk I/O | Linux: `/proc/diskstats`; Windows: **PowerShell `Win32_PerfRawData_PerfDisk_PhysicalDisk`**; macOS: `ioreg` exec | **Yes on Win/mac** |
| `/network/ping` (`inetLatency`) | **`ping` binary exec on every OS** (Windows: `ps.exec('ping host -n 1')`, stdout parsing) | **Yes** |
| GPU (`gpu()`) | NVIDIA: **`nvidia-smi` exec** (`src/common/nvidia.ts`, 5 call sites); others via WMI `Win32_VideoController` (no `memoryUsed`) | **Yes** |

Consequences for v1→v2: (1) at v1's polling rates (250 ms CPU, 3 s process list) the **Windows build spawns/streams PowerShell repeatedly** — `powerShellStart()`/`powerShellRelease()` was added in v6 *specifically* to pool persistent PowerShell processes, i.e. the maintainers acknowledge the overhead; (2) every metric depends on external binaries whose presence/format varies (`sensors`, `ping`, `nvidia-smi`, PowerShell ConstrainedLanguage mode — v5.33.33 changelog: "powerShell support ConstrainedLanguage"); (3) v6 migration is non-trivial (callbacks removed, async-everything, renamed fns) — but v1 is pinned at ^5.29 so this is a *choice point*, not a forced break. `systeminformation` also has no test-visible SLA on 250 ms polling: each `processes()` call is a `ps` fork (~30–80 ms on big systems) which is fine at 3 s but would be fatal if reused for faster loops.

#### `napi-rs` Rust addon path (the modernized-Electron telemetry upgrade)

- **`napi-rs` / `napi` crate 3.17.0** (crates.io, updated 2026-12-07; `napi-derive` 3.8.0; repo active, pushed 2026-12-17). Repo LICENSE file is MIT (GitHub reports "Other" because of bundled-component notices — the toolkit itself is MIT).
- Reuse the **entire T2 stack** (`sysinfo` 0.40.5, `surge-ping`, `reqwest`, `nvml-wrapper`) behind a NAPI addon; exposes typed functions + `napi` threadsafe functions / `tokio` runtime for push-style streams to the renderer (kills the JSON-string-per-call pattern from T1).
- **Build/packaging cost** (the real price): must build & ship prebuilt `.node` binaries per platform/arch via `napi cross-platform` + GitHub Actions matrix — linux-x64/gnu, linux-arm64 (gnu+musl), win32-x64 (MSVC), darwin-x64 + darwin-arm64. Add `@napi-rs/cli` to the Electron packaging (`electron-builder` supports `.node` bundling natively). This is *solved* tooling, but it's a CI matrix + release-engineering obligation `systeminformation` never imposes on users.
- Telemetry capability then **equals the T2 pure-Rust matrix** (NVIDIA-only GPU, no Windows CPU temp, etc.) with zero shell spawning anywhere.
- **Hybrid option worth noting**: keep `systeminformation` only for the rare/cold paths (hardware inventory at startup) and use the Rust addon for all hot poll paths (CPU/mem/process/net). Reduces addon API surface at the cost of keeping a Node dep.

**Node verdict**: `napi-rs` is a strict improvement over `systeminformation` on every axis SPEC cares about (no shell spawns, typed payloads, push streams, single source of truth with the Rust UI candidates — the *same* addon could back Tauri later), at the cost of one native-build CI matrix.

---

### D. Comparative summary

| Axis | C++ direct (btop pattern) | Flutter + FRB→Rust | Electron + `systeminformation` (v1 as-is) | Electron + `napi-rs`→Rust |
|---|---|---|---|---|
| Shell spawns on hot paths | None | None (Rust side) | **Yes** (`ps`, `ping`, PowerShell, `nvidia-smi`) | None |
| Telemetry capability ceiling | **Highest** (AppleSMC C++, Intel DRM ioctls) | = T2 Rust matrix | Broadest *out of box* but via external binaries | = T2 Rust matrix |
| Code we must maintain | **All of it** (3 OS collectors) | Rust stack + Dart glue + codegen | Nothing (upstream) but no control/SLA | Rust stack + NAPI shim |
| Toolchain/CI complexity | Medium (CMake, 3 compilers) | **Highest** (Flutter+Rust+codegen+3 OS) | Lowest | Low-Medium (napi prebuild matrix) |
| Idle overhead of approach | n/a (library) | Flutter engine (~+100–200 MB RSS class) | Electron already counted; si adds fork spikes | Electron already counted; addon ~0 |
| Privileges | Same as raw OS APIs | Same as T2 | Same, plus external binary presence | Same as T2 |
| License | Apache-2.0 (btop) to learn from; Mission Center GPL-3.0 **can't link** | MIT all around | MIT | MIT |

**Cross-cutting gotchas for downstream tasks (T6–T9):**
1. If T6 evaluates Tauri/Electron, the telemetry story "Rust core + thin bindings" is **shared** between `napi-rs` (Electron) and Tauri's native command layer — favor whichever UI wins, the telemetry crate stack is identical (T2).
2. `systeminformation` v6's optional `macos-smc` native addon **does read Apple Silicon SMC temps** (Tp*/Te* sensors, fans, GPU temp via `gpu().temperatureGpu`) — the only *packaged* path to Apple Silicon temps found anywhere; if CPU temp becomes a hard requirement, this is the pragmatic (if Node-only) answer, or port btop++'s `smc.cpp`.
3. Windows PowerShell dependency in `systeminformation` breaks under ConstrainedLanguage mode (enterprise policies) — another argument for the Rust addon.
4. No C++ or Dart "library" option exists that we could adopt wholesale; both are build-it-yourself.

### Sources

- btop++ repo & tree: https://github.com/aristocratos/btop (`src/{linux,macos,freebsd}/btop_collect.cpp`, `src/macos/smc.cpp`, `src/linux/intel_gpu_top/`) — Apache-2.0, pushed 2026-12-16
- btop architecture overview: https://deepwiki.com/aristocratos/btop/1-overview
- Mission Center: https://missioncenter.io/ | repo https://gitlab.com/mission-center-devs/mission-center (v1.2.0; `Cargo.toml` shows `sysinfo` 0.40, gtk4, vendored NVTOP under `gng/platform-linux/3rdparty/nvtop`; GPL-3.0; Linux-only per README)
- `flutter_rust_bridge`: https://crates.io/crates/flutter_rust_bridge (2.13.0, updated 2026-09-12) | https://github.com/fzyzcjy/flutter_rust_bridge (MIT, active) | pub.dev `flutter_rust_bridge` 2.13.0 (2026-08-23)
- Dart package survey: pub.dev `system_monitor_kit` 1.0.4, `easy_monitoring` 0.1.2 (Rust/sysinfo-backed, brand new), `system_info` 1.0.1 (2021, Android), `system_monitor` 1.0.6 (2023)
- `systeminformation` v6.0.5 (npm registry, MIT, Node ≥20): https://systeminformation.io/v6/migration.html | source-level verification of shell-outs: `src/linux/processes.ts` (`ps -axo`), `src/windows/inet-latency.ts` (`ping` exec), `src/windows/disks-io.ts` (PowerShell `Win32_PerfRawData_PerfDisk_PhysicalDisk`), `src/common/nvidia.ts` (`nvidia-smi`), `src/darwin/cpu-temperature.ts` (`osx-temperature-sensor` + optional `macos-smc`), `src/darwin/cpu.ts` (`sysctl`/`ioreg` exec)
- `macos-smc` npm 1.2.0 (node-gyp addon, darwin-only, "SMC reader … temperatures, frequencies, power and fans"): https://www.npmjs.com/package/macos-smc
- `napi-rs`: https://github.com/napi-rs/napi-rs (active, pushed 2026-12-17; LICENSE = MIT) | crates.io `napi` 3.17.0 / `napi-derive` 3.8.0 (updated 2026-12-07)
- `sysinfo` crate current: crates.io 0.40.5 (updated 2026-11-30)

<!-- END SECTION: T3 -->

---

## 4. UI Frameworks — Pure Rust GPU (`iced`, `egui`, `GPUI`)
<!-- SECTION: T4 -->

## UI Framework Deep Dive — Pure Rust GPU Frameworks (`iced`, `egui`, `GPUI`)

*All versions/dates verified 2026-12-19 against crates.io API, GitHub repos, and official docs. Evaluated against the T1 visual contract (dot-grid, annulus rings, segmented bars, hexagons, Voronoi blobs, >3:1 responsive grid, modal detail window) and SPEC §2.*

### Snapshot

| | `iced` | `egui` / `eframe` | `GPUI` (Zed) |
|---|---|---|---|
| **Latest version** (crates.io, 2026-12-19) | **0.14.0** (2026-12-07) | **0.38.1** (2026-12-15) | **0.3.0** (2026-12-09) |
| **License** | MIT | MIT OR Apache-2.0 | Apache-2.0 |
| **Stars / health** | ~32k stars, 7k commits, updated Dec 12, 2026; sponsored by Burstly (hecrj) | ~31k stars; sponsored by Rerun; emilk — very high cadence | 6,413 commits, pushed Dec 19, 2026 (daily); backed by Zed Industries full-time; ~900k total downloads |
| **Architecture** | Retained-mode, Elm/TEA (`update`/`view`), reactive rendering since 0.14 | **Immediate-mode** — full UI rebuild every frame, repaint-on-demand | Retained element tree + immediate paint; React-like views, explicit state (`cx.notify()`) |
| **Renderer** | `iced_wgpu` (wgpu) with `tiny_skia` software fallback; **zero unsafe core** | `epaint` tessellation → wgpu glow; glow fallback for old GPUs | **Direct platform APIs: Metal, DirectX 11, wgpu (Linux), WASM** — no common GL/wgpu layer on Win/mac |
| **Platform backends** | winit (X11 + **Wayland**, Win32, Cocoa) | winit (X11 + **Wayland**, Win32, Cocoa) | X11 **and** Wayland (opt-in features `gpui_platform/wayland`, `/x11`), Windows (DirectX 11), macOS (Metal); FreeBSD; browser WASM; iOS experimental |
| **Version churn risk** | 0.x, semi-annual breaking releases (0.13→0.14 migration guide exists) | 0.x but famously stable API; changelog-driven | **Explicit pre-1.0 breaking changes** ("releases can include breaking API changes"); no MSRV policy, tracks nightly-adjacent stable |

---

### Custom 2D vector graphics support (the core requirement — T1 primitives)

#### `iced` 0.14 — best primitive-level fit

- **`canvas` widget** ([widget/src/canvas.rs](https://github.com/iced-rs/iced/blob/master/widget/src/canvas.rs)): `canvas::Program::draw()` returns `Vec<canvas::Geometry>` built from `canvas::Frame` with a retained-mode drawing API — `Path::circle()`, arcs, bezier curves, `frame.fill()`, strokes, gradients, text. This maps **directly** onto the v1 SVG primitives: annulus segments = two arcs + fill rule; dot grid = many small circle fills; hexagons = polygon paths; the Voronoi disk widget = per-cell filled polygons (the hand-rolled Voronoi math from [diskAnalyzer.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/util/voronoi/diskAnalyzer.ts) ports to Rust unchanged — only the SVG-emitting draw calls change).
- **Escape hatch to raw geometry**: `advanced::graphics::mesh::Mesh2D` via the `Widget` trait (`examples/geometry`) — per-vertex colors, arbitrary triangle lists, single-draw-call solid-color batches (since 0.13). Also `draw_mesh_cache` in the `mesh::Renderer` trait (0.14) for cached geometry.
- **Shaders**: `Shader` widget since 0.13; `shader::Pipeline` trait added in 0.14 for easier wgpu resource management (#2876).
- **Text as geometry**: vectorial text for `Canvas` (0.13, #2204) — enables the v1 "dynamic text" inside rings.
- 60–120 FPS resizing: geometry re-tessellation per resize frame is a canvas `Program::draw` call — fine; 0.14 added "layout consistency" work reducing resize jitter.

#### `egui` 0.38 — strongest custom-paint ergonomics, immediate-mode idiom

- **`Painter` + `Shape` enum** ([epaint shapes](https://github.com/emilk/egui/blob/main/crates/epaint/src/shapes/shape.rs)): `Shape::Vec`, `CircleShape`, `RectShape`, `EllipseShape`, `PathShape`, `QuadraticBezierShape`, `CubicBezierShape`, `Mesh` (arbitrary triangles + texture ids), `TextShape`, plus recursive nesting. Custom widgets are `ui.painter()` / custom `Widget::ui()` implementations — no separate canvas indirection.
- **`Shape::Callback` / `PaintCallback`**: escape hatch into a **raw wgpu render pass** (or wgpu outside egui) — highest ceiling for procedural effects (e.g., a shader-based Voronoi field, animated gradients) while keeping egui's widget system around it.
- **`egui::Tessellator`** with feathering/tolerance control; anti-aliased strokes natively.
- The whole v1 UI can be written as ~6 custom immediate-mode widgets in one file per widget; per-frame rebuild cost for a monitor-sized UI is small (see footprint below).
- **No built-in charts** in egui core (unlike iced's `chart`): the segmented history bars are custom-painted anyway, so parity with iced here is moot.

#### `GPUI` 0.3 — capable but highest-effort path

- Custom painting = implementing the `Element` trait (`request_layout` / `paint(&mut self, cx: &mut PaintContext, window: &Window)`), drawing into a GPU quad/sprite/path batch; official examples cover **custom shaders**, SVG rendering (`svg` example with dragon artwork), and virtualized lists.
- No high-level "canvas frame" API like iced's — every primitive (arc tessellation, stroke joins) is on us or on a helper crate.
- `gpui-kit` (longbridge) adds 75+ components, data tables, charts, docking, accessibility, and UI integration tests — a real ecosystem signal, but third-party and GPUI-version-coupled.
- Rendering target split (Metal / D3D11 / wgpu) means custom shader code is effectively **per-platform** (MSL vs HLSL vs WGSL) — a real cost for the "same shader everywhere" aspiration.

---

### Responsive layouts, multi-window & modal overlays (T1 requirement)

| Need | `iced` 0.14 | `egui` 0.38 | `GPUI` 0.3 |
|---|---|---|---|
| **Grid/rows layout** | `grid` widget (#2885), `column`/`row` with `wrap` — good fit for the >3:1 point-grid engine | `Grid`, `horizontal_wrap` manual | Flexbox-first (Tailwind-like method chaining) — closest to CSS mental model from React |
| **Multi-window** | ✅ Since **0.13** (#1964); `window` tasks for size/resize/drag (#2633, #2642), `monitor_size` task | ✅ Multi-viewport since 0.24 (`ViewportCommand`, `create_window`); 0.38.0 added `egui::EmbeddedView` | ✅ Window/panel entities are core (Zed's model); multi-window & split panes proven in Zed |
| **Modal / detail overlay** | `overlay` module (modal, toasts, drag-drop; 0.14 added `overlay::menu::Style::shadow`) — covers v1's `detail.html` modal child window as an in-app overlay (arguably better than a second OS window) | `Area`/`Constraint` layers + `egui::modal`-style patterns; manual but flexible | `Modal`/layer system used throughout Zed; also `float` widget (#2916) |
| **Scrollable process table** | `table` widget (#3018) + `scrollable` `auto_scroll` (#2973) + smart scrollbars (#2922) — v1's per-PID table is close to drop-in | Manual `Scope`-based table (community crates: `egui_table`, `egui_extras::TableBuilder` — virtualized, handles 10k rows) | `Table` handling in gpui-kit; Zed does millions-of-lines tables in production |
| **HiDPI** | winit scale factor + `Rescaled` window event (#3001) | `pixels_per_point` everywhere; mature multi-monitor scaling | Native per-platform scale handling in Zed |

**Verdict on layout**: all three can express the T1 layout. `iced` maps most literally (widgets + canvas per v1 component); `egui` is the most code-direct; `GPUI` has the most polished layout *engine* but the least "widget library" out of the box.

---

### Idle CPU/RAM footprint & 60–120 FPS behavior

- **`egui`**: repaints **only on interaction or explicit `request_repaint`** — "if your app is idle, no CPU is wasted" (maintainer statement). Typical frame cost quoted at **1–2 ms** for normal UIs. A system monitor naturally calls `request_repaint()` on each telemetry tick (e.g., 250 ms CPU poll → 4 repaints/s when nothing else happens), so idle cost ≈ a few ms/s. Per-frame immediate rebuild cost scales with widget count — v1's UI is modest (dozens of widgets), so fine. RAM: single process, wgpu + font atlas; typically **~80–150 MB RSS** for a real egui app (epaint meshes for huge scrolling areas are the known footgun — mitigate with `egui_extras` virtualization).
- **`iced`**: 0.14's **reactive rendering** (#2662) — widgets no longer auto-redraw; you must `shell.request_redraw()` (the 0.13→0.14 migration's biggest behavioral change). Idle cost similarly driven by telemetry-tick redraws; retained geometry via `canvas::Cache` `draw_with_bounds` (#3035) avoids re-tessellating static layers (dot grid!) every frame. RAM comparable to egui; wgpu pipeline + geometry caches.
- **`GPUI`**: designed for **120 fps** direct-to-Metal/D3D11 rendering; Zed's real-world footprint is the evidence — a full IDE runs at low hundreds of MB with near-zero idle CPU (redraw on input/notify only). For a monitor app, GPUI would be the lightest of the three *at steady state*, but that's a marginal win; the framework's cost shows up elsewhere (below).
- **All three**: on Linux Wayland/X11 the wgpu/glow backend respects `present_mode`/vsync (`vsync` field in iced 0.14 `window::Settings`, #2837); at 250 ms data cadence, 60 FPS rendering only matters during resize/hover — none of these frameworks struggle with that.

---

### Cross-platform stability (Linux X11/Wayland, Windows, macOS)

- **`iced`**: winit-based; X11 + Wayland + Win32 + Cocoa all first-class; the `tiny_skia` software renderer is a genuine fallback for driver-less VMs/CI. Zero-unsafe core reduces platform-driver UB risk. Main caveat: 0.x breaking releases land ~2×/year and 0.13→0.14 required real migration work (widget API `on_event`→`update`, mandatory redraw requests, style types) — budget a migration pass per major.
- **`egui`/`eframe`**: the most battle-tested of the three (11.2M recent eframe downloads; runs everywhere including WASM). winit Wayland support mature; glow fallback covers ancient GPUs. Windows DPI + fractional scaling well-trodden. Lowest surprise-factor.
- **`GPUI`**: youngest story despite production pedigree. The **standalone** `gpui` + `gpui_platform` crate split is recent (crates first published under the current model 2025→2026; `gpui` on crates.io only reached 0.3.0 with the split in late 2026). Its platform layer needs **manual `[patch.crates-io]` forks** (zed-industries/calloop, khronos-egl) to fix real Linux bugs — documented in its own README as a consumer responsibility. No MSRV guarantee. Wayland is an opt-in feature flag (`gpui_platform/wayland`) — supported but visibly newer than the X11 path. It *is* what Zed ships on all 3 OSes today, so ceiling is proven; floor (docs/examples for non-Zed embedders) is thinner.

---

### Ecosystem maturity, docs & AI-agent codegen friendliness

- **`iced`**: official docs + example gallery (incl. `geometry`, `canvas`, `shaders`, `multi_window`); `comet` debugger + devtools foundations + time-travel debugging (0.14) — unusually strong introspection for a Rust GUI. Elm architecture is **extremely LLM-friendly**: state/Message enums + pure `view()` functions produce highly patterned code that models generate reliably; huge training-data presence.
- **`egui`**: the single largest pure-Rust GUI corpus on the internet (docs, demos, `egui` crates ecosystem, web playground). Immediate-mode `update()`-style code is trivially generatable; `eframe::App` template is a 20-line known shape. `egui_kittest` (below) gives agents a deterministic verify-loop. Main LLM hazard: immediate-mode code re-generated wholesale each edit can drift visually — mitigate with kittest snapshots.
- **`GPUI`**: docs site (gpui.rs) is new but genuinely good; official examples cover layout/text-input/virtualized-lists/**custom shaders**/menus/AccessKit; the repo even ships `AGENTS.md` and scoped `.agents/skills` — the most agent-native repo of the three by construction. But API surface churn (pre-1.0 breaking changes + no MSRV) means generated code rots faster than for egui/iced.

### Headless / automated verification hooks (detail in T7)

- **`iced`**: `iced_test` crate **0.14.0** (published in lockstep, 2025-12-07) — `Simulator` simulates interactions and queries produced `Element`s headlessly; plus first-class end-to-end testing (#3059).
- **`egui`**: `egui_kittest` **0.38.1** (2.5M recent downloads) — AccessKit-based interaction tests + **PNG snapshot tests** with per-platform tolerance config (`kittest.toml`, YIQ pixel distance, `max_failed_pixels`), `wait_for_loading`, even a video recorder plugin; `wgpu` feature renders offscreen.
- **`GPUI`**: `#[gpui::test]` + `TestAppContext` / `VisualTestContext` (test-support feature); 2026 work added **headless wgpu screenshot capture** (`TestAppContext::build_with_assets` + `Window::render_to_image`, PR #746/#816) and `Window::painted_quads` introspection; third-party `gpui-shot` for screenshots. All moving fast, API not yet settled.

---

### Fit-to-requirement scorecard

| SPEC criterion | `iced` | `egui` | `GPUI` |
|---|---|---|---|
| Custom 2D vector/procedural visuals | ✅✅ canvas + Mesh2D + shaders | ✅✅ Painter/Shape + wgpu callbacks | ✅ element paint + shaders (per-platform) |
| Voronoi/blob + annulus + dot-grid port | ✅ near 1:1 from SVG code | ✅ direct re-implementation, simplest API | ⚠️ primitives on you |
| Responsive >3:1 layout + modal overlays | ✅ grid + overlay | ✅ manual but easy | ✅✅ flexbox + Modal |
| Idle overhead | ✅ reactive (0.14) | ✅✅ repaint-on-demand | ✅✅ |
| Cross-platform day-1 stability | ✅ winit, tiny-skia fallback | ✅✅ most proven | ⚠️ proven-in-Zed but patch forks, no MSRV, opt-in Wayland |
| Headless agent verification | ✅ iced_test | ✅✅ egui_kittest snapshots | ⚠️ new, unstable API |
| Ecosystem/docs/AI-codegen | ✅ Elm pattern | ✅✅ biggest corpus | ⚠️ good docs, fast churn |
| License | MIT | MIT/Apache-2.0 | Apache-2.0 |

### Recommendation (within T4 scope)

1. **`egui`/`eframe`** — strongest overall for this app: immediate-mode custom painting is the shortest path from v1's SVG components to Rust, repaint-on-demand idles at ~zero, `egui_kittest` gives the autonomous loop a screenshot-diff verify mechanism no pure-Rust rival matches today, and it's the lowest-stability-risk choice. Watch-out: no built-in chart/table widgets for our exact look (we're custom-painting anyway) and per-frame rebuild discipline matters if the widget count grows.
2. **`iced` 0.14** — close runner-up; best *structural* fit (Elm architecture + canvas + overlay modals + 0.13 multi-window) and the tiny-skia fallback is valuable in CI/VMs. Costs: semi-annual breaking migrations, and headless story (`iced_test` 0.14.0) is interaction-focused with screenshots still maturing.
3. **`GPUI` 0.3** — highest performance ceiling and the most agent-friendly repo culture, but pre-1.0 API churn, consumer-maintained dependency patches, per-platform shader targets, and a thin non-Zed embedder ecosystem make it the riskiest day-1 pick for a 3-OS monitor. Revisit if Zed's standalone-GPUI story stabilizes post-1.0.

### Sources

- iced 0.14.0 release notes (2026-12-07): https://github.com/iced-rs/iced/releases/tag/0.14.0 (reactive rendering #2662, headless testing #2698, e2e testing #3059, table #3018, grid #2885, `shader::Pipeline` #2876, canvas `draw_with_bounds` #3035, vsync #2837)
- iced 0.13→0.14 migration guide (community): https://gist.github.com/acul009/9cda37422742edeeff28bc2187392c91
- iced canvas widget & geometry example: https://raw.githubusercontent.com/iced-rs/iced/0.14.0/widget/src/canvas.rs | https://github.com/iced-rs/iced/blob/master/examples/geometry/src/main.rs
- iced repo stats (MIT, ~32k stars, updated Dec 12 2026): https://github.com/iced-rs/iced | crates.io API: `iced` 0.14.0, `iced_test` 0.14.0 (2025-12-07)
- egui 0.38.1 release (2026-12-15) & 0.38.0 `EmbeddedView`: https://github.com/emilk/egui/releases | crates.io: `egui`/`eframe`/`egui_kittest` all 0.38.1 (eframe recent downloads 11.19M)
- egui custom painting (`Painter`, `Shape`, `PaintCallback`): https://docs.rs/egui/latest/egui/struct.Painter.html | https://github.com/emilk/egui/blob/main/crates/epaint/src/shapes/shape.rs | https://github.com/emilk/egui/blob/main/crates/epaint/src/shapes/paint_callback.rs
- egui idle/repaint & 1–2 ms/frame statement: https://github.com/emilk/egui (README/FAQ) ; multi-viewport since 0.24: egui CHANGELOG
- `egui_kittest` config/snapshots: https://github.com/emilk/egui/blob/main/crates/egui_kittest/README.md
- GPUI README (Apache-2.0, macOS/Windows/Linux/FreeBSD/WASM, pre-1.0 warning, patch forks, Metal/D3D11/wgpu, 120fps): https://github.com/zed-industries/gpui (pushed 2026-12-19) | https://gpui.rs/
- GPUI testing docs (`#[gpui::test]`, `TestAppContext`, `VisualTestContext`, headless render #746/#816): https://gpui.rs/docs/concepts/testing | https://github.com/zed-industries/gpui/pull/746 | https://github.com/zed-industries/gpui/pull/816
- GPUI ecosystem: https://github.com/longbridge/gpui-kit | https://zed-industries.github.io/awesome-gpui/ | crates.io `gpui` 0.3.0 (updated 2026-12-09, ~605k recent downloads)

<!-- END SECTION: T4 -->

---

## 5. UI Frameworks — Declarative & Hybrid Native (`Slint`, `Flutter Desktop`, `Qt 6 / QML`)
<!-- SECTION: T5 -->
### 5.1 Versions & Licensing (verified 2026-12-19)

| Framework | Current release | Date | License | Licensing verdict for **over-the-top** |
|---|---|---|---|---|
| **Slint** (Rust `slint` crate) | **1.19.1** (GitHub release + crates.io, semi-rolling 1.x) | 2026-11-24 | Triple: `GPL-3.0-only` **OR** `LicenseRef-Slint-Royalty-free-2.0` **OR** `LicenseRef-Slint-Software-3.0` (crates.io metadata; full royalty-free text in repo `LICENSES/`) | ✅ Free for desktop apps **without** copyleft — but the royalty-free license requires attribution (`AboutSlint` widget in an About dialog, or "Made with Slint" badge on the download page) and forbids standalone/embedded redistribution. Acceptable for an OSS monitor; note it is **not** MIT/Apache. |
| **Flutter Desktop** (Dart) | **3.50.3 stable** (flutter_infra releases JSON; tag `3.50.3` on github.com/flutter/flutter) | 2026-12-10 | BSD-3-Clause (framework + engine) | ✅ Cleanest license of the three. Telemetry bridge `flutter_rust_bridge` **2.13.0** (MIT, crates.io, 2026-09-12) — per T3 this reuses the entire T2 Rust telemetry core unchanged. |
| **Qt 6 / QML** | **6.12.1** (qt/qt5 tags; 6.12 declared LTS 2026-09-30, supported to 2031); prior LTS 6.8 supported to 2029-10 | 2026-11-24 | Commercial **or** GPL-2.0/3.0 **or** LGPL-3.0 (per-module; qt5 repo `LICENSES/` confirms LGPL-3.0-only + GPL + commercial mix) | ⚠️ Workable via **LGPL-3.0 dynamic linking** (ship Qt libs unmodified/re-linkable), but adds real compliance work: no static linking, per-module license audit (some Qt modules are GPL/commercial-only), and the open-source build path is slower to get official binaries. |

Rust bindings for Qt via **`cxx-qt` 0.10.0** (MIT OR Apache-2.0, crates.io, 2026-08-24) exist but are a second toolchain layer on top of an already heavy stack; C++/QML remains the first-class path.

### 5.2 Custom graphics fit vs. the T1 visual contract

| T1 primitive | Slint | Flutter (+Rust FFI) | Qt 6 / QML |
|---|---|---|---|
| Dot-grid background | Trivial: `Rectangle` grid or one `Image` (SVG) — cheap either way | Trivial: `CustomPainter` or cached image | Trivial: `Canvas` / `Shape` / QML `Repeater` |
| Concentric annulus CPU rings (arc segments, 100-segment history ring) | ⚠️ **Real friction**: Slint has no path/arc primitive; annuli must be pre-rendered PNG/SVG assets or reimplemented as rotated segment images. No arbitrary fragment-shader API — effects are limited to the built-in set (opacity, colorize, box-shadow, layer) | ✅ Excellent: `CustomPainter` with `Path` arcs, `drawArc`, sweeps, gradients at 60–120 FPS; Impeller backend; `FragmentProgram`/`CustomShader` for shader effects | ✅ Excellent: QML `Canvas` (immediate JS drawing), `Shape`/`ShapePath` (Scene Graph arcs), `ShaderEffect` for GLSL; **new in 6.12: Qt Canvas Painter** (C++ vector canvas) and hardware-accelerated 2D rendering work in 6.11 |
| Segmented history bars, hexagon badges | Possible via images/opacity animation | Trivial `CustomPainter` | Trivial `Canvas`/`Rectangle` |
| Voronoi disk blobs (port of [diskAnalyzer.ts](file:///home/joshua/Documents/Projects/over-the-top/src/ts/ui/util/voronoi/diskAnalyzer.ts)) | Port Voronoi math to Rust (per T4, math is UI-agnostic); draw as SVG `Image` regenerated per update, or many `Rectangle` cells — workable but the least natural target | ✅ Port math to Rust via `flutter_rust_bridge`, emit polygon vertices, paint with `Path` — natural fit | ✅ Port to C++/Rust, paint via `Canvas`/`ShapePath` — natural fit |
| Modal detail window (v1 `detail.html` child window) | ✅ Native multi-`Window` support | ✅ `Dialog`/`showDialog` + multiple `Window`s | ✅ `Dialog`, `Popup`, or separate `QQuickView`/`QWindow` |
| Responsive >3:1 layout engine | ✅ Conditional bindings + layouts | ✅ `LayoutBuilder`/media queries | ✅ `GridLayout`/`Flow` + anchors |

**Rendering backends.** Slint: default `femtovg` (CPU Skia-compatible rasterizer — deliberately lightweight, good idle cost, but *not* GPU-accelerated by default; `renderer-skia-opengl` exists), software renderer for driver-less environments. Flutter: Skia/Impeller GPU everywhere incl. Linux (GL/Vulkan). Qt Quick: Scene Graph with RHI (Vulkan/Metal/D3D11/OpenGL); `Canvas` item is CPU-rasterized unless using the new Qt 6.12 Canvas Painter path.

### 5.3 Footprint, toolchain & cross-platform polish (approximate release-build figures; verify in POC)

| Criterion | Slint | Flutter Desktop | Qt 6 / QML |
|---|---|---|---|
| Idle RAM (typical) | ~30–60 MB (lightest of the three) | ~100–180 MB (Dart VM + engine) | ~60–120 MB (QML app) |
| Binary size (typical, stripped, per-OS pkg) | ~3–8 MB single binary (femtovg, no webview) | ~15–25 MB (engine + Dart AOT); Linux needs bundled GTK3 | ~25–50 MB per app after `macdeployqt`/`windeployqt` + platform plugins |
| Build/toolchain friction | ✅ Lowest: `cargo build`; `slint-build` crate compiles `.slint` at build time; cross-compiles like normal Rust | ⚠️ Medium: Flutter SDK (~1–2 GB), Linux needs GTK3 dev libs + CMake/Ninja; `flutter_rust_bridge` codegen step; per-OS packaging (`flutter build linux/windows/macos`) | ❌ Highest: Qt Online Installer (multi-GB), CMake + `qt_add_qml_module`, license-file/deploytool step per OS; CI matrix is the heaviest of all 8 candidates |
| Wayland/X11 | ✅ `backend-winit` with `backend-winit-wayland`/`-x11` features; also `backend-qt` (uses Qt as platform plugin) | ⚠️ Linux = GTK4 (default) / X11&Wayland via GTK; occasional IME/scale-factor quirks on Wayland | ✅ Mature QPA plugins for X11 & Wayland; best-established desktop story of the three |
| HiDPI / fonts / scrolling large process tables | Basic: `ListView` with `VirtualView` (lazy) is good; font rendering via systemfonts | ✅ Excellent: `ListView.builder` lazy virtualization is best-in-class for the 3 s-refresh process table | ✅ Excellent: `ListView` with `model:` + delegates, `QAbstractItemView` for widgets |
| 60 FPS resize/hover | ✅ (declarative property animations) | ✅ | ✅ (QML animations on compositor thread) |
| Headless/agent testing (feeds T7) | ⚠️ `slint-viewer` + `LivePreview` exist; official headless snapshot harness is weaker than `egui_kittest`; `--native-style`+`xvfb-run` fallback | ✅ `flutter test` golden tests (`matchesGoldenFile`) are a mature, scriptable screenshot loop; `flutter drive` for integration | ⚠️ `tst_qqml`-style test modules + offscreen QPA (`QT_QPA_PLATFORM=offscreen`, `minimal`) screenshots; workable but clunkier |

### 5.4 Verdicts for this project

- **Flutter Desktop + `flutter_rust_bridge` 2.13.0** — strongest of the three for this app: BSD license, first-class custom 2D painting (`CustomPainter`, Impeller), best large-table virtualization, and mature golden-test screenshot loop for the T7 agent workflow. Costs: heaviest idle RAM of the three, ~1–2 GB SDK, and a Dart layer to maintain on top of the (UI-agnostic, per T3) Rust telemetry core. No rewrite of v1's React code is possible — all three are rewrites.
- **Slint 1.19.1** — most attractive footprint/toolchain (single small Rust binary, cargo-only build, stable 1.x API) **but** a poor fit for the T1 graphics contract: no vector path/arc primitive and no custom shader API means the annulus rings and Voronoi blobs must be shipped as generated raster/SVG images — a real regression risk for the 60 FPS resize behavior and a workaround-heavy architecture. Attribution requirement (AboutSlint widget/badge) must be accepted. Ranked below Flutter and Qt for *this* app despite its general merits.
- **Qt 6.12 LTS + QML** — technically the most capable (Scene Graph, `ShaderEffect`, `Canvas`, `ShapePath`, 6.12's new Qt Canvas Painter) and the most mature desktop polish, but the worst ergonomics for this repo: C++/QML toolchain + multi-GB installer, LGPL/GPL compliance overhead, heaviest CI/deploy matrix, and `cxx-qt` 0.10 adds friction rather than removing it. Only justified if the team is already C++-fluent.

**In-scope ranking for over-the-top: Flutter Desktop > Qt 6/QML > Slint** — and all three trail T4's `egui`/`iced` on "single small Rust binary + reuse of the T2 telemetry core without a second language," which is why they are unlikely finalists for T8.

### Sources

- Slint 1.19.1 release: https://github.com/slint-ui/slint/releases/tag/v1.19.1 (2026-11-24) | crates.io `slint` API metadata (license triple, renderer/backend features, 2026-11-24)
- Slint Royalty-free Desktop/Mobile/Web License v2.0 (full text): https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md
- Slint README (architecture, femtovg default renderer, stable 1.x, Live Preview, Figma plugin): https://github.com/slint-ui/slint
- Flutter 3.50.3 stable: https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json (2026-12-10); tag https://github.com/flutter/flutter/tree/3.50.3
- `flutter_rust_bridge` 2.13.0 (MIT, 2026-09-12): https://crates.io/crates/flutter_rust_bridge
- Qt 6.12.1 tag & 6.13.0-beta1: https://github.com/qt/qt5/tags (API) | Qt 6.12 docs (LTS, supported platforms, Canvas Painter): https://doc.qt.io/qt-6/supported-platforms.html
- Qt release history & licensing (commercial/GPL-2.0/GPL-3.0/LGPL-3.0; 6.8 LTS → 2029, 6.12 LTS → 2031): https://en.wikipedia.org/wiki/Qt_(software) | qt5 repo `LICENSES/`: https://github.com/qt/qt5/tree/dev/LICENSES
- `cxx-qt` 0.10.0 (MIT OR Apache-2.0, 2026-08-24): https://crates.io/crates/cxx-qt
<!-- END SECTION: T5 -->

---

## 6. UI Frameworks — Web-UI Baselines (`Tauri v2`, `Modernized Electron`)
<!-- SECTION: T6 -->

**Task T6 — Web-UI Desktop Baselines: `Tauri v2` vs `Modernized Electron`**
*Researched 2026-12-19. Versions verified live via npm registry / crates.io APIs (see Sources).*

### 0. Version & License Snapshot (verified 2026-12-19)

| Component | Version | License | Notes |
|---|---|---|---|
| `tauri` crate | **2.13.1** stable (2026-12-13); 3.0.0-alpha.7 in alpha | Apache-2.0 OR MIT | Tauri 3 adds an optional CEF runtime (`tauri-runtime-cef`) — a future escape hatch from WebKitGTK |
| `@tauri-apps/cli` | 2.13.1 | Apache-2.0 OR MIT | Bundler/installer (NSIS, MSI, AppImage/deb/rpm, dmg) built in |
| Electron (npm `latest`) | **45.8.2** (2026-12-18) | MIT | Simultaneously supported: 45 / 44.13.3 / 43.10.1; v1 pins `^37.2.0` (8 majors behind) |
| `electron-vite` | 6.0.0 | MIT | Vite 8.4.4 under the hood |
| `electron-builder` | 26.18.0 | MIT | v1 currently uses deprecated `electron-packager` (`@electron/packager` 20.3.1) |
| `napi` (napi-rs runtime) | 3.x active (2026-12-07) | MIT | Same stack scoped in T3 for the Rust telemetry addon |
| React | 19.3.1 | MIT | v1 already on `@types/react` 19.1.x |

### 1. Ground Truth: What Reuse Actually Exists in v1

Repo inspection (`src/`, 177 files; 90 `.tsx` + 72 `.ts`, ~880 KB of TS/TSX, 68 KB SCSS, 2 HTML pages):

| Asset | Reuse in Tauri v2 | Reuse in Electron |
|---|---|---|
| 90 React components (`src/ts/ui/**`: annulus rings, hexagons, history bars, dot grid, SVG charts) | ✅ **~100% as-is** — plain React 19 + SVG, zero Node APIs in the component tree | ✅ 100% |
| Hand-rolled Voronoi (`src/ts/ui/util/voronoi/`, 6 files: `diagramGenerator.ts`, assigner chain, `diskAnalyzer.ts`) | ✅ Pure TS math, imports nothing platform-specific | ✅ |
| SCSS stylesheets (13 files + theme) | ✅ As-is (bundle with Vite; v1 already uses `sass` 1.89) | ✅ |
| `two.js` usage | ⚠️ Only 3 util files (`getArcSegment.ts`, `dynamicText.ts`, `splitHistoryBars.ts`) — replaceable with pure math/Path2D, trivial either way | ✅ |
| `data/backend.ts` + `routes.ts` (16 JSON-string IPC routes) | ❌ **Rewrite required** — `ipcRenderer` calls in `ui/serverBackend.ts` must become `@tauri-apps/api/core` `invoke`/`Channel`; route payloads change from JSON strings to typed serde | ❌ Route signatures can survive, but `contextIsolation` migration forces touching every call site anyway |
| Node backend (`src/ts/backend/**`, `systeminformation` + `fkill`) | ❌ Replaced wholesale by the T2/T3 Rust core (`sysinfo` etc.) via `#[tauri::command]` | ⚠️ Can persist short-term (Node main process) or be replaced by `napi-rs` addon (T3) |
| `detail.html` modal child window (`src/ts/index.ts` `setWindowOpenHandler`) | ⚠️ Re-open as a second Tauri `WebviewWindow` — supported, but Tauri windows are heavier-weight than DOM; in-app overlay is the idiomatic pattern (v1's modal is only 600×500, so a DOM overlay works) | ✅ As-is (`window.open` handler already exists) |
| Electron `BrowserWindow` config, `nodeIntegration: true` | ❌ Deleted (that's the point) | ❌ Replaced by `contextBridge` preload |

**Net reuse verdict:** the *entire visual layer* (React + SCSS + SVG + Voronoi math) is framework-agnostic browser code — **~95% of `src/ts/ui/` ports unchanged to Tauri v2** with a thin adapter around `ServerBackend.connection`. Only the backend module and the IPC shim are rewritten — and that backend rewrite (to the Rust core) is required regardless of UI choice per T3's "telemetry core is UI-agnostic" finding. The real migration cost for both candidates is identical: flip `nodeIntegration:true`/`contextIsolation:false` to a safe bridge.

### 2. Cross-OS WebView Consistency

| | Tauri v2 | Electron |
|---|---|---|
| Linux | **System WebKitGTK** (via `wry`, GTK 3) — 3 different engines total, worst-case rendering parity | Bundled Chromium — one engine, pixel-identical everywhere |
| Windows | WebView2 (Chromium, Evergreen, bootstrapped or installer-bundled) | Bundled Chromium |
| macOS | WKWebView (Safari engine; **no DevTools**, Safari inspector only) | Bundled Chromium |
| Known breakage | **WebKitGTK + NVIDIA + Wayland `Error 71` crash** — still open upstream (WebKit bug #280210, reproduced Oct 2026 on WebKitGTK 2.54.1/Fedora 44). Workarounds: `__NV_DISABLE_EXPLICIT_SYNC=1` (best) or `WEBKIT_DISABLE_DMABUF_RENDERER=1` — but disabling DMABuf drops to CPU full-window repaints: measured 44–90 ms/frame vs 17–38 ms with `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` (tauri-explorer #1057). For a **60 FPS SVG dashboard**, this is the single biggest Tauri risk | None of this class — Chromium is vendored |
| SVG/Canvas fidelity | WebKitGTK lags Chromium on some CSS/SVG edge cases; v1's visuals are basic SVG (circles, paths, gradients) so risk is **low-moderate**, not high; needs a visual smoke test per distro | Reference quality |
| Future mitigation | Tauri 3.0-alpha ships optional CEF runtime (same Chromium as Electron, bigger binary) — an escape hatch that doesn't exist in Tauri 2 | n/a |

### 3. IPC Throughput for the T1 Poll Contract

T1 intervals (renderer-driven `IntervalObservable`): CPU usage 250 ms, speed 500 ms, temp 1 s, memory 5 s, network 2–10 s, **processes 3 s (list can be 500+ rows × ~10 fields)**, GPU 4 s. Heaviest realistic payload: process list ≈ 50–150 KB JSON per update; total steady-state ≈ 20–60 messages/s, well under 1 MB/s.

- **Tauri v2:** `invoke` is JSON-serialized request/reply over `postMessage`; fine for ≤10 Hz control flows. For the 1 Hz+ streams, use **Tauri Channels** (`Channel<T>` — binary serde, streaming, no per-message serialization of the RPC envelope). Both are comfortably sufficient for this contract; the payload sizes above are trivial (<1 ms serialize/deserialize on modern hardware).
- **Electron:** `ipcRenderer.invoke`/`ipcMain.handle` (what v1 already uses, via 16 `JSON.stringify` routes in `backend/server/ipc.ts`) is fine at this rate. Since Electron ≥29, `ipcRenderer` can no longer cross the `contextBridge` — the modern pattern for hot streams is `MessageChannelMain`/`MessagePort` pairs (one port per stream, exposed through the preload), which benchmarks (electron-bench, johnnyd710/electron-ipc-tests) show is markedly faster than `invoke` for repeated messaging. With the T2/T3 Rust core emitting typed pushes, a single `MessagePort` streaming the union of updates is the clean design.
- **Verdict:** neither IPC layer is a bottleneck at this contract. Tauri Channels ≈ Electron MessagePorts; both beat v1's current stringify-everything routes.

### 4. Memory / Bundle Footprint

| Metric | Tauri v2 | Electron |
|---|---|---|
| Installed footprint | ~3–10 MB app binary (engine is OS-provided) | ~100–270 MB node_modules + dist (v1's own `node_modules` already measures **534 MB**; built `dist/main.js` is 13.2 MB) |
| Published benchmark (same app, Windows 11, dawloom) | installer 1.07 MB, idle RAM **141.6 MB** | installer 115.6 MB, idle RAM **143.3 MB** |
| Published benchmark (macOS, Haikotek) | 7.3 MiB disk / **59.5 MiB** idle | 268.7 MiB disk / 86.0 MiB idle |
| Notes | Idle RAM is *not* dramatically lower in practice (webview + WKWebView/WebView2 processes); the win is disk/CI/bundle, plus no Node runtime when the Rust core replaces `systeminformation` | Electron RAM floor ≈ 2 renderer + GPU + main processes; v1's single-window app should stay ~150–250 MB RSS |

### 5. Build / CI / Agent Ergonomics

- **Tauri v2:** single `cargo`-driven build; `tauri build` produces AppImage/deb/rpm/MSI/NSIS/dmg. Linux CI needs `libwebkit2gtk-4.1-dev`, GTK3, etc. (documented prerequisites); Windows may need to bundle/download WebView2 (fixed-runtime option for air-gapped installs). Headless UI testing: `tauri-driver` + WebdriverIO works on Linux under Xvfb (verified end-to-end by third parties), but with real caveats: WebKitGTK rejects native `.click()` (must use `execute()`), wdio needs `'wdio:enforceWebDriverClassic': true`, and **macOS has no WKWebView driver** (only the paid CrabNebula path or the embedded WebDriver service). Playwright **cannot** drive the Linux WebKitGTK webview at all. → feeds T7.
- **Electron:** heavier toolchain (already half-migrated: webpack → `electron-vite` 6.0.0 is a small config change for this repo) but testing is best-in-class for agents: **Playwright drives Electron natively** (`_electron.launch()`), giving real Chromium automation + `page.screenshot()` with zero WebDriver ceremony. This is the strongest agent verify-loop of any candidate studied so far (T4/T5/T7 comparison).
- **Licensing/distribution:** both MIT-core and OSS-friendly. Tauri avoids shipping a browser engine (cleaner single-binary story, smaller CVE surface); Electron pins a Chromium version you control (better reproducibility, monthly security bumps you must track — v1 is 8 majors behind on Electron 37).

### 6. Tradeoff Summary

| Criterion (weight from SPEC §2) | Tauri v2 | Modernized Electron |
|---|---|---|
| v1 React/SCSS/Canvas reuse | ✅ ~95% UI reuse | ✅ ~100% |
| Cross-OS rendering parity | ⚠️ 3 engines; WebKitGTK/NVIDIA/Wayland `Error 71` still open upstream | ✅ 1 engine |
| 60 FPS stylized SVG at scale | ⚠️ OK when DMABuf path healthy; CPU-repaint fallback kills FPS on affected Linux boxes | ✅ Chromium compositor |
| IPC @ 250 ms–3 s polls | ✅ Commands + Channels | ✅ invoke + MessagePort |
| Idle RAM | ~60–145 MB | ~145–250 MB |
| Bundle/installer | ✅ ~5–10 MB | ❌ ~100–270 MB |
| Rust telemetry core integration (T2/T3) | ✅ Native — commands are Rust fns, no addon packaging | ⚠️ Needs `napi-rs` `.node` prebuild matrix (T3) |
| Agent/headless verification (feeds T7) | ⚠️ tauri-driver + WebdriverIO, Linux-only, click caveats | ✅ Playwright first-class |
| Security posture vs v1 | ✅ Impossible to keep nodeIntegration; cleanest rewrite | ⚠️ Requires contextBridge migration; Node stays in-process unless addon-ified |

**Bottom line for T6:** Both baselines preserve ~all of the existing React visual layer; neither is a rewrite. **Tauri v2 wins on footprint, security, and native Rust telemetry integration** (the T2/T3 core becomes `#[tauri::command]`s with zero FFI packaging), but carries a real, currently-unfixed Linux rendering risk (WebKitGTK DMABUF/`Error 71`) that directly threatens the 60 FPS requirement on NVIDIA/Wayland — partially mitigated by `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` and ultimately by Tauri 3's CEF runtime. **Modernized Electron wins on rendering determinism and agent-test ergonomics** (Playwright), at the cost of a 100× bigger bundle, higher idle RAM, and one extra native-addon CI matrix for the Rust core. For this app — a stylized 60 FPS dashboard where visual fidelity is the product — Electron's single-engine guarantee is a genuine feature, while Tauri's footprint win mostly matters for distribution, not runtime behavior.

### Sources

- Tauri crate 2.13.1 / 3.0.0-alpha.7 (crates.io API, queried 2026-12-19): https://crates.io/api/v1/crates/tauri
- Electron npm registry (45.8.2 latest; majors 43/44/45 dated 2026-12-18): https://registry.npmjs.org/electron
- electron-vite 6.0.0, electron-builder 26.18.0, react 19.3.1 (npm registry, 2026-12-19)
- Tauri Linux graphics issues (WebKitGTK DMABUF workarounds): https://tauri.app/develop/debug/linux-graphics
- WebKit bug #280210 — `Error 71` Wayland crash, still reproducing Oct 2026 on WebKitGTK 2.54.1: https://bugs.webkit.org/show_bug.cgi?id=280210
- tauri-explorer #1057 — measured CPU-repaint cost of DMABuf-disabled fallback; `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` numbers: https://github.com/xnmp/tauri-explorer/issues/1057
- Tauri 3.0 webview runtimes (wry vs CEF): https://v3.tauri.app/develop/webview-runtime
- Tauri WebDriver testing docs (Linux/Windows only; macOS caveats): https://v2.tauri.app/develop/tests/webdriver
- Third-party verified tauri-driver + WebdriverIO headless run under Xvfb (click caveat #6541): https://tangled.org/aquati.cat/Monochromatic/raw/24288a767701ecb071c0404a7c00914b76021a67/doc/decision/kotlin-android-kopia-pcloud-vet-report/vet-tauri-driver.md
- Desktop framework benchmark (Tauri 1.07 MB/141.6 MB vs Electron 115.6 MB/143.3 MB, Windows 11): https://dawloom.com/blog/tauri-vs-electron-vs-wpf-benchmark
- Tauri vs Electron macOS benchmark (7.3 MiB/59.5 MiB vs 268.7 MiB/86.0 MiB): https://haikotek.com/en/insights/tauri-or-electron
- Electron context isolation & contextBridge (ipcRenderer banned across bridge since v29): https://www.electronjs.org/docs/latest/tutorial/context-isolation | https://www.electronjs.org/docs/latest/api/context-bridge
- Electron MessagePort streaming pattern: https://www.electronjs.org/docs/latest/tutorial/message-ports | https://github.com/ZacWalk/electron-bench
- v1 ground truth: `src/ts/index.ts` (nodeIntegration/contextIsolation flags), `src/ts/data/routes.ts` (16 routes), `src/ts/backend/server/ipc.ts` (JSON.stringify IPC), `src/ts/ui/serverBackend.ts` (ipcRenderer adapter), `src/ts/ui/util/voronoi/` (hand-rolled Voronoi)
<!-- END SECTION: T6 -->

---

## 7. Automated UI Inspection & Agent-Loop Ergonomics
<!-- SECTION: T7 -->

**Question:** For each finalist framework, how does an autonomous coding agent — building and running locally on Linux with no human clicking — (a) build the app, (b) drive interactions in tests, and (c) capture screenshots for visual inspection? All versions below verified 2026-12-19 via crates.io/npm/pub.dev/GitHub APIs.

### 7.1 Framework-by-framework agent verify-loop

#### `egui` / `eframe` — 🥇 best pure-Rust agent loop

* **`egui_kittest` 0.38.1** (lockstep with egui, published 2026-12-15; built on `rerun-io/kittest` 0.5.0, Apache-2.0, active — pushed 2026-11-03) is purpose-built for exactly this loop:
  * **Interaction:** AccessKit-based `Harness` — `get_by_label("...").click()`, `run()` steps the UI to settle, assert widget state. Works **headless in `cargo test` with no window system**.
  * **Screenshots:** `harness.snapshot("name")` (features `snapshot` + `wgpu`) renders offscreen and does dify-based PNG diffing with `kittest.toml` per-OS tolerances (YIQ pixel distance, `max_failed_pixels`), `UPDATE_SNAPSHOTS=true` to re-baseline, `.diff.png`/`.new.png` artifacts for the agent to inspect. An **accessibility check runs before every snapshot** (unnamed widgets panic), which doubles as an a11y lint.
  * **Extras:** MP4 session recording (`KITTEST_RECORD=1`, needs ffmpeg) — useful for debugging animations; `eframe` feature tests full `eframe::App`s.
* **Driver-less CI fallback:** egui renders through `egui-wgpu`; on a displayless Linux box the agent needs either `xvfb-run` (software GL via LLVMpipe works) or the `wgpu` test renderer inside kittest (no X needed at all for snapshot tests).
* **Gotcha:** wgpu snapshot pixels vary slightly across GPU/driver/MSAA — the kittest docs explicitly warn about `dpdx`, denormal flushing, etc. For this app's anti-aliased rings/Voronoi, expect to tune `threshold` and pin the test renderer, and prefer testing custom painting geometry via recorded `Shape` primitives where possible.

#### `iced` 0.14 — good interaction tests, screenshots just landed

* **`iced_test` 0.14.0** (lockstep with iced, published 2025-12-07): `Simulator` runs the widget tree headlessly — `ui.click("+")`, `find("text")`, `tap_key`, `typewrite`, and `into_messages()` for message-level assertions. Selector-trait based, very agent-friendly.
* **Screenshots:** 0.14 added `iced_test::screenshot` (renders a `Program` with theme/viewport/scale-factor after N duration — confirmed in current docs.rs) plus `Simulator::snapshot`; first-class end-to-end test format (`ice` module). Still much newer than kittest — snapshot tooling is functional but with less real-world hardening.
* **CI/VM fallback:** iced's `tiny_skia` software renderer is the only first-party CPU renderer among the pure-Rust trio, so `cargo test` on a GPU-less Linux box is a supported path.
* **Gotcha:** iced's ~semi-annual breaking releases force mechanical test migrations each upgrade (0.13→0.14 already churned `shell.request_redraw()` semantics into tests).

#### GPUI (Zed) — surprisingly strong harness, but pre-1.0 instability

* **Official test harness** (gpui main, verified in source): `#[gpui::test]` macro + `TestAppContext` (headless, deterministic fake clock via `advance_clock`, proptest seed replay) and `VisualTestContext` (opens real windows in tests). Input simulation: `simulate_click`, `simulate_keystrokes("enter escape")`, `simulate_input("text")`. `run_until_parked()` drives async work — no wall-clock sleeps.
* **Screenshots:** the `test-support` feature (which pulls in the `headless-renderer` feature) exposes `PlatformWindow::render_to_image()` returning a `BgraImage` — offscreen scene rasterization inside `cargo test`. This is more mature than T4 noted (PR-era instability has settled into a documented harness, but the API is still `#[cfg(test)]`-gated internal API, not a stable published surface).
* **Gotchas:** consumer apps must track zed's exact commit or `[patch.crates-io]` fork (crates.io `gpui` 0.3.0, 2026-12-09, but the docs/source track `main`); community harnesses exist (`alexgorbatchev/gpui-screenshots` — headless PNG runner, MIT, **0 stars**, pushed 2026-12-04; `gpui_kit`) — none mature enough to bet on. Fastest feedback in principle (single `cargo test`, fake clock), highest API-churn risk in practice.

#### Flutter Desktop — strongest overall screenshot loop of all 8

* **Golden tests are first-party and mature:** `flutter test` runs widget tests headless (no display at all — the test framework renders to an offscreen surface); `await expectLater(find.byType(CpuRings()), matchesGoldenFile('goldens/rings.png'))` produces pixel goldens with `--update-goldens` re-baselining. This is the exact edit→test→screenshot loop an agent needs, with zero X server.
* **On-device shots:** `flutter screenshot` CLI (`--type=skia` renders the live app via VM-service; `--type=device` grabs the platform screenshot) works against a running desktop app.
* **Integration:** `integration_test` package (SDK-bundled; note pub.dev's standalone `integration_test` 1.0.2 is a stale legacy package — use the SDK one) drives the real app; desktop support exists but is far less polished than mobile — the agent loop should rely on golden/widget tests, not `integration_test`.
* **Impeller caveat:** Impeller (default on macOS; rolling out on Linux) rasterizes deterministically per platform, but goldens taken on one OS don't transfer — pin goldens per-OS or generate in CI on Linux only.
* **Cost:** the loop requires the full Flutter SDK (~1–2 GB) + Dart toolchain on the agent box.

#### Tauri v2 — much improved in late 2026, but two-tier

* **Frontend layer (works everywhere):** run the Vite dev server, point **Playwright 1.66.1** (2026-12-18) at it with `@tauri-apps/api/mocks` (`MockRuntime` intercepts `invoke`/events). Full Chromium/WebKit automation + `page.screenshot()`, no native app needed. KittyCAD's modeling-app uses exactly this pattern. Tests the React layer, not the Rust side or real WebView rendering.
* **Full app (tier 2):** WebdriverIO **`@wdio/tauri-service` 2.0.0** + the new official **`tauri-plugin-wdio-webdriver`** embedded WebDriver server (`driverProvider: 'embedded'`) now supports **all three desktop OSes including macOS WKWebView** (this is new — it's how macOS is supported without external drivers). `tauri-plugin-wdio` adds `browser.tauri.execute()` (real IPC), command mocking, and Rust-log capture.
* **Legacy/direct `tauri-driver`** (crates.io 2.2.0, 2026-11-28; 3.0.0-alpha.2 in flight): drives platform WebDriver — Linux needs `webkit2gtk-driver` (`WebKitWebDriver`) binary, Windows needs version-matched Edge WebDriver; **macOS still unsupported** driving directly. WebKitGTK caveats persist: native `.click()` unreliable (use `execute()`), `'wdio:enforceWebDriverClassic': true` needed.
* **Linux headless:** everything above runs under `xvfb-run` on the agent box. Community `srsholmes/tauri-playwright` (MIT, 42★) claims real-webview Playwright + headless mode with mocked IPC, but is early — monitor only.
* **Net:** the agent loop is two stacks (Playwright-for-frontend + wdio-for-e2e), and real-webview pixel verification still can't happen headless on a displayless CI box for macOS.

#### Modernized Electron — best full-app agent loop, period

* **Playwright drives Electron natively**: `const { _electron } = require('playwright'); const app = await _electron.launch({ args: ['vite/dev-or-dist'] })` → real Chromium, real IPC, `page.screenshot()`, `page.click()`, tracing, video. No WebDriver ceremony, no xvfb needed for the web contents (Electron can run with `--headless`-style offscreen or under xvfb-run for full-window shots).
* **Determinism bonus:** single vendored Chromium means agent screenshots on Linux ≈ what users see on Windows/macOS (modulo font rendering) — the golden images are meaningful across OSes, unlike per-WebView frameworks.
* **Cost:** loop boots a ~100+ MB app and full Chromium per test run (seconds, not ms), and the Rust `napi-rs` addon must be built for the host triple each iteration (`napi build` is incremental, fast after first).

#### Slint 1.19.1 — workable, self-hosted tooling only

* **Screenshot harness exists but lives inside the Slint repo:** `tests/screenshots/` renders `.slint` cases through the **software renderer** (`MinimalSoftwareWindow` + `compare_images` against reference PNGs; also skia/femtovg/anyrender variants). It's a cargo-workspace harness with `publish = false` driver crates — an outside app can copy the pattern but doesn't get a maintained crate.
* **Interaction:** the `i-slint-backend-testing` backend + `system-testing` feature (connect to a test server via `SLINT_TEST_SERVER`) drive events/properties headlessly — powerful but internal-facing, poorly documented for consumers.
* **Fallback:** `xvfb-run slint-viewer` + ImageMagick `import` for eyeball screenshots; functional, clunky.
* **Note:** Slint's default CPU renderer (`femtovg`) actually makes offscreen rendering *easier* than GPU frameworks — no GL context needed — but per T5 it also can't GPU-accelerate this app's visuals anyway.

#### Qt 6 / QML — clunkiest loop

* **Offscreen QPA:** `QT_QPA_PLATFORM=offscreen` renders without a display; Qt Test (`tst_qqml`) can drive QML and `QQuickWindow::grabWindow()` captures PNGs. Works, but the tooling is C++/CMake-centric with lots of ceremony per test.
* **Interaction-level e2e:** LinuxTest/Squish (commercial-ish, dated) or `xvfb-run` + `import`/`xdotool` pixel scraping. No modern screenshot-diff framework comparable to kittest/Playwright.
* **Loop cost:** `qmake/cmake` + Qt SDK on the agent box; compile times dominate. This is the weakest agent ergonomics of all 8.

### 7.2 Comparison matrix — agent-loop ergonomics (Linux agent box, no human)

| Framework | Interaction test API | Headless screenshot/diff | Needs display? | Feedback-loop latency* | Agent ergonomics |
|---|---|---|---|---|---|
| **egui/eframe** | `egui_kittest` 0.38.1 (AccessKit, `get_by_label().click()`) | ✅ `Harness::snapshot` + `kittest.toml` tolerances + diff PNGs + a11y check | ❌ (kittest wgpu renderer) | Rust compile ~10–60 s | 🥇 |
| **Flutter** | widget test `tester.tap/pump`, SDK `integration_test` | ✅✅ `matchesGoldenFile` goldens, `flutter screenshot` CLI | ❌ | Dart incremental test ~5–20 s | 🥇 (SDK-heavy) |
| **Electron** | Playwright 1.66 `_electron.launch` full stack | ✅ `page.screenshot()`, cross-OS-deterministic | ⚠️ xvfb for window-manager shots | app boot ~2–5 s + vite HMR | 🥇 for *full-app* truth |
| **iced** | `iced_test` 0.14 `Simulator` (mature) | ⚠️ `iced_test::screenshot` + `Simulator::snapshot` (new, thin real-world use) | ❌ (tiny_skia fallback) | Rust compile ~30–90 s | 🥈 |
| **Tauri v2** | Playwright vs Vite dev server (mocked IPC) **+** `@wdio/tauri-service` 2.0 + embedded WebDriver for real app | ⚠️ frontend: ✅ via Playwright; real webview: Linux/Win only, xvfb | ⚠️ xvfb for wdio tier | two stacks; vite HMR fast, cargo slow | 🥉 |
| **GPUI** | `#[gpui::test]`, `VisualTestContext`, `simulate_click/keystrokes`, fake clock | ⚠️ `render_to_image()` under `test-support` — capable but internal/unstable API | ❌ | Rust compile ~30–90 s | 🥉 (churn risk) |
| **Slint** | internal testing backend + `system-testing` feature | ⚠️ in-repo `tests/screenshots` harness, not a consumer crate; xvfb fallback | ⚠️ for eyeball path | Rust compile ~20–60 s | poor+ |
| **Qt 6/QML** | Qt Test / `tst_qqml`, offscreen QPA | ⚠️ `grabWindow()` DIY; no diff framework | ❌ (offscreen QPA) | C++ compile dominates | worst |

\* single edit→re-run of a focused test, warm cache, on a typical dev box.

### 7.3 Cross-cutting fallbacks & gotchas for the agent loop

* **`xvfb-run` + ImageMagick** (`xwd`/`import`) is the universal fallback for any GUI binary that insists on a display; software-GL (LLVMpipe) makes it work for wgpu/Skia stacks, but screenshots reflect the software rasterizer, not user GPUs — fine for layout/logic verification, not for AA-quality visual QA.
* **Pixel determinism is the real enemy**, not input simulation: egui's own docs detail MSAA/texture-filtering/WGSL-float divergence across drivers; GPUI/iced snapshot diffs will flake on mixed hardware unless renderers and MSAA are pinned. Golden-image suites must be generated on the same OS/renderer they're validated on (Flutter per-OS goldens; kittest per-OS `[linux]` tolerance sections exist precisely for this).
* **Two-tier testing is the norm**: mock the backend (kittest widget state, `MockRuntime` IPC, GPUI entities) for the fast loop; reserve one slow real-app run per milestone (wdio/Electron-launch/integration_test) for integration truth.
* **Repo ground truth:** v1 has **zero tests** (verified: no `test` script in `package.json`, no test dirs under `src/`) — every candidate starts the test suite from scratch, so the *framework's* harness quality is the entire cost driver here.
* **Bottom line for T8/T9:** pure-Rust ranking on agent ergonomics is **egui > iced > GPUI**; across all 8 it's **Flutter ≈ Electron > egui > iced > Tauri > GPUI > Slint > Qt**. If the autonomous loop is a first-class requirement, that meaningfully strengthens egui (T4's pick) and Flutter (T5's pick), and it's the strongest single argument for Electron over Tauri (T6's tradeoff): Electron is the only option whose *full-app* screenshots are simultaneously headless, cross-OS-deterministic, and driven by a mainstream tool (Playwright).

### Sources

* `egui_kittest` 0.38.1 docs (harness, snapshot tolerances, accessibility check, MP4 recording): https://docs.rs/egui_kittest/latest/egui_kittest/ | crates.io: egui/eframe/egui_kittest 0.38.1 (2026-12-15) | kittest (rerun-io, Apache-2.0, pushed 2026-11-03): https://github.com/rerun-io/kittest
* `iced_test` 0.14.0 docs (Simulator, `screenshot()`, `Simulator::snapshot`): https://docs.rs/iced_test/latest/iced_test/ | crates.io: iced/iced_test 0.14.0 (2025-12-07)
* GPUI testing docs (`TestAppContext`, `VisualTestContext`, `simulate_click/keystrokes`, fake clock): https://gpui.rs/docs/concepts/testing/ | `render_to_image` + `headless-renderer`/`test-support` features verified in source: https://github.com/zed-industries/gpui (`crates/gpui/src/platform/test/window.rs`, `Cargo.toml`); crates.io gpui 0.3.0 (2026-12-09)
* Community GPUI harness (0★, MIT): https://github.com/alexgorbatchev/gpui-screenshots
* Flutter golden tests & `flutter screenshot` command: https://docs.flutter.dev/testing | `screenshot.dart` verified in SDK: https://github.com/flutter/flutter/blob/master/packages/flutter_tools/lib/src/commands/screenshot.dart (Flutter 3.50 docs footer, updated 2026-11-20)
* Tauri WebDriver docs (embedded provider = macOS support; direct tauri-driver = Win/Linux only; WebKitWebDriver/Edge Driver requirements): https://v2.tauri.app/develop/tests/webdriver/ | https://tauri.app/develop/tests/webdriver/manual-setup (updated Nov 2026)
* WebdriverIO Tauri service (providers table, CrabNebula macOS via `CN_API_KEY`): https://webdriver.io/docs/desktop-testing/tauri | npm `@wdio/tauri-service` 2.0.0 | crates.io `tauri-driver` 2.2.0 (2026-11-28), 3.0.0-alpha.2 (2026-12-13)
* Tauri macOS E2E gap discussion + community tauri-playwright (MIT, 42★): https://github.com/tauri-apps/tauri/issues/7068 | https://github.com/srsholmes/tauri-playwright
* Playwright 1.66.1 (2026-12-18) & Electron automation: https://playwright.dev/docs/intro | Electron `_electron.launch`: https://www.electronjs.org/docs/latest/api/electron (npm electron 45.8.2)
* Slint test infra (in-repo screenshot harness w/ software renderer + `compare_images`; `system-testing` feature; `QT_QPA_PLATFORM=offscreen` in `run_tests.sh`): https://github.com/slint-ui/slint (`tests/screenshots/software.rs`, `api/rs/slint/Cargo.toml`, `tests/run_tests.sh`); crates.io slint 1.19.1 (2026-11-24)
* Headless Linux GUI guide (xvfb-run, LLVMpipe software GL, VirtualGL): https://jimmy-claw.github.io/blog/posts/headless-gui-testing.html
<!-- END SECTION: T7 -->

---

## 8. Master Comparison Matrix & Tradeoff Synthesis
**Task T8 — Master Comparison Matrix & Tradeoff Synthesis**
*Synthesis of T1–T7. All versions/facts below were verified 2026-12-19 in the preceding sections; the Tauri/WebKitGTK blocker was re-confirmed live this iteration (WebKit #280210 still open; Tauri Linux-graphics page current).*

### 8.1 Evaluation criteria & weights (derived from SPEC §2)

| # | Criterion | Weight | Rationale |
|---|---|---|---|
| C1 | Custom 2D vector/procedural graphics fidelity (annuli, Voronoi, dot grid, 60 FPS) | **20%** | The visual style *is* the product; weakest-link criterion |
| C2 | Cross-platform parity day 1 (Linux X11/Wayland, Win 10/11, macOS Intel+ARM) | **15%** | Hard SPEC requirement |
| C3 | Low resource overhead (idle RAM/CPU, no shell spawns on hot paths) | **15%** | A monitor that taxes the system defeats its purpose |
| C4 | Agent/automated UI verification ergonomics | **15%** | SPEC §2.5 — the project is built by an autonomous loop |
| C5 | Migration cost (reuse of v1 React/SVG/Voronoi layer) | **15%** | ~880 KB of tested-in-production UI code exists |
| C6 | Licensing & distribution simplicity | **10%** | OSS-friendly, small installer, sane CI matrix |
| C7 | Ecosystem maturity / API stability / AI-codegen friendliness | **10%** | Maintenance horizon of a solo-maintainer project |

Scoring: 0–5 per cell; weighted total = Σ(score × weight). Scores are grounded in T4–T7 findings; borderline calls are flagged in 8.4.

### 8.2 Master UI framework matrix (8 candidates)

| Criterion (weight) | **egui/eframe** 0.38.1 | **Flutter** 3.50.3 +FRB | **Electron** 45 +napi-rs | **iced** 0.14 | **Tauri v2** 2.13 | **Qt 6/QML** 6.12 | **GPUI** 0.3 | **Slint** 1.19.1 |
|---|---|---|---|---|---|---|---|---|
| C1 Graphics (20%) | **5** — Painter/Shape + wgpu `PaintCallback`; nearest 1:1 port of v1 SVG math | **5** — `CustomPainter` + Impeller, `drawArc`/gradients | **5** — full browser SVG/Canvas; v1 renders unchanged | 4.5 — canvas + Mesh2D + shaders; near-literal port | **4.5** — v1 UI *is* the graphics layer | 4.5 — QML Canvas/ShapePath/ShaderEffect | 3.5 — element paint; primitives DIY; per-platform shaders | **1.5** — ❌ no path/arc primitive, no shader API (T5) |
| C2 Cross-platform (15%) | **5** — winit X11+Wayland+Win32+Cocoa; glow fallback | 4 — GTK4 Linux quirks (IME/scale) | **5** — one vendored Chromium, pixel-identical | **5** — winit + tiny_skia driverless fallback | 2.5 — ⚠️ WebKitGTK+NVIDIA+Wayland `Error 71` **open upstream** (C1 risk on affected boxes) | 4.5 — best-established QPA | 3 — proven in Zed but patch-forks, opt-in Wayland, no MSRV | 4 — winit backends fine |
| C3 Overhead (15%) | **5** — repaint-on-demand idle ≈ 0; ~80–150 MB | 2.5 — ~100–180 MB + heaviest engine floor | 2.5 — ~145–250 MB RSS floor | **4.5** — reactive redraw since 0.14 | 3 — ~60–145 MB (smaller gap than disk; T6 correction) | 3.5 — ~60–120 MB | **5** — lightest steady state | **4.5** — ~30–60 MB, CPU renderer |
| C4 Agent verify (15%) | **4.5** — `egui_kittest` snapshots, headless, tolerances, a11y lint | **5** — golden tests first-party, no display needed, best loop | **5** — Playwright full-app, cross-OS-deterministic | 3.5 — mature `Simulator`, screenshots new | 2.5 — two-tier stack (Playwright-mocks + wdio); real-webview shots need xvfb | 1 — clunkiest loop, no diff framework (T7) | 3 — capable `render_to_image()` but `#[cfg(test)]`-gated churn | 2 — harness in-repo only, not consumable |
| C5 v1 reuse (15%) | 1 — full rewrite (SVG math ports, code doesn't) | 1 — full rewrite | **5** — ~100% of 90 components + SCSS + Voronoi port as-is | 1.5 — rewrite, but structurally 1:1 | **5** — ~95% UI reuse | 1 — full rewrite | 1 — full rewrite | 1 — full rewrite |
| C6 License/dist (10%) | **5** — MIT/Apache, 3–8 MB binary | 4 — BSD, ~15–25 MB, 3-toolchain CI | 2.5 — MIT but 100–270 MB bundle + `.node` matrix | **5** — MIT, single binary | **4.5** — Apache/MIT, ~5–10 MB, cargo-driven | 1.5 — LGPL compliance, static-link ban, heaviest CI/deploy | 4 — Apache-2.0 but consumer fork burden | 3 — royalty-free needs attribution badge; not MIT |
| C7 Maturity/stability (10%) | **5** — biggest corpus, famous API stability | 4 — stable SDK, rolling majors | **5** — huge corpus, monthly cadence | 3.5 — semi-annual breaking migrations | 4 — stable 2.x; 3.x alpha in flight | 4 — LTS to 2031, but `cxx-qt` adds churn | 2 — pre-1.0 breaking releases, no MSRV | 4 — stable 1.x semver |
| **Weighted total** | **🥈 4.33** | 3.68 | **🥇 4.38** | 3.93 | 3.70 | 2.95 | 3.10 | 2.73 |

Weighted arithmetic check (C1·.20 + C2·.15 + C3·.15 + C4·.15 + C5·.15 + C6·.10 + C7·.10): Electron 4.38 · egui 4.33 · iced 3.93 · Tauri 3.70 · Flutter 3.68 · GPUI 3.10 · Qt 2.95 · Slint 2.73.

**Tiering:**

- **Tier 1 finalists: Modernized Electron & `egui`** — separated by a hair (0.05), and honestly a weight-tilt apart: the score is not the verdict, the criterion hierarchy is (see 8.6).
  - **Electron** wins if *migration cost + rendering determinism + full-app agent truth* dominate. Cost: bundle size, RAM floor, 8-major version debt.
  - **egui** wins if *runtime purity* dominates (smallest real Rust binary, near-zero idle, best pure-Rust test loop, no JS anywhere). Cost: total UI rewrite of ~880 KB of battle-tested React/SVG code.
- **Tier 2: iced 3.93** (creditable pure-Rust runner-up — scores *above* Flutter under these weights; loses to egui on test-maturity and migration cadence), **Tauri 3.70** (blocked below Tier 1 by the open WebKitGTK bug *only* — Tauri 3's CEF runtime is the future unblock, and its ~95% reuse makes it the cheapest late re-entry), **Flutter 3.68** (strongest graphics/testing scores dragged down by overhead + zero reuse + toolchain weight — a one-weight-shift from beating iced/Tauri).
- **Tier 3: GPUI 3.10, Qt 2.95, Slint 2.73** — each fails a hard SPEC criterion (GPUI: C2/C7 stability; Qt: C4+C6; Slint: C1 outright — no arc/shader primitives).

### 8.3 Telemetry approach matrix (4 candidates)

The T3 key structural finding governs this matrix: **the telemetry core is UI-agnostic** — `sysinfo`/`surge-ping`/`reqwest`/`nvml-wrapper` serve egui, Tauri commands, `napi-rs` bindings, *and* Flutter-via-FRB identically. The four approaches differ in wrapper cost, not capability ceiling.

| Criterion | **Pure Rust (T2)** | **C++ direct / btop pattern (T3)** | **Flutter → FRB → Rust (T3)** | **Node: `systeminformation` (T3)** / **Node: `napi-rs`→Rust (T3)** |
|---|---|---|---|---|
| Shell spawns on hot paths | None ✅ | None ✅ | None ✅ (Rust side) | si: **`ps`/`ping`/PowerShell/`nvidia-smi` on every OS** ❌ · napi-rs: none ✅ |
| Capability ceiling (CPU temp, AMD/Intel/Apple GPU) | T2 matrix: NVIDIA-only GPU; no Win/AS CPU temp | **Highest** — btop ships AppleSMC C++ (`smc.cpp`), vendored `intel_gpu_top`; ~15 yrs of fixes to self-fund | = Pure Rust (same crates) | si: broadest out-of-box but via external binaries (incl. `macos-smc` addon = only packaged AS-temp path); napi-rs: = Pure Rust |
| Code we maintain | Thin crate wrappers | **All of it** — 3 OS collectors | Rust core + Dart glue + codegen | si: none (no SLA, ConstrainedLanguage breakage) · napi-rs: Rust core + NAPI shim + **prebuild `.node` CI matrix (5 targets)** |
| Process graceful-kill | `nix` SIGTERM Unix; **no Win equivalent** (abrupt `TerminateProcess`) | Same OS limits | Same as Pure Rust | si→`fkill` handles all 3 today · napi-rs: same as Pure Rust |
| Verdict | ✅ **Default choice for every finalist** | ❌ Not adoptable as a library; reference implementation only | ✅ If Flutter wins UI | si ❌ violates SPEC §2.3 (shell spawns) · **napi-rs ✅ if Electron wins UI** |

**Effective decision:** choose the UI framework's *native* binding of the same Rust core — `eframe` app calls the crate directly; Tauri exposes `#[tauri::command]`s; Electron loads a `napi-rs` addon; Flutter uses `flutter_rust_bridge`. The telemetry debate is therefore **solved** independent of T9's UI pick; only the binding layer changes.

### 8.4 Non-obvious blockers & deal-breakers (ranked)

1. **Slint cannot render the product (deal-breaker).** No path/arc primitive, no custom-shader API (T5) — annulus rings and Voronoi blobs degrade to pre-rendered raster images, breaking 60 FPS resize. No weighting rescues this.
2. **Tauri's WebKitGTK × NVIDIA × Wayland crash is *unfixed upstream*** (WebKit #280210, reproduced Oct 2026 on 2.54.1; re-confirmed this iteration). The DMABuf-disabled fallback costs 44–90 ms/frame CPU repaints (tauri-explorer #1057) — **fatal to the 60 FPS requirement** on a meaningful slice of Linux desktops. Workarounds (`__NV_DISABLE_EXPLICIT_SYNC=1`, `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`) are env-var roulette, not a fix. Tauri 3's CEF runtime is the escape hatch but is alpha.
3. **CPU temperature has no cross-platform answer in *any* pure-Rust path** (T2): absent on Windows (WMI class unreliable), impossible on Apple Silicon without SMC, Linux sysfs only. The *only* working Apple-Silicon paths found anywhere: btop++'s C++ `smc.cpp` (self-maintain ~1k LOC) or systeminformation's optional `macos-smc` npm addon (Node-only). **Consequence: v2 silently loses a v1 feature on macOS unless a C++/Node island is retained — this is a product decision, not a framework decision, and no framework matrix row captures it.**
4. **Multi-vendor GPU is a trap in every stack** (T2): NVIDIA-only is the honest POC scope everywhere. AMD = Linux-only sysfs; Intel = Linux-only DRM ioctls; Apple Silicon = entitlements + no crate. SPEC §2.4's "GPU across NVIDIA, AMD, Intel, Apple Silicon" is **not deliverable cross-platform in 2026** — it must be re-scoped in T9.
5. **`systeminformation` structurally violates SPEC §2.3**: verified v6 source shells out on all 3 OSes for the hot paths (`ps -axo`, `ping`, PowerShell perf counters); PowerShell path breaks under ConstrainedLanguage mode (enterprise Windows). Keeping si means keeping shell-spawn polling at 250 ms–3 s cadences.
6. **Windows has no graceful process terminate** (T2): `TerminateProcess` is always abrupt. v1's `fkill` "graceful" button is already a UX promise the OS can't fully keep on Windows — T9 should set expectations, not chase a fix.
7. **GPUI's consumer story is a fork-maintenance treadmill** (T4/T7): documented `[patch.crates-io]` forks (calloop, khronos-egl), pre-1.0 breaking releases, no MSRV. Zed-the-employer sustains it; a monitor-app maintainer inherits the burden.
8. **v1's Electron is 8 majors behind** (T6: pinned ^37 vs 45.8.2) and runs `nodeIntegration:true`/`contextIsolation:false` — *any* continuation of the Electron path is itself a security-migration project (contextBridge + MessagePort streams), not a free upgrade.

### 8.5 Hidden costs the raw matrices understate

- **Zero existing tests (verified T1/T7).** The framework's harness *is* the entire test-infrastructure budget. Flutter/Electron/egui arrive with near-built suites; Qt/Slint/GPUI start from a design document.
- **Golden-image determinism is the flake source, not input simulation** (T7): MSAA/WGSL-float/driver divergence means every screenshot suite needs per-OS/renderer pinning — a permanent CI tax on *all* GPU frameworks except Electron (single vendored Chromium is the only cross-OS-deterministic story).
- **Tauri's idle-RAM win is smaller than its disk win** (T6 correction): ~60–145 MB vs Electron's ~145–250 MB — don't oversell "lighter runtime"; the real Tauri win is bundle/CI, the real Electron win is determinism.
- **`napi-rs` adds a 5-target prebuilt-binary release matrix** (T3) that `systeminformation` never imposes — solved tooling, permanent obligation.
- **iced's semi-annual breaking migrations** (T4) are a recurring calendar cost (~½–1 week per major) that compounds with iced_test churn.
- **Flutter's 1–2 GB SDK + 3-toolchain CI** (T3/T5) is the heaviest build environment of the 8 — paid once in setup, every iteration forever.
- **The Voronoi engine is a port, not a dependency** (T1): hand-rolled assigner chain + Lloyd relaxation must be rewritten per stack (math is UI-agnostic; ~few days in any language) — no framework eliminates it, but only the web candidates keep it *free*.
- **Linux ICMP is distro-dependent** (T2): `ping_group_range` is set on Ubuntu/Fedora, not Arch/Alpine — a support-ticket generator for a distributed binary unless `surge-ping`'s socket fallback strategy is designed in.

### 8.6 Tradeoff synthesis (the shape of T9's decision)

The 8-way matrix collapses to a two-horse race (Electron vs egui, 0.05 apart) with iced/Tauri/Flutter within striking distance, and the deciding question is **which SPEC criterion is allowed to lose**:

| If this dominates… | Winner | What you accept |
|---|---|---|
| Runtime purity: single small Rust binary, ~0 idle, no JS | **egui/eframe + pure-Rust telemetry** | Full UI rewrite; CPU temp Linux-only; non-NVIDIA GPU absent |
| Migration leverage: keep the 880 KB React/SVG/Voronoi layer; deterministic rendering; best full-app agent loop | **Modernized Electron + `napi-rs`→Rust telemetry** | 100–270 MB bundle; ~150–250 MB RAM; contextBridge migration; `.node` CI matrix |
| Graphics/animation polish + strongest goldens, at a second-language price | **Flutter + FRB→Rust telemetry** | 1–2 GB SDK; 3 toolchains; heaviest engine floor |

`iced` is the designated fallback if egui's immediate-mode idiom fails the visual bar in POC; **Tauri v2 is the designated *future* option** — its Tier-2 position is entirely a function of an upstream WebKit bug that Tauri 3's CEF runtime is architected to bypass, and its ~95% UI reuse makes it the cheapest re-entry point *if* that bug is fixed or CEF graduates before the POC verdict is needed.

Two cross-cutting de-risks fall out regardless of winner: (1) **build the telemetry core first as a standalone Rust crate** (per T2/T3 — it is UI-agnostic), so the UI decision can be reversed cheaply; (2) **treat CPU temp and non-NVIDIA GPU as product-scope decisions with documented absence**, not as framework-selection criteria — no candidate resolves them (8.4 items 3–4).

### Sources

- Aggregated from in-repo evidence: `REPORT.md` sections T1–T7 (all versions verified 2026-12-19 against crates.io/npm/pub.dev/GitHub APIs) and `PROGRESS.md` T1–T7 entries.
- Tauri Linux graphics issues (WebKitGTK/NVIDIA/Wayland symptoms & workarounds; tauri-apps/tauri#9394): https://v2.tauri.app/develop/debug/linux-graphics/ (re-confirmed live 2026-12-19)
- WebKit bug #280210 — `Error 71 (Protocol error)` on Wayland, still open: https://bugs.webkit.org/show_bug.cgi?id=280210 (re-confirmed live 2026-12-19)
- Measured DMABuf-disabled fallback cost (44–90 ms/frame) & `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`: https://github.com/xnmp/tauri-explorer/issues/1057
- Tauri 3 CEF runtime (alpha escape hatch): https://v3.tauri.app/develop/webview-runtime
- systeminformation v6 shell-out verification (per-OS source paths) & `macos-smc` addon: see T3 Sources; btop++ AppleSMC C++ reader: https://github.com/aristocratos/btop (`src/macos/smc.cpp`)
- Agent-ergonomics ranking & golden-determinism analysis: T7 Sources (egui_kittest, iced_test, GPUI testing docs, Flutter goldens, Playwright/Electron, tauri-driver/wdio)
<!-- END SECTION: T8 -->

---

## 9. Final Recommendation, Risk Register & POC Roadmap
<!-- SECTION: T9 -->
**Task T9 — Final Recommendation, Architecture Blueprint & POC Plan**
*Synthesis of T1–T8. All versions below were re-verified live 2026-12-19 (crates.io / npm registry / Bugzilla REST API). This is the study's only prescriptive section: it picks a winner, justifies it against the matrix, and defines the exact POC the project should build next.*

### 9.1 Verdicts

- **🥇 Primary recommendation: `egui`/`eframe` 0.38.1 + the pure-Rust telemetry core** (T4's pick; matrix runner-up by 0.05).
- **🥈 Runner-up: `Modernized Electron` 45.8.2 + `napi-rs` 3.17 → the same Rust telemetry core** (T6's pick; matrix winner by 0.05).
- **Designated fallback:** `iced` 0.14.0 — *not* the runner-up, because it ties the primary on the criteria that matter most to a solo/agent-maintained project (single binary, MIT, one language) and beats it on test-loop maturity; it only loses on graphics ergonomics and API-churn budget.
- **Designated future option:** `Tauri v2` → `Tauri 3 CEF runtime` (see 9.7 trigger).

### 9.2 Why egui is primary and Electron is runner-up (tied to T1–T8)

The matrix says the two are "a weight-tilt apart" (4.38 vs 4.33, T8 §8.2). The tiebreakers below are the criteria the *numbers* can't encode — maintainer model, SPEC §2.3 as a hard requirement, and the project's autonomous build loop:

| Tiebreaker | Evidence | Effect |
|---|---|---|
| **SPEC §2.3 is explicit** ("no shell-spawning on hot poll paths"); the Rust core satisfies it with zero packaging | T2/T3: `systeminformation` shells out on all 3 OSes (T3 §C); `napi-rs` satisfies §2.3 but *adds* a 5-target prebuild matrix (T8 §8.5) | egui calls the core directly (`sysinfo`, `surge-ping`, `nvml-wrapper` as plain deps). Electron's addon is solved tooling but a permanent CI obligation. |
| **One language end-to-end** — the repo is built by an autonomous loop | T7: agent ranking Flutter ≈ Electron > egui; but egui adds *no second language* on top of Rust | Every candidate except the two web baselines rewrites the UI anyway (T8 §8.6), so "keep the React layer" is a migration-preference argument, not a reuse-of-tested-logic argument: v1's UI has **zero tests** (T1/T7) — the React layer is unverified code, and its Voronoi engine must be ported in *every* stack (T8 §8.5). |
| **Binary/distribution story** | egui: ~3–8 MB single binary, cargo-only build (T4/T5); Electron: 100–270 MB bundle + `.node` matrix + monthly Chromium CVE bumps (T6) | SPEC §2.6 favors egui; Electron's determinism win is real but is *testing* convenience, not product quality. |
| **Rendering risk profile** | Electron wins determinism (one vendored Chromium); egui's wgpu/winit stack is the most battle-tested of the pure-Rust options (T4) and needs no webview at all — it structurally cannot inherit Tauri-class WebKitGTK bugs (T8 §8.4 item 2) | The runner-up's headline advantage is hedged by the primary's *absence* of the entire webview risk class. |
| **Graphics fidelity** | egui `Painter`/`Shape` + wgpu `PaintCallback` is the nearest 1:1 port of v1's SVG arc math (`getArcSegment.ts` → `epaint::Shape` decomposition) (T4); Electron renders v1 unchanged (T6) | Both score 5 on C1. egui gets there with a port; Electron gets it for free — but pays footprint for it. |

**Honest counterweights** (from T8 §8.4–8.6): egui loses v1's 880 KB visual layer to a rewrite; its immediate-mode idiom is the least "component-shaped" of the finalists and may need a visual-quality spike (that's POC Phase 3); and golden-image determinism across GPU drivers is a permanent CI tax for egui that Electron doesn't have (mitigation: `egui_kittest` per-OS `kittest.toml` tolerances + pinned renderers, T7).

### 9.3 Architecture blueprint

**Workspace layout** (cargo workspace; UI-agnostic core first, per T8 §8.6 de-risk #1):

```
over-the-top-v2/
├── crates/
│   ├── ott-core/        # pure-Rust telemetry core — NO UI deps (T2 stack)
│   │   └── src/
│   │       ├── cpu.rs       # sysinfo Components refresh loop (250 ms usage, 500 ms speed)
│   │       ├── mem.rs       # mem/swap; macOS active/buffcache parity with v1 macMem
│   │       ├── proc.rs      # grouped-by-name process list; SIGTERM/SIGKILL via nix; TerminateProcess via windows
│   │       ├── net.rs       # sysinfo NetworkData deltas + surge-ping + reqwest HTTP check
│   │       ├── disk.rs      # sysinfo disks(); Voronoi input model (sites/usage%) lives HERE
│   │       ├── gpu.rs       # nvml-wrapper; capability-gated (NVIDIA only in POC)
│   │       ├── temp.rs      # Linux hwmon via procfs; capability-reported absence elsewhere
│   │       └── events.rs    # broadcast<TelemetryEvent> bus — the single portability seam
│   └── ott-ui/          # eframe app: widgets = port of v1 components
│       ├── src/widgets/ {cpu_annulus.rs, mem_bars.rs, proc_table.rs, disk_voronoi.rs,
│       │                  net_dotflow.rs, hex_badge.rs, dot_grid.rs, detail_modal.rs}
│       └── src/points.rs   # >3:1 responsive point-grid engine port
├── (optional later) bindings/electron-addon/  # napi-rs wrapper over ott-core if UI ever flips
└── (optional later) bindings/frb/             # flutter_rust_bridge over ott-core likewise
```

**Key design rules:**

1. **The telemetry core never imports UI crates.** It exposes `ott_core::TelemetryBus` (a `tokio::sync::broadcast` of typed events mirroring T1's route contract: `CpuUsage{overall, per_core}`, `CpuSpeed{ghz}`, `CpuTemp{°C}` *or* `TempUnavailable`, `MemUsage`, `SwapUsage`, `ProcessList{groups}`, `NetUsage{iface, up, down}`, `PingResult{ms|-1}`, `HttpCheck{ms, code|599}`, `DiskPartitions`, `GpuUsage` *or* `GpuUnavailable`). T1's JSON routes were the old IPC contract; typed Rust events are the new in-process one — same cadences (250 ms / 500 ms / 1 s / 3 s / 4 s).
2. **Capabilities are data, not silence.** v1's sin was silently dropping unavailable metrics (GPU `memoryUsed` filter, T1). v2 reports `*Unavailable` variants and the UI renders v1's "disabled widget" states — this makes the CPU-temp/GPU scope decisions (9.4) *visible product behavior* instead of missing features.
3. **Process kill uses the T2-verified split**: `nix` SIGTERM/SIGKILL on Unix; `windows` `OpenProcess(PROCESS_TERMINATE)` + `TerminateProcess` on Windows — with the documented caveat that Windows "graceful" stop is *abrupt* (T8 §8.4 item 6); the UI should say so in the confirm dialog.
4. **GPU is capability-gated from day 1**: `nvml-wrapper` 0.13.0 behind a feature; probe at boot (v1's `gpuPresent()` pattern) and gate the widget. NVIDIA-only POC scope is the honest position (T2/T8 §8.4 item 4).
5. **Voronoi math ports into `ott-core::disk`** as pure functions (assigner chain + Lloyd relaxation from `diskAnalyzer.ts`), emitting polygon cells; the UI only paints. This keeps the engine testable without a display and reusable if the UI flips to Electron/Tauri later.
6. **Version pins** (all re-verified 2026-12-19 on crates.io/npm):

| Component | Pin | Notes |
|---|---|---|
| `eframe`/`egui`/`egui_extras`/`egui_kittest` | **0.38.1** (2026-12-15) | one lockstep train; glow fallback feature for driverless boxes |
| `egui_dock` | 0.23.0 (optional) | only if multi-pane layout is wanted; not required for POC |
| `sysinfo` | **0.40.5** (2026-11-30) | T2's sample "0.30" is stale — pin 0.40.x APIs (`refresh_cpu_specifics`, `RefreshKind`) |
| `nix` | **0.32.0** (2026-11-17) | T2 sample said 0.27 — bump; signal API stable |
| `windows` | **0.101.0** (2026-11-30) | T2 sample said 0.52 — the `windows` crate breaks fast; pin exact + features `Win32_System_Threading`, `Win32_System_Diagnostics_Toolhelp` |
| `procfs` | 0.18.0 (2025-08-30) | Linux hwmon + `/proc/diskstats` for post-POC disk I/O |
| `surge-ping` | **0.9.1** (2026-09-16) | unprivileged ICMP via `ping_group_range`; design the fallback (T8 §8.5) |
| `reqwest` | **0.13.5** (2026-09-08), rustls | HTTP check route |
| `nvml-wrapper` | **0.13.0** (2026-08-31) | `libloading`-based; feature-gated |
| `serde`/`serde_json` | 1.0.230 | only for config persistence + kittest fixtures |
| Fallback UI: `iced` + `iced_test` | 0.14.0 / 0.14.0 (2025-12-07) | only if Phase 3 visual bar fails |
| Agent tooling | Playwright 1.66.1 (only if an Electron flip ever happens); `xvfb-run` + ImageMagick universal fallback | T7 §7.3 |

### 9.4 Product-scope re-scoping (SPEC §2.4) — decisions T9 must force

Per T8 §8.4 items 3–4, these are **not** framework problems; they need an explicit product call now:

1. **CPU temperature: ship Linux-only in v2.** Windows (`MSAcpi_ThermalZoneTemperature` unreliable/absent, T2) and Apple Silicon (AppleSMC removed; IOReport needs entitlements) are *unsupported with a visible `TempUnavailable` state*. New evidence this iteration: crates.io search surfaces young single-publisher SMC crates (`asmc` 0.1.0 Nov-2026, `smc-lib` 0.1.2 Feb-2026, `macmon` 0.12.3 Dec-2026 — the latter claims Apple-Silicon temps/power with no sudo). These **do not** overturn T2's "no maintained public crate" finding (all are 0.x, weeks old, unvetted), but `macmon` is worth a POC smoke-test as a candidate dependency for a *post-v2* macOS-temp feature. btop++'s C++ `smc.cpp` remains the fallback plan.
2. **GPU: NVIDIA-only for POC and v2.0.** AMD = Linux-only sysfs; Intel = Linux-only DRM; Apple Silicon = entitlements + no crate. SPEC's "NVIDIA, AMD, Intel, Apple Silicon" is re-scoped to "NVIDIA (NVML), documented stubs elsewhere."
3. **Windows "graceful stop" is renamed "stop (may be abrupt)"** in the UI copy — the OS cannot do better (T2/T8).
4. **Per-core frequency stays out of scope** (v1 never had it; Windows/macOS don't expose it; T2).

### 9.5 Phased POC roadmap — "CPU + Memory + Processes first"

Every phase ends with a **green `egui_kittest` snapshot suite** (T7: kittest runs headless via its wgpu renderer; per-OS tolerances in `kittest.toml`) — the agent verify-loop is the project's test infrastructure from day 1.

| Phase | Duration (est.) | Scope | Exit criteria |
|---|---|---|---|
| **P0 — Skeleton & core seam** | ~2–3 days | cargo workspace `ott-core`/`ott-ui`; `TelemetryEvent` enum mirroring T1 contract; eframe window with dot-grid background; config file load/save (port of `config/default.ts` → `directories` crate) | app boots on 3 OSes; dot-grid snapshot golden committed; `ott-core` compiles with zero UI deps (enforced by lint) |
| **P1 — CPU + Memory** | ~1 week | `ott-core::cpu` (250 ms usage, 500 ms speed, 1 s Linux temp via `procfs`), `mem` (5 s, incl. macOS active/buffcache parity); egui **annulus CPU widget** (port of `getArcSegment.ts` arc math to `epaint::Shape` meshes — the riskiest visual port); segmented memory bars | annulus at 250 ms refresh holds 60 FPS on resize (profile on all 3 OSes); kittest: widget state tests + Linux golden; temp shows `TempUnavailable` on Win/mac |
| **P2 — Processes** | ~1–1.5 weeks | `ott-core::proc` (grouped-by-name, per-PID stats, 3 s cadence); virtualized `egui_extras::TableBuilder` process list; detail modal (in-app overlay, replacing `detail.html` child window); sort by CPU/MEM; **search** (new vs v1, per SPEC); stop/force-stop with the T2-verified kill split | 500+ process rows scroll smoothly; kill round-trip tested against real PIDs on Linux+Windows (force-kill deterministic; graceful verified on Unix only); confirm-dialog copy reflects 9.4 item 3 |
| **P3 — Go/no-go gate** | ~1 day | Honest evaluation of the P1 annulus against v1's visual bar | **Green** → continue. **Red** → invoke `iced` fallback (0.14's `table`/`grid`/`canvas` + `iced_test` already cover P2 needs) *before* P4, while sunk cost is one widget |
| **P4 — Network + Disk** | ~1–1.5 weeks | `ott-core::net` (sysinfo deltas + `surge-ping` w/ fallback design + `reqwest` check); `ott-core::disk` + **Voronoi port** (pure-math unit tests with fixture sites — display-free); hexagon badges; dotflow graph with linear interpolation (port of `LinearInterpolatedObservable`) | ping works unprivileged on Ubuntu/Fedora *and* degrades gracefully on Arch/Alpine (T8 §8.5); Voronoi engine passes golden-polygon tests; disk widget hidden < 400 px (v1 threshold) |
| **P5 — GPU + packaging + agent CI** | ~1 week | `nvml-wrapper` feature + boot probe + gated widget; GitHub Actions build/dist matrix (AppImage/deb, MSI/NSIS, dmg universal2); kittest snapshots in CI with pinned renderer; `xvfb-run` smoke screenshots | installer artifacts on 3 OSes; CI golden suite green on ubuntu-latest; README documents 9.4 scope decisions |

**Deliberately excluded from POC:** multi-window docking, themes, autostart, per-core frequency, non-NVIDIA GPU, macOS CPU temp, Windows temp. Each maps to a documented "documented absence" in 9.4 rather than a TODO.

### 9.6 Cross-platform risk register

| # | Risk | Likelihood | Impact | Mitigation / owner |
|---|---|---|---|---|
| R1 | wgpu driver divergence → golden-image flakes across CI GPUs | Med | Med | Pin `kittest.toml` per-OS tolerances + LLVMpipe in CI (T7 §7.3); generate goldens on the same OS/renderer they validate |
| R2 | egui immediate-mode idiom fails the annulus visual bar | Low-Med | High | P3 hard gate; `iced` fallback pre-staged in roadmap; `PaintCallback` escape hatch to custom wgpu shaders (T4) |
| R3 | Unprivileged ICMP broken on Arch/Alpine (`ping_group_range` unset) | High (distro-dependent) | Low-Med | `surge-ping` fallback strategy designed in P4; documented in README; never shell out (SPEC §2.3) |
| R4 | macOS CPU temp = lost v1 feature | **Certain** | Med | 9.4 item 1: visible `TempUnavailable`; smoke-test `macmon` post-v2; btop++ `smc.cpp` as last resort |
| R5 | Windows WMI/temp unreliability + abrupt `TerminateProcess` | Certain | Low | 9.4 items 1/3; UI copy sets expectations |
| R6 | `windows` crate breaking updates (0.52→0.101 since T2's draft) | Med | Low | Exact-pin + bump PRs; small feature set isolated in `ott-core::proc` |
| R7 | iced fallback churn if R2 triggers (semi-annual breaking majors, T4) | Med (only if fallback used) | Med | Pin minor; budget ½–1 wk/major (T8 §8.5) |
| R8 | Wayland fractional-scaling / HiDPI quirks in winit | Low-Med | Low | `pixels_per_point` everywhere (T4); test on a Wayland session in P1 exit criteria |
| R9 | Future UI flip needed (Electron/Tauri for migration leverage) | Low | Med | `ott-core` UI-free + event-bus seam makes any flip a bindings-only project (napi-rs / FRB / `#[tauri::command]`) — T3/T8's decoupling guarantee |
| R10 | **WebKitGTK × NVIDIA × Wayland `Error 71`** — *relevant only if the Tauri option is ever exercised*: Bugzilla REST re-queried live this iteration — #280210 still **status NEW, unresolved** | High (on affected boxes) | High (Tauri path only) | Tauri stays out of scope; see 9.7 CEF trigger |

### 9.7 Tauri re-entry trigger (monitor, don't migrate)

Tauri v2 scored 3.70 solely because of R10 — re-confirmed *unfixed* this iteration (Bugzilla REST: #280210 `status: NEW`, `resolution: ""`). The escape hatch is real: Tauri 3's docs (fetched live) show `tauri-runtime-cef` shipping a pinned Chromium per-app on Win/mac/Linux with "the same Chromium version on every platform" — architecturally identical to why Electron wins determinism. **Trigger:** if Tauri 3 exits alpha (or #280210 is fixed) *and* the project later wants ~95% v1-UI reuse, the P0 seam (UI-agnostic `ott-core`) makes Tauri a bindings-only re-entry — no core rewrite. Until then it is explicitly out of scope.

### Sources

- All crate/npm versions above re-queried 2026-12-19 against the crates.io API and npm registry (`eframe`/`egui`/`egui_extras`/`egui_kittest` 0.38.1 2026-12-15; `sysinfo` 0.40.5; `nix` 0.32.0; `windows` 0.101.0; `procfs` 0.18.0; `surge-ping` 0.9.1; `reqwest` 0.13.5; `nvml-wrapper` 0.13.0; `serde` 1.0.230; `iced`/`iced_test` 0.14.0; `electron` 45.8.2; `napi` 3.17.0; `tauri` 2.13.1; `playwright` 1.66.1)
- WebKit bug #280210 status via Bugzilla REST (`status: NEW`, `resolution: ""`, product WebKit / component WebKitGTK), queried live: https://bugs.webkit.org/rest/bug/280210 | https://bugs.webkit.org/show_bug.cgi?id=280210
- Tauri 3 webview-runtime docs (wry vs CEF; CEF = same Chromium on every platform, ships with app; runtime selected via `tauri-runtime-cef` + `3.0.0-alpha.x`): https://v3.tauri.app/develop/webview-runtime (fetched live 2026-12-19)
- crates.io search for Apple-SMC/IOReport Rust crates (`asmc` 0.1.0 2026-11-22, `smc-lib` 0.1.2 2026-02-04, `macmon` 0.12.3 2026-12-16 "Apple Silicon system monitor & Rust library — CPU/GPU power, temperature, RAM. No sudo"): https://crates.io/search?q=apple+smc — all 0.x, single-publisher; treated as post-v2 candidates, not POC dependencies
- In-repo synthesis: `REPORT.md` T1 (telemetry contract & visual primitives), T2 (pure-Rust sourcing matrix), T3 (napi-rs/FRB bindings), T4 (egui/iced deep dive), T5–T7 (comparative), T8 (weighted matrix & blocker ranking); `PROGRESS.md` T1–T8 entries
- Repo ground truth: `package.json` (v0.8.1, Electron ^37), `src/ts/ui/shapes/getArcSegment.ts`, `src/ts/ui/util/voronoi/diskAnalyzer.ts`, `src/ts/backend/process/killer.ts`, `src/ts/backend/config/default.ts`
<!-- END SECTION: T9 -->

