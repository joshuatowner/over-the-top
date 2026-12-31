//! PA10: the GeoIP one-click download wiring — the app-owned downloader
//! handle + the per-frame poll that hot-reloads the geo resolver the moment
//! an install lands (zero app restart).
//!
//! Lifecycle: a surface button click ([`OverTheTopApp::request_geoip_download`])
//! spawns the background thread ([`ott_core::GeoIpDownloader`]);
//! [`OverTheTopApp::poll_geoip_download`] runs once per frame from
//! `take_frame_snapshot`, publishes the status into the surfaces'
//! [`GeoDbView`], and on the **Ready edge** re-scans the drop dir through
//! the provider's `reload_geo` + re-samples the socket table immediately —
//! the 2D map, 3D globe and `CC` ledger column light up without a restart.

use ott_core::{geoip::HomeIpState, DownloadStatus};

use super::OverTheTopApp;
use crate::widgets::geo_install::GeoDbView;

/// The app-owned GeoIP install state (P0.0 line-budget split: the fields
/// live here; the poll/view/request logic below is the `OverTheTopApp` impl).
pub(super) struct GeoIpInstall {
    /// The background downloader (PA9: thread + shared status).
    pub(super) downloader: ott_core::GeoIpDownloader,
    /// Last polled lifecycle state (the surfaces' button/row input).
    pub(super) status: DownloadStatus,
    /// One-shot guard: the Ready edge fires the resolver reload exactly
    /// once per run (a new Downloading run — or a fresh request — rearms).
    pub(super) reloaded: bool,
}

impl GeoIpInstall {
    pub(super) fn new() -> Self {
        Self {
            downloader: ott_core::GeoIpDownloader::new(),
            status: DownloadStatus::Idle,
            reloaded: false,
        }
    }
}

impl OverTheTopApp {
    /// PA10: poll the downloader once per frame; the edge logic lives in
    /// [`geoip_apply`](Self::geoip_apply) (the test seam).
    pub(super) fn poll_geoip_download(&mut self) {
        let status = self.geoip.downloader.status();
        self.geoip_apply(status);
    }

    /// PA10: apply one polled status. The Ready edge (fresh run, not yet
    /// reloaded) hot-reloads the provider's geo resolver and re-samples the
    /// socket table immediately; a busy provider lock keeps the edge armed
    /// (retries next frame); a new Downloading run rearms the one-shot
    /// (the UPDATE path). Q1: the edge also restarts the home probe when it
    /// settled `Unresolved` — `Ready` means the DB file is already on disk,
    /// so the fresh-machine story (probe ran against the empty drop dir,
    /// the user then installs the DB) resolves home without an app restart.
    pub(super) fn geoip_apply(&mut self, status: DownloadStatus) {
        if matches!(status, DownloadStatus::Downloading { .. }) {
            self.geoip.reloaded = false;
        }
        let due = matches!(status, DownloadStatus::Ready) && !self.geoip.reloaded;
        self.geoip.status = status;
        if due && self.reload_geo_now() {
            self.geoip.reloaded = true;
            // Q1: live mode only (the NC5 contract: headless/`--demo` never
            // start the locator), and only while unresolved — the Resolved
            // gate plus `start`'s double-start guard keep this a one-shot
            // retry per install edge (a failed re-probe never storms).
            if self.poller.is_some()
                && !matches!(self.home_ip.state(), HomeIpState::Resolved { .. })
            {
                self.home_ip.start();
            }
        }
    }

    /// PA10/P7: the Ready-edge payload. Live mode routes through the
    /// poller thread — the request flag is consumed on its next calm tick
    /// (≤1s), where the resolver reload (drop-dir scan + MMDB open) and
    /// the socket resample run: zero `/proc` / file walks on the UI thread
    /// during `update()`. Direct mode keeps the synchronous never-block
    /// `try_lock` path (`false` when the provider lock is busy — the
    /// caller keeps the edge armed).
    fn reload_geo_now(&mut self) -> bool {
        if let Some(poller) = &self.poller {
            poller.request_geo_reload();
            return true;
        }
        // The guard drops before the commit (the never-block idiom: the
        // frame write is a plain `&mut self` call).
        let table = {
            let Ok(mut provider) = self.provider.try_lock() else {
                return false;
            };
            provider.reload_geo();
            provider.sample_socket_table()
        };
        self.commit_socket_table(table);
        true
    }

    /// PA10: the install view for the surfaces (the Settings row + the
    /// Global Network GEO-OFFLINE empty state read this each frame).
    pub(super) fn geoip_view(&self) -> GeoDbView {
        GeoDbView {
            installed: self.geoip_installed(),
            status: self.geoip.status.clone(),
        }
    }

    /// PA10: the installed DB file name in the drop dir (`None` = not
    /// installed) — a cheap `read_dir` over the tiny drop dir, the same
    /// truth [`ott_core::GeoResolver::auto`] scans at reload time.
    pub(super) fn geoip_installed(&self) -> Option<String> {
        ott_core::geoip_data_dir()
            .and_then(|dir| ott_core::discover_mmdb(&dir))
            .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
    }

    /// PA10: a surface triggered the download (the Settings row or the
    /// lens button). The double-click guard lives in the downloader; a
    /// refused start (a run is still live) changes nothing.
    pub(super) fn request_geoip_download(&mut self) {
        if self.geoip.downloader.start() {
            self.geoip.reloaded = false;
        }
    }
}
