//! The deterministic reference intelligence backend (todo.md Phases 3–4).
//!
//! `ReferenceBackend` is two things at once:
//!
//! * **Phase 3's mock/reference backend** — a dependency-free `IntelligenceBackend` used by
//!   tests, examples and the conformance suite (`crate::conformance`).
//! * **Phase 4's first working backend** — a real, if trivial, intelligence function:
//!   deterministic, hash-derived decisions over structured input, supporting binary
//!   decisions, categorical choices, rankings, comparisons, scores, calibrated confidence
//!   and explicit abstention.
//!
//! ## Determinism
//!
//! Every answer is a pure function of the request's *content* (question kind, structured
//! input, evidence, context, candidate identity — candidate `id` where present, otherwise
//! position). Two identical requests produce identical responses, byte for byte: no timing,
//! no randomness, no environment. Latency metadata is deliberately left unset, since
//! recording wall-clock time would break replayability.
//!
//! ## Abstention
//!
//! When the request carries a [`ConfidenceRequirement`] and the derived confidence falls
//! short, the backend abstains with `AbstentionReason::InsufficientConfidence` (spec §19) —
//! a value, not an error.
//!
//! ## Axiom seam
//!
//! Every probability and confidence value passes through `tpt-intellect-core`'s validated
//! constructors ([`Probability::new`] / [`Confidence::new`]), the seam that will become
//! Axiom validation when `axiom-core` lands (see `tpt-intellect-core`'s crate docs). Choice
//! distributions are constructed to sum to one and every entry is validated on creation.

use std::collections::BTreeSet;

use tpt_intellect_core::{
    AbstentionReason, BackendId, BinaryDecision, BinaryOutcome, CategoricalChoice, Comparison,
    ComparisonOutcome, Confidence, ConfidenceRequirement, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, Ranking, ResultMetadata, Score, Value,
};

use crate::backend::{BackendInfo, IntelligenceBackend};
use crate::capability::BackendCapabilities;
use crate::config::BackendConfig;
use crate::error::BackendError;
use crate::health::Health;

/// Configuration for [`ReferenceBackend`].
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceConfig {
    /// The backend identifier reported in capabilities and provenance.
    pub id: String,
    /// The model identifier reported in provenance.
    pub model: Option<String>,
    /// The model version reported in provenance.
    pub model_version: Option<String>,
    /// The inclusive score range used for `DecisionKind::Score` answers.
    pub score_range: (f64, f64),
    /// The decision kinds the backend advertises. Defaults to the kinds it can answer
    /// without fabricating candidate values: binary, choice, ranking, comparison, score.
    pub supported_kinds: BTreeSet<DecisionKind>,
}

impl Default for ReferenceConfig {
    fn default() -> Self {
        let supported_kinds = [
            DecisionKind::Binary,
            DecisionKind::Choice,
            DecisionKind::Ranking,
            DecisionKind::Comparison,
            DecisionKind::Score,
        ]
        .into_iter()
        .collect();
        Self {
            id: "reference".to_owned(),
            model: Some("reference-model".to_owned()),
            model_version: Some("0.1.0".to_owned()),
            score_range: (0.0, 100.0),
            supported_kinds,
        }
    }
}

impl ReferenceConfig {
    /// Constructs a configuration from a generic [`BackendConfig`].
    ///
    /// Recognised parameters: `id` (text), `model` (text), `model_version` (text),
    /// `score_min` / `score_max` (numbers).
    ///
    /// # Errors
    /// `BackendError::InvalidConfiguration` on mistyped parameters or an inverted score
    /// range.
    pub fn from_backend_config(config: &BackendConfig) -> Result<Self, BackendError> {
        let mut this = Self {
            id: config
                .get_string("id")?
                .unwrap_or_else(|| Self::default().id),
            ..Self::default()
        };
        if let Some(model) = config.get_string("model")? {
            this.model = Some(model);
        }
        if let Some(version) = config.get_string("model_version")? {
            this.model_version = Some(version);
        }
        if let Some(min) = config.get_f64("score_min")? {
            this.score_range.0 = min;
        }
        if let Some(max) = config.get_f64("score_max")? {
            this.score_range.1 = max;
        }
        if this.score_range.0 > this.score_range.1 {
            return Err(BackendError::InvalidConfiguration {
                reason: format!(
                    "score range min {} exceeds max {}",
                    this.score_range.0, this.score_range.1
                ),
            });
        }
        Ok(this)
    }

    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::new(BackendId::new(self.id.clone()))
            .supporting_kinds(self.supported_kinds.iter().copied())
            .running_locally()
            .with_tags(["deterministic", "offline", "reference"])
            // Local deterministic computation is free and instant as far as declarations
            // go; real wall-clock accounting is instrumentation's job.
            .with_costs(0.0, 0.0);
        if let Some(model) = &self.model {
            capabilities.model = Some(model.clone());
        }
        if let Some(version) = &self.model_version {
            capabilities.model_version = Some(version.clone());
        }
        capabilities
    }
}

