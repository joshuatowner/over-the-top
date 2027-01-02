//! Core telemetry types and the `RingBuffer` history container.
//!
//! This module defines the telemetry primitives (snapshots, readings) and
//! the fixed-capacity ring buffer used for rolling history in the UI.

use std::fmt::Debug;

/// Default number of samples retained in a [`RingBuffer`].
pub const DEFAULT_RING_CAPACITY: usize = 60;

/// Fixed-capacity ring buffer for telemetry history.
///
/// Pushes beyond capacity overwrite the oldest entries. Iteration order is
/// always chronological (oldest → newest).
#[derive(Debug, Clone)]
pub struct RingBuffer<T> {
    items: Vec<T>,
    capacity: usize,
    head: usize,
    len: usize,
}

impl<T: Clone + Debug> RingBuffer<T> {
    /// Create a new ring buffer with the default capacity (60).
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_RING_CAPACITY)
    }

    /// Create a ring buffer with a specific capacity.
    ///
    /// A capacity of 0 is allowed: the buffer then behaves as a no-op sink
    /// (every [`push`](Self::push) is ignored, iteration yields nothing).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            items: Vec::with_capacity(capacity),
            capacity,
            head: 0,
            len: 0,
        }
    }

    /// Return the maximum number of items this buffer can hold.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Return the current number of items (≤ capacity).
    pub fn len(&self) -> usize {
        self.len
    }

    /// Return `true` when the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Push an item, overwriting the oldest when at capacity.
    ///
    /// Pushes into a zero-capacity buffer are silently ignored (no panic,
    /// no divide-by-zero in the wrap-around modulo).
    pub fn push(&mut self, item: T) {
        if self.capacity == 0 {
            return;
        }
        if self.len < self.capacity {
            // Not yet full: append.
            self.items.push(item);
            self.len += 1;
        } else {
            // Full: overwrite at head, advance head.
            self.items[self.head] = item;
            self.head = (self.head + 1) % self.capacity;
        }
    }

    /// Iterate over items in chronological order (oldest → newest).
    pub fn iter(&self) -> Box<dyn Iterator<Item = &T> + '_> {
        if self.len < self.capacity {
            // Not wrapped: iterate from start.
            Box::new(self.items.iter())
        } else {
            // Wrapped: iterate from head, then from start to head.
            Box::new(
                self.items[self.head..]
                    .iter()
                    .chain(self.items[..self.head].iter()),
            )
        }
    }

    /// Return a slice-like view of all items in chronological order.
    pub fn as_slice(&self) -> Vec<&T> {
        self.iter().collect()
    }

    /// Clear all items, resetting to empty.
    pub fn clear(&mut self) {
        self.items.clear();
        self.head = 0;
        self.len = 0;
    }

    /// Return the last pushed item, if any.
    pub fn last(&self) -> Option<&T> {
        if self.len == 0 {
            None
        } else if self.len < self.capacity {
            self.items.last()
        } else {
            // Full: last item is just before head.
            let idx = (self.head + self.capacity - 1) % self.capacity;
            Some(&self.items[idx])
        }
    }
}

impl<T: Clone + Debug> Default for RingBuffer<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// CPU temperature reading: either a valid Celsius value or unavailable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TempReading {
    /// Valid temperature in degrees Celsius.
    Celsius(f32),
    /// Temperature not available (unsupported hardware, missing sensor, etc.).
    Unavailable,
}

impl TempReading {
    /// Return the temperature in Celsius, or `None` if unavailable.
    pub fn celsius(&self) -> Option<f32> {
        match self {
            TempReading::Celsius(v) => Some(*v),
            TempReading::Unavailable => None,
        }
    }

    /// Return `true` when the reading is available (not `Unavailable`).
    pub fn is_available(&self) -> bool {
        matches!(self, TempReading::Celsius(_))
    }
}

/// CPU telemetry snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct CpuSnapshot {
    /// Overall CPU usage (0.0..=1.0).
    pub overall: f32,
    /// Per-core usage (0.0..=1.0 each), ordered by core ID.
    pub per_core: Vec<f32>,
    /// Average CPU frequency in GHz, if available. macOS has no
    /// unprivileged live CPU clock (M5/DF7: sysinfo's Apple path freezes
    /// one static scalar), so this degrades to `None` there — see
    /// `sysinfo_provider::macos`.
    pub avg_freq_ghz: Option<f32>,
    /// Maximum (rated) CPU frequency in GHz, if available. The speed arc
    /// renders `avg_freq_ghz / max_freq_ghz` as a fraction of its 270°
    /// sweep. On macOS DF7 preserves the frozen static scalar here (the
    /// honest rated max) while the avg degrades — the widget displays it
    /// as a bare `"{max} GHz"` run beside a dark arc.
    pub max_freq_ghz: Option<f32>,
    /// CPU temperature reading.
    pub temp: TempReading,
}

/// Memory and swap telemetry snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct MemorySnapshot {
    /// Total physical RAM in bytes.
    pub total: u64,
    /// Used physical RAM in bytes (includes active + buffers/cache).
    pub used: u64,
    /// Available physical RAM in bytes (free + reclaimable).
    pub available: u64,
    /// Active (in-use) RAM in bytes. Linux: `MemTotal - MemAvailable`
    /// (P2 — the `free -h` / `btop` used reading; the old
    /// `Active(anon) + Active(file)` sum ignored `Inactive(anon)`
    /// resident memory and under-reported). Off Linux (no
    /// `/proc/meminfo`) it mirrors [`used`](Self::used) — the honest
    /// Activity Monitor / Task Manager semantics (M1).
    pub active: u64,
    /// Buffer/cache RAM in bytes.
    pub buffcache: u64,
    /// Total swap in bytes.
    pub swap_total: u64,
    /// Used swap in bytes.
    pub swap_used: u64,
}

