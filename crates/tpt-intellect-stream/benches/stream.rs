//! Streaming latency (todo.md Phase 11, "benchmark streaming latency").
//!
//! Measures the per-item round trip through the stream machinery (offer → pump → decide →
//! drain) against a direct-decide baseline that builds the same request without any stream
//! machinery. The gap is the cost of bounds and backpressure bookkeeping — the price of
//! bounded memory. Methodology in `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use std::sync::OnceLock;
use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_stream::{Reading, StreamConfig, StreamProcessor};

#[derive(Debug)]
struct BenchDetector {
    id: BackendId,
}

impl BenchDetector {
    fn new() -> Self {
        Self {
            id: BackendId::new("bench-detector"),
        }
    }
}

impl BackendInfo for BenchDetector {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: OnceLock<BackendCapabilities> = OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("bench-detector"))
                .supporting(DecisionKind::Binary)
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Reading> for BenchDetector {
    fn decide(
        &self,
        request: &IntelligenceRequest<Reading>,
    ) -> Result<IntelligenceResponse<Reading>, BackendError> {
        let reading = request
            .candidates
            .last()
            .map(|candidate| candidate.value)
            .unwrap_or(Reading::new(0, 0.0));
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if reading.value > 80.0 {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::new(0.9).unwrap(),
                }),
                Confidence::new(0.9).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn direct_request(reading: &Reading) -> IntelligenceRequest<Reading> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "reading".to_owned(),
            Value::Number(reading.value),
        )])),
        DecisionKind::Binary,
    )
}

fn bench_stream_per_item(c: &mut Criterion) {
    let detector = BenchDetector::new();
    let mut stream = StreamProcessor::new(
        &detector,
        StreamConfig::new()
            .with_window_capacity(16)
            .with_inbox_capacity(64)
            .with_outbox_capacity(16)
            .with_items_per_pump(1),
    );
    let mut sequence = 0u64;
    let mut group = c.benchmark_group("stream_latency");
    group.throughput(criterion::Throughput::Elements(1));
    group.bench_function(BenchmarkId::new("per_item", 1), |b| {
        b.iter(|| {
            sequence += 1;
            stream.offer(Reading::new(sequence, 60.0 + (sequence % 30) as f64));
            stream.pump();
            black_box(stream.drain().count())
        })
    });
    group.finish();
}

fn bench_stream_batched(c: &mut Criterion) {
    let detector = BenchDetector::new();
    let mut stream = StreamProcessor::new(
        &detector,
        StreamConfig::new()
            .with_window_capacity(16)
            .with_inbox_capacity(256)
            .with_outbox_capacity(128)
            .with_items_per_pump(64),
    );
    let mut group = c.benchmark_group("stream_latency");
    group.throughput(criterion::Throughput::Elements(100));
    group.bench_function(BenchmarkId::new("per_item", 100), |b| {
        b.iter(|| {
            let mut handled = 0;
            for sequence in 100..200u64 {
                stream.offer(Reading::new(sequence, 60.0 + (sequence % 30) as f64));
            }
            while handled < 100 {
                stream.pump();
                handled += stream.drain().count();
            }
            black_box(handled)
        })
    });
    group.finish();
}

fn bench_direct_baseline(c: &mut Criterion) {
    let detector = BenchDetector::new();
    let mut group = c.benchmark_group("stream_latency");
    group.throughput(criterion::Throughput::Elements(100));
    group.bench_function(BenchmarkId::new("direct_decide", 100), |b| {
        b.iter(|| {
            let mut handled = 0;
            for sequence in 100..200u64 {
                let reading = Reading::new(sequence, 60.0 + (sequence % 30) as f64);
                let response = detector.decide(&direct_request(&reading));
                handled += usize::from(response.is_ok());
            }
            black_box(handled)
        })
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_stream_per_item,
    bench_stream_batched,
    bench_direct_baseline,
);
criterion_main!(benches);
