//! # tpt-intellect-ensemble
//!
//! Ensemble intelligence for [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect)
//! (the Phase 8 deliverable in `todo.md`, spec §14): several backends answer the same
//! question simultaneously, and a combination strategy fuses their answers into one typed
//! decision.
//!
//! The ensemble *is* a backend: [`Ensemble`] implements [`tpt_intellect_backend::IntelligenceBackend`], so it
//! nests — cascades can route to it, caches can memoise it, and an ensemble can itself be a
//! member of a larger one. Its derived capabilities are the intersection of its members'
//! (combination needs every voice), its declared costs sum, and its expected latency is the
//! slowest member.
//!
//! Combination (todo.md Phase 8):
//!
//! * [`WeightedVoting`] — discrete weighted-majority over binary and choice outcomes; the
//!   winner's weight share becomes the probability and the confidence.
//! * [`ProbabilityAveraging`] — the weighted mean of members' distributions (binary, choice,
//!   classification, and range-normalised scores).
//! * [`ConfidenceWeightedAveraging`] — averaging where a member's effective weight scales
//!   with its self-reported confidence.
//! * [`LogLinearPooling`] — weighted geometric-mean pooling (a log-opinion pool): sharper
//!   than averaging under well-calibrated disagreement, and the documented seam for
//!   **Bayesian combination through Augur** once `tpt-augur` publishes.
//!
//! Any custom [`CombinationStrategy`] plugs in behind the same trait.
//!
//! Member discipline: abstaining and failed members do not vote and count against
//! [`QuorumPolicy`]; the ensemble reports an execution failure — never an unrepresentative
//! combination — when the quorum is not met.
//!
//! ## Todos (Phase 8)
//!
//! - [x] Define ensemble backend ([`Ensemble`] implements the backend trait; ensembles nest)
//! - [x] Support multiple simultaneous backends (concurrent scoped-thread dispatch,
//!   sequential mode available)
//! - [x] Implement weighted voting
//! - [x] Implement probability averaging
//! - [x] Implement confidence-weighted combination
//! - [x] Define pluggable combination strategies ([`CombinationStrategy`])
//! - [~] Integrate Bayesian combination through Augur where appropriate (blocked, as with
//!   Axiom: [`LogLinearPooling`] is the documented log-opinion-pool seam where Augur's
//!   Bayesian machinery lands once it publishes)
//! - [x] Benchmark ensemble latency and quality (`benches/ensemble.rs` for latency; the
//!   accuracy-versus-members property is asserted in `tests/ensemble.rs`)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod ensemble;
pub mod fit;
pub mod strategy;

pub use ensemble::{Ensemble, EnsembleError, EnsembleMember, QuorumPolicy};
pub use fit::{
    FitConfig, FitError, FitReport, LabelledPool, Platt, expected_calibration_error,
    fit_log_linear_weights, fit_platt,
};
pub use strategy::{
    CombinationStrategy, ConfidenceWeightedAveraging, LogLinearPooling, MemberResponse,
    ProbabilityAveraging, WeightedVoting,
};
