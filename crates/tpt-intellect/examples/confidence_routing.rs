//! Demonstration: confidence-aware routing (todo.md Phase 18).
//!
//! An economy backend answers first; the application routes on confidence — low-confidence
//! answers go to a premium backend. `cargo run -p tpt-intellect --example confidence_routing`

#![allow(missing_docs)]

use std::sync::OnceLock;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};

#[derive(Debug)]
struct TierBackend {
    id: BackendId,
    confidence_easy: f64,
    confidence_hard: f64,
}

impl TierBackend {
    fn new(name: &str, confidence_easy: f64, confidence_hard: f64) -> Self {
        Self {
            id: BackendId::new(name),
            confidence_easy,
            confidence_hard,
        }
    }
}

impl BackendInfo for TierBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: OnceLock<BackendCapabilities> = OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("tier")).supporting(DecisionKind::Binary)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for TierBackend {
    fn decide(
        &self,
        request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        let hard = match &request.input.value {
            Value::Text(subject) => subject.ends_with("-hard"),
            _ => false,
        };
        let confidence = if hard {
            self.confidence_hard
        } else {
            self.confidence_easy
        };
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if hard {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::clamped(confidence),
                }),
                Confidence::new(confidence).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn main() {
    let economy = TierBackend::new("economy", 0.95, 0.6);
    let premium = TierBackend::new("premium", 0.99, 0.97);
    let route_threshold = Confidence::new(0.9).unwrap();

    for subject in ["invoice-easy", "invoice-hard"] {
        let request = IntelligenceRequest::new(
            StructuredInput::new(Value::Text(subject.to_owned())),
            DecisionKind::Binary,
        );

        // Route on confidence: the economy tier answers first.
        let economy_response = economy.decide(&request).expect("answers");
        if economy_response.decision.confidence.meets(route_threshold) {
            let DecisionOutcome::Binary(binary) = &economy_response.decision.outcome else {
                continue;
            };
            println!(
                "{subject}: economy tier, answer {:?} at {:.2}",
                binary.outcome == BinaryOutcome::True,
                economy_response.decision.confidence.value()
            );
            continue;
        }

        // Low confidence: escalate to the premium tier.
        let premium_response = premium.decide(&request).expect("answers");
        let DecisionOutcome::Binary(binary) = &premium_response.decision.outcome else {
            continue;
        };
        println!(
            "{subject}: escalated to premium, answer {:?} at {:.2}",
            binary.outcome == BinaryOutcome::True,
            premium_response.decision.confidence.value()
        );
    }
}
