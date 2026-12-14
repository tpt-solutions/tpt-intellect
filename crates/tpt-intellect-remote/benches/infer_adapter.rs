//! Latency of one `decide` call through the `tpt-infer` adapter on the reference 2-layer MLP
//! (todo.md "Benchmark the `tpt-infer` adapter", docs/RESEARCH.md §4).
//!
//! Run with: `cargo bench -p tpt-intellect-remote --features infer --bench infer_adapter`

#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use tpt_infer::prelude::{GraphBuilder, Sh};
use tpt_intellect_backend::IntelligenceBackend;
use tpt_intellect_core::{Candidate, DecisionKind, IntelligenceRequest, StructuredInput, Value};
use tpt_intellect_remote::infer_backend::InferClassificationBackend;

/// The same 2-layer MLP used by the adapter tests: x [1,4] → MatMul → Relu → MatMul → 2 classes.
fn two_layer_graph() -> tpt_infer::prelude::ComputationGraph {
    let mut builder = GraphBuilder::<Sh<1, 4>>::input("x");
    let w1 = builder
        .add_initializer::<Sh<4, 3>>(
            "w1",
            vec![
                0.1, -0.2, 0.3, 0.05, 0.2, -0.1, -0.3, 0.15, 0.25, 0.4, -0.05, 0.1,
            ],
        )
        .unwrap();
    let mut builder = builder.matmul(w1).relu();
    let w2 = builder
        .add_initializer::<Sh<3, 2>>("w2", vec![0.2, -0.4, 0.1, 0.3, -0.25, 0.5])
        .unwrap();
    builder.matmul(w2).into_graph()
}

fn request(features: [f64; 4]) -> IntelligenceRequest<String> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::List(
            features.iter().map(|value| Value::Number(*value)).collect(),
        )),
        DecisionKind::Classification,
    )
    .with_candidates(vec![
        Candidate::new("negative".to_owned()),
        Candidate::new("positive".to_owned()),
    ])
}

fn bench_decide(c: &mut Criterion) {
    let backend = InferClassificationBackend::new(
        "edge-classifier",
        two_layer_graph(),
        4,
        vec!["negative".to_owned(), "positive".to_owned()],
    );
    let req = request([1.0, -2.0, 0.5, 3.0]);

    c.bench_function("infer_adapter/decide_mlp_4_3_2", |b| {
        b.iter(|| {
            let response = backend.decide(black_box(&req));
            black_box(response)
        });
    });
}

criterion_group!(benches, bench_decide);
criterion_main!(benches);
