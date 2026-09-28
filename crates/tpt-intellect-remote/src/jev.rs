//! The Jev-pattern reference backend (todo.md Phase 9, "experimental Jev adapter").
//!
//! ## What Jev is here — and what it is not
//!
//! Jev is an **external reference implementation** of non-generative structured
//! intelligence: deterministic models that answer structured questions with typed
//! uncertainty, cheap enough for edge deployment (spec §34). Per that spec,
//! `tpt-intellect` must **not** clone Jev's API or take it as a core dependency — Jev is
//! *one possible intelligence backend*.
//!
//! This module therefore does two things and no more:
//!
//! 1. It provides [`JevStyleBackend`], a small in-repo backend expressing the Jev
//!    *pattern* — non-generative, structured-input, classification-first, confidence-
//!    floored with explicit abstention, free and local — so the pattern is executable
//!    today (it also powers the `jev_service` wire-protocol example).
//! 2. It documents the bridge for the real thing: a published Jev attaches either through
//!    [`crate::FnBackend`] (in-process model handle) or [`crate::RemoteBackend`] (out-of-
//!    process service speaking the wire protocol). Nothing in this crate, or in
//!    `tpt-intellect` at large, needs to change for either — which *is* the verification
//!    that Jev is expressible cleanly through the generic abstraction (see the tests at
//!    the bottom of this file and `tests/remote_protocol.rs`).
//!
//! ## Axiom seam
//!
//! As everywhere in the workspace, the per-label confidences below are produced through
//! `tpt-intellect-core`'s validated `Probability`/`Confidence` constructors — the seam where
//! `tpt-axiom` uncertainty types land once `axiom-core` publishes.

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    AbstentionReason, BackendId, BinaryDecision, BinaryOutcome, CategoricalChoice, Confidence,
    ConfidenceRequirement, Decision, DecisionKind, DecisionOutcome, IntelligenceRequest,
    IntelligenceResponse, Probability, Ranking, ResultMetadata,
};

/// A deterministic, non-generative, edge-style reference backend (see the module docs).
///
/// Answers binary, choice, ranking and classification questions by hash-weighted scoring of
/// the structured input and the candidate identity (id, else position) — the same recipe as
/// `tpt-intellect-backend`'s `ReferenceBackend`, but classification-first: the classification
/// answer carries a full normalised label distribution, and any unmet
/// [`ConfidenceRequirement`] produces an explicit abstention rather than a low-confidence
/// guess.
pub struct JevStyleBackend {
    id: BackendId,
    capabilities: BackendCapabilities,
    health: Health,
}

impl JevStyleBackend {
    /// The identity used by the reference instance.
    pub const REFERENCE_ID: &'static str = "jev-reference";

    /// The model metadata the reference instance reports (todo.md Phase 9, "model metadata
    /// interface").
    #[must_use]
    pub fn model_info() -> crate::ModelInfo {
        crate::ModelInfo {
            name: Self::REFERENCE_ID.to_owned(),
            version: "0.1.0".to_owned(),
            architecture: Some("edge-detection-style".to_owned()),
        }
    }

    fn capabilities_for(id: &BackendId) -> BackendCapabilities {
        BackendCapabilities::new(id.clone())
            .supporting_kinds([
                DecisionKind::Binary,
                DecisionKind::Choice,
                DecisionKind::Ranking,
                DecisionKind::Classification,
            ])
            .running_locally()
            .with_tags(["deterministic", "offline", "jev-pattern", "edge"])
            .with_costs(0.0, 0.0)
    }

    /// Constructs a ready reference instance.
    #[must_use]
    pub fn new() -> Self {
        Self {
            id: BackendId::new(Self::REFERENCE_ID),
            capabilities: Self::capabilities_for(&BackendId::new(Self::REFERENCE_ID)),
            health: Health::Ready,
        }
    }

    /// Constructs an instance under a custom identity (e.g. a concrete deployment name).
    #[must_use]
    pub fn with_id(id: impl Into<String>) -> Self {
        let id = BackendId::new(id);
        Self {
            capabilities: Self::capabilities_for(&id),
            id,
            health: Health::Ready,
        }
    }

