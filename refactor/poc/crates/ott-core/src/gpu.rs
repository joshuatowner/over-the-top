//! GPU/VRAM telemetry (T34): v1 `src/ts/backend/gpu.ts` + `src/ts/data/gpu.ts`.
//!
//! Mock-first: [`MockTelemetryProvider`](crate::MockTelemetryProvider) always
//! produces deterministic samples. The real NVML source is behind the `nvml`
//! Cargo feature and dlopenes `libnvidia-ml.so.1` at runtime (zero
//! subprocesses, per the cross-platform rules).

/// v1 `GpuUsageUpdate` (`src/ts/data/gpu.ts`): VRAM + core utilization.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuSnapshot {
    /// Allocated framebuffer memory, bytes (v1 `vramUsageBytes`).
    pub vram_used_bytes: u64,
    /// Total framebuffer memory, bytes (v1 `vramCapacityBytes`).
    pub vram_total_bytes: u64,
    /// GPU core utilization percent, `0.0..=100.0` (v1 `gpuUsage`; the
    /// Phase-1 VRAM-bar widget paints VRAM only).
    pub gpu_usage: f32,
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
    /// NVML error, so callers render their no-data state instead.
    pub fn sample(&mut self) -> Option<GpuSnapshot> {
        let device = self.nvml.device_by_index(0).ok()?;
        let memory = device.memory_info().ok()?;
        let utilization = device.utilization_rates().ok()?;
        Some(GpuSnapshot {
            vram_used_bytes: memory.used,
            vram_total_bytes: memory.total,
            gpu_usage: utilization.gpu as f32,
        })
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
    /// samples well-formed VRAM. Machine-dependent — hosts without NVML
    /// exercise the graceful `None` path.
    #[cfg(feature = "nvml")]
    #[test]
    fn nvml_probe_and_sample_smoke() {
        if let Some(mut gpu) = NvmlGpuProvider::probe() {
            let snapshot = gpu.sample().expect("present GPU samples cleanly");
            assert!(snapshot.vram_total_bytes > 0);
            assert!(snapshot.vram_used_bytes <= snapshot.vram_total_bytes);
            assert!((0.0..=100.0).contains(&snapshot.gpu_usage));
        }
    }
}
