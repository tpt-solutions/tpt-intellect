//! # tpt-intellect-specialist
//!
//! Specialist model support for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 10
//! deliverable in `todo.md`): the contracts a *distilled specialist* — a small, cheap,
//! narrow-domain model distilled from a stronger teacher — must satisfy before it joins a
//! ladder, a cache or an ensemble.
//!
//! The specialist story of the spec in one line: route every request to the cheapest
//! model that can answer it confidently, and escalate only the residue. Phases 5–9 built
//! that machinery; this crate defines what "can answer it confidently" *certifies*:
//!
//! 1. **Metadata contract** — [`SpecialistMetadata`]: domain, lineage (version, teacher,
//!    distillation method, dataset snapshot) and a calibration declaration backed by a
//!    minimum held-out set. [`SpecialistModel::deploy`] refuses incomplete metadata, so
//!    future TPT distillation tooling has exactly one artefact shape to emit (todo.md
//!    Phase 10, "compatibility requirements").
//! 2. **Calibration requirements** — [`calibration::CalibrationReport`] measures the gap
//!    between declared and observed accuracy plus the binned expected calibration error;
//!    [`calibration::CalibrationRequirements`] gates them.
//! 3. **Evaluation** — [`evaluation::evaluate`] runs a specialist over ground truth and
//!    [`evaluation::AcceptanceCriteria::decide`] issues an explicit
//!    [`evaluation::DeploymentDecision`]: the gate between *trained* and *deployed*.
//! 4. **Provenance** — every response a [`SpecialistModel`] produces names its exact
//!    artefact (`specialist <id>@<version> …`) in its diagnostics (todo.md Phase 10,
//!    "model version/provenance tracking").
//!
//! ## Todos (Phase 10)
//!
//! - [x] Define backend interface suitable for distilled specialist models
//!   ([`SpecialistModel`]: the standard backend contract + metadata enforcement + provenance
//!   stamping — deliberately *not* a new trait, so specialists compose with everything)
//! - [x] Define model metadata required for specialist deployment
//!   ([`metadata::SpecialistMetadata`])
//! - [x] Define confidence/calibration requirements ([`calibration`])
//! - [x] Define model version/provenance tracking ([`metadata::ModelLineage`] +
//!   [`metadata::ProvenanceStamp`] in every response)
//! - [x] Define evaluation requirements for distilled models ([`evaluation`])
//! - [x] Define compatibility requirements for future TPT distillation tooling (the
//!   metadata contract above *is* the artefact spec: a distiller emits metadata + a
//!   model function + an evaluation set; deployment is [`SpecialistModel::deploy`] plus
//!   [`evaluation::AcceptanceCriteria::decide`])

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod calibration;
pub mod evaluation;
pub mod metadata;
pub mod specialist;

pub use calibration::{CALIBRATION_BINS, CalibrationReport, CalibrationRequirements, ObservedCase};
pub use evaluation::{
    AcceptanceCriteria, DeploymentDecision, EvalCase, EvaluationReport, EvaluationSet,
    MIN_EVALUATION_SET, evaluate,
};
pub use metadata::{
    CalibrationInfo, CalibrationMethod, MIN_CALIBRATION_CASES, ModelLineage, ProvenanceStamp,
    SpecialistMetadata,
};
pub use specialist::{SpecialistError, SpecialistModel};
