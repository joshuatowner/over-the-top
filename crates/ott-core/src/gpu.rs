//! GPU/VRAM telemetry (T34): v1 `src/ts/backend/gpu.ts` + `src/ts/data/gpu.ts`.
//!
//! Mock-first: [`MockTelemetryProvider`](crate::MockTelemetryProvider) always
//! produces deterministic samples. Two real sources feed the VRAM strip,
//! resolved once at boot by [`GpuSource::probe`] (CG2 — "it should show up if
//! available"):
//!
//! - **NVIDIA** — behind the `nvml` Cargo feature, dlopening
//!   `libnvidia-ml.so.1` at runtime (zero subprocesses, per the
//!   cross-platform rules).
//! - **AMD (Linux)** — unprivileged amdgpu sysfs reads (pure `std::fs`,
//!   zero new crates; see the `amd_sysfs` submodule).
//!
//! NVML wins on dual-vendor hosts (it reports core utilization, VRAM and the
//! model name), so a dual-GPU machine shows its NVIDIA card.
//!
//! GS1: every snapshot also carries the four optional strip-v1 telemetry
//! cells — temperature, power draw, core clock and fan duty (see
//! [`GpuSnapshot`]). Each is an `Option` so a source that cannot report one
//! degrades honestly to `None` instead of fabricating a number.

#[cfg(feature = "nvml")]
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};

// The amdgpu sysfs source is Linux-only (CG2) — the whole submodule sits
// behind the same gate, so its fs/path imports need no inner cfg.
#[cfg(target_os = "linux")]
mod amd_sysfs;

/// v1 `GpuUsageUpdate` (`src/ts/data/gpu.ts`): VRAM + core utilization,
/// plus the four optional strip-v1 telemetry cells (GS1).
#[derive(Debug, Clone, PartialEq)]
pub struct GpuSnapshot {
    /// Allocated framebuffer memory, bytes (v1 `vramUsageBytes`).
    pub vram_used_bytes: u64,
    /// Total framebuffer memory, bytes (v1 `vramCapacityBytes`).
    pub vram_total_bytes: u64,
    /// GPU core utilization percent, `0.0..=100.0` (v1 `gpuUsage`; the
    /// Phase-1 VRAM-bar widget paints VRAM only).
    pub gpu_usage: f32,
    /// GPU die temperature, °C (strip v1 TEMP cell). `None` when the
    /// source cannot report it — never a fabricated zero.
    pub temperature_c: Option<f32>,
    /// Power draw, W (strip v1 PWR cell); `None` when unavailable.
    pub power_watts: Option<f32>,
    /// Core (graphics) clock, MHz (strip v1 CLK cell); `None` when
    /// unavailable.
    pub core_clock_mhz: Option<u32>,
    /// Fan duty, `0..=100` percent (strip v1 FAN cell); `None` when the
    /// card has no fan or the source cannot report it.
    pub fan_percent: Option<u8>,
}

/// T34 boot-probe GPU source (v1 `gpuPresent()` + `gpuUsageUpdate()`).
///
/// With the `nvml` feature it wraps NVML; without the feature it is an inert
/// stub whose probe always reports unavailable, so `SysinfoProvider` needs
/// no `cfg`-gated fields.
pub struct NvmlGpuProvider {
    #[cfg(feature = "nvml")]
    nvml: nvml_wrapper::Nvml,
}

#[cfg(feature = "nvml")]
impl NvmlGpuProvider {
    /// Boot probe: `None` unless NVML initializes and reports ≥1 device
    /// (v1 `gpuPresent()`).
    pub fn probe() -> Option<Self> {
        let nvml = nvml_wrapper::Nvml::init().ok()?;
        if nvml.device_count().unwrap_or(0) == 0 {
            return None;
        }
        Some(Self { nvml })
    }

    /// Latest sample from GPU 0 (v1 takes `nvidiaGpus[0]`); `None` on any
    /// NVML error, so callers render their no-data state instead. The four
    /// GS1 telemetry cells degrade to `None` independently — a sensor the
    /// device does not support (e.g. a fan-less card) never sinks the
    /// VRAM + utilization sample.
    pub fn sample(&mut self) -> Option<GpuSnapshot> {
        let device = self.nvml.device_by_index(0).ok()?;
        let memory = device.memory_info().ok()?;
        let utilization = device.utilization_rates().ok()?;
        Some(GpuSnapshot {
            vram_used_bytes: memory.used,
            vram_total_bytes: memory.total,
            gpu_usage: utilization.gpu as f32,
            temperature_c: device
                .temperature(TemperatureSensor::Gpu)
                .ok()
                .map(|celsius| celsius as f32),
            power_watts: device
                .power_usage()
                .ok()
                .map(|milliwatts| milliwatts as f32 / 1000.0),
            core_clock_mhz: device.clock_info(Clock::Graphics).ok(),
            fan_percent: device
                .num_fans()
                .ok()
                .filter(|fans| *fans > 0)
                .and_then(|_| device.fan_speed(0).ok())
                .and_then(|pct| u8::try_from(pct).ok()),
        })
    }

    /// S2: marketing name of GPU 0 for the system-info detail view; `None`
    /// on any NVML error (graceful "Unavailable" fallback upstream).
    pub fn model(&self) -> Option<String> {
        self.nvml
            .device_by_index(0)
            .ok()
            .and_then(|device| device.name().ok())
    }
}

#[cfg(not(feature = "nvml"))]
impl NvmlGpuProvider {
    /// Without the `nvml` feature the boot probe always reports unavailable.
    pub fn probe() -> Option<Self> {
        None
    }

