//! Demonstration: an ERP-style invoice approval decision (todo.md Phase 18).
//!
//! The intelligence layer estimates approval risk; the deterministic application policy —
//! amount thresholds plus the typed decision — owns the action. Abstention routes to a
//! human. This is the spec §18 boundary in miniature.
//! `cargo run -p tpt-intellect --example erp_decision`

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
struct RiskModel {
    id: BackendId,
}

impl BackendInfo for RiskModel {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: OnceLock<BackendCapabilities> = OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("risk-model")).supporting(DecisionKind::Binary)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for RiskModel {
    fn decide(
        &self,
        request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        // The risk model "knows" vendor risk from the evidence fields.
        let risky = match &request.input.value {
            Value::Fields(fields) => fields
                .iter()
                .any(|(key, value)| key == "country_risk" && *value == Value::Number(3.0)),
            _ => false,
        };
        let confidence = if risky { 0.55 } else { 0.93 };
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if risky {
                        BinaryOutcome::True // risky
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

/// The deterministic application policy. Returns the *action* — the intelligence layer
/// never executes this itself (spec §18).
fn approval_action(amount: f64, answer: Option<bool>, confidence: f64) -> &'static str {
    match answer {
        Some(true) if amount >= 10_000.0 => "route to fraud review",
        Some(true) => "reject invoice",
        Some(false) if confidence >= 0.9 && amount < 1_000.0 => "auto-approve",
        Some(false) => "approve with manager sign-off",
        // Abstention or unusable answer: a human decides.
        None => "route to human reviewer",
    }
}

fn main() {
    let model: &'static RiskModel = Box::leak(Box::new(RiskModel {
        id: BackendId::new("risk-model"),
    }));
    let confidence_floor = Confidence::new(0.9).unwrap();

    let invoices: Vec<(&str, f64, f64)> = vec![
        ("INV-1001", 250.0, 1.0),    // low risk, small: auto-approve
        ("INV-1002", 25_000.0, 1.0), // risky + large: fraud review
        ("INV-1003", 4_000.0, 3.0),  // low confidence: human
    ];

    for (invoice, amount, country_risk) in invoices {
        let request: IntelligenceRequest<String> = IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                ("invoice".into(), Value::Text(invoice.to_owned())),
                ("amount".into(), Value::Number(amount)),
                ("country_risk".into(), Value::Number(country_risk)),
            ])),
            DecisionKind::Binary, // "is this invoice risky?"
        );

        let response = model.decide(&request).expect("risk model answers");
        let answer = match &response.decision.outcome {
            DecisionOutcome::Binary(binary) => Some(binary.outcome == BinaryOutcome::True),
            tpt_intellect_core::DecisionOutcome::Abstain(_) => None,
            _ => None,
        };
        let usable = answer.is_some() && response.decision.confidence.meets(confidence_floor);

        let action = if usable {
            approval_action(amount, answer, response.decision.confidence.value())
        } else {
            approval_action(amount, None, 0.0)
        };
        println!("{invoice} (€{amount:.0}): {action}");
    }
}
