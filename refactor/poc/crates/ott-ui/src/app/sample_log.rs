//! Timestamped sample log (F2): the background poller thread records every
//! telemetry sample with a real timestamp into a bounded shared ring, so
//! history keeps advancing even while the UI paints zero frames (unfocused /
//! minimized / occluded / on another desktop). The UI drains the log in
//! order each frame — a clean catch-up on wake, never a lost or burst-
//! stalled backlog.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// One telemetry sample stamped with its real arrival time.
#[derive(Debug, Clone)]
pub struct Timed<T> {
    /// Elapsed ms since the shared start instant when the sample was taken.
    pub at_ms: u64,
    /// The sampled value.
    pub value: T,
}

/// Bounded FIFO of timestamped samples shared between the poller thread
/// (producer) and the UI thread (consumer). Pushes past capacity drop the
/// oldest entry — exactly the samples the consumer's history ring would have
/// overwritten anyway, so a frame-less stretch can never grow the backlog
/// without bound.
#[derive(Debug)]
pub struct SampleLog<T> {
    items: VecDeque<Timed<T>>,
    capacity: usize,
}

impl<T> SampleLog<T> {
    /// A log retaining at most `capacity` samples (clamped to ≥1).
    pub fn new(capacity: usize) -> Self {
        Self {
            items: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    /// Number of samples currently buffered.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `true` when no sample is waiting to be drained.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Record one sample, dropping the oldest when at capacity.
    pub fn push(&mut self, item: Timed<T>) {
        if self.items.len() >= self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(item);
    }

    /// Take every buffered sample, oldest → newest, leaving the log empty.
    pub fn drain(&mut self) -> Vec<Timed<T>> {
        std::mem::take(&mut self.items).into()
    }
}

/// Shared, thread-safe log handle (poller thread + UI thread).
pub type SharedLog<T> = Arc<Mutex<SampleLog<T>>>;

/// Producer side: record a sample, recovering from a poisoned lock
/// (telemetry is plain data) so a sample is never lost to an unrelated panic.
pub fn push_shared<T>(log: &SharedLog<T>, item: Timed<T>) {
    log.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(item);
}

/// Consumer side: drain every pending sample without ever blocking — a busy
/// producer costs at most one frame of latency (T6 never-block contract);
/// the buffered samples wait in the log for the next frame.
pub fn drain_shared<T>(log: &SharedLog<T>) -> Vec<Timed<T>> {
    match log.try_lock() {
        Ok(mut guard) => guard.drain(),
        // Poisoned: telemetry is plain data — recover the guard.
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().drain(),
        // Would-block: the producer holds the lock this instant; the samples
        // wait in the log for the next frame.
        Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_preserves_chronological_order() {
        let mut log = SampleLog::new(8);
        for i in 0..5 {
            log.push(Timed {
                at_ms: i * 100,
                value: i,
            });
        }
        let drained = log.drain();
        assert!(log.is_empty());
        let values: Vec<u64> = drained.iter().map(|t| t.value).collect();
        assert_eq!(values, vec![0, 1, 2, 3, 4]);
        assert_eq!(drained.last().unwrap().at_ms, 400);
    }

    #[test]
    fn push_past_capacity_drops_the_oldest() {
        let mut log = SampleLog::new(3);
        for i in 0..5 {
            log.push(Timed { at_ms: i, value: i });
        }
        assert_eq!(log.len(), 3);
        let values: Vec<u64> = log.drain().iter().map(|t| t.value).collect();
        assert_eq!(values, vec![2, 3, 4]);
    }

    #[test]
    fn shared_log_round_trip_and_empty_drain() {
        let log: SharedLog<u8> = Arc::new(Mutex::new(SampleLog::new(4)));
        assert!(drain_shared(&log).is_empty());
        push_shared(&log, Timed { at_ms: 7, value: 9 });
        let drained = drain_shared(&log);
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].at_ms, 7);
        assert_eq!(drained[0].value, 9);
    }
}
