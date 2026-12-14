//! The local model adapter: turning any inference function into a backend (todo.md Phase 9,
//! "implement local model adapter").
//!
//! A local model — a statistical model, a rule engine, or a handle onto an embedded runtime
//! such as a future `tpt-infer` session — is, from `tpt-intellect`'s point of view, a
//! function from request to response. [`FnBackend`] wraps exactly that function behind the
//! full [`IntelligenceBackend`] contract, so local models are first-class citizens: they
//! declare capabilities, participate in discovery, routing, cascades, caches and ensembles,
//! and they report health.
//!
//! # Example
//!
//! ```
//! use tpt_intellect_backend::{BackendCapabilities, BackendInfo, IntelligenceBackend};
//! use tpt_intellect_core::{BackendId, Confidence, Decision, DecisionKind, DecisionOutcome,
//!     IntelligenceRequest, IntelligenceResponse, ResultMetadata, Score, StructuredInput,
//!     Value};
//! use tpt_intellect_remote::FnBackend;
//!
//! let model = FnBackend::new(
//!     "fixed-scorer",
//!     BackendCapabilities::new(BackendId::new("fixed-scorer"))
//!         .supporting(DecisionKind::Score)
//!         .running_locally(),
//!     |request: &IntelligenceRequest<()>| {
//!         Ok(IntelligenceResponse::new(
//!             Decision::new(
//!                 DecisionOutcome::Score(Score::new(0.42, 0.0, 1.0)),
//!                 tpt_intellect_core::Confidence::new(0.9).unwrap(),
//!             ),
//!             ResultMetadata::from_backend(BackendId::new("fixed-scorer")),
//!         ))
//!     },
//! );
//!
//! let request = IntelligenceRequest::<()>::new(
//!     StructuredInput::new(Value::Null),
//!     DecisionKind::Score,
//! );
//! let response = model.decide(&request).expect("the model answers");
//! assert_eq!(model.id().0, "fixed-scorer");
//! assert!(matches!(response.decision.outcome, DecisionOutcome::Score(_)));
//! ```

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{BackendId, IntelligenceRequest, IntelligenceResponse};

/// A backend implemented by a caller-supplied function.
///
/// The function should be deterministic to honour the backend contract's replayability
/// expectations (spec §18): the same request produces the same response.
pub struct FnBackend<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    id: BackendId,
    capabilities: BackendCapabilities,
    health: Health,
    decide: F,
    _request: std::marker::PhantomData<fn(&T)>,
}

impl<T, F> FnBackend<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    /// Wraps `decide` as a backend with the given identity and capabilities.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: BackendCapabilities, decide: F) -> Self {
        Self {
            id: BackendId::new(id),
            capabilities,
            health: Health::Ready,
            decide,
            _request: std::marker::PhantomData,
        }
    }

    /// Overrides the reported health (e.g. while a model is still loading).
    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }
}

impl<T, F> BackendInfo for FnBackend<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn health(&self) -> Health {
        self.health.clone()
    }
}

impl<T, F> IntelligenceBackend<T> for FnBackend<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        (self.decide)(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{DecisionKind, DecisionOutcome, Score, StructuredInput, Value};

    #[test]
    fn wraps_a_function_behind_the_contract() {
        let model = FnBackend::new(
            "fixed-scorer",
            BackendCapabilities::new(BackendId::new("fixed-scorer"))
                .supporting(DecisionKind::Score)
                .running_locally()
                .with_costs(0.0, 0.0),
            |request: &IntelligenceRequest<()>| {
                let _ = request;
                Ok(IntelligenceResponse::new(
                    tpt_intellect_core::Decision::new(
                        DecisionOutcome::Score(Score::new(0.42, 0.0, 1.0)),
                        tpt_intellect_core::Confidence::new(0.9).unwrap(),
                    ),
                    tpt_intellect_core::ResultMetadata::from_backend(BackendId::new(
                        "fixed-scorer",
                    )),
                ))
            },
        );

        assert_eq!(model.id().0, "fixed-scorer");
        assert!(model.capabilities().supports(DecisionKind::Score));
        assert!(model.capabilities().runs_locally());
        assert!(model.health().is_serving());

        let request =
            IntelligenceRequest::<()>::new(StructuredInput::new(Value::Null), DecisionKind::Score);
        let response = model.decide(&request).expect("the model answers");
        let DecisionOutcome::Score(score) = response.decision.outcome else {
            panic!("expected a score");
        };
        assert!((score.value - 0.42).abs() < 1e-12);

        let mut model = model;
        model.set_health(Health::Unavailable {
            reason: "loading".into(),
        });
        assert!(!model.health().is_serving());
    }
}
