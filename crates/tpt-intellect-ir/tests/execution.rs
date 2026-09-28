//! End-to-end IR tests: validation, compilation to backend execution, the optimiser, and
//! serialisation.

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend, QualityTier,
};
use tpt_intellect_core::{
    BackendId, Confidence, Decision, DecisionKind, DecisionOutcome, IntelligenceRequest,
    IntelligenceResponse, Probability, ResultMetadata, Value,
};
use tpt_intellect_ir::{
    BackendRequirement, BackendResolver, Executor, IrCandidate, IrCandidateSet, IrConstraints,
    IrEvidence, IrPipeline, IrStep, optimize, validate,
};

/// A deterministic scoring backend for a fixed candidate domain.
#[derive(Debug)]
struct EdgeBackend {
    id: BackendId,
}

impl EdgeBackend {
    fn new(name: &str) -> Self {
        Self {
            id: BackendId::new(name),
        }
    }
}

impl BackendInfo for EdgeBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("edge"))
                .supporting_kinds([DecisionKind::Choice, DecisionKind::Binary])
                .running_locally()
                .with_tags(["deterministic", "edge"])
                .with_quality(QualityTier::Economy)
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Value> for EdgeBackend {
    fn decide(
        &self,
        request: &IntelligenceRequest<Value>,
    ) -> Result<IntelligenceResponse<Value>, BackendError> {
        // Deterministic choice: the first candidate wins with a decaying distribution.
        let Some(first) = request.candidates.first() else {
            return Err(BackendError::MalformedRequest {
                reason: "no candidates".into(),
            });
        };
        let count = request.candidates.len();
        let total: f64 = (1..=count as u64).map(|rank| 1.0 / rank as f64).sum();
        let distribution = request
            .candidates
            .iter()
            .enumerate()
            .map(|(index, candidate)| {
                (
                    candidate.value.clone(),
                    Probability::new((1.0 / (index as u64 + 1) as f64) / total).unwrap(),
                )
            })
            .collect();
        let _ = &first.id;
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Choice(tpt_intellect_core::CategoricalChoice {
                    chosen: request.candidates[0].value.clone(),
                    distribution,
                }),
                Confidence::new(0.85).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

/// A map-based resolver: the compilation target registry.
struct MapResolver {
    backends: Vec<Box<dyn IntelligenceBackend<Value>>>,
}

impl<'a> BackendResolver<'a> for &'a MapResolver {
    fn resolve(
        &self,
        requirement: &BackendRequirement,
    ) -> Option<&'a (dyn IntelligenceBackend<Value> + 'a)> {
        self.backends
            .iter()
            .map(|backend| backend.as_ref())
            .find(|backend| requirement.unsatisfied_reasons(*backend).is_empty())
    }
}

fn step_candidates(count: usize) -> IrCandidateSet {
    IrCandidateSet {
        candidates: (0..count)
            .map(|index| {
                IrCandidate::with_id(format!("c{index}"), Value::Text(format!("option-{index}")))
            })
            .collect(),
    }
}

fn pipeline_with_gate(gate_minimum: f64) -> IrPipeline {
    IrPipeline::new(
        "screening",
        vec![
            IrStep::Decide {
                id: "first-pass".to_owned(),
                question: DecisionKind::Choice,
                input: Value::Fields(vec![("scene".into(), Value::Text("street".into()))]),
                candidates: step_candidates(4),
                evidence: IrEvidence::default(),
                constraints: IrConstraints::default(),
                requirement: BackendRequirement::supports(DecisionKind::Choice)
                    .local_only()
                    .deterministic_only(),
                minimum_confidence: None,
            },
            IrStep::Reduce {
                id: "narrow".to_owned(),
                keep: 2,
            },
            IrStep::Decide {
                id: "final".to_owned(),
                question: DecisionKind::Choice,
                input: Value::Fields(vec![("scene".into(), Value::Text("street".into()))]),
                candidates: step_candidates(4),
                evidence: IrEvidence::default(),
                constraints: IrConstraints::default(),
                requirement: BackendRequirement::supports(DecisionKind::Choice)
                    .local_only()
                    .deterministic_only(),
                minimum_confidence: None,
            },
            IrStep::Gate {
                id: "accept".to_owned(),
                minimum_confidence: gate_minimum,
            },
        ],
    )
}

