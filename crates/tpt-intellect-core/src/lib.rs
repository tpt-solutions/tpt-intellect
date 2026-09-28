//! # tpt-intellect-core
//!
//! Core request/response/decision types for [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect).
//!
//! This crate defines the typed intelligence primitive at the centre of the project (spec §6,
//! §7): a caller sends an [`IntelligenceRequest`], a backend returns an [`IntelligenceResponse`]
//! carrying a typed [`Decision`] rather than generated text. It is the Phase 1 deliverable
//! scoped in `todo.md`.
//!
//! ## Todos (Phase 1)
//!
//! - [x] Define `IntelligenceRequest`
//! - [x] Define `IntelligenceResponse`
//! - [x] Define `Decision<T>`
//! - [x] Define binary decisions
//! - [x] Define categorical choices
//! - [x] Define rankings
//! - [x] Define scores
//! - [x] Define estimates
//! - [x] Define classifications
//! - [x] Define predictions
//! - [x] Define comparisons
//! - [x] Define abstention
//! - [x] Define confidence requirements
//! - [x] Define request constraints
//! - [x] Define structured input representation
//! - [x] Define candidate representation
//! - [x] Define result metadata
//! - [ ] Integrate core result types with `tpt-axiom` — blocked: `axiom-core` in the sibling
//!   `tpt-axiom` repository is currently an unimplemented skeleton (its `lib.rs` declares
//!   `mod fuzzy`/`mod distribution` with no backing files, so the workspace does not build).
//!   [`confidence::Probability`] and [`confidence::Confidence`] are written as the seam this
//!   integration will replace or wrap once `axiom-core` compiles.
//!
//! > No AI vendor, model architecture, inference provider, or cloud service is named here
//! > (spec §1). Backend execution is introduced starting in Phase 3.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod confidence;
pub mod decision;
pub mod request;
pub mod response;

pub use confidence::{Confidence, ConfidenceRequirement, InvalidProbability, Probability};
pub use decision::{
    Abstention, AbstentionReason, BinaryDecision, BinaryOutcome, CategoricalChoice, Classification,
    Comparison, ComparisonOutcome, Decision, DecisionOutcome, Estimate, Prediction, Ranking, Score,
};
pub use request::{
    Candidate, DecisionKind, IntelligenceRequest, RequestConstraints, StructuredInput, Value,
};
pub use response::{BackendId, IntelligenceResponse, ResultMetadata};
