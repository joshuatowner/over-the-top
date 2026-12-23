//! DD3: ≥60 s SMART cache + sleeping-drive guard (E10 §4/§5 rule 4).
//!
//! A SMART poll can **wake a sleeping drive** (libatasmart docs warn;
//! E10 §4), so the polled path never touches the backend within
//! [`SMART_CACHE_MIN_S`] of the last fetch — it serves the cached
//! snapshot instead. Only [`CachedSmartBackend::refresh`] (the explicit
//! user refresh, E10 §3.1(d): "call `SmartUpdate()` only on explicit
//! user refresh") bypasses the window, and
//! [`CachedSmartBackend::cached`] is the pure-read seam for the
//! `SLEEPING` dim-tag view path (E10 §5 rule 4: cached values + tag).
//!
//! Timestamps are caller-supplied (`now_s`), mirroring the
//! [`DiskIoTracker`](crate::DiskIoTracker) /
//! [`BatteryHistory`](crate::BatteryHistory) contract — no wall-clock
//! dependency inside the cache, so tests stay synthetic.

use std::collections::HashMap;

use super::{SmartBackend, SmartSnapshot};

/// Minimum seconds between backend SMART fetches on the polled path
/// (E10 §3.1(d): "Cache attributes ≥ 60 s").
pub const SMART_CACHE_MIN_S: u64 = 60;

/// One cached fetch: stamp + snapshot clone.
#[derive(Debug, Clone)]
struct CachedEntry {
    /// `now_s` of the fetch that produced [`snapshot`](Self::snapshot).
    fetched_s: u64,
    snapshot: SmartSnapshot,
}

/// [`SmartBackend`] wrapper enforcing the ≥60 s cache window and the
/// sleeping-drive guard.
///
/// Wrap any backend ([`NoSmartBackend`](super::NoSmartBackend),
/// [`MockSmartBackend`](super::MockSmartBackend), the future UDisks
/// client) and poll through it; the inner backend is only contacted
/// when the cache is stale or [`refresh`](Self::refresh) is called.
#[derive(Debug, Clone)]
pub struct CachedSmartBackend<B> {
    /// `pub(super)` test seam: the guard tests count backend queries.
    pub(super) inner: B,
    min_interval_s: u64,
    cache: HashMap<String, CachedEntry>,
}

impl<B: SmartBackend> CachedSmartBackend<B> {
    /// New cache around `inner` with the default
    /// [`SMART_CACHE_MIN_S`] window.
    pub fn new(inner: B) -> Self {
        Self::with_min_interval(inner, SMART_CACHE_MIN_S)
    }

    /// New cache with an explicit window (tests use short windows with
    /// synthetic timestamps; production keeps 60 s).
    pub fn with_min_interval(inner: B, min_interval_s: u64) -> Self {
        Self {
            inner,
            min_interval_s,
            cache: HashMap::new(),
        }
    }

    /// Polled read with the sleeping-drive guard: the cached snapshot
    /// when it is younger than the window (the backend is **never
    /// touched** — no wake), otherwise a fresh backend query that
    /// re-stamps the cache. `None` when the backend has no story for
    /// the drive (nothing is cached for misses).
    pub fn poll(&mut self, disk: &str, now_s: u64) -> Option<SmartSnapshot> {
        if let Some(entry) = self.cache.get(disk) {
            // Backwards clock saturates to age 0 → stays cached (a
            // clock jump must never trigger a wake).
            let age_s = now_s.saturating_sub(entry.fetched_s);
            if age_s < self.min_interval_s {
                return Some(entry.snapshot.clone());
            }
        }
        let snapshot = self.inner.smart_for(disk)?;
        self.store(disk, now_s, &snapshot);
        Some(snapshot)
    }

    /// Explicit user refresh: **always** queries the backend and
    /// re-stamps the cache (the only wake bypass, E10 §3.1(d)).
    pub fn refresh(&mut self, disk: &str, now_s: u64) -> Option<SmartSnapshot> {
        let snapshot = self.inner.smart_for(disk)?;
        self.store(disk, now_s, &snapshot);
        Some(snapshot)
    }

    /// Pure cached read — no backend contact, staleness ignored. The
    /// `SLEEPING` dim-tag view path (E10 §5 rule 4) renders these
    /// values when the caller knows the drive is spun down.
    pub fn cached(&self, disk: &str) -> Option<&SmartSnapshot> {
        self.cache.get(disk).map(|entry| &entry.snapshot)
    }

    fn store(&mut self, disk: &str, now_s: u64, snapshot: &SmartSnapshot) {
        self.cache.insert(
            disk.to_owned(),
            CachedEntry {
                fetched_s: now_s,
                snapshot: snapshot.clone(),
            },
        );
    }
}