    fn digest(&self, input: &str, salt: u64) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325 ^ salt;
        for byte in input.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    fn unit(&self, input: &str, salt: u64) -> f64 {
        // Top 53 bits as a [0, 1) fraction: deterministic, well-distributed.
        (self.digest(input, salt) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn meets<T>(
        &self,
        request: &IntelligenceRequest<T>,
        confidence: Confidence,
    ) -> Option<Decision<T>> {
        match &request.confidence {
            Some(ConfidenceRequirement { minimum }) if !confidence.meets(*minimum) => {
                Some(Decision::abstain(AbstentionReason::InsufficientConfidence))
            }
            _ => None,
        }
    }
}

impl Default for JevStyleBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl BackendInfo for JevStyleBackend {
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

impl<T: Clone> IntelligenceBackend<T> for JevStyleBackend {
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        if !self.health.is_serving() {
            return Err(BackendError::Unavailable {
                reason: "not serving".to_owned(),
            });
        }
        if !self.capabilities.supports(request.question) {
            return Err(BackendError::UnsupportedRequest);
        }

        // The signal: the structured input's text content, stable across representations.
        let input = input_text(&request.input.value);
        let (outcome, confidence) = match request.question {
            DecisionKind::Classification => {
                if request.candidates.is_empty() {
                    return Err(BackendError::MalformedRequest {
                        reason: "classification requires candidate labels".to_owned(),
                    });
                }
                let raw: Vec<f64> = request
                    .candidates
                    .iter()
                    .enumerate()
                    .map(|(position, candidate)| {
                        let id_salt = candidate
                            .id
                            .as_deref()
                            .map_or(position as u64, |id| self.digest(id, 0x1abe1));
                        1.0 + self.unit(&input, id_salt)
                    })
                    .collect();
                let total: f64 = raw.iter().sum();
                let distribution: Vec<Probability> = raw
                    .iter()
                    .map(|weight| Probability::new(weight / total).expect("share is in range"))
                    .collect();
                let best = distribution
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.value().total_cmp(&b.1.value()))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                let labels: Vec<(T, Probability)> = request
                    .candidates
                    .iter()
                    .cloned()
                    .zip(&distribution)
                    .map(|(candidate, probability)| (candidate.value, *probability))
                    .collect();
                let confidence =
                    Confidence::new(distribution[best].value()).expect("share is in range");
                (
                    DecisionOutcome::Classification(tpt_intellect_core::Classification { labels }),
                    confidence,
                )
            }
            DecisionKind::Choice => {
                if request.candidates.is_empty() {
                    return Err(BackendError::MalformedRequest {
                        reason: "choice requires at least one candidate".to_owned(),
                    });
                }
                let raw: Vec<f64> = request
                    .candidates
                    .iter()
                    .enumerate()
                    .map(|(position, candidate)| {
                        let id_salt = candidate
                            .id
                            .as_deref()
                            .map_or(position as u64, |id| self.digest(id, 0x1abe1));
                        1.0 + self.unit(&input, id_salt)
                    })
                    .collect();
                let total: f64 = raw.iter().sum();
                let distribution: Vec<(T, Probability)> = request
                    .candidates
                    .iter()
                    .cloned()
                    .zip(&raw)
                    .map(|(candidate, weight)| {
                        (
                            candidate.value,
                            Probability::new(weight / total).expect("share is in range"),
                        )
                    })
                    .collect();
                let best = distribution
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.1.value().total_cmp(&b.1.1.value()))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                let confidence =
                    Confidence::new(distribution[best].1.value()).expect("share is in range");
                let chosen = request.candidates[best].value.clone();
                (
                    DecisionOutcome::Choice(CategoricalChoice {
                        chosen,
                        distribution,
                    }),
                    confidence,
                )
            }
            DecisionKind::Ranking => {
                if request.candidates.is_empty() {
                    return Err(BackendError::MalformedRequest {
                        reason: "ranking requires at least one candidate".to_owned(),
                    });
                }
                let mut order: Vec<usize> = (0..request.candidates.len()).collect();
                order.sort_by(|a, b| {
                    let weight = |position: usize| {
                        let id_salt = request.candidates[position]
                            .id
                            .as_deref()
                            .map_or(position as u64, |id| self.digest(id, 0x1abe1));
                        self.unit(&input, id_salt)
                    };
                    weight(*b).total_cmp(&weight(*a))
                });
                let confidence =
                    Confidence::new(0.5 + 0.5 * self.unit(&input, 0x2abe2)).expect("in range");
                (
                    DecisionOutcome::Ranking(Ranking {
                        order: order
                            .iter()
                            .map(|index| request.candidates[*index].value.clone())
                            .collect(),
                    }),
                    confidence,
                )
            }
            DecisionKind::Binary => {
                let p_true = 0.02 + 0.96 * self.unit(&input, 0x3abe3);
                let (outcome, probability) = if p_true >= 0.5 {
                    (BinaryOutcome::True, p_true)
                } else {
                    (BinaryOutcome::False, 1.0 - p_true)
                };
                let probability = Probability::new(probability).expect("in range");
                let confidence =
                    Confidence::new(probability.value()).expect("mirrors an in-range p");
                (
                    DecisionOutcome::Binary(BinaryDecision {
                        outcome,
                        probability,
                    }),
                    confidence,
                )
            }
            _ => return Err(BackendError::UnsupportedRequest),
        };

        let mut decision = Decision::new(outcome, confidence);
        if let Some(abstention) = self.meets(request, decision.confidence) {
            decision = abstention;
        }
        Ok(IntelligenceResponse::new(
            decision,
            ResultMetadata {
                backend: self.id.clone(),
                model: Some(Self::model_info().name),
                model_version: Some("0.1.0".to_owned()),
                latency: None,
                request_id: None,
                diagnostics: Some("jev-pattern: non-generative, edge-style".to_owned()),
            },
        ))
    }
}

