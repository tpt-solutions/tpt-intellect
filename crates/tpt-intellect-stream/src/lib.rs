//! # tpt-intellect-stream
//!
//! Streaming intelligence for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 11
//! deliverable in `todo.md`, spec §17): typed decisions over unbounded feeds — sensor
//! telemetry, metrics, events — with hard bounds at every stage.
//!
//! The design is deliberately synchronous and pull-based: no async runtime, no hidden
//! threads, no unbounded queues. Data moves when the caller pumps, bounds are visible in
//! the config, and backpressure is an ordinary return value rather than an awaiting future.
//! (An async frontend can wrap this later; the bounds and semantics are the stable core.)
//!
//! ```text
//! producer → offer() → inbox ≤ N → pump() → window ≤ W → decide → outbox ≤ M → drain()
//! ```
//!
//! * [`StreamProcessor`] — the API: [`offer`](StreamProcessor::offer) a [`Reading`],
//!   [`pump`](StreamProcessor::pump) up to a batch through the backend, and
//!   [`drain`](StreamProcessor::drain) incremental [`StreamDecision`]s.
//! * [`StreamBuffer`] — the bounded-memory primitive, with [`Overflow::RejectNewest`]
//!   (backpressure: the producer feels a full queue) and [`Overflow::EvictOldest`]
//!   (sliding windows: newest wins, bound holds).
//! * [`CancellationToken`] — cooperative cancellation, shared between consumer and
//!   producers; processing stops between items.
//!
//! Backend failures are isolated per reading and surface as failed [`StreamDecision`]s —
//! the stream continues (spec §15).
//!
//! ## Todos (Phase 11)
//!
//! - [x] Define streaming intelligence API ([`StreamProcessor`])
//! - [x] Implement incremental requests (per-reading snapshots built from the sliding
//!   window: reading + window mean/spread/size as input, window as candidates)
//! - [x] Implement incremental results (decisions land in the outbox as produced; drain
//!   at will)
//! - [x] Implement bounded-memory streaming (inbox, window and outbox are capacity-hard
//!   `StreamBuffer`s)
//! - [x] Implement cancellation ([`CancellationToken`], shared with producers; stops
//!   between items)
//! - [x] Implement backpressure (full inbox refuses offers; full outbox stalls `pump`)
//! - [x] Benchmark streaming latency (`benches/stream.rs`: per-item round trip vs a
//!   direct-decide baseline)
//! - [x] Demonstrate sensor/telemetry workload (`examples/telemetry_monitor.rs` + the
//!   telemetry tests: windowed anomaly detection with backpressure and cancellation)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod buffer;
pub mod processor;
pub mod token;

pub use buffer::{Admission, Overflow, StreamBuffer};
pub use processor::{Reading, StreamConfig, StreamDecision, StreamProcessor, StreamStats};
pub use token::CancellationToken;
