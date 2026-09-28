//! Single-request latency baselines (todo.md Phase 5).
//!
//! The floor every pipeline is built on: how long one typed request takes to answer, per
//! decision kind, against the deterministic reference backend. Methodology in
//! `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend, ReferenceConfig};
use tpt_intellect_core::{Candidate, DecisionKind, IntelligenceRequest, StructuredInput, Value};

fn request(kind: DecisionKind, candidates: usize, tag: u64) -> IntelligenceRequest<String> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("subject".into(), Value::Text(format!("job-{tag}"))),
            ("priority".into(), Value::Number(3.0)),
            ("weight".into(), Value::Number(41.5)),
        ])),
        kind,
    )
    .with_candidates(
        (0..candidates)
            .map(|index| Candidate::with_id(format!("c{index}"), format!("candidate-{index}")))
            .collect(),
    )
}

fn bench_binary(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let request = request(DecisionKind::Binary, 0, 1);
    c.bench_function("single_request/binary", |b| {
        b.iter(|| black_box(backend.decide(black_box(&request)).expect("answers")))
    });
}

fn bench_score(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let request = request(DecisionKind::Score, 0, 2);
    c.bench_function("single_request/score", |b| {
        b.iter(|| black_box(backend.decide(black_box(&request)).expect("answers")))
    });
}

fn bench_choice_small(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let request = request(DecisionKind::Choice, 4, 3);
    c.bench_function("single_request/choice_4_candidates", |b| {
        b.iter(|| black_box(backend.decide(black_box(&request)).expect("answers")))
    });
}

fn bench_choice_large(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let request = request(DecisionKind::Choice, 64, 4);
    c.bench_function("single_request/choice_64_candidates", |b| {
        b.iter(|| black_box(backend.decide(black_box(&request)).expect("answers")))
    });
}

fn bench_ranking(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let request = request(DecisionKind::Ranking, 16, 5);
    c.bench_function("single_request/ranking_16_candidates", |b| {
        b.iter(|| black_box(backend.decide(black_box(&request)).expect("answers")))
    });
}

criterion_group!(
    benches,
    bench_binary,
    bench_score,
    bench_choice_small,
    bench_choice_large,
    bench_ranking,
);
criterion_main!(benches);