/// Extracts a stable text signal from the structured input.
fn input_text(value: &tpt_intellect_core::Value) -> String {
    use tpt_intellect_core::Value;
    match value {
        Value::Text(text) => text.clone(),
        Value::Fields(fields) => fields
            .iter()
            .map(|(key, value)| format!("{key}={}", input_text(value)))
            .collect::<Vec<_>>()
            .join("&"),
        Value::Number(number) => format!("{}", number.to_bits()),
        Value::Bool(flag) => flag.to_string(),
        Value::List(items) => items.iter().map(input_text).collect::<Vec<_>>().join(","),
        Value::Null => String::new(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{Candidate, StructuredInput, Value};

    fn request(kind: DecisionKind, labels: &[&str]) -> IntelligenceRequest<String> {
        IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                ("scene".into(), Value::Text("street".into())),
                ("frame".into(), Value::Number(42.0)),
            ])),
            kind,
        )
        .with_candidates(
            labels
                .iter()
                .enumerate()
                .map(|(index, label)| Candidate::with_id(format!("l{index}"), (*label).to_owned()))
                .collect(),
        )
    }

    #[test]
    fn classification_distributes_over_all_labels_deterministically() {
        let jev = JevStyleBackend::new();
        let first = jev
            .decide(&request(
                DecisionKind::Classification,
                &["car", "person", "bike"],
            ))
            .unwrap();
        let second = jev
            .decide(&request(
                DecisionKind::Classification,
                &["car", "person", "bike"],
            ))
            .unwrap();
        assert_eq!(first, second, "deterministic");

        let DecisionOutcome::Classification(classification) = &first.decision.outcome else {
            panic!("expected classification");
        };
        assert_eq!(classification.labels.len(), 3);
        let total: f64 = classification.labels.iter().map(|(_, p)| p.value()).sum();
        assert!((total - 1.0).abs() < 1e-9);
    }

    #[test]
    fn unmet_confidence_abstains_and_unsupported_kinds_error() {
        let jev = JevStyleBackend::new();
        let mut demanding = request(DecisionKind::Classification, &["car", "person"]);
        demanding.confidence = Some(ConfidenceRequirement::at_least(Confidence::CERTAIN));
        let response = jev.decide(&demanding).unwrap();
        assert!(response.decision.is_abstention());

        let score = request(DecisionKind::Score, &[]);
        assert!(matches!(
            jev.decide(&score),
            Err(BackendError::UnsupportedRequest)
        ));

        let empty = request(DecisionKind::Choice, &[]);
        assert!(matches!(
            jev.decide(&empty),
            Err(BackendError::MalformedRequest { .. })
        ));
    }

    #[test]
    fn metadata_names_the_reference_model() {
        assert_eq!(JevStyleBackend::model_info().name, "jev-reference");
        let jev = JevStyleBackend::new();
        let response = jev.decide(&request(DecisionKind::Binary, &[])).unwrap();
        assert_eq!(response.metadata.model.as_deref(), Some("jev-reference"));
        assert_eq!(response.metadata.backend.0, "jev-reference");
    }
}
