//! # tpt-intellect-ir
//!
//! The Intelligence IR for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 13
//! deliverable in `todo.md`, spec §26): a serialisable, composable description of an
//! intelligence task that a compiler executes against the workspace's backends — with an
//! optimiser pass and validation in front of it.
//!
//! The representation reuses the workspace vocabulary (`tpt_intellect_core::Value`,
//! `DecisionKind`,
//! `RequestConstraints`, `Decision`); the pipeline composes three step kinds:
//!
//! ```text
//! IrPipeline { name, steps }
//!   ├── IrStep::Decide   — question + input + candidates + evidence + constraints,
//!   │                      executed on a backend satisfying BackendRequirement
//!   ├── IrStep::Reduce   — prune the candidate set (by prior decision mass, else order)
//!   └── IrStep::Gate     — abstain unless the last decision's confidence meets a floor
//! ```
//!
//! * **Validation** — [`validate::validate`]: structural rules only (unique ids, state
//!   dependencies, candidate-count bounds per question kind, threshold ranges).
//! * **Compilation** — [`compile::Executor`] + [`compile::BackendResolver`]: the fold from
//!   steps to backend execution, with a per-step audit trace.
//! * **Optimisation** — [`optimize::optimize`]: a peephole pass (no-op reduction removal,
//!   trivial gate removal, consecutive-reduction merging), with the deeper optimisation
//!   directions recorded in its module docs.
//!
//! Spec §26's caution applies: this stays experimental until the core abstraction is
//! proven by use. The linear pipeline is the initial composition model; branching plans are
//! future work.
//!
//! ## Todos (Phase 13)
//!
//! - [x] Investigate Intelligence IR requirements (spec §26 + the pipeline sketch; findings
//!   reflected in the representation and this list)
//! - [x] Define initial IR representation ([`ir::IrPipeline`])
//! - [x] Represent inputs ([`ir::IrInput`] = schema-less `Value`)
//! - [x] Represent questions ([`ir::IrQuestion`] = `DecisionKind`)
//! - [x] Represent candidate sets ([`ir::IrCandidateSet`] / [`ir::IrCandidate`])
//! - [x] Represent constraints ([`ir::IrConstraints`])
//! - [x] Represent evidence ([`ir::IrEvidence`])
//! - [x] Represent decisions ([`ir::IrDecision`]: outcome + confidence + question)
//! - [x] Represent backend requirements ([`ir::BackendRequirement`] with a satisfiability
//!   check against declared capabilities)
//! - [x] Represent composition ([`ir::IrPipeline`] — linear composition; DAGs are future
//!   work, recorded in the `optimize` module's docs)
//! - [x] Implement IR validation ([`validate()`])
//! - [x] Implement IR serialisation (serde derives on every IR type under the `serde`
//!   feature; round-trip tested)
//! - [x] Investigate IR optimisation ([`optimize()`]: three implemented peephole rewrites +
//!   four documented directions)
//! - [x] Investigate compilation from IR to backend execution ([`compile`]: a working
//!   three-step compiler with audit traces; documented limitations)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod compile;
pub mod ir;
pub mod optimize;
pub mod validate;

pub use compile::{
    BackendResolver, ExecutionOutcome, Executor, PipelineEnd, StepFailure, StepTrace,
};
pub use ir::{
    BackendRequirement, IrCandidate, IrCandidateSet, IrConstraints, IrDecision, IrEvidence,
    IrInput, IrPipeline, IrQuestion, IrStep,
};
pub use optimize::optimize;
pub use validate::{ValidationIssue, ValidationReport, validate};
