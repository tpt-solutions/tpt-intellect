//! The complete request → inference → typed-result pipeline (todo.md Phase 4).
//!
//! Demonstrates the full orchestration path the phases have built so far: a typed request
//! goes through capability-based selection to the deterministic reference backend, the typed
//! result is pattern-matched by deterministic application logic, and the cache memoises the
//! round trip — with provenance intact and backend/model identity respected.

use tpt_intellect_backend::{
    BackendSelector, ConstraintSelector, IntelligenceBackend, ProbeSet, ReferenceBackend,
    ReferenceConfig, assert_conformance, verify_conformance,
};
use tpt_intellect_cache::{BackendIdentity, CacheOrigin, CachePolicy, DecisionCache};
use tpt_intellect_core::{
    DecisionKind, DecisionOutcome, IntelligenceRequest, IntelligenceResponse, StructuredInput,
    Value,
};

fn dispatch_request(job: &str) -> IntelligenceRequest<String> {
    let mut request = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("subject".into(), Value::Text(job.into())),
            ("amount".into(), Value::Number(1_500.0)),
        ])),
        DecisionKind::Choice,
    )
    .with_candidates(vec![
        tpt_intellect_core::Candidate::with_id("tech-a", "alice".to_owned()),
        tpt_intellect_core::Candidate::with_id("tech-b", "bob".to_owned()),
        tpt_intellect_core::Candidate::with_id("tech-c", "carol".to_owned()),
    ]);
    request.constraints.local_only = true;
    request
}

#[test]
fn request_flows_through_selection_backend_and_cache_to_a_typed_result() {
    // One cache shared by every backend, keyed by backend/model identity.
    let cache = DecisionCache::new(CachePolicy::new().with_max_entries(128));
    let selector = ConstraintSelector;

    // Two capable local backends; the first is the preferred (cheaper) route.
    let backends: Vec<Box<dyn tpt_intellect_backend::IntelligenceBackend<String>>> = vec![
        Box::new(ReferenceBackend::new(ReferenceConfig::default())),
        Box::new(ReferenceBackend::new(ReferenceConfig {
            id: "reference-secondary".into(),
            ..ReferenceConfig::default()
        })),
    ];

    let request = dispatch_request("job-42");

    // Selection: capability + health based, priority order.
    let backend = selector
        .select(&backends, &request)
        .expect("an eligible backend");
    assert_eq!(backend.id().0, "reference");

    // Cache-aside dispatch: miss → inference → typed result.
    let identity = BackendIdentity::new(backend.id().clone())
        .with_model(backend.capabilities().model.clone().unwrap_or_default())
        .with_model_version(
            backend
                .capabilities()
                .model_version
                .clone()
                .unwrap_or_default(),
        );
    let (response, origin) = cache.get_or_insert_with(&identity, &request, || {
        backend
            .decide(&request)
            .expect("reference backend answers choice questions")
    });
    assert_eq!(origin, CacheOrigin::Fresh);

    // Deterministic application logic consumes the probabilistic result (spec §18).
    let DecisionOutcome::Choice(choice) = &response.decision.outcome else {
        panic!("choice question must yield a choice outcome");
    };
    assert!(
        choice
            .distribution
            .iter()
            .all(|(_, probability)| (0.0..=1.0).contains(&probability.value()))
    );
    assert!(
        choice
            .distribution
            .iter()
            .any(|(candidate, _)| *candidate == choice.chosen)
    );

    // The identical request is now served from cache, byte-identical.
    let (_, origin) = cache.get_or_insert_with(&identity, &request, || {
        panic!("cache must answer without dispatching");
    });
    assert_eq!(origin, CacheOrigin::Cached);

    // A different backend version is a different cache identity: it dispatches fresh.
    let upgraded = BackendIdentity::new(backend.id().clone())
        .with_model("reference-model")
        .with_model_version("2.0.0");
    let (fresh_for_upgrade, origin) = cache.get_or_insert_with(&upgraded, &request, || {
        backend.decide(&request).expect("reference backend answers")
    });
    assert_eq!(origin, CacheOrigin::Fresh);
    assert_eq!(
        fresh_for_upgrade.metadata.model_version.as_deref(),
        Some("0.1.0")
    );

    let stats = cache.statistics();
    assert_eq!(stats.hits, 1);
    assert_eq!(stats.misses, 2);
}

#[test]
fn pipeline_component_passes_conformance() {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    // One probe per advertised kind — the coverage check requires it.
    let named = |values: &[&str]| {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                tpt_intellect_core::Candidate::with_id(format!("c{index}"), (*value).to_owned())
            })
            .collect()
    };
    let probe = |kind, candidates| {
        IntelligenceRequest::new(StructuredInput::new(Value::Null), kind)
            .with_candidates(candidates)
    };
    let probes = ProbeSet::<String>::new()
        .supported(probe(DecisionKind::Binary, vec![]))
        .supported(probe(DecisionKind::Score, vec![]))
        .supported(probe(DecisionKind::Choice, named(&["a", "b"])))
        .supported(probe(DecisionKind::Ranking, named(&["a", "b", "c"])))
        .supported(probe(DecisionKind::Comparison, named(&["a", "b"])))
        .unsupported(probe(DecisionKind::Estimate, vec![]))
        .with_determinism([IntelligenceRequest::new(
            StructuredInput::new(Value::Null),
            DecisionKind::Binary,
        )]);
    let report = verify_conformance(&backend, &probes);
    assert_conformance(&report);
}

#[test]
fn confidence_requirements_flow_through_the_whole_pipeline() {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let mut request = dispatch_request("demanding-job");
    request.confidence = Some(tpt_intellect_core::ConfidenceRequirement::at_least(
        tpt_intellect_core::Confidence::CERTAIN,
    ));

    let response: IntelligenceResponse<String> = backend.decide(&request).unwrap();
    assert!(
        response.decision.is_abstention(),
        "an impossible confidence bar must produce an abstention, not an error or a guess"
    );
    assert_eq!(
        response.decision.confidence,
        tpt_intellect_core::Confidence::NONE
    );
}
