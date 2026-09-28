//! Demonstration: model cascade (todo.md Phase 18).
//!
//! A free local specialist is tried first; the confidence policy escalates to a stronger
//! backend when the answer falls below the bar, and the result is cached.
//! `cargo run -p tpt-intellect --example model_cascade`

#![allow(missing_docs)]

use std::sync::OnceLock;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_cache::{BackendIdentity, CachePolicy, DecisionCache};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_policy::{CachedCascade, Cascade, ConfidencePolicy};

#[derive(Debug)]
struct Tier {
    id: BackendId,
    confidence: f64,
}

impl Tier {
    fn new(name: &str, confidence: f64) -> Self {
        Self {
            id: BackendId::new(name),
            confidence,
        }
    }
}

impl BackendInfo for Tier {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: OnceLock<BackendCapabilities> = OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("tier"))
                .supporting(DecisionKind::Binary)
                .running_locally()
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for Tier {
    fn decide(
        &self,
        _request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::True,
                    probability: Probability::clamped(self.confidence),
                }),
                Confidence::new(self.confidence).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn main() {
    let ladder: Vec<Box<dyn IntelligenceBackend<String>>> = vec![
        Box::new(Tier::new("local-specialist", 0.75)),
        Box::new(Tier::new("cloud-strong", 0.98)),
    ];
    let policy = ConfidencePolicy::finalize_at(Confidence::new(0.95).unwrap());
    let cache = DecisionCache::new(CachePolicy::new().with_max_entries(64));
    let identity = BackendIdentity::new(BackendId::new("cascade")).with_model_version("1");
    let cascade = CachedCascade::new(Cascade::over(&ladder, &policy), &cache, identity);

    for ticket in ["ticket-1", "ticket-1", "ticket-2"] {
        let request = IntelligenceRequest::new(
            StructuredInput::new(Value::Text(ticket.to_owned())),
            DecisionKind::Binary,
        );
        let (outcome, origin) = cascade.run(&request);
        match outcome.response() {
            Some(response) => println!(
                "{ticket}: {:?} via {} ({}), confidence {:.2}",
                origin,
                response.metadata.backend.0,
                if outcome.backend_calls() > 1 {
                    "escalated"
                } else {
                    "first rung"
                },
                response.decision.confidence.value()
            ),
            None => println!(
                "{ticket}: abstained after {} calls",
                outcome.backend_calls()
            ),
        }
    }
}
