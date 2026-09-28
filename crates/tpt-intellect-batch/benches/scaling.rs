//! Parallel scaling: fixed batch, varying worker counts (todo.md Phase 5).
//!
//! The reference backend's work is trivial, so scaling gains here are dominated by dispatch
//! overhead — exactly what this suite is meant to expose: the point where threading stops
//! paying for itself. Real model backends do far more work per request and scale further.
//! Methodology in `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_backend::{ReferenceBackend, ReferenceConfig};
use tpt_intellect_batch::{ParallelConfig, dispatch_parallel};
use tpt_intellect_core::{Candidate, DecisionKind, IntelligenceRequest, StructuredInput, Value};

fn batch(len: usize) -> Vec<IntelligenceRequest<String>> {
    (0..len)
        .map(|index| {
            IntelligenceRequest::new(
                StructuredInput::new(Value::Fields(vec![
                    ("subject".into(), Value::Text(format!("job-{index}"))),
                    (
                        "priority".into(),
                        Value::Number(f64::from(index as u32 % 100)),
                    ),
                ])),
                DecisionKind::Choice,
            )
            .with_candidates(
                (0..8)
                    .map(|candidate| {
                        Candidate::with_id(
                            format!("c{candidate}"),
                            format!("candidate-{candidate}"),
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

fn bench_parallel_scaling(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let requests = batch(1024);
    let mut group = c.benchmark_group("parallel_scaling/1024_choice8");
    for &threads in &[1usize, 2, 4, 8] {
        let config = ParallelConfig::new()
            .with_max_threads(threads)
            // Force parallelism even at the 1-thread point so every run exercises the same
            // dispatch machinery (the sequential-inline path is covered by `throughput`).
            .with_sequential_threshold(0);
        group.bench_with_input(
            BenchmarkId::from_parameter(threads),
            &requests,
            |b, requests| {
                b.iter(|| {
                    let result =
                        dispatch_parallel(black_box(&backend), black_box(requests), &config);
                    black_box(result.len())
                })
            },
        );
    }
    group.finish();
}

criterion_group!(benches, bench_parallel_scaling);
criterion_main!(benches);
