//! Batch throughput: sequential versus parallel dispatch across batch sizes (todo.md
//! Phase 5). Methodology in `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_backend::{ReferenceBackend, ReferenceConfig};
use tpt_intellect_batch::{ParallelConfig, dispatch_parallel, dispatch_sequential};
use tpt_intellect_core::{Candidate, DecisionKind, IntelligenceRequest, StructuredInput, Value};

fn batch(len: usize) -> Vec<IntelligenceRequest<String>> {
    (0..len)
        .map(|index| {
            let kind = match index % 4 {
                0 => DecisionKind::Binary,
                1 => DecisionKind::Score,
                2 => DecisionKind::Choice,
                _ => DecisionKind::Ranking,
            };
            let candidates = match kind {
                DecisionKind::Choice => 5,
                DecisionKind::Ranking => 8,
                _ => 0,
            };
            IntelligenceRequest::new(
                StructuredInput::new(Value::Fields(vec![
                    ("subject".into(), Value::Text(format!("job-{index}"))),
                    (
                        "priority".into(),
                        Value::Number(f64::from(index as u32 % 100)),
                    ),
                ])),
                kind,
            )
            .with_candidates(
                (0..candidates)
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

fn bench_batch_throughput(c: &mut Criterion) {
    let backend = ReferenceBackend::new(ReferenceConfig::default());
    let mut group = c.benchmark_group("batch_throughput");
    for &len in &[16usize, 128, 1024] {
        let requests = batch(len);
        group.throughput(criterion::Throughput::Elements(len as u64));
        group.bench_with_input(format!("sequential/{len}"), &requests, |b, requests| {
            b.iter(|| {
                let result = dispatch_sequential(black_box(&backend), black_box(requests));
                black_box(result.len())
            })
        });
        group.bench_with_input(format!("parallel/{len}"), &requests, |b, requests| {
            b.iter(|| {
                let result = dispatch_parallel(
                    black_box(&backend),
                    black_box(requests),
                    &ParallelConfig::new(),
                );
                black_box(result.len())
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_batch_throughput);
criterion_main!(benches);
