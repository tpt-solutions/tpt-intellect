//! # tpt-intellect-reduce
//!
//! Candidate reduction for [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect)
//! (the Phase 6 deliverable in `todo.md`, and the "Candidate Reduction" stage of the
//! repository architecture diagram).
//!
//! A request does not have to present every candidate it owns to a backend: deterministic
//! filters, rankings and bounds narrow the set first, so the expensive decision ranges over
//! only the candidates worth deciding between. The funnel from the spec — ten thousand
//! customers, deterministic filters, cache hits, reduction, then the specialist model — is
//! this crate plus `tpt-intellect-cache` and `tpt-intellect-batch`.
//!
//! The public surface:
//!
//! 1. **The set** — [`CandidateSet`], an ordered candidate collection that records every
//!    reduction in its provenance (see [`set::ReductionStage`]).
//! 2. **Filtering** — [`filter::CandidateFilter`], with deterministic built-ins
//!    ([`filter::PredicateFilter`], [`filter::IdFilter`]).
//! 3. **Ranking** — [`rank::CandidateRanker`] over [`rank::CandidateScorer`]s:
//!    [`rank::ScoreRanker`] (stable descending), [`rank::FunctionScorer`] (closures), and
//!    [`rank::BackendScorer`] — backend-driven scoring, where a cheap backend scores each
//!    candidate so only the promising ones reach the expensive decision.
//! 4. **Reductions** — [`CandidateSet::top_k`], [`CandidateSet::capped_by_constraints`]
//!    (enforces `RequestConstraints::max_candidates`), and the chainable
//!    [`StagedReduction`] builder.
//!
//! Every operation records a [`set::ReductionStage`] (operation name, before/after counts);
//! surviving candidates keep their ids, so applications can always map results back to the
//! candidates they started with.
//!
//! ## Todos (Phase 6)
//!
//! - [x] Define `CandidateSet<T>`
//! - [x] Define candidate filtering interface
//! - [x] Define deterministic candidate filters
//! - [x] Define candidate ranking interface
//! - [x] Support top-K reduction
//! - [x] Support constraint-based reduction
//! - [x] Support backend-driven candidate reduction
//! - [x] Support staged candidate reduction
//! - [x] Support candidate provenance
//! - [x] Benchmark candidate reduction versus full evaluation (`benches/reduction.rs`;
//!   methodology in `docs/BENCHMARKS.md`)
//!
//! > Information-gain-driven reduction — cutting candidates by *expected value of more
//! > information* rather than by score — is Phase 7 work and will consume this crate's
//! > interfaces.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod filter;
pub mod rank;
pub mod set;
pub mod staged;

pub use filter::{CandidateFilter, IdFilter, PredicateFilter};
pub use rank::{BackendScorer, CandidateRanker, CandidateScorer, FunctionScorer, ScoreRanker};
pub use set::{CandidateSet, ReductionStage};
pub use staged::StagedReduction;
