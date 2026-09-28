//! The intelligence response model (spec §9, §21).

use crate::decision::Decision;
use core::time::Duration;

/// The identity of the backend that produced a response.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackendId(pub String);

impl BackendId {
    /// Constructs a backend identifier.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// Provenance and diagnostic metadata accompanying a [`Decision`] (spec §21).
///
/// Every field here is optional or otherwise ignorable: an application that only cares about
/// the decision itself must be able to discard [`ResultMetadata`] without losing the semantic
/// result (spec §9).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ResultMetadata {
    /// The backend that produced the result.
    pub backend: BackendId,
    /// The model identifier, where the backend is model-based.
    pub model: Option<String>,
    /// The model or backend version, where applicable.
    pub model_version: Option<String>,
    /// Wall-clock time taken to produce the result.
    pub latency: Option<Duration>,
    /// The caller-supplied or backend-assigned request identifier, for correlating a response
    /// with the request that produced it.
    pub request_id: Option<String>,
    /// Free-form diagnostic information (e.g. why a backend abstained).
    pub diagnostics: Option<String>,
}

impl ResultMetadata {
    /// Constructs metadata for a response produced by `backend`, with every optional field
    /// unset.
    #[must_use]
    pub fn from_backend(backend: BackendId) -> Self {
        Self {
            backend,
            model: None,
            model_version: None,
            latency: None,
            request_id: None,
            diagnostics: None,
        }
    }
}

/// A response from an intelligence primitive: a typed [`Decision`] plus ignorable metadata
/// (spec §9).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IntelligenceResponse<T> {
    /// The typed decision.
    pub decision: Decision<T>,
    /// Provenance and diagnostic metadata.
    pub metadata: ResultMetadata,
}

impl<T> IntelligenceResponse<T> {
    /// Constructs a response from a decision and metadata.
    #[must_use]
    pub fn new(decision: Decision<T>, metadata: ResultMetadata) -> Self {
        Self { decision, metadata }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::confidence::Confidence;
    use crate::decision::AbstentionReason;

    #[test]
    fn metadata_from_backend_leaves_optionals_unset() {
        let meta = ResultMetadata::from_backend(BackendId::new("mock"));
        assert_eq!(meta.backend.0, "mock");
        assert!(meta.model.is_none());
        assert!(meta.latency.is_none());
    }

    #[test]
    fn response_carries_decision_and_metadata() {
        let decision: Decision<()> = Decision::abstain(AbstentionReason::UnsupportedRequest);
        let response = IntelligenceResponse::new(
            decision,
            ResultMetadata::from_backend(BackendId::new("mock")),
        );
        assert!(response.decision.is_abstention());
        assert_eq!(response.decision.confidence, Confidence::NONE);
    }
}
