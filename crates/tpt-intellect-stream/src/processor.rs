//! The streaming intelligence API (todo.md Phase 11, "define streaming intelligence API").
//!
//! [`StreamProcessor`] connects a stream of [`Reading`]s to an
//! [`tpt_intellect_backend::IntelligenceBackend`] with explicit bounds at
//! every stage:
//!
//! ```text
//! producer → offer() → [inbox ≤ N] → pump() → [window ≤ W] → decide → [outbox ≤ M] → drain()
//! ```
//!
//! * **Incremental requests** — each `pump` builds the request from the *current window
//!   state* (recent readings plus aggregate statistics) and the incoming reading: the
//!   question the backend answers is "what about this, given everything recent?" — no
//!   unbounded history is ever accumulated.
//! * **Incremental results** — decisions land in the outbox as they are produced and are
//!   drained individually; nothing waits for a batch boundary.
//! * **Bounded memory** — inbox, window and outbox are all [`StreamBuffer`]s with hard
//!   capacities.
//! * **Backpressure** — a full inbox refuses new offers (the producer feels it); a full
//!   outbox stalls `pump` (the consumer must drain). Pressure propagates end to end.
//! * **Cancellation** — a [`CancellationToken`] stops `pump` between items; producers share
//!   the same token to stop offering.
//!
//! Backend failures are isolated per reading: a `decide` error becomes a
//! [`StreamDecision`] with an `Err` outcome and the stream continues (spec §15).

use tpt_intellect_backend::IntelligenceBackend;
use tpt_intellect_core::{
    Candidate, DecisionKind, IntelligenceRequest, IntelligenceResponse, StructuredInput, Value,
};

use crate::buffer::{Admission, Overflow, StreamBuffer};
use crate::token::CancellationToken;

/// One observation in a telemetry stream: a numeric reading with a monotonically
/// increasing sequence number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// The producer-assigned sequence number.
    pub sequence: u64,
    /// The observed value.
    pub value: f64,
}

impl Reading {
    /// Constructs a reading.
    #[must_use]
    pub fn new(sequence: u64, value: f64) -> Self {
        Self { sequence, value }
    }
}

/// The bounds and batch size of a stream (todo.md Phase 11, bounded memory + backpressure).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamConfig {
    /// Sliding-window size: how many recent readings the incremental request sees.
    pub window_capacity: usize,
    /// How many unprocessed readings may queue before producers feel backpressure.
    pub inbox_capacity: usize,
    /// How many produced decisions may queue before `pump` stalls.
    pub outbox_capacity: usize,
    /// The maximum number of readings processed per [`StreamProcessor::pump`] call.
    pub items_per_pump: usize,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            window_capacity: 64,
            inbox_capacity: 256,
            outbox_capacity: 64,
            items_per_pump: 32,
        }
    }
}

impl StreamConfig {
    /// The default configuration (see the field docs).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the window size.
    #[must_use]
    pub fn with_window_capacity(mut self, window_capacity: usize) -> Self {
        self.window_capacity = window_capacity;
        self
    }

    /// Sets the inbox bound.
    #[must_use]
    pub fn with_inbox_capacity(mut self, inbox_capacity: usize) -> Self {
        self.inbox_capacity = inbox_capacity;
        self
    }

    /// Sets the outbox bound.
    #[must_use]
    pub fn with_outbox_capacity(mut self, outbox_capacity: usize) -> Self {
        self.outbox_capacity = outbox_capacity;
        self
    }

    /// Sets the per-pump batch size.
    #[must_use]
    pub fn with_items_per_pump(mut self, items_per_pump: usize) -> Self {
        self.items_per_pump = items_per_pump;
        self
    }
}

/// One processed reading: the decision (or the backend error that replaced it).
#[derive(Debug)]
pub struct StreamDecision {
    /// The reading the decision is about.
    pub reading: Reading,
    /// The backend's response, or the error that replaced it.
    pub outcome: Result<IntelligenceResponse<Reading>, tpt_intellect_backend::BackendError>,
}

/// Counters for the whole stream lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamStats {
    /// Readings offered to the processor.
    pub offered: u64,
    /// Readings admitted into the inbox (offered − rejected, including evictions).
    pub admitted: u64,
    /// Readings refused because the inbox was full (backpressure observed).
    pub rejected: u64,
    /// Readings evicted from the sliding window as it advanced.
    pub window_evicted: u64,
    /// Readings processed through the backend.
    pub processed: u64,
    /// Decisions produced (successful or failed).
    pub decisions: u64,
}

/// A streaming processor: readings in, typed decisions out, bounds everywhere.
pub struct StreamProcessor<'a> {
    backend: &'a dyn IntelligenceBackend<Reading>,
    config: StreamConfig,
    cancelled: CancellationToken,
    window: StreamBuffer<Reading>,
    inbox: StreamBuffer<Reading>,
    outbox: StreamBuffer<StreamDecision>,
    stats: StreamStats,
}

