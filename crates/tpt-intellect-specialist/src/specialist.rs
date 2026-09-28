//! The specialist backend wrapper (todo.md Phase 10, "backend interface suitable for
//! distilled specialist models").
//!
//! [`SpecialistModel`] is the deployment shape of a distilled model: a model function plus
//! its mandatory [`SpecialistMetadata`], behind the standard [`IntelligenceBackend`]
//! contract. Construction *enforces* the metadata contract — an undocumented specialist
//! cannot be constructed — and every response the model produces carries a
//! [`ProvenanceStamp`] in its diagnostics, so cascade audits and caches can always trace
//! an answer back to the exact artefact.
//!
//! Because it is an ordinary backend, a specialist drops straight into the cheapest rung of
//! a cascade (its free, local, low-cost capability declarations make `CheapestSufficient
//! Selector` and the confidence policy prefer it), and the escalation path handles
//! everything it cannot answer.

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{BackendId, IntelligenceRequest, IntelligenceResponse};

use crate::metadata::{ProvenanceStamp, SpecialistMetadata};

/// A distilled specialist model behind the standard backend contract.
pub struct SpecialistModel<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    id: BackendId,
    metadata: SpecialistMetadata,
    capabilities: BackendCapabilities,
    health: Health,
    decide: F,
    _request: std::marker::PhantomData<fn(&T)>,
}

impl<T, F> SpecialistModel<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    /// Deploys a specialist: wraps `decide` with `metadata`, validating the metadata
    /// contract first.
    ///
    /// # Errors
    /// [`SpecialistError::IncompleteMetadata`] when the metadata has deficiencies
    /// (undeclared teacher, thin calibration claim, …). The model cannot be constructed
    /// into an incomplete state.
    pub fn deploy(
        id: impl Into<String>,
        metadata: SpecialistMetadata,
        capabilities: BackendCapabilities,
        decide: F,
    ) -> Result<Self, SpecialistError> {
        let deficiencies = metadata.deficiencies();
        if !deficiencies.is_empty() {
            return Err(SpecialistError::IncompleteMetadata { deficiencies });
        }
        Ok(Self {
            id: BackendId::new(id),
            metadata,
            capabilities,
            health: Health::Ready,
            decide,
            _request: std::marker::PhantomData,
        })
    }

    /// The specialist's metadata.
    #[must_use]
    pub fn metadata(&self) -> &SpecialistMetadata {
        &self.metadata
    }

    /// The provenance stamp embedded in every response.
    #[must_use]
    pub fn stamp(&self) -> ProvenanceStamp {
        ProvenanceStamp {
            backend: self.id.clone(),
            lineage: self.metadata.lineage.clone(),
            domain: self.metadata.domain.clone(),
        }
    }

    /// Overrides the reported health.
    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }

    fn stamped(&self, mut response: IntelligenceResponse<T>) -> IntelligenceResponse<T> {
        let stamp = self.stamp();
        let annotated = match response.metadata.diagnostics.take() {
            Some(existing) => format!("{existing} | {stamp}"),
            None => stamp.to_string(),
        };
        response.metadata.diagnostics = Some(annotated);
        response
    }
}

/// Why a specialist could not be deployed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum SpecialistError {
    /// The metadata contract is unmet; the deficiencies list every gap.
    IncompleteMetadata {
        /// The missing or malformed metadata fields.
        deficiencies: Vec<String>,
    },
}

impl core::fmt::Display for SpecialistError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::IncompleteMetadata { deficiencies } => write!(
                f,
                "specialist metadata incomplete: {}",
                deficiencies.join("; ")
            ),
        }
    }
}

impl core::error::Error for SpecialistError {}

impl<T, F> BackendInfo for SpecialistModel<T, F>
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

