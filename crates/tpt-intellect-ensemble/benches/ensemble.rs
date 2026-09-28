//! Ensemble latency (todo.md Phase 8, "benchmark ensemble latency and quality": quality is
//! asserted in `tests/ensemble.rs`).
//!
//! Measures single-request decide cost across ensemble sizes, concurrent versus sequential
//! member dispatch. With simulated members whose work is trivial, thread-spawn overhead
//! dominates concurrency — exactly like the batch suites; real model members amortise far
//! more work per call. Methodology in `docs/BENCHMARKS.md`.

#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};
use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_ensemble::{Ensemble, EnsembleMember, WeightedVoting};

/// A trivial deterministic member: hash-derived binary answers (see
/// `tests/ensemble.rs` for accuracy-bearing members).
#[derive(Debug)]
struct BenchMember {
    id: BackendId,
    salt: u64,
}

impl BenchMember {
    fn new(salt: u64) -> Self {
        Self {
            id: BackendId::new(format!("member-{salt}")),
            salt,
        }
    }

    fn hash(&self, input: &str) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325 ^ self.salt;
        for byte in input.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

impl BackendInfo for BenchMember {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("bench"))
                .supporting(DecisionKind::Binary)
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl<T> IntelligenceBackend<T> for BenchMember {
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        let input = match &request.input.value {
            Value::Text(text) => text.as_str(),
            _ => "",
        };
        let answer = self.hash(input) % 2 == 0;
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if answer {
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

fn request() -> IntelligenceRequest<Value> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Text("bench-input".to_owned())),
        DecisionKind::Binary,
    )
}

fn ensemble_of(members: usize, sequential: bool) -> Ensemble<'static, Value> {
    // Leak the members for the benchmark's 'static ensemble; benches are process-lifetime.
    let owned: Vec<BenchMember> = (0..members)
        .map(|salt| BenchMember::new(salt as u64))
        .collect();
    let leaked: &'static [BenchMember] = Box::leak(owned.into_boxed_slice());
    let member_refs: Vec<EnsembleMember<Value>> = leaked
        .iter()
        .map(|member| EnsembleMember::new(member))
        .collect();
    let strategy: &'static WeightedVoting = Box::leak(Box::new(WeightedVoting));
    let ensemble = Ensemble::new(format!("panel-{members}"), member_refs, strategy);
    if sequential {
        ensemble.sequential()
    } else {
        ensemble
    }
}

fn bench_ensemble_latency(c: &mut Criterion) {
    let request = request();
    let mut group = c.benchmark_group("ensemble_latency");
    for &members in &[1usize, 2, 4, 8] {
        let parallel = ensemble_of(members, false);
        let sequential = ensemble_of(members, true);
        group.bench_with_input(
            BenchmarkId::new("concurrent", members),
            &request,
            |b, request| b.iter(|| black_box(ensemble_peek(&parallel, black_box(request)))),
        );
        group.bench_with_input(
            BenchmarkId::new("sequential", members),
            &request,
            |b, request| b.iter(|| black_box(ensemble_peek(&sequential, black_box(request)))),
        );
    }
    group.finish();
}

fn ensemble_peek(
    ensemble: &Ensemble<'static, Value>,
    request: &IntelligenceRequest<Value>,
) -> usize {
    ensemble
        .decide(request)
        .map(|response| {
            response
                .metadata
                .diagnostics
                .as_ref()
                .map_or(0, |text| text.len())
        })
        .unwrap_or(0)
}

criterion_group!(benches, bench_ensemble_latency);
criterion_main!(benches);
