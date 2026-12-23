//! GN6: the Global Network socket-table sampler for [`SysinfoProvider`]
//! (split out of `mod.rs` for the 500-line file-size gate) — the
//! zero-shell `/proc/net` table over the provider's cached geo resolver.

use super::SysinfoProvider;
use crate::geoip::GeoHit;
use crate::net_sockets::{SocketProvider, SocketTable, SystemNetSockets};

impl SysinfoProvider {
    /// GN6: one Global Network tick — the zero-shell socket table
    /// (CG5: the platform provider — `/proc/net` on Linux, the libproc
    /// fd walk on macOS, the IP-helper tables on Windows) + per-row geo
    /// hits over the cached [`GeoResolver`] + the geo load state (E15
    /// §2.5: four sub-ms reads; the resolver's LRU keeps repeat
    /// lookups off the DB). Rows without a remote endpoint (listeners)
    /// carry the honest empty hit; the surface degrades per field
    /// (E15 §3.4).
    pub fn sample_socket_table(&mut self) -> SocketTable {
        let mut sockets = SystemNetSockets;
        let rows = sockets.sample_sockets();
        let hits = rows
            .iter()
            .map(|row| match row.raddr {
                Some(ip) => self.geo.resolve(ip),
                None => GeoHit::unknown(),
            })
            .collect();
        SocketTable {
            geo: self.geo.status().clone(),
            rows,
            hits,
        }
    }

    /// PA10: hot-reload the geo resolver — re-scan the drop directory and
    /// swap the [`GeoResolver`] (fresh LRU + freshly opened MMDB). Called
    /// by the app the moment a one-click DB install lands, so the next
    /// socket-table tick resolves real country codes with zero restart.
    pub fn reload_geo(&mut self) {
        self.geo = crate::geoip::GeoResolver::auto();
    }
}
