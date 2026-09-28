//! # tpt-intellect-provenance
//!
//! Result-level provenance and calibration for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 12
//! deliverable in `todo.md`, spec §21): the structured record of *how* a decision was
//! produced, carried alongside the decision itself.
//!
//! Where `tpt-intellect-specialist` certifies a model before deployment, this crate certifies
//! a decision after it: [`DecisionProvenance`] records the backend identity, model identity
//! and version, the configuration in force, the execution facts (attempts, latency, cache
//! origin), what the reported confidence *means* ([`ConfidenceSemantics`]), the artefact
//! lineage, and a replay digest over every deterministic field — the reproducibility
//! metadata (todo.md Phase 12, "support reproducibility metadata").
//!
//! [`ProvenanceRecorder`] is the integration point: wrap any backend, declare the durable
//! facts once, and every `record` call returns the response paired with its complete
//! provenance — renderable into the response's diagnostics for downstream audit.
//!
//! ## Integrity contract
//!
//! The replay digest covers every deterministic field with latency deliberately excluded,
//! so a replayed decision carries the same digest as its original. Any change to any
//! recorded field changes the digest; identical provenance always produces identical
//! digests. `tests/integrity.rs` enforces both directions, field by field.
//!
//! ## Todos (Phase 12)
//!
//! - [x] Define result provenance ([`DecisionProvenance`])
//! - [x] Record backend identity ([`DecisionProvenance::backend`])
//! - [x] Record model identity/version ([`ModelIdentity`])
//! - [x] Record configuration ([`ConfigRecord`] — canonical, sorted, deduplicated)
//! - [x] Record execution metadata ([`ExecutionMetadata`]: latency, attempts, cache origin)
//! - [x] Support reproducibility metadata ([`ReplayMetadata`] + the stability-contracted
//!   digest from `tpt-intellect-cache::digest`)
//! - [x] Define calibration metadata ([`ConfidenceSemantics::Calibrated`], bridged from
//!   `tpt-intellect-specialist`'s `CalibrationInfo`)
//! - [x] Define confidence semantics (the module docs of [`semantics`]: confidence is trust
//!   in the answer; probability is an outcome likelihood; a confidence is actionable only
//!   with its semantics)
//! - [x] Add calibration benchmarks (`benches/calibration.rs`: ECE computation cost at
//!   scale, via `tpt-intellect-specialist`)
//! - [x] Add provenance integrity tests (`tests/integrity.rs`: field-by-field digest
//!   mutation detection, serialization round-trips, recorder stamping)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod identity;
pub mod provenance;
pub mod semantics;

pub use identity::{ConfigRecord, ModelIdentity};
pub use provenance::{
    DecisionProvenance, ExecutionMetadata, ProvenanceRecorder, Record, ReplayMetadata,
};
pub use semantics::{ConfidenceSemantics, LineageRef};
