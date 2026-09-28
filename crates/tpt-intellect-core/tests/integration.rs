//! Integration tests exercising the public API as an external caller would.

use tpt_intellect_core::response::BackendId;
use tpt_intellect_core::{
    BinaryDecision, BinaryOutcome, Candidate, Confidence, ConfidenceRequirement, Decision,
    DecisionKind, DecisionOutcome, IntelligenceRequest, IntelligenceResponse, Probability,
    ResultMetadata, StructuredInput, Value,
};

#[test]
fn full_request_response_round_trip() {
    let request: IntelligenceRequest<()> = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "temperature".into(),
            Value::Number(21.5),
        )])),
        DecisionKind::Binary,
    )
    .with_confidence(ConfidenceRequirement::at_least(
        Confidence::new(0.9).unwrap(),
    ));

    assert_eq!(request.question, DecisionKind::Binary);
    assert!(
        request
            .confidence
            .unwrap()
            .is_satisfied_by(Confidence::CERTAIN)
    );

    let decision: Decision<()> = Decision::new(
        DecisionOutcome::Binary(BinaryDecision {
            outcome: BinaryOutcome::True,
            probability: Probability::ONE,
        }),
        Confidence::CERTAIN,
    );
    let response = IntelligenceResponse::new(
        decision,
        ResultMetadata::from_backend(BackendId::new("mock")),
    );

    assert!(!response.decision.is_abstention());
    assert_eq!(response.metadata.backend.0, "mock");
}

#[test]
fn candidates_carry_optional_identifiers() {
    let candidates = [Candidate::new("a"), Candidate::with_id("second", "b")];
    assert!(candidates[0].id.is_none());
    assert_eq!(candidates[1].id.as_deref(), Some("second"));
}