    /// Without the `nvml` feature there is never a sample.
    pub fn sample(&mut self) -> Option<GpuSnapshot> {
        None
    }

    /// Without the `nvml` feature there is never a model name.
    pub fn model(&self) -> Option<String> {
        None
    }
}

/// CG2: the boot-probed GPU source behind the VRAM strip — NVML when it
/// answers (richest: core utilization, VRAM, model name), else the amdgpu
/// sysfs fallback (Linux). `None` from [`probe`](Self::probe) keeps the
/// strip hidden; every method degrades to `None` on read errors, never
/// stale or fabricated numbers.
pub(crate) enum GpuSource {
    // Boxed: `nvml_wrapper::Nvml` carries a ~12 KiB library handle table
    // (`clippy::large_enum_variant` would otherwise inflate every variant).
    #[cfg(feature = "nvml")]
    Nvml(Box<NvmlGpuProvider>),
    #[cfg(target_os = "linux")]
    Amd(amd_sysfs::AmdSysfsGpu),
}

impl GpuSource {
    /// Boot probe (v1 `gpuPresent()`): NVML first, then amdgpu sysfs;
    /// `None` when no source answers (no GPU, or a non-Linux build without
    /// the `nvml` feature — an empty enum whose `match`es stay exhaustive).
    pub(crate) fn probe() -> Option<Self> {
        #[cfg(feature = "nvml")]
        if let Some(nvml) = NvmlGpuProvider::probe() {
            return Some(Self::Nvml(Box::new(nvml)));
        }
        #[cfg(target_os = "linux")]
        if let Some(amd) = amd_sysfs::AmdSysfsGpu::probe() {
            return Some(Self::Amd(amd));
        }
        None
    }

    /// Latest sample from the probed source; `None` on any error, so
    /// callers render their no-data state instead.
    pub(crate) fn sample(&mut self) -> Option<GpuSnapshot> {
        match self {
            #[cfg(feature = "nvml")]
            Self::Nvml(nvml) => nvml.sample(),
            #[cfg(target_os = "linux")]
            Self::Amd(amd) => amd.sample(),
            // Only compiled when both variants above are cfg-ed out (a
            // non-Linux build without the `nvml` feature): the enum is then
            // empty, and the match still needs an exhaustive arm.
            #[cfg(not(any(feature = "nvml", target_os = "linux")))]
            _ => None,
        }
    }

    /// S2: marketing name of the probed card for the system-info detail
    /// view; `None` when the source has no name (the AMD sysfs path exposes
    /// none without shell or a PCI-ID database) or on any error (graceful
    /// "Unavailable" fallback upstream).
    pub(crate) fn model(&self) -> Option<String> {
        match self {
            #[cfg(feature = "nvml")]
            Self::Nvml(nvml) => nvml.model(),
            #[cfg(target_os = "linux")]
            Self::Amd(_) => None,
            // Empty-enum guard — see [`sample`](Self::sample).
            #[cfg(not(any(feature = "nvml", target_os = "linux")))]
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the feature the source is an inert stub: probe and sample
    /// never fabricate data (capability-gated, off by default).
    #[cfg(not(feature = "nvml"))]
    #[test]
    fn stub_is_unavailable_without_the_nvml_feature() {
        assert!(NvmlGpuProvider::probe().is_none());
        let mut gpu = NvmlGpuProvider {};
        assert!(gpu.sample().is_none());
    }

    /// `nvml` feature smoke: probe/sample never panic, and a present GPU
    /// samples well-formed VRAM plus the GS1 telemetry cells — a present
    /// NVML device universally reports temperature, power draw and core
    /// clock. Machine-dependent — hosts without NVML exercise the graceful
    /// `None` path.
    #[cfg(feature = "nvml")]
    #[test]
    fn nvml_probe_and_sample_smoke() {
        if let Some(mut gpu) = NvmlGpuProvider::probe() {
            let snapshot = gpu.sample().expect("present GPU samples cleanly");
            assert!(snapshot.vram_total_bytes > 0);
            assert!(snapshot.vram_used_bytes <= snapshot.vram_total_bytes);
            assert!((0.0..=100.0).contains(&snapshot.gpu_usage));
            let temp = snapshot
                .temperature_c
                .expect("NVML device reports temperature");
            assert!((0.0..150.0).contains(&temp), "temperature {temp} °C");
            let watts = snapshot
                .power_watts
                .expect("NVML device reports power draw");
            assert!((1.0..2000.0).contains(&watts), "power draw {watts} W");
            assert!(
                snapshot
                    .core_clock_mhz
                    .expect("NVML device reports core clock")
                    > 0,
                "core clock must be nonzero"
            );
            // The fan cell is the one host-dependent reading (a fan-less
            // card honestly degrades to `None`), so it stays unasserted —
            // fan-cooled hosts verify it live in the GS2 screenshots.
        }
    }

    /// CG2 seam smoke: the boot probe never panics, and a probed source
    /// samples well-formed (host-dependent — GPU-less hosts and non-Linux
    /// feature-off builds exercise the graceful `None` path).
    #[test]
    fn gpu_source_probe_and_sample_smoke() {
        if let Some(mut source) = GpuSource::probe() {
            let snapshot = source.sample().expect("probed GPU source samples cleanly");
            assert!(snapshot.vram_total_bytes > 0);
            assert!(snapshot.vram_used_bytes <= snapshot.vram_total_bytes);
            assert!((0.0..=100.0).contains(&snapshot.gpu_usage));
            let _ = source.model(); // never panics; None on the AMD path
        }
    }
}
