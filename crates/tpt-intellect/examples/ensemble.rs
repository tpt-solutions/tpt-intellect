//! Demonstration: ensemble with weighted voting (todo.md Phase 18).
//! `cargo run -p tpt-intellect --example ensemble`

#![allow(missing_docs)]

use std::sync::OnceLock;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_ensemble::{Ensemble, EnsembleMember, WeightedVoting};

#[derive(Debug)]
struct Voter {
    id: BackendId,
    salt: u64,
}

impl Voter {
    fn new(salt: u64) -> Self {
        Self {
            id: BackendId::new(format!("voter-{salt}")),
            salt,
        }
    }

    fn answer(&self, subject: &str) -> bool {
        let mut hash = 0xcbf2_9ce4_8422_2325 ^ self.salt;
        for byte in subject.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash % 3 != 0 // two of three seeds agree on "approve"
    }
}

impl BackendInfo for Voter {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: OnceLock<BackendCapabilities> = OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("voter")).supporting(DecisionKind::Binary)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for Voter {
    fn decide(
        &self,
        request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        let answer = match &request.input.value {
            Value::Text(subject) => self.answer(subject),
            _ => false,
        };
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if answer {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::new(0.8).unwrap(),
                }),
                Confidence::new(0.8).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn main() {
    let voters: Vec<Voter> = (1..=3).map(Voter::new).collect();
    let members: Vec<EnsembleMember<String>> = voters
        .iter()
        .map(|voter| EnsembleMember::new(voter))
        .collect();
    let strategy = WeightedVoting;
    let panel = Ensemble::new("approval-panel", members, &strategy);

    for subject in ["invoice-a", "invoice-b", "invoice-c"] {
        let request = IntelligenceRequest::new(
            StructuredInput::new(Value::Text(subject.to_owned())),
            DecisionKind::Binary,
        );
        let response = panel.decide(&request).expect("panel answers");
        match &response.decision.outcome {
            DecisionOutcome::Binary(binary) => println!(
                "{subject}: panel vote {:?} at {:.2} share ({})",
                binary.outcome == BinaryOutcome::True,
                binary.probability.value(),
                response.metadata.diagnostics.as_deref().unwrap_or_default()
            ),
            _ => println!("{subject}: unexpected outcome"),
        }
    }
}
