//! The sensor/telemetry demonstration (todo.md Phase 11): a temperature feed flows through
//! a bounded `StreamProcessor` into a threshold-anomaly backend, showing incremental
//! decisions, sliding-window context, backpressure under overload, and cancellation.
//!
//! Run with:
//!
//! ```sh
//! cargo run -p tpt-intellect-stream --example telemetry_monitor
//! ```

#![allow(missing_docs)]

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, Value,
};
use tpt_intellect_stream::{Admission, Reading, StreamConfig, StreamProcessor};

const LIMIT_CELSIUS: f64 = 80.0;

#[derive(Debug)]
struct ThresholdDetector {
    id: BackendId,
}

impl BackendInfo for ThresholdDetector {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("threshold-detector"))
                .supporting(DecisionKind::Binary)
                .running_locally()
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Reading> for ThresholdDetector {
    fn decide(
        &self,
        request: &IntelligenceRequest<Reading>,
    ) -> Result<IntelligenceResponse<Reading>, BackendError> {
        let field = |key: &str| match &request.input.value {
            Value::Fields(fields) => {
                fields
                    .iter()
                    .find(|(name, _)| name == key)
                    .and_then(|(_, value)| match value {
                        Value::Number(number) => Some(*number),
                        _ => None,
                    })
            }
            _ => None,
        };
        let (Some(reading), Some(mean)) = (field("reading"), field("window_mean")) else {
            return Err(BackendError::MalformedRequest {
                reason: "missing reading/window_mean".into(),
            });
        };
        let anomalous = reading > LIMIT_CELSIUS;
        // Confidence grows with distance from the limit and window agreement.
        let confidence =
            (0.7 + (reading - LIMIT_CELSIUS).abs() / 200.0 + (reading - mean).abs() / 400.0)
                .min(0.999);
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if anomalous {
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
    let detector = ThresholdDetector {
        id: BackendId::new("threshold-detector"),
    };
    let config = StreamConfig::new()
        .with_window_capacity(16)
        .with_inbox_capacity(8)
        .with_outbox_capacity(4)
        .with_items_per_pump(4);
    let mut stream = StreamProcessor::new(&detector, config);
    let token = stream.token();

    println!(
        "telemetry monitor: limit {LIMIT_CELSIUS} °C, window {}, inbox {}, outbox {}",
        config.window_capacity, config.inbox_capacity, config.outbox_capacity
    );

    let mut anomalies = 0;
    let mut rejections = 0;
    for sequence in 0..120u64 {
        // A feed with a heat spike in the middle.
        let value = match sequence {
            50..=59 => 85.0 + f64::from(sequence as u8 % 10),
            _ => 58.0 + (sequence % 7) as f64,
        };

        // The producer checks the shared token before offering.
        if token.is_cancelled() {
            println!("producer: cancelled, stopping at sequence {sequence}");
            break;
        }
        if let Admission::Rejected { .. } = stream.offer(Reading::new(sequence, value)) {
            rejections += 1; // backpressure: slow the producer, retry next tick
        }

        if sequence % 3 == 0 {
            stream.pump();
            for decision in stream.drain() {
                match decision.outcome {
                    Ok(response) => {
                        let tpt_intellect_core::DecisionOutcome::Binary(binary) =
                            &response.decision.outcome
                        else {
                            continue;
                        };
                        if binary.outcome == BinaryOutcome::True {
                            anomalies += 1;
                            println!(
                                "  ANOMALY at seq {}: {:.1} °C (confidence {:.2})",
                                decision.reading.sequence,
                                decision.reading.value,
                                response.decision.confidence.value()
                            );
                        }
                    }
                    Err(error) => println!("  fault at seq {}: {error}", decision.reading.sequence),
                }
            }
        }
    }

    // Drain whatever remains, then cancel: the producer and processor both stop.
    stream.pump();
    let drained = stream.drain().count();
    stream.cancel();
    assert_eq!(stream.pump(), 0, "cancelled streams do not process");

    let stats = stream.stats();
    println!(
        "summary: {anomalies} anomalies, {drained} drained, {rejections} backpressured offers"
    );
    println!(
        "stats: offered {} admitted {} rejected {} window_evicted {} processed {}",
        stats.offered, stats.admitted, stats.rejected, stats.window_evicted, stats.processed
    );
    println!(
        "window bound held: {} of {}",
        stream.window_snapshot().len(),
        config.window_capacity
    );
}
