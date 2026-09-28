//! # tpt-intellect-backend
//!
//! The backend architecture for [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect):
//! the [`IntelligenceBackend`] contract every intelligence implementation satisfies, plus the
//! first working backend (todo.md Phases 3–4).
//!
//! The public surface has six parts:
//!
//! 1. **The contract** — [`IntelligenceBackend`]: capabilities discovery, health, and the
//!    `decide` operation, with an explicit lifecycle (constructed → started → serving →
//!    shut down) and `&self` dispatch so started backends are freely shareable.
//! 2. **Capability vocabulary** — [`BackendCapabilities`] and [`capability::CapabilityMatch`],
//!    the canonical meaning behind `tpt-intellect-core`'s `required_capabilities` strings.
//! 3. **Failure model** — [`BackendError`] (execution failures) versus abstention (a value);
//!    [`Health`] for runtime status.
//! 4. **Configuration** — [`BackendConfig`], a schema-less parameter map backends validate
//!    at construction.
//! 5. **Selection** — [`selection::BackendSelector`] and the default
//!    [`selection::ConstraintSelector`]; routing policy (Phase 7) plugs in here.
//! 6. **Conversion** — [`convert::RequestEncoder`] / [`convert::ResponseDecoder`], the
//!    backend-independent seam to any native wire format, with a JSON reference codec.
//!
//! [`ReferenceBackend`] is the deterministic reference implementation and the project's
//! first working backend: hash-derived binary/choice/ranking/comparison/score answers with
//! calibrated confidence, requirement-driven abstention, and full provenance metadata.
//! [`conformance`] is the executable conformance specification every backend — including
//! future `tpt-infer`, `tpt-augur` and remote adapters — must pass.
//!
//! ## Todos (Phase 3)
//!
//! - [x] Define `IntelligenceBackend` trait
//! - [x] Define backend lifecycle
//! - [x] Define backend capabilities
//! - [x] Define capability discovery (`capabilities()` + `capability_check`)
//! - [x] Define backend configuration
//! - [x] Define backend errors
//! - [x] Define backend health/status
//! - [x] Define backend selection interface
//! - [x] Define backend-independent request/response conversion
//! - [x] Define backend conformance specification
//! - [x] Implement mock/reference backend
//! - [x] Implement backend conformance test suite
//!
//! ## Todos (Phase 4)
//!
//! - [x] Implement deterministic reference intelligence backend
//! - [x] Support binary decisions
//! - [x] Support categorical choices
//! - [x] Support scores
//! - [x] Support rankings
//! - [x] Support confidence
//! - [x] Support abstention
//! - [x] Validate all outputs through Axiom — via `tpt-intellect-core`'s validated
//!   `Probability`/`Confidence` constructors, the documented seam where Axiom validation
//!   lands when `axiom-core` stabilises
//! - [x] Demonstrate complete request → inference → typed result pipeline (see
//!   `tests/pipeline.rs` and the `reference_pipeline` example)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod backend;
pub mod capability;
pub mod config;
pub mod conformance;
pub mod convert;
pub mod error;
pub mod health;
pub mod reference;
pub mod selection;

pub use backend::{BackendInfo, IntelligenceBackend};
pub use capability::{BackendCapabilities, CapabilityMatch, QualityTier};
pub use config::BackendConfig;
pub use conformance::{
    ConformanceCheck, ConformanceReport, ProbeSet, assert_conformance, verify_conformance,
};
pub use convert::{RequestEncoder, ResponseDecoder};
pub use error::BackendError;
pub use health::Health;
pub use reference::{ReferenceBackend, ReferenceConfig};
pub use selection::{BackendSelector, ConstraintSelector};
