//! Integration tests: the specialist lifecycle as an external caller would drive it —
//! deploy with metadata, evaluate against ground truth, gate on calibration and accuracy,
//! stamp provenance into every answer, and serve as the cheap rung of a cascade.

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, BackendSelector, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_policy::{Cascade, CheapestSufficientSelector, ConfidencePolicy};
use tpt_intellect_specialist::{
    AcceptanceCriteria, CalibrationInfo, CalibrationMethod, CalibrationRequirements,
    DeploymentDecision, EvalCase, EvaluationSet, ModelLineage, SpecialistMetadata, SpecialistModel,
};

/// A simulated distilled specialist: deterministic binary answers whose accuracy and
/// confidence behaviour are configurable — the artefact a distiller would hand over.
#[derive(Debug)]
struct DistilledModel {
    accuracy_pct: u64,
    confidence: f64,
}

impl DistilledModel {
    fn hash(&self, input: &str) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325;
        for byte in input.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

impl BackendInfo for DistilledModel {
    fn id(&self) -> &BackendId {
        static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
        ID.get_or_init(|| BackendId::new("distilled"))
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("distilled")).supporting(DecisionKind::Binary)
        })
    }
    fn health(&self) -> Health {
        tpt_intellect_backend::Health::Ready
    }
}

impl IntelligenceBackend<String> for DistilledModel {
    fn decide(
        &self,
        request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        let input = match &request.input.value {
            Value::Text(text) => text.as_str(),
            _ => "",
        };
        if input.is_empty() {
            return Err(BackendError::MalformedRequest {
                reason: "empty input".into(),
            });
        }
        let truth = self.hash(input) % 2 == 0;
        let flips = self.hash(input) / 2 % 100 >= self.accuracy_pct;
        let answer = truth != flips;
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if answer {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::new(self.confidence).unwrap(),
                }),
                Confidence::new(self.confidence).unwrap(),
            ),
            ResultMetadata::from_backend(BackendId::new("distilled")),
        ))
    }
}

fn metadata(accuracy: f64, cases: usize) -> SpecialistMetadata {
    SpecialistMetadata {
        domain: "fraud-screening".to_owned(),
        lineage: ModelLineage {
            version: "1.0.0".to_owned(),
            teacher: Some("fraud-teacher-v7".to_owned()),
            distillation_method: "logit-distillation".to_owned(),
            dataset_snapshot: "transactions-2026-08".to_owned(),
        },
        calibration: CalibrationInfo {
            method: CalibrationMethod::PostHoc,
            expected_accuracy: Probability::new(accuracy).unwrap(),
            evaluated_on: cases,
        },
    }
}

fn capabilities() -> BackendCapabilities {
    BackendCapabilities::new(BackendId::new("fraud-specialist"))
        .supporting(DecisionKind::Binary)
        .running_locally()
        .with_costs(0.0, 0.0)
        .with_tags(["specialist", "fraud"])
}

fn evaluation_set(size: usize) -> EvaluationSet<String> {
    let cases: Vec<_> = (0..size)
        .map(|index| {
            let input = format!("txn-{index:05}");
            // Ground truth derived the same way the model derives its base answer: the
            // model's flips decide whether the expectation is inverted.
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for byte in input.bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            let truth = hash % 2 == 0;
            EvalCase::new(
                IntelligenceRequest::<String>::new(
                    StructuredInput::new(Value::Text(input)),
                    DecisionKind::Binary,
                ),
                truth,
                Confidence::new(0.8).unwrap(),
            )
        })
        .collect();
    EvaluationSet::from_cases(cases)
}

#[test]
fn a_well_behaved_specialist_is_deployed_end_to_end() {
    // 96%-accurate model declaring 94%: inside the five-point declared tolerance, and its
    // constant 0.9 confidence is roughly honest.
    let model = DistilledModel {
        accuracy_pct: 96,
        confidence: 0.9,
    };
    let specialist = SpecialistModel::<String, _>::deploy(
        "fraud-specialist",
        metadata(0.94, 4_096),
        capabilities(),
        |request: &IntelligenceRequest<String>| model.decide(request),
    )
    .expect("complete metadata deploys");

    let criteria = AcceptanceCriteria::new(0.90, 0.10, CalibrationRequirements::new(0.05, 0.15));
    let decision = criteria
        .decide(&specialist, 0.94, &evaluation_set(512))
        .expect("evaluation runs");
    assert_eq!(decision, DeploymentDecision::Approved);

    // Provenance: every answer names its artefact.
    let request = IntelligenceRequest::new(
        StructuredInput::new(Value::Text("txn-00001".to_owned())),
        DecisionKind::Binary,
    );
    let response = specialist.decide(&request).unwrap();
    let diagnostics = response.metadata.diagnostics.as_deref().unwrap();
    assert!(diagnostics.contains("specialist fraud-specialist@1.0.0"));
    assert!(diagnostics.contains("teacher=fraud-teacher-v7"));
}

