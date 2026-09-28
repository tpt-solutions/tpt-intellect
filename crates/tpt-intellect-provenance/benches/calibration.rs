//! Calibration benchmark cost (todo.md Phase 12, "add calibration benchmarks").
//!
//! Times `CalibrationReport::compute` — the binned expected-calibration-error evaluation —
//! over growing observation sets, so regression in the calibration path (which acceptance
//! gates run on every deployment check) is visible. Methodology in `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_core::Confidence;
use tpt_intellect_specialist::{CalibrationReport, ObservedCase};

fn observations(count: usize) -> Vec<ObservedCase> {
    // Deterministic, mildly realistic: confidence grows with index, accuracy tracks it.
    (0..count)
        .map(|index| {
            let confidence = 0.5 + 0.5 * (index % 100) as f64 / 100.0;
            let correct = (index * 7_919) % 100 < (confidence * 100.0) as usize;
            ObservedCase::new(Confidence::new(confidence).unwrap(), correct)
        })
        .collect()
}

fn bench_ece(c: &mut Criterion) {
    let mut group = c.benchmark_group("calibration/ece");
    for &size in &[1_000usize, 100_000] {
        let set = observations(size);
        group.throughput(criterion::Throughput::Elements(size as u64));
        group.bench_with_input(BenchmarkId::from_parameter(size), &set, |b, set| {
            b.iter(|| black_box(CalibrationReport::compute(0.9, black_box(set))))
        });
    }
    group.finish();
}

criterion_group!(benches, bench_ece);
criterion_main!(benches);
