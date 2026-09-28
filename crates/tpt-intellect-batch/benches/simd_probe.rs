//! Vectorisation probe (todo.md Phase 14, "investigate SIMD acceleration").
//!
//! Compares three summation strategies over the same `f64` slice — a strictly sequential
//! fold (which LLVM will not vectorise, because floating-point addition is not
//! associative), a manually unrolled multi-lane accumulation (which it will), and the same
//! lane structure written with explicit chunks. The ratio between the first and the others
//! is the measured auto-vectorisation headroom on the build machine, and the evidence base
//! for the findings in `docs/PERFORMANCE.md`.

#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};

const ELEMENTS: usize = 100_000;

fn slice() -> Vec<f64> {
    (0..ELEMENTS)
        .map(|index| ((index % 97) as f64).sqrt())
        .collect()
}

fn sequential_sum(values: &[f64]) -> f64 {
    values.iter().sum()
}

fn unrolled4_sum(values: &[f64]) -> f64 {
    let mut lanes = [0.0f64; 4];
    let chunks = values.chunks_exact(4);
    let remainder = chunks.remainder();
    for chunk in chunks {
        for (lane, value) in lanes.iter_mut().zip(chunk) {
            *lane += *value;
        }
    }
    for (lane, value) in lanes.iter_mut().zip(remainder) {
        *lane += *value;
    }
    lanes.iter().sum()
}

fn unrolled8_sum(values: &[f64]) -> f64 {
    let mut lanes = [0.0f64; 8];
    let chunks = values.chunks_exact(8);
    let remainder = chunks.remainder();
    for chunk in chunks {
        for (lane, value) in lanes.iter_mut().zip(chunk) {
            *lane += *value;
        }
    }
    for (lane, value) in lanes.iter_mut().zip(remainder) {
        *lane += *value;
    }
    lanes.iter().sum()
}

fn bench_summation_strategies(c: &mut Criterion) {
    let values = slice();
    // Sanity: all strategies must agree (up to summation-order rounding).
    let reference = sequential_sum(&values);
    assert!((unrolled4_sum(&values) - reference).abs() < 1e-6);
    assert!((unrolled8_sum(&values) - reference).abs() < 1e-6);

    let mut group = c.benchmark_group("simd_probe/sum_f64");
    group.throughput(criterion::Throughput::Elements(ELEMENTS as u64));
    group.bench_function("sequential", |b| {
        b.iter(|| black_box(sequential_sum(black_box(&values))))
    });
    group.bench_function("unrolled4", |b| {
        b.iter(|| black_box(unrolled4_sum(black_box(&values))))
    });
    group.bench_function("unrolled8", |b| {
        b.iter(|| black_box(unrolled8_sum(black_box(&values))))
    });
    group.finish();
}

criterion_group!(benches, bench_summation_strategies);
criterion_main!(benches);