#[test]
fn a_screening_pipeline_validates_and_executes_to_a_decision() {
    let pipeline = pipeline_with_gate(0.5);
    assert!(validate(&pipeline).is_valid());

    let backends: Vec<Box<dyn IntelligenceBackend<Value>>> =
        vec![Box::new(EdgeBackend::new("edge"))];
    let resolver = MapResolver {
        backends: Vec::new(),
    };
    let _ = resolver; // placeholder; the real resolver borrows the vec below
    let registry = MapResolver { backends };
    let outcome = Executor::new()
        .execute(&pipeline, &registry.backends, &&registry)
        .expect("the pipeline executes");

    let tpt_intellect_ir::PipelineEnd::Decided(decision) = outcome.end else {
        panic!("expected a decision");
    };
    assert_eq!(decision.question, DecisionKind::Choice);
    assert_eq!(decision.backend.as_ref().unwrap().0, "edge");
    let tpt_intellect_core::DecisionOutcome::Choice(choice) = &decision.decision.outcome else {
        panic!("expected a choice");
    };
    assert_eq!(
        choice.distribution.len(),
        2,
        "the reduce narrowed to 2 candidates"
    );

    // Trace: four steps, the reduce narrowing 4 → 2.
    assert_eq!(outcome.trace.len(), 4);
    assert_eq!(outcome.trace[1].candidates_in, 4);
    assert_eq!(outcome.trace[1].candidates_out, 2);
}

#[test]
fn a_gate_that_cannot_be_met_abstains_instead_of_failing() {
    let pipeline = pipeline_with_gate(0.99);
    let backends: Vec<Box<dyn IntelligenceBackend<Value>>> =
        vec![Box::new(EdgeBackend::new("edge"))];
    let registry = MapResolver { backends };
    let outcome = Executor::new()
        .execute(&pipeline, &registry.backends, &&registry)
        .expect("execution runs");

    let tpt_intellect_ir::PipelineEnd::Abstained {
        step,
        observed,
        required,
    } = outcome.end
    else {
        panic!("expected an abstention");
    };
    assert_eq!(step, "accept");
    assert!((observed - 0.85).abs() < 1e-9);
    assert!((required - 0.99).abs() < 1e-9);
}

#[test]
fn unsatisfiable_requirements_fail_at_their_step() {
    let pipeline = IrPipeline::new(
        "pinned",
        vec![IrStep::Decide {
            id: "cloud-only".to_owned(),
            question: DecisionKind::Choice,
            input: Value::Null,
            candidates: step_candidates(2),
            evidence: IrEvidence::default(),
            constraints: IrConstraints::default(),
            requirement: BackendRequirement::supports(DecisionKind::Choice)
                .pinned_to(BackendId::new("cloud")),
            minimum_confidence: None,
        }],
    );
    let backends: Vec<Box<dyn IntelligenceBackend<Value>>> =
        vec![Box::new(EdgeBackend::new("edge"))];
    let registry = MapResolver { backends };
    let error = Executor::new()
        .execute(&pipeline, &registry.backends, &&registry)
        .expect_err("pinned backend is absent");
    assert!(matches!(
        error,
        tpt_intellect_ir::StepFailure::Unresolved { ref step } if step == "cloud-only"
    ));
}

#[test]
fn optimisation_removes_no_ops_before_execution() {
    let mut pipeline = pipeline_with_gate(0.5);
    pipeline.steps.insert(
        1,
        IrStep::Reduce {
            id: "noop".to_owned(),
            keep: 99,
        },
    );
    assert!(validate(&pipeline).is_valid());

    let optimized = optimize(&pipeline);
    assert_eq!(optimized.len(), 4, "the 99-keep no-op reduce was removed");

    // The optimised pipeline executes to the same decision as the original.
    let backends: Vec<Box<dyn IntelligenceBackend<Value>>> =
        vec![Box::new(EdgeBackend::new("edge"))];
    let registry = MapResolver { backends };
    let a = Executor::new()
        .execute(&pipeline, &registry.backends, &&registry)
        .unwrap();
    let b = Executor::new()
        .execute(&optimized, &registry.backends, &&registry)
        .unwrap();
    assert_eq!(a.end, b.end, "the rewrite is equivalence-preserving");
}

#[cfg(feature = "serde")]
#[test]
fn pipelines_round_trip_through_json() {
    let pipeline = pipeline_with_gate(0.5);
    let json = serde_json::to_string(&pipeline).expect("serialise");
    let decoded: IrPipeline = serde_json::from_str(&json).expect("deserialise");
    assert_eq!(decoded, pipeline, "the IR is faithfully serialisable");
}
