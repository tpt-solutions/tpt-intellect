//! Demonstration: minimal choice over candidates (todo.md Phase 18).
//! `cargo run -p tpt-intellect --example choice`

#![allow(missing_docs)]

use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend};
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput, Value,
};

fn main() {
    let backend = ReferenceBackend::new(tpt_intellect_backend::ReferenceConfig::default());
    let request: IntelligenceRequest<String> = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "job".into(),
            Value::Text("dispatch-17".into()),
        )])),
        DecisionKind::Choice,
    )
    .with_candidates(vec![
        Candidate::with_id("tech-a", "alice".to_owned()),
        Candidate::with_id("tech-b", "bob".to_owned()),
        Candidate::with_id("tech-c", "carol".to_owned()),
    ]);

    let response: tpt_intellect_core::IntelligenceResponse<String> =
        backend.decide(&request).expect("answers");
    match &response.decision.outcome {
        DecisionOutcome::Choice(choice) => {
            println!(
                "chosen: {} (confidence {:.2})",
                choice.chosen,
                response.decision.confidence.value()
            );
            for (candidate, probability) in &choice.distribution {
                println!("  {candidate}: {:.3}", probability.value());
            }
        }
        tpt_intellect_core::DecisionOutcome::Abstain(abstention) => {
            println!("abstained: {:?}", abstention.reason);
        }
        _ => println!("unexpected outcome kind"),
    }
}
