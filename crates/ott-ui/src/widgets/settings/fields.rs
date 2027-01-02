//! S1: the settings form's numeric field grammar — the [`Field`] enum, the
//! string-backed [`NumericDrafts`] buffers (direct typing into plain text
//! boxes) and the range-validation helpers shared by the renderer, the
//! footer and the tests.
//!
//! Validation model (S1/P0): the buffers are the typed-edit source of
//! truth — a buffer that parses into range mirrors into [`super::Field`]'s
//! config slot on every valid edit, while a bad buffer raises a clear
//! inline error instead of corrupting the draft. The draft-value range
//! check ([`field_error`]) stays for values mutated outside the buffers.

use ott_core::{
    Config, MAX_SUNBURST_DEPTH, MAX_TREEMAP_DEPTH, MIN_POLL_INTERVAL_MS, MIN_SUNBURST_DEPTH,
    MIN_TREEMAP_DEPTH,
};

/// Upper bound for every interval field (60s — a calm ceiling).
pub(super) const MAX_INTERVAL_MS: u64 = 60_000;
/// History-ring sample bounds (the ring is a fixed allocation).
pub(super) const HISTORY_MIN: u64 = 10;
pub(super) const HISTORY_MAX: u64 = 1_000;

/// The seven editable numeric fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, std::hash::Hash)]
pub enum Field {
    /// `poll_interval_ms` (floor [`MIN_POLL_INTERVAL_MS`]).
    Poll,
    /// `history_samples`.
    History,
    /// `memory_poll_interval_ms`.
    Memory,
    /// `process_poll_interval_ms`.
    Process,
    /// `gpu_poll_interval_ms` — always editable (the strip's visibility is
    /// probe-driven, the cadence stays configurable).
    GpuPoll,
    /// FU1: `sunburst_depth` — the File Usage sunburst ring depth
    /// (`1..=8`, the FILE section's viz control).
    SunburstDepth,
    /// FU1: `treemap_depth` — the File Usage treemap nesting depth
    /// (`1..=6`, under the sunburst row).
    TreemapDepth,
}

impl Field {
    /// The field order used by the form and the error list (display order).
    pub const ORDER: [Field; 7] = [
        Field::Poll,
        Field::History,
        Field::Memory,
        Field::Process,
        Field::GpuPoll,
        Field::SunburstDepth,
        Field::TreemapDepth,
    ];

    /// The config key named in validation messages.
    pub fn key(self) -> &'static str {
        match self {
            Field::Poll => "poll_interval_ms",
            Field::History => "history_samples",
            Field::Memory => "memory_poll_interval_ms",
            Field::Process => "process_poll_interval_ms",
            Field::GpuPoll => "gpu_poll_interval_ms",
            Field::SunburstDepth => "sunburst_depth",
            Field::TreemapDepth => "treemap_depth",
        }
    }

    /// `(min, max, unit)` — the inclusive range and the message unit.
    pub fn range(self) -> (u64, u64, &'static str) {
        match self {
            Field::Poll => (MIN_POLL_INTERVAL_MS, MAX_INTERVAL_MS, " ms"),
            Field::History => (HISTORY_MIN, HISTORY_MAX, ""),
            Field::Memory => (100, MAX_INTERVAL_MS, " ms"),
            Field::Process => (100, MAX_INTERVAL_MS, " ms"),
            Field::GpuPoll => (100, MAX_INTERVAL_MS, " ms"),
            // FU1: the File Usage viz depths — dimensionless ring/level counts.
            Field::SunburstDepth => (MIN_SUNBURST_DEPTH as u64, MAX_SUNBURST_DEPTH as u64, ""),
            Field::TreemapDepth => (MIN_TREEMAP_DEPTH as u64, MAX_TREEMAP_DEPTH as u64, ""),
        }
    }

    /// `true` for the millisecond cadence fields (the `MS` unit suffix).
    pub fn is_ms(self) -> bool {
        self.range().2 == " ms"
    }

    /// The draft config slot this field edits.
    pub fn get(self, c: &Config) -> u64 {
        match self {
            Field::Poll => c.poll_interval_ms,
            Field::History => c.history_samples as u64,
            Field::Memory => c.memory_poll_interval_ms,
            Field::Process => c.process_poll_interval_ms,
            Field::GpuPoll => c.gpu_poll_interval_ms,
            Field::SunburstDepth => c.sunburst_depth as u64,
            Field::TreemapDepth => c.treemap_depth as u64,
        }
    }

    /// Writes the draft config slot (the value a valid typed buffer mirrors
    /// into, and the stepper nudges).
    pub fn set(self, c: &mut Config, value: u64) {
        match self {
            Field::Poll => c.poll_interval_ms = value,
            Field::History => c.history_samples = value as usize,
            Field::Memory => c.memory_poll_interval_ms = value,
            Field::Process => c.process_poll_interval_ms = value,
            Field::GpuPoll => c.gpu_poll_interval_ms = value,
            Field::SunburstDepth => c.sunburst_depth = value as usize,
            Field::TreemapDepth => c.treemap_depth = value as usize,
        }
    }
}

