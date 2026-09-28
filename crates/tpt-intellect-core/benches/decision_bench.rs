//! Core-type micro-benchmarks (Phase 0 infrastructure item).
//!
//! The Phase 5 workload benchmarks — single-request latency, batch throughput, parallel
//! scaling — live in `crates/tpt-intellect-batch/benches` (methodology in `docs/BENCHMARKS.md`).
//! This bench keeps `cargo bench` proven for `tpt-intellect-core` itself.

#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_core::{
    BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionOutcome, Probability,
};

fn construct_binary_decision(c: &mut Criterion) {
    c.bench_function("construct_binary_decision", |b| {
        b.iter(|| {
            let decision: Decision<()> = Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::True,
                    probability: Probability::ONE,
                }),
                Confidence::CERTAIN,
            );
            black_box(decision)
        });
    });
}

criterion_group!(benches, construct_binary_decision);
criterion_main!(benches);
