//! Memory-bandwidth probe (todo.md Phase 14, "benchmark memory bandwidth").
//!
//! A memcpy-style copy and a sequential read over a large `f64` buffer establish the
//! machine's effective memory ceiling, so every other number in this workspace can be read
//! against it: a processing rate that moves more bytes than the ceiling is bandwidth-bound,
//! and optimisation effort should target memory movement, not computation. Machine-specific
//! by design — record alongside the environment (see `docs/PERFORMANCE.md`).

#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use std::hint::black_box as hint_black_box;

const BUFFER_ELEMENTS: usize = 8 * 1024 * 1024; // 64 MiB of f64

fn bench_copy(c: &mut Criterion) {
    let source = vec![1.5f64; BUFFER_ELEMENTS];
    let mut group = c.benchmark_group("bandwidth/copy");
    // One iteration moves the buffer in and the buffer out: report the buffer size; the
    // actual traffic is 2× (read + write).
    group.throughput(criterion::Throughput::Bytes((BUFFER_ELEMENTS * 8) as u64));
    group.bench_with_input(
        BenchmarkId::from_parameter("64MiB"),
        &source,
        |b, source| {
            b.iter(|| {
                let mut destination = Vec::with_capacity(source.len());
                destination.extend_from_slice(source);
                black_box(destination.len());
                destination
            })
        },
    );
    group.finish();
}

fn bench_sequential_read(c: &mut Criterion) {
    let source = vec![1.5f64; BUFFER_ELEMENTS];
    let mut group = c.benchmark_group("bandwidth/read_sum");
    group.throughput(criterion::Throughput::Bytes((BUFFER_ELEMENTS * 8) as u64));
    group.bench_with_input(
        BenchmarkId::from_parameter("64MiB"),
        &source,
        |b, source| {
            b.iter(|| {
                // Sequential read: the summation is measurement scaffolding, the traffic is
                // the point.
                let sum: f64 = source.iter().sum();
                hint_black_box(sum)
            })
        },
    );
    group.finish();
}

criterion_group!(benches, bench_copy, bench_sequential_read);
criterion_main!(benches);
