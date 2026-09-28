//! Candidate reduction versus full evaluation (todo.md Phase 6).
//!
//! Compares answering a choice over `n` candidates directly ("full evaluation") against the
//! reduction funnel (deterministic filter + top-K, then a choice over the survivors).
//! Like the other suites, this runs against the deterministic reference backend, so it
//! measures reduction machinery and decision cost as a function of candidate count —
//! methodology and caveats in `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend, ReferenceConfig};
use tpt_intellect_core::{Candidate, DecisionKind, IntelligenceRequest, StructuredInput, Value};
use tpt_intellect_reduce::{CandidateSet, FunctionScorer, PredicateFilter, ScoreRanker};

fn candidates(n: usize) -> Vec<Candidate<String>> {
    (0..n)
        .map(|index| Candidate::with_id(format!("c-{index:05}"), format!("technician-{index:05}")))
        .collect()
}

fn base_request() -> IntelligenceRequest<String> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("job".into(), Value::Text("dispatch-42".into())),
            ("priority".into(), Value::Number(2.0)),
        ])),
        DecisionKind::Choice,
    )
}

fn bench_full_evaluation(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let mut group = c.benchmark_group("full_evaluation");
    for &n in &[128usize, 1024] {
        let request = base_request().with_candidates(candidates(n));
        group.bench_with_input(BenchmarkId::from_parameter(n), &request, |b, request| {
            b.iter(|| black_box(backend.decide(black_box(request)).expect("answers")))
        });
    }
    group.finish();
}

fn bench_reduced_evaluation(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let mut group = c.benchmark_group("reduced_evaluation");
    for &n in &[128usize, 1024] {
        let source = candidates(n);
        let ranker = ScoreRanker::new(FunctionScorer::new(
            "name-order",
            |candidate: &Candidate<String>| {
                let index = candidate
                    .id
                    .as_deref()
                    .and_then(|id| id.rsplit('-').next())
                    .and_then(|suffix| suffix.parse::<u32>().ok())
                    .unwrap_or(0);
                -(f64::from(index))
            },
        ));
        let accepts = PredicateFilter::new("even-index", |candidate: &Candidate<String>| {
            candidate
                .id
                .as_deref()
                .and_then(|id| id.rsplit('-').next())
                .and_then(|suffix| suffix.parse::<u32>().ok())
                .is_some_and(|index| index % 2 == 0)
        });
        let request = base_request();

        group.bench_with_input(BenchmarkId::from_parameter(n), &source, |b, source| {
            b.iter(|| {
                // The funnel: build the set, filter, top-K to 32, then decide.
                let mut set = CandidateSet::from_candidates(source.to_vec());
                set.retain(&accepts).top_k(&ranker, 32);
                let survivors = set.into_candidates();
                let request = request.clone().with_candidates(survivors);
                black_box(backend.decide(black_box(&request)).expect("answers"))
            })
        });
    }
    group.finish();
}

fn bench_reduction_ops_only(c: &mut Criterion) {
    let mut group = c.benchmark_group("reduction_ops_only");
    for &n in &[128usize, 1024] {
        let source = candidates(n);
        let ranker = ScoreRanker::new(FunctionScorer::new(
            "name-order",
            |candidate: &Candidate<String>| {
                let index = candidate
                    .id
                    .as_deref()
                    .and_then(|id| id.rsplit('-').next())
                    .and_then(|suffix| suffix.parse::<u32>().ok())
                    .unwrap_or(0);
                -(f64::from(index))
            },
        ));
        let accepts = PredicateFilter::new("even-index", |candidate: &Candidate<String>| {
            candidate
                .id
                .as_deref()
                .and_then(|id| id.rsplit('-').next())
                .and_then(|suffix| suffix.parse::<u32>().ok())
                .is_some_and(|index| index % 2 == 0)
        });

        group.bench_with_input(BenchmarkId::from_parameter(n), &source, |b, source| {
            b.iter(|| {
                let mut set = CandidateSet::from_candidates(source.to_vec());
                set.retain(&accepts).top_k(&ranker, 32);
                black_box(set.len())
            })
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_full_evaluation,
    bench_reduced_evaluation,
    bench_reduction_ops_only,
);
criterion_main!(benches);