#[test]
fn an_overclaiming_specialist_is_rejected_with_reasons() {
    // 70%-accurate model declaring 94%: fails accuracy AND declared error.
    let model = DistilledModel {
        accuracy_pct: 70,
        confidence: 0.9,
    };
    let specialist = SpecialistModel::<String, _>::deploy(
        "fraud-specialist",
        metadata(0.94, 4_096),
        capabilities(),
        |request: &IntelligenceRequest<String>| model.decide(request),
    )
    .unwrap();

    let criteria = AcceptanceCriteria::default();
    let decision = criteria
        .decide(&specialist, 0.94, &evaluation_set(512))
        .unwrap();
    let DeploymentDecision::Rejected { reasons } = decision else {
        panic!("an overclaiming specialist must be rejected");
    };
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("accuracy") && reason.contains("below")),
        "reasons: {reasons:?}"
    );
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("calibration out of tolerance")),
        "reasons: {reasons:?}"
    );
}

#[test]
fn the_specialist_serves_as_the_cheap_rung_of_a_cascade() {
    // A strong but expensive rung answers everything the specialist cannot.
    struct StrongRung;
    impl BackendInfo for StrongRung {
        fn id(&self) -> &BackendId {
            static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
            ID.get_or_init(|| BackendId::new("strong-rung"))
        }
        fn capabilities(&self) -> &BackendCapabilities {
            static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
            CAPS.get_or_init(|| {
                BackendCapabilities::new(BackendId::new("strong-rung"))
                    .supporting(DecisionKind::Binary)
                    .with_costs(5.0, 5.0)
            })
        }
        fn health(&self) -> tpt_intellect_backend::Health {
            tpt_intellect_backend::Health::Ready
        }
    }
    impl IntelligenceBackend<String> for StrongRung {
        fn decide(
            &self,
            _request: &IntelligenceRequest<String>,
        ) -> Result<IntelligenceResponse<String>, BackendError> {
            Ok(IntelligenceResponse::new(
                Decision::new(
                    DecisionOutcome::Binary(BinaryDecision {
                        outcome: BinaryOutcome::True,
                        probability: Probability::new(0.99).unwrap(),
                    }),
                    Confidence::new(0.99).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new("strong-rung")),
            ))
        }
    }

    // The specialist declares 0.8 confidence; the policy demands 0.95, so every case the
    // specialist answers escalates to the strong rung.
    let model = DistilledModel {
        accuracy_pct: 96,
        confidence: 0.8,
    };
    let specialist = SpecialistModel::<String, _>::deploy(
        "fraud-specialist",
        metadata(0.94, 4_096),
        capabilities(),
        |request: &IntelligenceRequest<String>| model.decide(request),
    )
    .unwrap();
    let strong = StrongRung;
    let ladder: Vec<Box<dyn IntelligenceBackend<String>>> =
        vec![Box::new(specialist), Box::new(strong)];

    // Routing prefers the free specialist first.
    let request = IntelligenceRequest::new(
        StructuredInput::new(Value::Text("txn-00042".to_owned())),
        DecisionKind::Binary,
    );
    let selector = CheapestSufficientSelector;
    let ladder_view = &ladder;
    let chosen = selector.eligible(ladder_view, &request);
    assert_eq!(
        chosen.first().map(|backend| backend.id().0.as_str()),
        Some("fraud-specialist")
    );

    // The cascade escalates off the specialist to the confident rung.
    let policy = ConfidencePolicy::finalize_at(Confidence::new(0.95).unwrap());
    let cascade = Cascade::over(ladder_view, &policy);
    let outcome = cascade.run(&request);
    assert_eq!(
        outcome.response().unwrap().metadata.backend.0,
        "strong-rung"
    );
    assert_eq!(outcome.backend_calls(), 2);
}