impl<T, F> IntelligenceBackend<T> for SpecialistModel<T, F>
where
    F: Fn(&IntelligenceRequest<T>) -> Result<IntelligenceResponse<T>, BackendError> + Send + Sync,
{
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        let response = (self.decide)(request)?;
        Ok(self.stamped(response))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{CalibrationInfo, CalibrationMethod, ModelLineage};
    use tpt_intellect_core::{
        Confidence, DecisionKind, DecisionOutcome, IntelligenceResponse, Probability,
        ResultMetadata, Score, StructuredInput, Value,
    };

    fn metadata() -> SpecialistMetadata {
        SpecialistMetadata {
            domain: "score-estimation".to_owned(),
            lineage: ModelLineage {
                version: "0.3.1".to_owned(),
                teacher: Some("teacher-x".to_owned()),
                distillation_method: "response-distillation".to_owned(),
                dataset_snapshot: "snap-2026-09".to_owned(),
            },
            calibration: CalibrationInfo {
                method: CalibrationMethod::PostHoc,
                expected_accuracy: Probability::new(0.9).unwrap(),
                evaluated_on: 512,
            },
        }
    }

    fn scoring_model()
    -> impl Fn(&IntelligenceRequest<()>) -> Result<IntelligenceResponse<()>, BackendError> + Send + Sync
    {
        |request: &IntelligenceRequest<()>| {
            let _ = request;
            Ok(IntelligenceResponse::new(
                tpt_intellect_core::Decision::new(
                    DecisionOutcome::Score(Score::new(0.7, 0.0, 1.0)),
                    Confidence::new(0.9).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new("score-estimation")),
            ))
        }
    }

    #[test]
    fn deployment_requires_complete_metadata() {
        let incomplete = SpecialistMetadata {
            calibration: CalibrationInfo {
                evaluated_on: 10,
                ..metadata().calibration
            },
            ..metadata()
        };
        let outcome = SpecialistModel::<(), _>::deploy(
            "specialist",
            incomplete,
            BackendCapabilities::new(BackendId::new("specialist")).supporting(DecisionKind::Score),
            scoring_model(),
        );
        assert!(matches!(
            outcome,
            Err(SpecialistError::IncompleteMetadata { .. })
        ));

        let deployed = SpecialistModel::<(), _>::deploy(
            "specialist",
            metadata(),
            BackendCapabilities::new(BackendId::new("specialist")).supporting(DecisionKind::Score),
            scoring_model(),
        )
        .expect("complete metadata deploys");
        assert_eq!(deployed.metadata().domain, "score-estimation");
    }

    #[test]
    fn every_response_carries_the_provenance_stamp() {
        let specialist = SpecialistModel::<(), _>::deploy(
            "specialist",
            metadata(),
            BackendCapabilities::new(BackendId::new("specialist")).supporting(DecisionKind::Score),
            scoring_model(),
        )
        .unwrap();

        let request =
            IntelligenceRequest::<()>::new(StructuredInput::new(Value::Null), DecisionKind::Score);
        let response = specialist.decide(&request).unwrap();
        let diagnostics = response.metadata.diagnostics.as_deref().unwrap();
        assert!(
            diagnostics.contains("specialist specialist@0.3.1"),
            "stamp present: {diagnostics}"
        );
        assert!(diagnostics.contains("teacher=teacher-x"));
        assert!(diagnostics.contains("data=snap-2026-09"));

        // A model that writes its own diagnostics keeps them, with the stamp appended.
        let chatty = SpecialistModel::<(), _>::deploy(
            "chatty",
            metadata(),
            BackendCapabilities::new(BackendId::new("chatty")).supporting(DecisionKind::Score),
            |request: &IntelligenceRequest<()>| {
                let _ = request;
                Ok(IntelligenceResponse::new(
                    tpt_intellect_core::Decision::new(
                        DecisionOutcome::Score(Score::new(0.1, 0.0, 1.0)),
                        Confidence::new(0.5).unwrap(),
                    ),
                    ResultMetadata {
                        diagnostics: Some("model-internal-note".to_owned()),
                        ..ResultMetadata::from_backend(BackendId::new("chatty"))
                    },
                ))
            },
        )
        .unwrap();
        let response = chatty.decide(&request).unwrap();
        let diagnostics = response.metadata.diagnostics.as_deref().unwrap();
        assert!(diagnostics.starts_with("model-internal-note | specialist chatty@"));
    }
}
