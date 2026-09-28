//! Information-gain routing: cascade with and without the escalation gate (todo.md Phase 7).
//!
//! The workload is a two-rung ladder (cheap deterministic backend, then a "stronger" one)
//! with a confidence target the cheap rung meets only some of the time. Without the gate,
//! every sub-target answer escalates. With the gate, escalations only happen while the
//! current answer still carries meaningful uncertainty (entropy above the minimum useful
//! gain) — high-confidence answers terminate immediately.
//!
//! Like the other suites this runs against the reference backend, so it measures the
//! *routing machinery*: how much of the ladder the gate prunes. Methodology in
//! `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend, ReferenceConfig};
use tpt_intellect_core::{Confidence, IntelligenceRequest, StructuredInput, Value};
use tpt_intellect_policy::{
    ConfidencePolicy, InformationGain, InformationGainGate, InformationPolicy,
    UncertaintyEstimator, cascade::Cascade,
};
use std::sync::OnceLock;

const REQUEST_COUNT: usize = 256;
const CONFIDENCE_TARGET: f64 = 0.75;

fn requests() -> &'static Vec<IntelligenceRequest<String>> {
    static WORKLOAD: OnceLock<Vec<IntelligenceRequest<String>>> = OnceLock::new();
    WORKLOAD.get_or_init(|| {
        (0..REQUEST_COUNT)
            .map(|index| {
                IntelligenceRequest::new(
                    StructuredInput::new(Value::Fields(vec![
                        ("job".into(), Value::Text(format!("job-{index}"))),
                        (
                            "amount".into(),
                            Value::Number(f64::from(index as u32 % 500)),
                        ),
                    ])),
                    tpt_intellect_core::DecisionKind::Binary,
                )
            })
            .collect()
    })
}

fn ladder() -> Vec<Box<dyn IntelligenceBackend<String>>> {
    vec![
        Box::new(ReferenceBackend::new(ReferenceConfig {
            id: "cheap".into(),
            ..ReferenceConfig::default()
        })),
        Box::new(ReferenceBackend::new(ReferenceConfig {
            id: "strong".into(),
            ..ReferenceConfig::default()
        })),
    ]
}

fn confidence_policy() -> ConfidencePolicy {
    ConfidencePolicy::finalize_at(Confidence::new(CONFIDENCE_TARGET).unwrap())
}

fn bench_cascade_without_gate(c: &mut Criterion) {
    let backends = ladder();
    let policy = confidence_policy();
    let cascade = Cascade::over(&backends, &policy);
    let mut group = c.benchmark_group("gain_routing/ungated");
    group.throughput(criterion::Throughput::Elements(REQUEST_COUNT as u64));
    group.bench_with_input("256_requests", requests(), |b, requests| {
        b.iter(|| {
            let calls: usize = requests
                .iter()
                .map(|request| black_box(cascade.run(request)).backend_calls())
                .sum();
            black_box(calls)
        })
    });
    group.finish();
}

fn bench_cascade_with_gain_gate(c: &mut Criterion) {
    let backends = ladder();
    let policy = confidence_policy();
    let estimator = UncertaintyEstimator;
    // Escalate only while the remaining uncertainty is meaningful: 0.25 bits means the
    // current answer is still close to a coin flip (a 0.75-confident binary answer carries
    // ~0.81 bits and escalates; a 0.9-confident one carries ~0.47 bits and stops).
    let gate = InformationGainGate::new(
        &estimator,
        InformationPolicy::new(InformationGain::new(0.25).unwrap(), 0.0),
    );
    let cascade = Cascade::over(&backends, &policy).with_gate(&gate);
    let mut group = c.benchmark_group("gain_routing/gated");
    group.throughput(criterion::Throughput::Elements(REQUEST_COUNT as u64));
    group.bench_with_input("256_requests", requests(), |b, requests| {
        b.iter(|| {
            let calls: usize = requests
                .iter()
                .map(|request| black_box(cascade.run(request)).backend_calls())
                .sum();
            black_box(calls)
        })
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_cascade_without_gate,
    bench_cascade_with_gain_gate,
);
criterion_main!(benches);
