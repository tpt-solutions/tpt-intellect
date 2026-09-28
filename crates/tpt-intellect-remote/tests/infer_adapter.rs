//! Tests for the `tpt-infer` adapter (todo.md Phases 9/17): a real computation graph
//! executed through the real runtime, exposed as a typed classification backend.

use std::sync::Arc;

use tpt_intellect_backend::IntelligenceBackend;
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput, Value,
};
use tpt_intellect_remote::infer_backend::InferClassificationBackend;
use tpt_infer::prelude::{GraphBuilder, Sh};

/// The 2-layer MLP from the `tpt-infer` docs: x [1,4] → MatMul(w1 [4,3]) → Relu →
/// MatMul(w2 [3,2]) — two output classes.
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

fn backend() -> InferClassificationBackend {
    InferClassificationBackend::new(
        "edge-classifier",
        two_layer_graph(),
        4,
        vec!["negative".to_owned(), "positive".to_owned()],
    )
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
fn infer_backend_classifies_with_normalised_distribution() {
    let backend = backend();
    let response = backend
        .decide(&request([1.0, -2.0, 0.5, 3.0]))
        .expect("forward pass succeeds");

    let DecisionOutcome::Classification(classification) = &response.decision.outcome else {
        panic!("expected a classification outcome");
    };
    assert_eq!(classification.labels.len(), 2);
    let total: f64 = classification.labels.iter().map(|(_, p)| p.value()).sum();
    assert!((total - 1.0).abs() < 1e-9, "softmax-normalised");
    assert!(response.decision.confidence.value() <= 1.0);
}

#[test]
fn infer_backend_is_deterministic_across_calls() {
    let backend = backend();
    let first = backend.decide(&request([0.5, 0.5, -1.0, 2.0])).unwrap();
    let second = backend.decide(&request([0.5, 0.5, -1.0, 2.0])).unwrap();
    assert_eq!(first, second, "interpreted runtime is a pure function");
}

#[test]
fn wrong_feature_count_is_a_malformed_request() {
    let backend = backend();
    let bad = IntelligenceRequest::new(
        StructuredInput::new(Value::List(vec![Value::Number(1.0), Value::Number(2.0)])),
        DecisionKind::Classification,
    )
    .with_candidates(vec![
        Candidate::new("negative".to_owned()),
        Candidate::new("positive".to_owned()),
    ]);
    let error = backend.decide(&bad).expect_err("feature mismatch");
    assert!(error.to_string().contains("features"));
}

#[test]
fn infer_backend_shares_the_arc_across_threads() {
    let backend: Arc<InferClassificationBackend> = Arc::new(backend());
    let handles: Vec<_> = (0..4)
        .map(|index| {
            let backend = Arc::clone(&backend);
            std::thread::spawn(move || {
                backend
                    .decide(&request([index as f64 + 0.1, 1.0, -0.5, 2.0]))
                    .expect("thread-safe forward pass")
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("worker thread");
    }
}
