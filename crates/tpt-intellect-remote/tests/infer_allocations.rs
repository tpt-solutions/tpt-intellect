//! Allocation count per `decide` call on the `tpt-infer` adapter (docs/RESEARCH.md §4).
//!
//! This binary installs the counting allocator, so it runs as a single test to keep the
//! counter free of other tests' allocations. Run with `--nocapture` to see the measured
//! count.

use tpt_infer::prelude::{GraphBuilder, Sh};
use tpt_intellect_backend::IntelligenceBackend;
use tpt_intellect_core::{Candidate, DecisionKind, IntelligenceRequest, StructuredInput, Value};
use tpt_intellect_remote::infer_backend::InferClassificationBackend;
use tpt_intellect_test_support::{CountingAllocator, reset_counters, total_allocations};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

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

#[test]
fn decide_allocations_per_call_on_reference_mlp() {
    let backend = InferClassificationBackend::new(
        "edge-classifier",
        two_layer_graph(),
        4,
        vec!["negative".to_owned(), "positive".to_owned()],
    );
    let req = request([1.0, -2.0, 0.5, 3.0]);

    // Warm up: the first call may allocate lazily (e.g. one-time runtime state).
    let _ = backend.decide(&req).unwrap();

    const CALLS: usize = 100;
    reset_counters();
    for _ in 0..CALLS {
        let response = backend.decide(&req).unwrap();
        std::hint::black_box(response);
    }
    let per_call = total_allocations() as f64 / CALLS as f64;
    println!("infer adapter: {per_call:.2} allocations per decide call");
    // Measured at 11.00 per call when this was written. A rise means a new per-call
    // allocation on the decide path; lower it when the path gets leaner.
    assert!(
        per_call <= 11.0,
        "allocations per decide rose to {per_call:.2} (bound 11)"
    );
}