/// A deterministic, dependency-free intelligence backend (see the module docs).
#[derive(Debug)]
pub struct ReferenceBackend {
    config: ReferenceConfig,
    capabilities: BackendCapabilities,
    health: Health,
}

impl ReferenceBackend {
    /// Constructs a started, ready backend from `config`.
    #[must_use]
    pub fn new(config: ReferenceConfig) -> Self {
        let capabilities = config.capabilities();
        Self {
            config,
            capabilities,
            health: Health::Ready,
        }
    }

    /// Overrides the reported health (e.g. to exercise degraded routing in tests).
    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }

    /// Derives the answer's pseudo-entropy: a stable 64-bit digest of the request content.
    fn digest<T>(&self, request: &IntelligenceRequest<T>) -> u64 {
        let mut digest = Digest::new();
        digest.write_str("tpt-intellect/reference");
        digest.write_u8(kind_tag(request.question));
        digest.write_value(&request.input.value);
        digest.write_len(request.evidence.len());
        for evidence in &request.evidence {
            digest.write_value(&evidence.value);
        }
        match &request.context {
            Some(context) => {
                digest.write_bool(true);
                digest.write_str(context);
            }
            None => digest.write_bool(false),
        }
        digest.write_len(request.candidates.len());
        for (position, candidate) in request.candidates.iter().enumerate() {
            match &candidate.id {
                // Candidate identity: caller-assigned id, else position (see module docs).
                Some(id) => {
                    digest.write_bool(true);
                    digest.write_str(id);
                }
                None => {
                    digest.write_bool(false);
                    digest.write_len(position);
                }
            }
        }
        digest.finish()
    }

    fn uniform(&self, digest: u64, salt: u64) -> f64 {
        // Mix a per-answer salt so the different aspects of one request (e.g. each
        // candidate's weight) decorrelate without extra state.
        let mut mixer = Digest::new();
        mixer.write_u64(digest);
        mixer.write_u64(salt);
        (mixer.finish() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn requirement_met<T>(
        &self,
        request: &IntelligenceRequest<T>,
        confidence: Confidence,
    ) -> Option<Decision<T>> {
        match request.confidence {
            Some(ConfidenceRequirement { minimum }) if !confidence.meets(minimum) => {
                Some(Decision::abstain(AbstentionReason::InsufficientConfidence))
            }
            _ => None,
        }
    }

    fn metadata(&self, digest: u64) -> ResultMetadata {
        ResultMetadata {
            backend: BackendId::new(self.config.id.clone()),
            model: self.config.model.clone(),
            model_version: self.config.model_version.clone(),
            latency: None,
            request_id: None,
            diagnostics: Some(format!("reference digest {digest:016x}")),
        }
    }
}

impl BackendInfo for ReferenceBackend {
    fn id(&self) -> &BackendId {
        &self.capabilities.backend
    }

    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn health(&self) -> Health {
        self.health.clone()
    }
}

impl<T: Clone> IntelligenceBackend<T> for ReferenceBackend {
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        if !self.health.is_serving() {
            return Err(match &self.health {
                Health::Unavailable { reason } => BackendError::Unavailable {
                    reason: reason.clone(),
                },
                _ => BackendError::Unavailable {
                    reason: "not serving".to_owned(),
                },
            });
        }
        if !self.capabilities.supports(request.question) {
            return Err(BackendError::UnsupportedRequest);
        }

        let digest = self.digest(request);
        let (outcome, confidence) = match request.question {
            DecisionKind::Binary => {
                let p_true = 0.02 + 0.96 * self.uniform(digest, 1);
                let (outcome, probability) = if p_true >= 0.5 {
                    (BinaryOutcome::True, p_true)
                } else {
                    (BinaryOutcome::False, 1.0 - p_true)
                };
                let probability = Probability::new(probability)
                    .expect("reference derives in-range probabilities");
                (
                    DecisionOutcome::Binary(BinaryDecision {
                        outcome,
                        probability,
                    }),
                    Confidence::new(probability.value())
                        .expect("confidence mirrors an in-range probability"),
                )
            }
            DecisionKind::Choice => {
                if request.candidates.is_empty() {
                    return Err(BackendError::MalformedRequest {
                        reason: "choice requires at least one candidate".to_owned(),
                    });
                }
                let weights: Vec<f64> = (0..request.candidates.len())
                    .map(|position| 1.0 + 999.0 * self.uniform(digest, 1_000 + position as u64))
                    .collect();
                let total: f64 = weights.iter().sum();
                let distribution: Vec<(T, Probability)> = request
                    .candidates
                    .iter()
                    .zip(&weights)
                    .map(|(candidate, weight)| {
                        let p = Probability::new(weight / total)
                            .expect("weights are positive, so each share is in (0, 1)");
                        (candidate.value.clone(), p)
                    })
                    .collect();
                let best = weights
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                let chosen = request.candidates[best].value.clone();
                let confidence = Confidence::new(distribution[best].1.value())
                    .expect("confidence mirrors an in-range probability");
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
                        1.0 + 999.0 * self.uniform(digest, 2_000 + position as u64)
                    };
                    weight(*b).total_cmp(&weight(*a))
                });
                let ranking = Ranking {
                    order: order
                        .iter()
                        .map(|index| request.candidates[*index].value.clone())
                        .collect(),
                };
                let confidence = Confidence::new(0.5 + 0.5 * self.uniform(digest, 2_999))
                    .expect("derived confidence is in range");
                (DecisionOutcome::Ranking(ranking), confidence)
            }
            DecisionKind::Comparison => {
                if request.candidates.len() != 2 {
                    return Err(BackendError::MalformedRequest {
                        reason: format!(
                            "comparison requires exactly two candidates, got {}",
                            request.candidates.len()
                        ),
                    });
                }
                let left = self.uniform(digest, 3_001);
                let right = self.uniform(digest, 3_002);
                let outcome = if (left - right).abs() < 0.05 {
                    ComparisonOutcome::Equivalent
                } else if left > right {
                    ComparisonOutcome::Left
                } else {
                    ComparisonOutcome::Right
                };
                let confidence = Confidence::new(0.5 + (left - right).abs() / 2.0)
                    .expect("derived confidence is in range");
                let comparison = Comparison {
                    left: request.candidates[0].value.clone(),
                    right: request.candidates[1].value.clone(),
                    outcome,
                };
                (DecisionOutcome::Comparison(comparison), confidence)
            }
            DecisionKind::Score => {
                let (min, max) = self.config.score_range;
                let unit = self.uniform(digest, 4);
                let score = Score::new(min + (max - min) * unit, min, max);
                let confidence =
                    Confidence::new(0.5 + unit * 0.5).expect("derived confidence is in range");
                (DecisionOutcome::Score(score), confidence)
            }
            // Kinds that would need to fabricate values of `T` (estimate, prediction,
            // classification labels) are advertised as unsupported unless a caller opts in
            // via `ReferenceConfig::supported_kinds` — and even then, `decide` cannot invent
            // payloads, so they stay unsupported here by construction.
            DecisionKind::Estimate | DecisionKind::Prediction | DecisionKind::Classification => {
                return Err(BackendError::UnsupportedRequest);
            }
            _ => return Err(BackendError::UnsupportedRequest),
        };

        let mut decision = Decision::new(outcome, confidence);
        if let Some(abstention) = self.requirement_met(request, decision.confidence) {
            decision = abstention;
        }

        Ok(IntelligenceResponse::new(decision, self.metadata(digest)))
    }

    fn start(&mut self) -> Result<(), BackendError> {
        self.health = Health::Ready;
        Ok(())
    }

    fn shutdown(&mut self) {
        self.health = Health::Unavailable {
            reason: "shut down".to_owned(),
        };
    }
}

