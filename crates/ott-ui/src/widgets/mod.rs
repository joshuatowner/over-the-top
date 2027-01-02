//! Dashboard widgets.

pub mod alerts_drawer;
pub mod battery;
pub mod cpu;
pub mod detail_shell;
pub mod disk;
pub mod disk_blobs;
pub mod disk_detail;
pub mod dot_grid;
pub mod file_usage;
pub mod framing;
/// PA10: the GeoIP one-click install grammar shared by the Global Network
/// `GEO-OFFLINE` empty state and the Settings `GEOIP DATABASE` row.
pub mod geo_install;
pub mod global_network;
pub mod gpu;
/// SH2 GPU instanced shader POC — strictly behind the off-by-default
/// `gpu-shaders` feature: the default CPU `Painter` build never compiles it.
#[cfg(feature = "gpu-shaders")]
pub mod gpu_shaders;
/// W1b (Round 4 Option C): the unified top title bar — the 44px chrome band
/// with the Fastfetch-matched `user@hostname` title (clickable SysInfo
/// trigger) and the right rail (local clock + borderless alert group +
/// Gear 4 + Tuck 4) that replaced the separate alerts bar.
pub mod header;
pub mod memory;
pub mod net_status;
pub mod network;
pub mod process_detail;
pub mod processes;
pub mod settings;
pub mod sysinfo;

#[cfg(test)]
pub(crate) mod testutil;