impl<'a> StreamProcessor<'a> {
    /// Constructs a processor over `backend` with `config`.
    #[must_use]
    pub fn new(backend: &'a dyn IntelligenceBackend<Reading>, config: StreamConfig) -> Self {
        Self {
            backend,
            cancelled: CancellationToken::new(),
            window: StreamBuffer::new(config.window_capacity, Overflow::EvictOldest),
            inbox: StreamBuffer::new(config.inbox_capacity, Overflow::RejectNewest),
            outbox: StreamBuffer::new(config.outbox_capacity, Overflow::RejectNewest),
            stats: StreamStats::default(),
            config,
        }
    }

    /// The cancellation token; clone it and hand it to producers so they can stop offering.
    #[must_use]
    pub fn token(&self) -> CancellationToken {
        self.cancelled.clone()
    }

    /// Cancels processing: subsequent `pump` calls do nothing (in-flight items complete).
    pub fn cancel(&self) {
        self.cancelled.cancel();
    }

    /// Returns `true` once cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.is_cancelled()
    }

    /// Offers a reading. A full inbox refuses the reading — the producer's cue to slow
    /// down or come back later.
    pub fn offer(&mut self, reading: Reading) -> Admission<Reading> {
        self.stats.offered += 1;
        match self.inbox.offer(reading) {
            Admission::Admitted => {
                self.stats.admitted += 1;
                Admission::Admitted
            }
            Admission::Rejected { returned } => {
                self.stats.rejected += 1;
                Admission::Rejected { returned }
            }
            Admission::EvictedOldest { evicted } => {
                self.stats.admitted += 1;
                Admission::EvictedOldest { evicted }
            }
        }
    }

    /// Processes up to `items_per_pump` queued readings, producing decisions into the
    /// outbox. Stops early on cancellation, an empty inbox, or a full outbox (backpressure
    /// reaching the processor). Returns the number of readings processed.
    pub fn pump(&mut self) -> usize {
        let mut processed = 0;
        while !self.cancelled.is_cancelled() && processed < self.config.items_per_pump {
            // Outbox room first: producing into a full outbox would lose decisions, so the
            // correct behaviour is to stall and let the consumer drain.
            if self.outbox.is_full() {
                break;
            }
            let Some(reading) = self.inbox.take() else {
                break;
            };

            // Advance the sliding window (bounded: oldest evicted at capacity).
            match self.window.offer(reading) {
                Admission::EvictedOldest { .. } => self.stats.window_evicted += 1,
                Admission::Admitted | Admission::Rejected { .. } => {}
            }

            let outcome = self.backend.decide(&self.build_request(&reading));
            self.outbox.offer(StreamDecision { reading, outcome });
            self.stats.processed += 1;
            self.stats.decisions += 1;
            processed += 1;
        }
        processed
    }

    /// Takes every produced decision so far, oldest first.
    pub fn drain(&mut self) -> impl Iterator<Item = StreamDecision> + '_ {
        std::iter::from_fn(move || self.outbox.take())
    }

    /// The number of decisions waiting in the outbox.
    #[must_use]
    pub fn pending_decisions(&self) -> usize {
        self.outbox.len()
    }

    /// A snapshot of the current sliding window, oldest first.
    #[must_use]
    pub fn window_snapshot(&self) -> Vec<Reading> {
        self.window.iter().copied().collect()
    }

    /// The lifecycle counters.
    #[must_use]
    pub fn stats(&self) -> StreamStats {
        self.stats
    }

    /// Builds the incremental request: the incoming reading plus the current window
    /// aggregates as input, and the window contents as candidates. This is the "what about
    /// now, given what just happened?" question — built fresh per reading, nothing
    /// accumulates.
    fn build_request(&self, reading: &Reading) -> IntelligenceRequest<Reading> {
        let readings: Vec<Reading> = self.window.iter().copied().collect();
        let values: Vec<f64> = readings.iter().map(|reading| reading.value).collect();
        let count = values.len() as f64;
        let mean = if count > 0.0 {
            values.iter().sum::<f64>() / count
        } else {
            reading.value
        };
        let spread = if count > 0.0 {
            let min = values.iter().copied().fold(f64::INFINITY, f64::min);
            let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            max - min
        } else {
            0.0
        };

        IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                (
                    "sequence".to_owned(),
                    Value::Number(reading.sequence as f64),
                ),
                ("reading".to_owned(), Value::Number(reading.value)),
                ("window_mean".to_owned(), Value::Number(mean)),
                ("window_spread".to_owned(), Value::Number(spread)),
                ("window_size".to_owned(), Value::Number(count)),
            ])),
            DecisionKind::Binary,
        )
        .with_candidates(
            readings
                .iter()
                .map(|candidate| Candidate::with_id(candidate.sequence.to_string(), *candidate))
                .collect(),
        )
    }
}
