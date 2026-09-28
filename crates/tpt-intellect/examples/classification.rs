//! Demonstration: minimal classification (todo.md Phase 18).
//!
//! A structured question with labeled candidates, answered by the deterministic reference
//! backend; the application matches on the typed result. Run with:
//! `cargo run -p tpt-intellect --example classification`

#![allow(missing_docs)]

use tpt_intellect_backend::IntelligenceBackend;
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput, Value,
};
use tpt_intellect_remote::jev::JevStyleBackend;

fn main() {
    // The Jev-pattern backend is classification-first (see tpt-intellect-remote::jev).
    let backend = JevStyleBackend::new();
    let request: IntelligenceRequest<String> = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "scene".into(),
            Value::Text("warehouse-aisle-3".into()),
        )])),
        DecisionKind::Classification,
    )
    .with_candidates(vec![
        Candidate::with_id("forklift", "forklift".to_owned()),
        Candidate::with_id("worker", "worker".to_owned()),
        Candidate::with_id("crate", "crate".to_owned()),
    ]);

    let response: tpt_intellect_core::IntelligenceResponse<String> =
        backend.decide(&request).expect("answers");
    match &response.decision.outcome {
        DecisionOutcome::Classification(classification) => {
            println!("provenance: backend={:?}", response.metadata.backend.0);
            for (label, probability) in &classification.labels {
                println!("  {label}: {:.3}", probability.value());
            }
            let best = classification
                .labels
                .iter()
                .max_by(|a, b| a.1.value().total_cmp(&b.1.value()))
                .expect("labels present");
            // Deterministic application logic consumes the typed result.
            println!("route to: {} lane", best.0);
        }
        tpt_intellect_core::DecisionOutcome::Abstain(abstention) => {
            println!("backend abstained: {:?}", abstention.reason);
        }
        _ => println!("unexpected outcome kind"),
    }
}
