//! # tpt-intellect
//!
//! A structured intelligence runtime for high-performance software: probabilistic decisions —
//! classify, choose, rank, score, estimate, predict, compare, abstain — as typed computational
//! values instead of generated text (see `spec.txt` in the repository root).
//!
//! This is the umbrella crate. It re-exports the public preludes of [`tpt_intellect_core`]
//! (request/response/decision types), [`tpt_intellect_cache`] (canonical request identity and
//! the decision cache), [`tpt_intellect_backend`] (the backend contract and the deterministic
//! reference backend), [`tpt_intellect_batch`] (batch and parallel dispatch),
//! [`tpt_intellect_reduce`] (candidate reduction), [`tpt_intellect_policy`] (policies, cascades,
//! information-aware escalation and budgets), [`tpt_intellect_ensemble`] (ensemble backends
//! with pluggable combination strategies), [`tpt_intellect_remote`] (external backends: the
//! remote protocol, transports and adapters), [`tpt_intellect_specialist`] (specialist
//! metadata, calibration and evaluation), [`tpt_intellect_stream`] (bounded streaming
//! intelligence with backpressure and cancellation), [`tpt_intellect_provenance`] (decision
//! provenance, confidence semantics, replay digests), [`tpt_intellect_ir`] (the intelligence
//! IR: plan, validate, optimise, execute) and [`tpt_intellect_guards`] (security and
//! reliability guardrails: limits, validation, timeouts); runtime crates are added in
//! later phases as the workspace grows beyond a single crate's architectural boundaries
//! (spec §33).

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub use tpt_intellect_backend::*;
pub use tpt_intellect_batch::*;
pub use tpt_intellect_cache::*;
pub use tpt_intellect_core::*;
pub use tpt_intellect_ensemble::*;
pub use tpt_intellect_guards::*;
pub use tpt_intellect_ir::*;
pub use tpt_intellect_policy::*;
pub use tpt_intellect_provenance::*;
pub use tpt_intellect_reduce::*;
#[cfg(feature = "serde")]
pub use tpt_intellect_remote::*;
pub use tpt_intellect_specialist::*;
pub use tpt_intellect_stream::*;
pub use tpt_intellect_verify::*;
