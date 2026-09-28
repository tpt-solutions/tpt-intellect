//! Demonstration: ranking candidates (todo.md Phase 18).
//! `cargo run -p tpt-intellect --example ranking`

#![allow(missing_docs)]

use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend};
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput, Value,
};

fn main() {
    let backend = ReferenceBackend::new(tpt_intellect_backend::ReferenceConfig::default());
    let request: IntelligenceRequest<String> = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "queue".into(),
            Value::Text("maintenance".into()),
        )])),
        DecisionKind::Ranking,
    )
    .with_candidates(vec![
        Candidate::with_id("job-1", "replace-filter".to_owned()),
        Candidate::with_id("job-2", "recalibrate".to_owned()),
        Candidate::with_id("job-3", "inspect-belt".to_owned()),
    ]);

    let response: tpt_intellect_core::IntelligenceResponse<String> =
        backend.decide(&request).expect("answers");
    match &response.decision.outcome {
        DecisionOutcome::Ranking(ranking) => {
            println!(
                "maintenance order (confidence {:.2}):",
                response.decision.confidence.value()
            );
            for (position, job) in ranking.order.iter().enumerate() {
                println!("  {}. {job}", position + 1);
            }
        }
        tpt_intellect_core::DecisionOutcome::Abstain(abstention) => {
            println!("abstained: {:?}", abstention.reason);
        }
        _ => println!("unexpected outcome kind"),
    }
}