/// S1: the string-backed draft buffers for the seven numeric fields — the
/// form's plain text boxes edit these directly (no steppers, no scrub
/// bars). Each buffer re-syncs from the draft config on load / reset /
/// [`commit`](super::SettingsState::commit_numeric) fallback, and a valid
/// typed value mirrors back into the config slot immediately.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NumericDrafts {
    pub poll: String,
    pub history: String,
    pub memory: String,
    pub process: String,
    pub gpu_poll: String,
    pub sunburst: String,
    pub treemap: String,
}

impl NumericDrafts {
    /// Fresh buffers seeded from a config (the bare numbers — the `MS`
    /// unit suffix paints beside the box, never inside the buffer).
    pub fn from_config(c: &Config) -> Self {
        Self {
            poll: Field::Poll.get(c).to_string(),
            history: Field::History.get(c).to_string(),
            memory: Field::Memory.get(c).to_string(),
            process: Field::Process.get(c).to_string(),
            gpu_poll: Field::GpuPoll.get(c).to_string(),
            sunburst: Field::SunburstDepth.get(c).to_string(),
            treemap: Field::TreemapDepth.get(c).to_string(),
        }
    }

    /// The buffer for one field (the text box's bound string).
    pub fn get(&self, field: Field) -> &str {
        match field {
            Field::Poll => &self.poll,
            Field::History => &self.history,
            Field::Memory => &self.memory,
            Field::Process => &self.process,
            Field::GpuPoll => &self.gpu_poll,
            Field::SunburstDepth => &self.sunburst,
            Field::TreemapDepth => &self.treemap,
        }
    }

    /// The mutable buffer for one field.
    pub fn get_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Poll => &mut self.poll,
            Field::History => &mut self.history,
            Field::Memory => &mut self.memory,
            Field::Process => &mut self.process,
            Field::GpuPoll => &mut self.gpu_poll,
            Field::SunburstDepth => &mut self.sunburst,
            Field::TreemapDepth => &mut self.treemap,
        }
    }
}

/// The typed-buffer parse outcome for one numeric field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum BufferParse {
    /// Parsed and inside the field's range.
    Ok(u64),
    /// Not a whole number (empty, text, decimals, signs).
    NotANumber,
    /// Parsed but outside the range.
    OutOfRange(u64),
}

/// S1: parses one typed buffer against the field's whole-number range.
pub(super) fn parse_buffer(field: Field, text: &str) -> BufferParse {
    match text.trim().parse::<u64>() {
        Ok(value) => {
            let (min, max, _) = field.range();
            if value < min || value > max {
                BufferParse::OutOfRange(value)
            } else {
                BufferParse::Ok(value)
            }
        }
        Err(_) => BufferParse::NotANumber,
    }
}

/// Per-field range check on the draft value: `Some(message)` when the
/// config slot is out of range (the red-border / banner trigger for
/// values mutated outside the typed buffers).
pub fn field_error(field: Field, c: &Config) -> Option<String> {
    let (key, value, min, max, unit) = (
        field.key(),
        field.get(c),
        field.range().0,
        field.range().1,
        field.range().2,
    );
    if value < min || value > max {
        Some(format!("{key} = {value} must be {min}-{max}{unit}"))
    } else {
        None
    }
}

