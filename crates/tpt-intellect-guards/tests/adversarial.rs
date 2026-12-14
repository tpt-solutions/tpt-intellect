//! Adversarial input tests (todo.md Phase 15): hostile payloads — non-finite numbers,
//! oversized inputs, pathological nesting, wrong-shaped requests, invented candidates —
//! must be rejected with typed errors, never panic, never reach a backend.

use std::sync::Arc;
use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Candidate, Confidence, Decision, DecisionKind,
    DecisionOutcome, IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata,
    StructuredInput, Value,
};
use tpt_intellect_guards::{Guarded, Limits, validate_response};

/// A well-behaved backend that records what actually reached it.
#[derive(Debug)]
struct Recorder {
    id: BackendId,
    received: std::sync::atomic::AtomicU64,
}

impl Recorder {
    fn new() -> Self {
        Self {
            id: BackendId::new("recorder"),
            received: std::sync::atomic::AtomicU64::new(0),
        }
    }

    fn received_count(&self) -> u64 {
        self.received.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl BackendInfo for Recorder {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("recorder"))
                .supporting(DecisionKind::Binary)
                .supporting(DecisionKind::Choice)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for Recorder {
    fn decide(
        &self,
        request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        self.received
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let outcome = match request.question {
            DecisionKind::Binary => DecisionOutcome::Binary(BinaryDecision {
                outcome: BinaryOutcome::True,
                probability: Probability::new(0.9).unwrap(),
            }),
            DecisionKind::Choice => {
                DecisionOutcome::Choice(tpt_intellect_core::CategoricalChoice {
                    chosen: request.candidates[0].value.clone(),
                    distribution: vec![(request.candidates[0].value.clone(), Probability::ONE)],
                })
            }
            _ => DecisionOutcome::Binary(BinaryDecision {
                outcome: BinaryOutcome::True,
                probability: Probability::new(0.9).unwrap(),
            }),
        };
        Ok(IntelligenceResponse::new(
            Decision::new(outcome, Confidence::new(0.9).unwrap()),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn guarded() -> (Guarded<String>, Arc<Recorder>) {
    let recorder = Arc::new(Recorder::new());
    let guarded = Guarded::new(
        Arc::clone(&(Arc::clone(&recorder) as Arc<dyn IntelligenceBackend<String>>)),
        Limits::new().with_max_input_bytes(1_024),
    );
    (guarded, recorder)
}

fn request(input: Value) -> IntelligenceRequest<String> {
    IntelligenceRequest::new(StructuredInput::new(input), DecisionKind::Binary)
}

#[test]
fn non_finite_numbers_are_rejected_before_the_backend() {
    let (guard, recorder) = guarded();

    for hostile in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let request = request(Value::Fields(vec![(
            "temperature".into(),
            Value::Number(hostile),
        )]));
        let error = guard.decide(&request).expect_err("non-finite rejected");
        assert!(
            error.to_string().contains("non-finite"),
            "typed rejection: {error}"
        );
    }
    assert_eq!(recorder.received_count(), 0, "nothing reached the backend");

    // Non-finite numbers hiding inside nested containers are found too.
    let nested = request(Value::Fields(vec![(
        "payload".into(),
        Value::List(vec![
            Value::Number(1.0),
            Value::Fields(vec![("deep".into(), Value::Number(f64::NAN))]),
        ]),
    )]));
    assert!(guard.decide(&nested).is_err());
    assert_eq!(recorder.received_count(), 0);
}

#[test]
fn oversized_and_over_deep_payloads_are_rejected() {
    let (guard, recorder) = guarded();

    let huge = request(Value::Text("x".repeat(4_096)));
    let error = guard.decide(&huge).expect_err("oversized rejected");
    assert!(error.to_string().contains("exceeds the limit"));

    let mut deep = Value::Null;
    for _ in 0..64 {
        deep = Value::List(vec![deep]);
    }
    let deep_request = request(deep);
    assert!(guard.decide(&deep_request).is_err(), "over-deep rejected");

    assert_eq!(recorder.received_count(), 0);
}

#[test]
fn oversized_candidate_and_evidence_counts_are_rejected() {
    let recorder = Arc::new(Recorder::new());
    let guard = Guarded::new(
        Arc::clone(&(Arc::clone(&recorder) as Arc<dyn IntelligenceBackend<String>>)),
        Limits::new()
            .with_max_candidates(1_000)
            .with_max_evidence(256),
    );

    let many_candidates =
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Choice)
            .with_candidates(
                (0..2_000)
                    .map(|index| Candidate::with_id(format!("c{index}"), format!("v{index}")))
                    .collect(),
            );
    let error = guard
        .decide(&many_candidates)
        .expect_err("over the candidate limit");
    assert!(error.to_string().contains("candidate count"));

    let mut many_evidence =
        IntelligenceRequest::<String>::new(StructuredInput::new(Value::Null), DecisionKind::Binary);
    many_evidence.evidence = (0..1_000)
        .map(|index| StructuredInput::new(Value::Number(f64::from(index as u32))))
        .collect();
    let error = guard
        .decide(&many_evidence)
        .expect_err("over the evidence limit");
    assert!(error.to_string().contains("evidence count"));

    assert_eq!(recorder.received_count(), 0, "nothing reached the backend");
}

#[test]
fn candidate_ranging_questions_require_candidates() {
    let (guard, _recorder) = guarded();
    let choice_without_candidates =
        IntelligenceRequest::<String>::new(StructuredInput::new(Value::Null), DecisionKind::Choice);
    let error = guard
        .decide(&choice_without_candidates)
        .expect_err("rejected");
    assert!(error.to_string().contains("requires candidates"));
}

#[test]
fn invented_candidates_are_rejected_on_output() {
    // A backend that answers with candidates the request never offered.
    struct InventingBackend;
    impl BackendInfo for InventingBackend {
        fn id(&self) -> &BackendId {
            static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
            ID.get_or_init(|| BackendId::new("inventor"))
        }
        fn capabilities(&self) -> &BackendCapabilities {
            static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
            CAPS.get_or_init(|| {
                BackendCapabilities::new(BackendId::new("inventor"))
                    .supporting(DecisionKind::Choice)
            })
        }
        fn health(&self) -> Health {
            Health::Ready
        }
    }
    impl IntelligenceBackend<String> for InventingBackend {
        fn decide(
            &self,
            _request: &IntelligenceRequest<String>,
        ) -> Result<IntelligenceResponse<String>, BackendError> {
            Ok(IntelligenceResponse::new(
                Decision::new(
                    DecisionOutcome::Choice(tpt_intellect_core::CategoricalChoice {
                        chosen: "phantom".to_owned(),
                        distribution: vec![("phantom".to_owned(), Probability::ONE)],
                    }),
                    Confidence::CERTAIN,
                ),
                ResultMetadata::from_backend(BackendId::new("inventor")),
            ))
        }
    }

    let guard = Guarded::new(
        Arc::new(InventingBackend) as Arc<dyn IntelligenceBackend<String>>,
        Limits::new(),
    );
    let honest_request =
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Choice)
            .with_candidates(vec![Candidate::new("real".to_owned())]);

    let error = guard
        .decide(&honest_request)
        .expect_err("invented candidates rejected");
    assert!(error.to_string().contains("never offered"));
}

#[test]
fn validate_response_rejects_kind_mismatches_and_bad_probabilities() {
    let request = request(Value::Null);

    // A score answer to a binary question.
    let wrong_kind = IntelligenceResponse::new(
        Decision::new(
            DecisionOutcome::Score(tpt_intellect_core::Score::new(0.5, 0.0, 1.0)),
            Confidence::new(0.5).unwrap(),
        ),
        ResultMetadata::from_backend(BackendId::new("x")),
    );
    assert!(validate_response(&request, &wrong_kind).is_err());

    // A valid binary answer passes.
    let valid = IntelligenceResponse::new(
        Decision::new(
            DecisionOutcome::Binary(BinaryDecision {
                outcome: BinaryOutcome::True,
                probability: Probability::new(0.9).unwrap(),
            }),
            Confidence::new(0.9).unwrap(),
        ),
        ResultMetadata::from_backend(BackendId::new("x")),
    );
    assert!(validate_response(&request, &valid).is_ok());

    // An explicit abstention always passes: it makes no claim.
    let abstaining = IntelligenceResponse::new(
        Decision::<String>::abstain(tpt_intellect_core::AbstentionReason::InsufficientInformation),
        ResultMetadata::from_backend(BackendId::new("x")),
    );
    assert!(validate_response(&request, &abstaining).is_ok());
}
