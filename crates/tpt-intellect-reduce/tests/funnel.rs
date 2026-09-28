//! Integration tests: the candidate-reduction funnel as an external caller would use it —
//! deterministic filters, top-K, constraint caps, backend-driven refinement, provenance, and
//! a final typed decision over the survivors.

use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend, ReferenceConfig};
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, RequestConstraints,
    StructuredInput, Value,
};
use tpt_intellect_reduce::{
    BackendScorer, CandidateFilter, CandidateSet, FunctionScorer, IdFilter, PredicateFilter,
    ScoreRanker, StagedReduction,
};

/// The spec1.txt funnel in miniature: a wide candidate set is narrowed deterministically,
/// refined by backend-driven scoring, and the survivors become the candidate list of a
/// Choice request whose typed answer references only surviving, still-identifiable
/// candidates.
#[test]
fn the_reduction_funnel_flows_into_a_typed_decision() {
    let backend = ReferenceBackend::new(ReferenceConfig::default());

    // 10,000 candidates in the spec; 2,000 here so the test stays fast.
    let set = CandidateSet::from_candidates(
        (0..2_000u32)
            .map(|index| {
                Candidate::with_id(format!("tech-{index:04}"), format!("technician-{index:04}"))
            })
            .collect(),
    );

    // Stage 1: deterministic filters — deterministic predicates, no backend involvement.
    let accepts = PredicateFilter::new("capacity", |candidate: &Candidate<String>| {
        candidate
            .id
            .as_deref()
            .and_then(|id| id.rsplit('-').next())
            .and_then(|suffix| suffix.parse::<u32>().ok())
            .is_some_and(|index| index % 2 == 0)
    });
    // Stage 2: top-K by a deterministic scorer.
    let ranker = ScoreRanker::new(FunctionScorer::new(
        "name-order",
        |candidate: &Candidate<String>| {
            // Reverse index preference: deterministic, pure.
            let index = candidate
                .id
                .as_deref()
                .and_then(|id| id.rsplit('-').next())
                .and_then(|suffix| suffix.parse::<u32>().ok())
                .unwrap_or(0);
            -(f64::from(index))
        },
    ));

    let mut reduced = set;
    reduced.retain(&accepts).top_k(&ranker, 100);

    assert_eq!(reduced.original_count(), 2_000);
    assert_eq!(reduced.len(), 100);
    assert_eq!(reduced.stages().len(), 2);
    assert_eq!(reduced.stages()[0].before(), 2_000);
    assert_eq!(
        reduced.stages()[0].after(),
        1_000,
        "even indices survived the capacity filter"
    );
    assert_eq!(reduced.stages()[1].operation(), "top_k(100):name-order");

    // Stage 3: backend-driven refinement — the reference backend scores each survivor,
    // keeping the top 10.
    let base = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("job".into(), Value::Text("dispatch-42".into())),
            ("priority".into(), Value::Number(1.0)),
        ])),
        DecisionKind::Score,
    );
    reduced.top_k(&ScoreRanker::new(BackendScorer::new(&backend, &base)), 10);
    assert_eq!(reduced.len(), 10);
    assert_eq!(reduced.stages().len(), 3);
    assert_eq!(reduced.stages()[2].operation(), "top_k(10):backend_score");

    // Provenance: any survivor is still addressable by its original id.
    let first_id = reduced.candidates()[0]
        .id
        .clone()
        .expect("ids survive reduction");
    assert!(reduced.index_of_id(&first_id).is_some());

    // The survivors become the candidate list of the real request; the typed decision
    // references exactly one of them.
    let survivors: std::collections::HashSet<String> = reduced.values().cloned().collect();
    let request = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("job".into(), Value::Text("dispatch-42".into())),
            ("priority".into(), Value::Number(1.0)),
        ])),
        DecisionKind::Choice,
    )
    .with_candidates(reduced.into_candidates());

    let response = backend.decide(&request).expect("choice over 10 candidates");
    let DecisionOutcome::Choice(choice) = &response.decision.outcome else {
        panic!("expected a choice outcome");
    };
    assert_eq!(
        choice.distribution.len(),
        10,
        "the distribution covers exactly the survivors"
    );
    assert!(
        survivors.contains(&choice.chosen),
        "the chosen candidate came from the reduced set"
    );
    assert_eq!(
        response.metadata.backend.0, "reference",
        "provenance names the backend that answered"
    );
}

