//! # tpt-intellect
//!
//! A structured intelligence runtime for high-performance software: probabilistic decisions —
//! classify, choose, rank, score, estimate, predict, compare, abstain — as typed computational
//! values instead of generated text (see `spec.txt` in the repository root).
//!
//! This is the umbrella crate. It re-exports the public preludes of [`intellect_core`]
//! (request/response/decision types), [`intellect_cache`] (canonical request identity and
//! the decision cache), [`intellect_backend`] (the backend contract and the deterministic
//! reference backend), [`intellect_batch`] (batch and parallel dispatch),
//! [`intellect_reduce`] (candidate reduction), [`intellect_policy`] (policies, cascades,
//! information-aware escalation and budgets), [`intellect_ensemble`] (ensemble backends
//! with pluggable combination strategies), [`intellect_remote`] (external backends: the
//! remote protocol, transports and adapters), [`intellect_specialist`] (specialist
//! metadata, calibration and evaluation), [`intellect_stream`] (bounded streaming
//! intelligence with backpressure and cancellation), [`intellect_provenance`] (decision
//! provenance, confidence semantics, replay digests), [`intellect_ir`] (the intelligence
//! IR: plan, validate, optimise, execute) and [`intellect_guards`] (security and
//! reliability guardrails: limits, validation, timeouts); runtime crates are added in
//! later phases as the workspace grows beyond a single crate's architectural boundaries
//! (spec §33).

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub use intellect_backend::*;
pub use intellect_batch::*;
pub use intellect_cache::*;
pub use intellect_core::*;
pub use intellect_ensemble::*;
pub use intellect_guards::*;
pub use intellect_ir::*;
pub use intellect_policy::*;
pub use intellect_provenance::*;
pub use intellect_reduce::*;
#[cfg(feature = "serde")]
pub use intellect_remote::*;
pub use intellect_specialist::*;
pub use intellect_stream::*;
pub use intellect_verify::*;