/// S1: the typed buffer's inline validation message — `Some(message)`
/// when the buffer does not parse into a whole number or falls outside
/// the field's range (the red-box + footer trigger for direct typing).
pub fn buffer_error(field: Field, numeric: &NumericDrafts) -> Option<String> {
    let (min, max, unit) = field.range();
    match parse_buffer(field, numeric.get(field)) {
        BufferParse::Ok(_) => None,
        BufferParse::NotANumber => Some(format!(
            "{} must be a whole number {}-{}{}",
            field.key(),
            min,
            max,
            unit
        )),
        BufferParse::OutOfRange(value) => Some(format!(
            "{} = {value} must be {min}-{max}{unit}",
            field.key()
        )),
    }
}

/// The stepper's value text for one field (`600 ms`, `100`).
pub fn field_value(field: Field, c: &Config) -> String {
    let value = field.get(c).to_string();
    if field.is_ms() {
        format!("{value} ms")
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buffers seed from a config as bare numbers and round-trip a
    /// field's slot back through [`Field::set`].
    #[test]
    fn buffers_seed_from_config_and_round_trip() {
        let config = Config::default();
        let numeric = NumericDrafts::from_config(&config);
        assert_eq!(numeric.get(Field::Poll), "256");
        assert_eq!(numeric.get(Field::History), "100");
        assert_eq!(numeric.get(Field::SunburstDepth), "5");
        assert_eq!(numeric.get(Field::TreemapDepth), "2");
        let mut edited = config.clone();
        Field::Poll.set(&mut edited, 300);
        assert_eq!(edited.poll_interval_ms, 300);
        Field::SunburstDepth.set(&mut edited, 7);
        assert_eq!(edited.sunburst_depth, 7);
    }

    /// The parse grammar: whole numbers only — text, decimals and signs
    /// are `NotANumber`; in-range values pass, edge values clamp cleanly.
    #[test]
    fn buffer_parse_grammar() {
        assert_eq!(parse_buffer(Field::Poll, "300"), BufferParse::Ok(300));
        assert_eq!(parse_buffer(Field::Poll, " 300 "), BufferParse::Ok(300));
        assert_eq!(parse_buffer(Field::Poll, "200"), BufferParse::Ok(200));
        assert_eq!(parse_buffer(Field::Poll, "60000"), BufferParse::Ok(60_000));
        assert_eq!(
            parse_buffer(Field::Poll, "199"),
            BufferParse::OutOfRange(199)
        );
        assert_eq!(
            parse_buffer(Field::Poll, "60001"),
            BufferParse::OutOfRange(60_001)
        );
        assert_eq!(parse_buffer(Field::Poll, "abc"), BufferParse::NotANumber);
        assert_eq!(parse_buffer(Field::Poll, ""), BufferParse::NotANumber);
        assert_eq!(parse_buffer(Field::Poll, "2.5"), BufferParse::NotANumber);
        assert_eq!(parse_buffer(Field::Poll, "-4"), BufferParse::NotANumber);
    }

    /// The inline messages: the whole-number grammar for bad text, the
    /// range grammar (the draft-error twin) for out-of-range values.
    #[test]
    fn buffer_error_messages() {
        let mut numeric = NumericDrafts::default();
        assert!(buffer_error(Field::Poll, &numeric).is_some());
        numeric.poll = "100".to_owned();
        assert_eq!(
            buffer_error(Field::Poll, &numeric).as_deref(),
            Some("poll_interval_ms = 100 must be 200-60000 ms")
        );
        numeric.poll = "x".to_owned();
        assert_eq!(
            buffer_error(Field::Poll, &numeric).as_deref(),
            Some("poll_interval_ms must be a whole number 200-60000 ms")
        );
        numeric.history = "5".to_owned();
        assert_eq!(
            buffer_error(Field::History, &numeric).as_deref(),
            Some("history_samples = 5 must be 10-1000")
        );
    }
}