#[test]
fn constraint_caps_follow_the_request() {
    let ranker = ScoreRanker::new(FunctionScorer::new(
        "prefer-even",
        |candidate: &Candidate<u32>| {
            if candidate.value % 2 == 0 { 1.0 } else { 0.0 }
        },
    ));
    let constraints = RequestConstraints {
        max_candidates: Some(4),
        ..RequestConstraints::default()
    };

    let set = CandidateSet::from_values(0..20u32);
    let reduced = StagedReduction::new(set)
        .capped_by(&ranker, &constraints)
        .finish();

    assert_eq!(reduced.len(), 4, "capped to the request's max_candidates");
    let values: Vec<u32> = reduced.values().copied().collect();
    // All evens tie at the top; the stable sort preserves their input order, so the cap
    // keeps the first four evens.
    assert_eq!(
        values,
        [0, 2, 4, 6],
        "even candidates rank first, stable order"
    );
    assert_eq!(
        reduced.stages()[0].operation(),
        "constraint(max_candidates=4)"
    );
}

#[test]
fn id_allowlists_intersect_with_survivors() {
    let set = CandidateSet::from_candidates(vec![
        Candidate::with_id("keep-me", "a".to_owned()),
        Candidate::with_id("drop-me", "b".to_owned()),
        Candidate::new("no-id-drops".to_owned()),
    ]);
    let filter = IdFilter::allow(["keep-me"]);
    let mut reduced = set;
    reduced.retain(&filter);
    assert_eq!(reduced.len(), 1);
    assert_eq!(reduced.candidates()[0].value, "a");
}

/// A regression-style check that the whole funnel is deterministic: run it twice, get the
/// identical reduced set and provenance.
#[test]
fn the_funnel_replays_identically() {
    let run = || {
        let set = CandidateSet::from_values((0..200u32).rev());
        let ranker = ScoreRanker::new(FunctionScorer::new(
            "value",
            |candidate: &Candidate<u32>| f64::from(candidate.value % 7),
        ));
        let mut reduced = set;
        reduced
            .retain(&PredicateFilter::new(
                "even",
                |candidate: &Candidate<u32>| candidate.value % 2 == 0,
            ))
            .top_k(&ranker, 10);
        (reduced.candidates().to_vec(), reduced.stages().to_vec())
    };
    assert_eq!(run(), run());
}

/// Filters can be composed through traits without the builder, and trait objects work for
/// heterogeneous pipelines.
#[test]
fn filters_compose_through_trait_objects() {
    struct And<T> {
        left: Box<dyn CandidateFilter<T>>,
        right: Box<dyn CandidateFilter<T>>,
    }
    impl<T> CandidateFilter<T> for And<T> {
        fn name(&self) -> &str {
            "and"
        }
        fn keeps(&self, candidate: &Candidate<T>) -> bool {
            self.left.keeps(candidate) && self.right.keeps(candidate)
        }
    }

    let both = And {
        left: Box::new(IdFilter::allow(["a", "b", "c"])),
        right: Box::new(PredicateFilter::new(
            "short",
            |candidate: &Candidate<String>| candidate.value.len() < 5,
        )),
    };
    let set = CandidateSet::from_candidates(vec![
        Candidate::with_id("a", "abc".to_owned()),
        Candidate::with_id("b", "longer".to_owned()),
        Candidate::with_id("c", "hi".to_owned()),
    ]);
    let mut reduced = set;
    reduced.retain(&both);
    let values: Vec<&String> = reduced.values().collect();
    assert_eq!(values, [&"abc".to_owned(), &"hi".to_owned()]);
}
