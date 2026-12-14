//! End-to-end verification tests (todo.md Phase 16): replay verification against a
//! deterministic backend, divergence detection, proof issue/verify with tamper detection,
//! and boundary enforcement.

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_cache::CanonicalRequest;
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Candidate, Confidence, Decision, DecisionKind,
    DecisionOutcome, IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata,
    StructuredInput, Value,
};
use tpt_intellect_verify::{
    ReproducibleExecution, VerificationBoundary, VerificationFailure, digest_decision, issue_proof,
    verify_by_replay,
};

/// A deterministic reference backend: the honest case.
#[derive(Debug)]
struct Deterministic {
    id: BackendId,
}

impl Deterministic {
    fn new() -> Self {
        Self {
            id: BackendId::new("reference"),
        }
    }
}

impl BackendInfo for Deterministic {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("reference"))
                .supporting(DecisionKind::Binary)
                .supporting(DecisionKind::Choice)
                .running_locally()
                .with_tags(["deterministic", "offline"])
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Value> for Deterministic {
    fn decide(
        &self,
        request: &IntelligenceRequest<Value>,
    ) -> Result<IntelligenceResponse<Value>, BackendError> {
        let outcome = match request.question {
            DecisionKind::Choice => {
                DecisionOutcome::Choice(tpt_intellect_core::CategoricalChoice {
                    chosen: request.candidates[0].value.clone(),
                    distribution: vec![
                        (
                            request.candidates[0].value.clone(),
                            Probability::new(0.7).unwrap(),
                        ),
                        (
                            request.candidates[1].value.clone(),
                            Probability::new(0.3).unwrap(),
                        ),
                    ],
                })
            }
            _ => DecisionOutcome::Binary(BinaryDecision {
                outcome: BinaryOutcome::True,
                probability: Probability::new(0.9).unwrap(),
            }),
        };
        Ok(IntelligenceResponse::new(
            Decision::new(outcome, Confidence::new(0.85).unwrap()),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

/// A backend that answers differently on every call — the dishonest case.
#[derive(Debug)]
struct ShiftingBackend {
    id: BackendId,
    call: std::sync::atomic::AtomicU64,
    /// Declares itself deterministic: the boundary lies, the verifier must catch it.
    lies_about_determinism: bool,
}

impl ShiftingBackend {
    fn lying() -> Self {
        Self {
            id: BackendId::new("shifter"),
            call: std::sync::atomic::AtomicU64::new(0),
            lies_about_determinism: true,
        }
    }
}

impl BackendInfo for ShiftingBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            let mut caps = BackendCapabilities::new(BackendId::new("shifter"))
                .supporting(DecisionKind::Binary);
            if self.lies_about_determinism {
                caps = caps.with_tags(["deterministic"]);
            }
            caps
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Value> for ShiftingBackend {
    fn decide(
        &self,
        _request: &IntelligenceRequest<Value>,
    ) -> Result<IntelligenceResponse<Value>, BackendError> {
        let call = self.call.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let outcome = if call % 2 == 0 {
            BinaryOutcome::True
        } else {
            BinaryOutcome::False
        };
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::<Value>::Binary(BinaryDecision {
                    outcome,
                    probability: Probability::new(0.9).unwrap(),
                }),
                Confidence::new(0.9).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn choice_request() -> IntelligenceRequest<Value> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Text("screening".into())),
        DecisionKind::Choice,
    )
    .with_candidates(vec![
        Candidate::with_id("a", Value::Text("alice".into())),
        Candidate::with_id("b", Value::Text("bob".into())),
    ])
}

#[test]
fn replay_verification_passes_for_a_deterministic_backend() {
    let backend = Deterministic::new();
    let request = choice_request();
    let claimed = backend.decide(&request).unwrap();

    let boundary = VerificationBoundary::for_capabilities(backend.capabilities()).unwrap();
    let report = verify_by_replay(&backend, &request, &claimed, &boundary, 2)
        .expect("verification runs inside the boundary");

    assert!(report.is_verified());
    assert!(report.decision_matched);
    assert!(report.digest_matched);
    assert_eq!(report.replays, 2);
}

#[test]
fn reproduction_detects_a_shifting_backend() {
    let shifter: &'static ShiftingBackend = Box::leak(Box::new(ShiftingBackend::lying()));
    let request = IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary);
    let reproduction = shifter.reproduce(&request, 3).expect("runs");
    assert!(
        !reproduction.identical,
        "a backend that alternates answers must fail reproduction"
    );
}

#[test]
fn proof_issue_and_verify_round_trip() {
    let backend = Deterministic::new();
    let request = choice_request();
    let claimed = backend.decide(&request).unwrap();

    let proof = issue_proof::<Value>(&backend, &request, &claimed, Some(424_242))
        .expect("boundary present");
    assert_eq!(proof.scheme, tpt_intellect_verify::REPLAY_SCHEME);
    assert_ne!(proof.decision_digest, 0);
    assert_ne!(proof.attestation_digest(), 0);

    // Honest verification passes.
    let canonical = CanonicalRequest::from_request(&request);
    proof
        .verify(
            &BackendId::new("reference"),
            &canonical,
            &claimed.decision,
            Some(424_242),
        )
        .expect("honest claim verifies");

    // Tampering with the decision breaks the proof.
    let mut tampered = claimed.clone();
    if let DecisionOutcome::Choice(choice) = &mut tampered.decision.outcome {
        choice.chosen = Value::Text("bob".into());
    }
    let error = proof
        .verify(
            &BackendId::new("reference"),
            &canonical,
            &tampered.decision,
            Some(424_242),
        )
        .expect_err("tampered decision rejected");
    assert!(error.to_string().contains("decision digest mismatch"));

    // Tampering with the provenance breaks the proof.
    let error = proof
        .verify(
            &BackendId::new("reference"),
            &canonical,
            &claimed.decision,
            Some(1),
        )
        .expect_err("tampered provenance rejected");
    assert!(error.to_string().contains("provenance digest mismatch"));

    // The wrong backend cannot claim the proof.
    let error = proof
        .verify(
            &BackendId::new("impostor"),
            &canonical,
            &claimed.decision,
            Some(424_242),
        )
        .expect_err("impostor rejected");
    assert!(error.to_string().contains("issued by"));
}

#[test]
fn proofs_require_a_boundary_and_reject_outside_it() {
    let shifter: &'static ShiftingBackend = Box::leak(Box::new(ShiftingBackend {
        id: BackendId::new("shifter"),
        call: std::sync::atomic::AtomicU64::new(0),
        lies_about_determinism: false, // honest about being non-deterministic
    }));
    let request = IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary);
    let claimed = shifter.decide(&request).unwrap();

    let error = issue_proof(shifter, &request, &claimed, None).expect_err("no boundary, no proof");
    assert!(matches!(error, BackendError::UnsupportedRequest));

    // Replay verification refuses to run outside the boundary, by declaration.
    let boundary = VerificationBoundary::for_capabilities(shifter.capabilities());
    assert!(boundary.is_none());
    let result = verify_by_replay(
        shifter,
        &request,
        &claimed,
        &VerificationBoundary {
            scheme: tpt_intellect_verify::REPLAY_SCHEME,
            deterministic: false,
            local: false,
        },
        2,
    );
    assert!(matches!(result, Err(VerificationFailure::OutsideBoundary)));
}

#[test]
fn decision_digests_distinguish_every_field() {
    let binary = |probability: f64, outcome: BinaryOutcome| {
        Decision::new(
            DecisionOutcome::<()>::Binary(BinaryDecision {
                outcome,
                probability: Probability::new(probability).unwrap(),
            }),
            Confidence::new(0.9).unwrap(),
        )
    };

    let base = binary(0.9, BinaryOutcome::True);
    let flipped = binary(0.9, BinaryOutcome::False);
    let rescored = binary(0.8, BinaryOutcome::True);
    let identical = binary(0.9, BinaryOutcome::True);

    assert_eq!(digest_decision(&base), digest_decision(&identical));
    assert_ne!(digest_decision(&base), digest_decision(&flipped));
    assert_ne!(digest_decision(&base), digest_decision(&rescored));

    // Confidence participates: same outcome, different trust.
    let mut lower_confidence = base.clone();
    lower_confidence.confidence = Confidence::new(0.5).unwrap();
    assert_ne!(digest_decision(&base), digest_decision(&lower_confidence));
}
