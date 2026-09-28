//! Demonstration: edge/IoT decision loop (todo.md Phase 18).
//!
//! A battery-constrained edge device runs a free local specialist behind a guard, streaming
//! readings through bounded windows and escalating nothing — abstention goes to the log.
//! `cargo run -p tpt-intellect --example edge_iot`

#![allow(missing_docs)]

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata,
};
use tpt_intellect_guards::{Guarded, Limits};
use tpt_intellect_specialist::{
    CalibrationInfo, CalibrationMethod, ModelLineage, SpecialistMetadata, SpecialistModel,
};
use tpt_intellect_stream::{Reading, StreamConfig, StreamProcessor};

/// A distilled temperature-threshold specialist: deterministic, free, local.
#[derive(Debug)]
struct EdgeThermometer {
    id: BackendId,
}

impl EdgeThermometer {
    fn metadata() -> SpecialistMetadata {
        SpecialistMetadata {
            domain: "edge-temperature".to_owned(),
            lineage: ModelLineage {
                version: "1.0.0".to_owned(),
                teacher: Some("cloud-thermometer-v5".to_owned()),
                distillation_method: "response-distillation".to_owned(),
                dataset_snapshot: "edge-telemetry-2026-08".to_owned(),
            },
            calibration: CalibrationInfo {
                method: CalibrationMethod::DuringTraining,
                expected_accuracy: Probability::new(0.97).unwrap(),
                evaluated_on: 8_192,
            },
        }
    }
}

impl BackendInfo for EdgeThermometer {
    fn id(&self) -> &BackendId {
        static ID: OnceLock<BackendId> = OnceLock::new();
        ID.get_or_init(|| BackendId::new("edge-thermometer"))
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: OnceLock<BackendCapabilities> = OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("edge-thermometer"))
                .supporting(DecisionKind::Binary)
                .running_locally()
                .with_tags(["deterministic", "offline", "edge"])
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Reading> for EdgeThermometer {
    fn decide(
        &self,
        request: &IntelligenceRequest<Reading>,
    ) -> Result<IntelligenceResponse<Reading>, BackendError> {
        let reading = request
            .candidates
            .last()
            .map(|candidate| candidate.value)
            .unwrap_or(Reading::new(0, 0.0));
        let overheating = reading.value > 80.0;
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if overheating {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::new(0.96).unwrap(),
                }),
                Confidence::new(0.96).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn main() {
    // Deploy the specialist (metadata contract enforced at construction).
    let inner = EdgeThermometer {
        id: BackendId::new("edge-thermometer"),
    };
    let mut specialist = SpecialistModel::<Reading, _>::deploy(
        "edge-thermometer",
        EdgeThermometer::metadata(),
        inner.capabilities().clone(),
        move |request: &IntelligenceRequest<Reading>| inner.decide(request),
    )
    .expect("complete metadata deploys");

    // Guard it (edge devices face noisy buses and flaky sensors).
    specialist.set_health(Health::Ready);
    let guarded = Guarded::new(
        Arc::new(specialist),
        Limits::new()
            .with_max_input_bytes(2_048)
            .with_max_candidates(64)
            .with_execution_timeout(Duration::from_millis(100)),
    );

    // Stream the sensor feed through bounded windows.
    let config = StreamConfig::new()
        .with_window_capacity(8)
        .with_inbox_capacity(8)
        .with_outbox_capacity(4)
        .with_items_per_pump(4);
    let mut stream = StreamProcessor::new(&guarded, config);

    let feed: Vec<f64> = (0..40)
        .map(|index| {
            if (20..28).contains(&index) {
                82.0 + f64::from(index % 6) // a heat spike
            } else {
                60.0 + (index % 5) as f64
            }
        })
        .collect();

    let mut anomalies = 0;
    for (sequence, value) in feed.iter().enumerate() {
        stream.offer(Reading::new(sequence as u64, *value));
        stream.pump();
        for decision in stream.drain() {
            match decision.outcome {
                Ok(response) => {
                    if let tpt_intellect_core::DecisionOutcome::Binary(binary) =
                        &response.decision.outcome
                    {
                        if binary.outcome == BinaryOutcome::True {
                            anomalies += 1;
                            println!(
                                "seq {}: OVERHEATING at {:.1} °C (lineage: {})",
                                decision.reading.sequence,
                                decision.reading.value,
                                response.metadata.diagnostics.as_deref().unwrap_or_default()
                            );
                        }
                    }
                }
                Err(error) => println!(
                    "seq {}: sensor fault isolated: {error}",
                    decision.reading.sequence
                ),
            }
        }
    }
    println!("edge loop complete: {anomalies} overheating readings, window bound held");
}