/// Combined system snapshot (CPU + Memory).
#[derive(Debug, Clone, PartialEq)]
pub struct SystemSnapshot {
    /// CPU telemetry.
    pub cpu: CpuSnapshot,
    /// Memory and swap telemetry.
    pub memory: MemorySnapshot,
}

impl SystemSnapshot {
    /// An all-zero/empty snapshot: safe to render before the first real
    /// sample lands, and used by providers that fail to initialize.
    pub fn zeroed() -> Self {
        Self {
            cpu: CpuSnapshot {
                overall: 0.0,
                per_core: vec![],
                avg_freq_ghz: None,
                max_freq_ghz: None,
                temp: TempReading::Unavailable,
            },
            memory: MemorySnapshot {
                total: 0,
                used: 0,
                available: 0,
                active: 0,
                buffcache: 0,
                swap_total: 0,
                swap_used: 0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_empty() {
        let rb: RingBuffer<i32> = RingBuffer::new();
        assert_eq!(rb.len(), 0);
        assert!(rb.is_empty());
        assert_eq!(rb.last(), None);
        assert_eq!(rb.as_slice().len(), 0);
    }

    #[test]
    fn ring_buffer_partial() {
        let mut rb = RingBuffer::with_capacity(10);
        rb.push(1);
        rb.push(2);
        rb.push(3);
        assert_eq!(rb.len(), 3);
        assert!(!rb.is_empty());
        assert_eq!(rb.last(), Some(&3));
        assert_eq!(rb.as_slice(), vec![&1, &2, &3]);
    }

    #[test]
    fn ring_buffer_exact_capacity() {
        let mut rb = RingBuffer::with_capacity(5);
        for i in 1..=5 {
            rb.push(i);
        }
        assert_eq!(rb.len(), 5);
        assert_eq!(rb.capacity(), 5);
        assert_eq!(rb.last(), Some(&5));
        assert_eq!(rb.as_slice(), vec![&1, &2, &3, &4, &5]);
    }

    #[test]
    fn ring_buffer_wrap_around() {
        let mut rb = RingBuffer::with_capacity(3);
        rb.push(1);
        rb.push(2);
        rb.push(3);
        // Now full, next push overwrites oldest (1).
        rb.push(4);
        assert_eq!(rb.len(), 3);
        assert_eq!(rb.last(), Some(&4));
        assert_eq!(rb.as_slice(), vec![&2, &3, &4]);

        rb.push(5);
        assert_eq!(rb.as_slice(), vec![&3, &4, &5]);
    }

    #[test]
    fn ring_buffer_chronological_order() {
        let mut rb = RingBuffer::with_capacity(4);
        for i in 1..=6 {
            rb.push(i);
        }
        // Capacity is 4, so we've pushed 6, wrapped twice.
        // Should contain [3, 4, 5, 6] in chronological order.
        assert_eq!(rb.len(), 4);
        assert_eq!(rb.as_slice(), vec![&3, &4, &5, &6]);
    }

    #[test]
    fn ring_buffer_clear() {
        let mut rb = RingBuffer::new();
        rb.push(1);
        rb.push(2);
        rb.clear();
        assert!(rb.is_empty());
        assert_eq!(rb.last(), None);
    }

    #[test]
    fn ring_buffer_zero_capacity_is_noop() {
        let mut rb: RingBuffer<i32> = RingBuffer::with_capacity(0);
        assert_eq!(rb.capacity(), 0);
        assert!(rb.is_empty());
        // Must not panic (no divide-by-zero, no out-of-bounds write).
        for i in 0..10 {
            rb.push(i);
        }
        assert_eq!(rb.len(), 0);
        assert!(rb.is_empty());
        assert_eq!(rb.last(), None);
        assert!(rb.as_slice().is_empty());
        rb.clear();
        rb.push(42);
        assert_eq!(rb.len(), 0);
    }

    #[test]
    fn temp_reading_available() {
        let t = TempReading::Celsius(55.5);
        assert!(t.is_available());
        assert_eq!(t.celsius(), Some(55.5));
    }

    #[test]
    fn temp_reading_unavailable() {
        let t = TempReading::Unavailable;
        assert!(!t.is_available());
        assert_eq!(t.celsius(), None);
    }

    #[test]
    fn cpu_snapshot_basic() {
        let snap = CpuSnapshot {
            overall: 0.42,
            per_core: vec![0.3, 0.5, 0.4, 0.45],
            avg_freq_ghz: Some(3.7),
            max_freq_ghz: Some(4.5),
            temp: TempReading::Celsius(62.0),
        };
        assert_eq!(snap.overall, 0.42);
        assert_eq!(snap.per_core.len(), 4);
        assert_eq!(snap.avg_freq_ghz, Some(3.7));
        assert_eq!(snap.max_freq_ghz, Some(4.5));
        assert_eq!(snap.temp.celsius(), Some(62.0));
    }

    #[test]
    fn memory_snapshot_basic() {
        let snap = MemorySnapshot {
            total: 16_000_000_000,
            used: 8_000_000_000,
            available: 8_000_000_000,
            active: 6_000_000_000,
            buffcache: 2_000_000_000,
            swap_total: 4_000_000_000,
            swap_used: 1_000_000_000,
        };
        assert_eq!(snap.total, 16_000_000_000);
        assert_eq!(snap.swap_total, 4_000_000_000);
    }
}