fn kind_tag(kind: DecisionKind) -> u8 {
    match kind {
        DecisionKind::Binary => 0,
        DecisionKind::Choice => 1,
        DecisionKind::Ranking => 2,
        DecisionKind::Score => 3,
        DecisionKind::Estimate => 4,
        DecisionKind::Classification => 5,
        DecisionKind::Prediction => 6,
        DecisionKind::Comparison => 7,
        _ => u8::MAX,
    }
}

/// A tiny FNV-1a digest local to the reference backend, so it stays dependency-free and
/// self-contained (the cache crate has its own, with the same well-specified constants).
struct Digest(u64);

impl Digest {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn write_bool(&mut self, value: bool) {
        self.write(&[u8::from(value)]);
    }

    fn write_u8(&mut self, value: u8) {
        self.write(&[value]);
    }

    fn write_u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }

    fn write_len(&mut self, len: usize) {
        self.write_u64(len as u64);
    }

    fn write_str(&mut self, value: &str) {
        self.write_len(value.len());
        self.write(value.as_bytes());
    }

    fn write_value(&mut self, value: &Value) {
        match value {
            Value::Null => self.write_u8(0),
            Value::Bool(b) => {
                self.write_u8(1);
                self.write_bool(*b);
            }
            Value::Number(n) => {
                self.write_u8(2);
                self.write_u64(n.to_bits());
            }
            Value::Text(text) => {
                self.write_u8(3);
                self.write_str(text);
            }
            Value::List(items) => {
                self.write_u8(4);
                self.write_len(items.len());
                for item in items {
                    self.write_value(item);
                }
            }
            // Field order is insignificant for identity: sort keys before writing.
            Value::Fields(fields) => {
                self.write_u8(5);
                let mut keys: Vec<&String> = fields.iter().map(|(key, _)| key).collect();
                keys.sort();
                self.write_len(keys.len());
                for key in keys {
                    let value = &fields
                        .iter()
                        .find(|(name, _)| name == key)
                        .expect("key came from the same list")
                        .1;
                    self.write_str(key);
                    self.write_value(value);
                }
            }
            _ => self.write_u8(u8::MAX),
        }
    }

    fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{Abstention, Candidate, DecisionKind as Kind, StructuredInput};

    fn request_for(kind: Kind, candidates: Vec<Candidate<String>>) -> IntelligenceRequest<String> {
        let mut request = IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                ("subject".into(), Value::Text("job-17".into())),
                ("priority".into(), Value::Number(3.0)),
            ])),
            kind,
        )
        .with_candidates(candidates);
        request.context = Some("dispatch scenario".into());
        request
    }

    fn named(values: &[&str]) -> Vec<Candidate<String>> {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| Candidate::with_id(format!("c{index}"), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn same_request_same_answer_across_kinds() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        for (kind, candidates) in [
            (Kind::Binary, vec![]),
            (Kind::Score, vec![]),
            (Kind::Choice, named(&["a", "b", "c"])),
            (Kind::Ranking, named(&["a", "b", "c"])),
            (Kind::Comparison, named(&["a", "b"])),
        ] {
            let request = request_for(kind, candidates);
            let first = backend.decide(&request).expect("answers");
            let second = backend.decide(&request).expect("answers");
            assert_eq!(first, second, "kind {kind:?} must be deterministic");
            assert!(!first.decision.is_abstention());
        }
    }

    #[test]
    fn different_content_changes_the_answer() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let a = request_for(Kind::Score, vec![]);
        let mut b = request_for(Kind::Score, vec![]);
        b.input = StructuredInput::new(Value::Fields(vec![
            ("subject".into(), Value::Text("job-18".into())),
            ("priority".into(), Value::Number(3.0)),
        ]));
        assert_ne!(backend.decide(&a).unwrap(), backend.decide(&b).unwrap());
    }

    #[test]
    fn field_order_does_not_change_the_answer() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let a: IntelligenceRequest<String> = IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                ("x".into(), Value::Number(1.0)),
                ("y".into(), Value::Number(2.0)),
            ])),
            Kind::Score,
        );
        let b: IntelligenceRequest<String> = IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                ("y".into(), Value::Number(2.0)),
                ("x".into(), Value::Number(1.0)),
            ])),
            Kind::Score,
        );
        assert_eq!(backend.decide(&a).unwrap(), backend.decide(&b).unwrap());
    }

    #[test]
    fn confidence_requirement_triggers_abstention() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let mut request = request_for(Kind::Binary, vec![]);
        request.confidence = Some(ConfidenceRequirement::at_least(Confidence::CERTAIN));
        let response = backend.decide(&request).expect("abstention is a value");
        assert!(response.decision.is_abstention());
        assert_eq!(response.decision.confidence, Confidence::NONE);
        assert!(
            matches!(
                response.decision.outcome,
                DecisionOutcome::Abstain(Abstention {
                    reason: AbstentionReason::InsufficientConfidence,
                })
            ),
            "abstention reason must be insufficient confidence"
        );
    }

    #[test]
    fn unsupported_kinds_error_and_malformed_requests_error() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let estimate = request_for(Kind::Estimate, vec![]);
        assert!(matches!(
            backend.decide(&estimate),
            Err(BackendError::UnsupportedRequest)
        ));

        let empty_ranking = request_for(Kind::Ranking, vec![]);
        assert!(matches!(
            backend.decide(&empty_ranking),
            Err(BackendError::MalformedRequest { .. })
        ));

        let one_sided = request_for(Kind::Comparison, named(&["a"]));
        assert!(matches!(
            backend.decide(&one_sided),
            Err(BackendError::MalformedRequest { .. })
        ));

        // An empty candidate set is malformed for every candidate-ranging kind; it must be
        // an error, never a panic (spec §31).
        let empty_choice = request_for(Kind::Choice, vec![]);
        assert!(matches!(
            backend.decide(&empty_choice),
            Err(BackendError::MalformedRequest { .. })
        ));
    }

    #[test]
    fn choice_distribution_sums_to_one_and_ranks_every_candidate() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let request = request_for(Kind::Choice, named(&["a", "b", "c", "d"]));
        let response = backend.decide(&request).expect("answers");
        let DecisionOutcome::Choice(choice) = &response.decision.outcome else {
            panic!("expected a choice");
        };
        let total: f64 = choice.distribution.iter().map(|(_, p)| p.value()).sum();
        assert!(
            (total - 1.0).abs() < 1e-9,
            "distribution sums to 1, got {total}"
        );
        assert_eq!(choice.distribution.len(), 4);
        assert!(
            choice
                .distribution
                .iter()
                .any(|(candidate, _)| *candidate == choice.chosen)
        );
    }

    #[test]
    fn score_answers_respect_the_configured_range() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let request = request_for(Kind::Score, vec![]);
        for _ in 0..8 {
            let response = backend.decide(&request).expect("answers");
            let DecisionOutcome::Score(score) = &response.decision.outcome else {
                panic!("expected a score");
            };
            assert!((0.0..=100.0).contains(&score.value));
            assert_eq!((score.min, score.max), (0.0, 100.0));
        }
    }

    #[test]
    fn lifecycle_controls_health() {
        let mut backend = ReferenceBackend::new(ReferenceConfig::default());
        IntelligenceBackend::<()>::shutdown(&mut backend);
        assert!(!backend.health().is_serving());
        let request = request_for(Kind::Binary, vec![]);
        assert!(matches!(
            backend.decide(&request),
            Err(BackendError::Unavailable { .. })
        ));
        IntelligenceBackend::<()>::start(&mut backend).expect("restart");
        assert!(backend.health().is_serving());
        assert!(backend.decide(&request).is_ok());

        backend.set_health(Health::Degraded {
            reason: "thermal".into(),
        });
        assert!(backend.decide(&request).is_ok(), "degraded still serves");
    }

    #[test]
    fn config_driven_construction_and_validation() {
        let config = BackendConfig::new()
            .with_param("id", Value::Text("edge-scorer".into()))
            .with_param("score_min", Value::Number(-1.0))
            .with_param("score_max", Value::Number(1.0));
        let backend = ReferenceBackend::new(ReferenceConfig::from_backend_config(&config).unwrap());
        assert_eq!(backend.id().0, "edge-scorer");

        let broken = BackendConfig::new()
            .with_param("score_min", Value::Number(5.0))
            .with_param("score_max", Value::Number(-5.0));
        assert!(ReferenceConfig::from_backend_config(&broken).is_err());

        let mistyped = BackendConfig::new().with_param("id", Value::Number(1.0));
        assert!(ReferenceConfig::from_backend_config(&mistyped).is_err());
    }
}
