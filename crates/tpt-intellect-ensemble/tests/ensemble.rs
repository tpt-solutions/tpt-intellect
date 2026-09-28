//! Integration tests for ensembles, exercised as an external caller would — including the
//! accuracy-versus-members quality property (todo.md Phase 8, "benchmark ensemble latency
//! and quality": latency lives in `benches/ensemble.rs`, quality here).

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_ensemble::{
    ConfidenceWeightedAveraging, Ensemble, EnsembleMember, ProbabilityAveraging, QuorumPolicy,
    WeightedVoting,
};

/// The FNV-1a digest of `input` seeded with `seed` — deterministic pseudo-randomness for
/// the simulated members, no timing or external state.
fn seeded_hash(input: &str, seed: u64) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325 ^ seed;
    for byte in input.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The ground truth: a fixed function of the input alone.
fn ground_truth(input: &str) -> bool {
    seeded_hash(input, 0) % 2 == 0
}

/// A simulated member: deterministic binary answers with a controlled accuracy against
/// [`ground_truth`]. Different `salt`s produce different, reproducible error patterns —
/// exactly the diversity ensembles need.
#[derive(Debug)]
struct SimMember {
    id: BackendId,
    salt: u64,
    accuracy_pct: u64,
}

impl SimMember {
    fn new(name: &str, salt: u64, accuracy_pct: u64) -> Self {
        Self {
            id: BackendId::new(name),
            salt,
            accuracy_pct,
        }
    }

    fn answer(&self, input: &str) -> bool {
        let truth = ground_truth(input);
        let flips = seeded_hash(input, self.salt) % 100 >= self.accuracy_pct;
        truth != flips
    }
}

impl BackendInfo for SimMember {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("sim"))
                .supporting(DecisionKind::Binary)
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl<T> IntelligenceBackend<T> for SimMember {
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        let input = match &request.input.value {
            Value::Text(text) => text.as_str(),
            _ => "",
        };
        let answer = self.answer(input);
        let reliability = f64::from(self.accuracy_pct as u8) / 100.0;
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if answer {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::new(reliability).unwrap(),
                }),
                Confidence::new(reliability).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn request(input: &str) -> IntelligenceRequest<Value> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Text(input.to_owned())),
        DecisionKind::Binary,
    )
}

fn binary_answer(response: &IntelligenceResponse<Value>) -> bool {
    match &response.decision.outcome {
        DecisionOutcome::Binary(binary) => binary.outcome == BinaryOutcome::True,
        _ => false,
    }
}

#[test]
fn ensemble_answers_as_a_backend_with_combined_metadata() {
    let members = [SimMember::new("m1", 1, 90), SimMember::new("m2", 2, 90)];
    let member_refs: Vec<EnsembleMember<Value>> = members
        .iter()
        .map(|member| EnsembleMember::new(member))
        .collect();
    let strategy = WeightedVoting;
    let ensemble = Ensemble::new("panel", member_refs, &strategy);

    let response = ensemble
        .decide(&request("anything"))
        .expect("ensemble answers");
    assert_eq!(response.metadata.backend.0, "panel");
    assert!(
        response
            .metadata
            .diagnostics
            .as_deref()
            .is_some_and(|diagnostics| diagnostics.starts_with("ensemble [m1=")),
        "diagnostics name the members and their confidences"
    );
    assert!(matches!(
        response.decision.outcome,
        DecisionOutcome::Binary(BinaryDecision { .. })
    ));
}

#[test]
fn capabilities_are_the_intersection_and_costs_sum() {
    // Both members only support Binary, so the ensemble supports only Binary.
    let members = [SimMember::new("m1", 1, 90), SimMember::new("m2", 2, 90)];
    let member_refs: Vec<EnsembleMember<Value>> = members
        .iter()
        .map(|member| EnsembleMember::new(member))
        .collect();
    let strategy = WeightedVoting;
    let ensemble = Ensemble::new("panel", member_refs, &strategy);

    assert!(ensemble.capabilities().supports(DecisionKind::Binary));
    assert!(!ensemble.capabilities().supports(DecisionKind::Ranking));
    assert!(
        (ensemble.capabilities().cost_units - 0.0).abs() < 1e-12,
        "both members are free"
    );
}

