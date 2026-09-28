//! The `IntelligenceBackend` trait: the seam between `tpt-intellect` orchestration and any
//! intelligence implementation (spec §10, todo.md Phase 3).
//!
//! ## The contract
//!
//! A backend answers [`tpt_intellect_core::IntelligenceRequest`]s with [`tpt_intellect_core::IntelligenceResponse`]s
//! carrying typed [`tpt_intellect_core::Decision`]s — never text, never partial results. It owns nothing about the caller's
//! domain: requests and responses are fully described by `tpt-intellect-core`'s types, which are
//! the *backend-independent* representation of the conversation (spec §10; see
//! [`crate::convert`] for the conversion seam to backend-native formats).
//!
//! ## Lifecycle (todo.md Phase 3, "backend lifecycle")
//!
//! ```text
//! constructed → started → serving ⇄ (health may fluctuate) → shut down
//! ```
//!
//! * **constructed** — capabilities are fixed here (spec §11): they describe what the
//!   backend *can* do, and never change for the life of the instance.
//! * **started** — [`IntelligenceBackend::start`] acquires resources (model weights,
//!   connections). The default is a no-op for stateless backends. Calling [`IntelligenceBackend::decide`]
//!   before `start` is not a memory-safety issue; stateful backends report
//!   `Health::Unavailable` or `BackendError::Unavailable` until started.
//! * **serving** — [`IntelligenceBackend::decide`], [`BackendInfo::health`] and
//!   [`BackendInfo::capabilities`] take `&self` only, so a started backend can be
//!   shared behind an `Arc` and dispatched to concurrently (todo.md Phase 5). Implementations
//!   must therefore be thread-safe in these methods.
//! * **shut down** — [`IntelligenceBackend::shutdown`] releases resources. Default no-op.
//!
//! ## Result validity
//!
//! A backend must return `Ok(response)` only when `response.decision` is a genuine answer to
//! `request.question`: either an outcome of the requested kind with a meaningful
//! [`tpt_intellect_core::Confidence`], or an explicit abstention with [`tpt_intellect_core::Confidence::NONE`] (spec §19). "Does not
//! know" is a value, not an error; errors ([`BackendError`]) mean execution itself failed.
//! The `conformance` module provides an executable specification of these invariants.

use tpt_intellect_core::{BackendId, IntelligenceRequest, IntelligenceResponse};

use crate::capability::BackendCapabilities;
use crate::error::BackendError;
use crate::health::Health;

/// The backend-independent identity and observability facet of a backend.
pub trait BackendInfo {
    /// The backend's identity, for routing and provenance.
    fn id(&self) -> &BackendId;

    /// The backend's capabilities (spec §11) — the capability-discovery operation. Fixed for
    /// the life of the instance.
    fn capabilities(&self) -> &BackendCapabilities;

    /// The backend's current operational status.
    fn health(&self) -> Health;
}

/// A provider of typed intelligence decisions.
///
/// The trait is generic over the candidate payload type `T` (the `T` in
/// `IntelligenceRequest<T>` / `Decision<T>`), which keeps it object-safe:
/// `Box<dyn IntelligenceBackend<String>>` can be shared and selected over (see
/// `crate::selection`). Input *content* is backend-independent `Value` data regardless of
/// `T`; only candidate payloads are typed. The T-free observability facet lives in the
/// non-generic [`BackendInfo`] supertrait, so `id()`/`capabilities()`/`health()` are
/// callable without type annotation on any concrete backend.
///
/// Backends are required to be `Send + Sync`: `decide` takes `&self` precisely so a started
/// backend can be shared behind an `Arc` and dispatched to concurrently — batched and
/// parallel dispatch (`tpt-intellect-batch`, todo.md Phase 5) depends on it.
pub trait IntelligenceBackend<T>: BackendInfo + Send + Sync {
    /// Answers a typed request with a typed response.
    ///
    /// Implementations must never panic on caller-supplied requests (spec §31): any
    /// unanswerable request is an `Err(BackendError)` or an abstention. On `Ok`, the
    /// response's provenance metadata must identify this backend.
    ///
    /// # Errors
    /// See [`BackendError`]. Unsupported-but-valid requests for decision kinds outside
    /// [`BackendInfo::capabilities`] should return `BackendError::UnsupportedRequest`.
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError>;

    /// Acquires whatever resources the backend needs before serving. Optional: stateless
    /// backends need not override.
    ///
    /// # Errors
    /// Implementations report acquisition failures as `BackendError`.
    fn start(&mut self) -> Result<(), BackendError> {
        let _ = self;
        Ok(())
    }

    /// Releases resources and stops serving. Optional: stateless backends need not
    /// override. After `shutdown`, `health` should report `Health::Unavailable`.
    fn shutdown(&mut self) {
        let _ = self;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::ReferenceBackend;
    use tpt_intellect_core::{DecisionKind, StructuredInput, Value};

    #[test]
    fn trait_is_object_safe_and_lifecycle_defaults_are_noops() {
        let mut backend: Box<dyn IntelligenceBackend<String>> = Box::new(ReferenceBackend::new(
            crate::reference::ReferenceConfig::default(),
        ));

        // Lifecycle: start returns the backend to serving; shutdown stops it.
        backend.start().expect("start");

        assert_eq!(backend.id().0, "reference");
        assert!(backend.health().is_serving());
        assert!(backend.capabilities().supports(DecisionKind::Binary));

        let request: IntelligenceRequest<String> =
            IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary);
        let response = backend.decide(&request).expect("deterministic answer");
        assert!(response.metadata.backend.0 == "reference");

        backend.shutdown();
        assert!(!backend.health().is_serving(), "shutdown must stop serving");
    }
}