#[test]
fn quorum_gates_unrepresentative_combinations() {
    struct AlwaysFails;
    impl BackendInfo for AlwaysFails {
        fn id(&self) -> &BackendId {
            static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
            ID.get_or_init(|| BackendId::new("failing"))
        }
        fn capabilities(&self) -> &BackendCapabilities {
            static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
            CAPS.get_or_init(|| {
                BackendCapabilities::new(BackendId::new("failing")).supporting(DecisionKind::Binary)
            })
        }
        fn health(&self) -> Health {
            Health::Ready
        }
    }
    impl<T> IntelligenceBackend<T> for AlwaysFails {
        fn decide(
            &self,
            _request: &IntelligenceRequest<T>,
        ) -> Result<IntelligenceResponse<T>, BackendError> {
            Err(BackendError::ExecutionFailed {
                reason: "scripted".into(),
            })
        }
    }

    let failing = AlwaysFails;
    let member = EnsembleMember::new(&failing);
    let strategy = WeightedVoting;
    let ensemble =
        Ensemble::new("panel", vec![member], &strategy).with_quorum(QuorumPolicy::at_least(1));

    let error = ensemble
        .decide(&request("anything"))
        .expect_err("quorum failure");
    assert!(
        error.to_string().contains("quorum not met"),
        "quorum failure is an execution error: {error}"
    );
}

/// The quality property: weighted voting over diverse 75/80/85%-accurate members classifies
/// measurably better than the average member — and at least as well as the best member —
/// on a deterministic 500-input workload (todo.md Phase 8, ensemble quality).
#[test]
fn voting_ensemble_outperforms_its_average_member() {
    let members = [
        SimMember::new("weak", 11, 75),
        SimMember::new("middle", 22, 80),
        SimMember::new("strong", 33, 85),
    ];
    let inputs: Vec<String> = (0..500).map(|index| format!("case-{index:04}")).collect();

    let accuracy = |answers: &[bool]| -> f64 {
        let correct = answers
            .iter()
            .zip(&inputs)
            .filter(|(answer, input)| **answer == ground_truth(input))
            .count();
        f64::from(correct as u32) / answers.len() as f64
    };

    let member_accuracies: Vec<f64> = members
        .iter()
        .map(|member| {
            let answers: Vec<bool> = inputs.iter().map(|input| member.answer(input)).collect();
            accuracy(&answers)
        })
        .collect();

    let member_refs: Vec<EnsembleMember<Value>> = members
        .iter()
        .map(|member| EnsembleMember::new(member))
        .collect();
    let strategy = WeightedVoting;
    let ensemble = Ensemble::new("panel", member_refs, &strategy);
    let ensemble_answers: Vec<bool> = inputs
        .iter()
        .map(|input| binary_answer(&ensemble.decide(&request(input)).expect("answers")))
        .collect();
    let ensemble_accuracy = accuracy(&ensemble_answers);

    let average_member = member_accuracies.iter().sum::<f64>() / member_accuracies.len() as f64;
    let best_member = member_accuracies
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);

    assert!(
        ensemble_accuracy > average_member,
        "ensemble {ensemble_accuracy:.3} must beat the average member {average_member:.3}"
    );
    assert!(
        ensemble_accuracy >= best_member,
        "ensemble {ensemble_accuracy:.3} should match or beat the best member {best_member:.3}"
    );
}

#[test]
fn averaging_and_confidence_weighting_both_answer() {
    let members = [SimMember::new("m1", 1, 90), SimMember::new("m2", 2, 80)];
    let member_refs: Vec<EnsembleMember<Value>> = members
        .iter()
        .map(|member| EnsembleMember::new(member))
        .collect();
    let averaging = ProbabilityAveraging;
    let averaging_ensemble = Ensemble::new("avg", member_refs.clone(), &averaging);
    let confidence_weighted = ConfidenceWeightedAveraging;
    let weighted_ensemble = Ensemble::new("weighted", member_refs, &confidence_weighted);

    let averaged = averaging_ensemble.decide(&request("sample")).unwrap();
    let weighted = weighted_ensemble.decide(&request("sample")).unwrap();
    assert!(matches!(
        averaged.decision.outcome,
        DecisionOutcome::Binary(BinaryDecision { .. })
    ));
    assert!(matches!(
        weighted.decision.outcome,
        DecisionOutcome::Binary(BinaryDecision { .. })
    ));
}

#[test]
fn nested_ensembles_are_backends_too() {
    let inner_members = [SimMember::new("i1", 5, 85), SimMember::new("i2", 6, 85)];
    let inner_strategy = WeightedVoting;
    let inner_refs: Vec<EnsembleMember<Value>> = inner_members
        .iter()
        .map(|member| EnsembleMember::new(member))
        .collect();
    let inner = Ensemble::new("inner", inner_refs, &inner_strategy);

    let direct = SimMember::new("direct", 7, 90);
    let mut outer_list = vec![EnsembleMember::new(&direct)];
    outer_list.push(EnsembleMember::new(&inner).with_weight(2.0));
    let outer_strategy = WeightedVoting;
    let outer = Ensemble::new("outer", outer_list, &outer_strategy);

    let response = outer
        .decide(&request("nested"))
        .expect("nested ensemble answers");
    assert_eq!(response.metadata.backend.0, "outer");
}
