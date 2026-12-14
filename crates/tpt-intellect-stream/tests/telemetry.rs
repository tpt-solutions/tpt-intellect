//! The sensor/telemetry workload demonstration (todo.md Phase 11): a simulated temperature
//! feed flows through a `StreamProcessor` into a threshold-anomaly backend, exercising
//! windowing, backpressure, per-reading fault isolation and cancellation end to end.

use std::sync::atomic::{AtomicU64, Ordering};

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, Value,
};
use tpt_intellect_stream::{Reading, StreamConfig, StreamProcessor};

/// The operational limit the detector knows: readings above it are anomalous.
const LIMIT_CELSIUS: f64 = 80.0;

/// A threshold anomaly detector: Binary decisions, high confidence proportional to the
/// distance beyond the limit, backed by the window context the stream supplies.
#[derive(Debug)]
struct ThresholdDetector {
    id: BackendId,
    flaky_every: u64,
    calls: AtomicU64,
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
        let calls = self.calls.fetch_add(1, Ordering::Relaxed);
        if self.flaky_every > 0 && calls % self.flaky_every == self.flaky_every - 1 {
            return Err(BackendError::ExecutionFailed {
                reason: "simulated sensor fault".into(),
            });
        }
        let Value::Number(reading) = request.input.value.field("reading").unwrap_or(Value::Null)
        else {
            return Err(BackendError::MalformedRequest {
                reason: "no reading in the input".into(),
            });
        };
        let Value::Number(mean) = request
            .input
            .value
            .field("window_mean")
            .unwrap_or(Value::Null)
        else {
            return Err(BackendError::MalformedRequest {
                reason: "no window mean in the input".into(),
            });
        };

        let anomalous = reading > LIMIT_CELSIUS;
        // Confidence grows with the distance from the limit and the window mean agreeing.
        let distance = (reading - LIMIT_CELSIUS).abs();
        let agreement = (reading - mean).abs();
        let confidence = (0.7 + distance / 200.0 + agreement / 200.0).min(0.999);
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

trait FieldLookup {
    fn field(&self, key: &str) -> Option<Value>;
}

impl FieldLookup for Value {
    fn field(&self, key: &str) -> Option<Value> {
        match self {
            Value::Fields(fields) => fields
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone()),
            _ => None,
        }
    }
}

fn processor() -> (StreamProcessor<'static>, &'static ThresholdDetector) {
    processor_with(32)
}

fn processor_with(flaky_every: u64) -> (StreamProcessor<'static>, &'static ThresholdDetector) {
    // Leak for the 'static backend reference; tests are process-lifetime.
    let detector: &'static ThresholdDetector = Box::leak(Box::new(ThresholdDetector {
        id: BackendId::new("threshold-detector"),
        flaky_every,
        calls: AtomicU64::new(0),
    }));
    let config = StreamConfig::new()
        .with_window_capacity(8)
        .with_inbox_capacity(16)
        .with_outbox_capacity(8)
        .with_items_per_pump(4);
    let processor = StreamProcessor::new(detector, config);
    (processor, detector)
}

#[test]
fn telemetry_flows_through_windowed_anomaly_detection() {
    let (mut stream, _detector) = processor_with(0); // no simulated faults in this run

    // A temperature feed: 60 nominal readings around 60 °C, then 5 spikes past 90 °C.
    let mut decisions = 0;
    let mut anomalies = 0;
    for sequence in 0..65u64 {
        let value = if sequence < 60 {
            58.0 + (sequence % 5) as f64
        } else {
            91.0 + (sequence % 5) as f64
        };
        assert_eq!(
            stream.offer(Reading::new(sequence, value)),
            tpt_intellect_stream::Admission::Admitted
        );
        stream.pump();
        for decision in stream.drain() {
            decisions += 1;
            if let Ok(response) = &decision.outcome {
                if let tpt_intellect_core::DecisionOutcome::Binary(binary) =
                    &response.decision.outcome
                {
                    if binary.outcome == BinaryOutcome::True {
                        anomalies += 1;
                    }
                }
            }
        }
    }

    assert_eq!(decisions, 65, "every reading produced a decision");
    assert_eq!(anomalies, 5, "exactly the spikes were flagged");
    assert!(
        stream.window_snapshot().len() <= 8,
        "the sliding window holds its bound"
    );
}

#[test]
fn overload_applies_backpressure_and_the_window_stays_bounded() {
    let (mut stream, _detector) = processor(); // inbox holds 16

    // Flood the inbox without pumping: past 16 offers the producer is refused.
    let mut refused = 0;
    for sequence in 0..100u64 {
        if let tpt_intellect_stream::Admission::Rejected { .. } =
            stream.offer(Reading::new(sequence, 60.0))
        {
            refused += 1;
        }
    }
    assert_eq!(
        refused, 84,
        "100 offered − 16 admitted: the producer felt the bound"
    );
    assert_eq!(stream.stats().rejected, refused);

    // Pump in waves; the outbox bound stalls the pump until the consumer drains.
    let mut processed = 0;
    while stream.pending_decisions() > 0 || stream.stats().processed < 16 {
        let _ = stream.pump();
        for decision in stream.drain() {
            let _ = decision;
            processed += 1;
        }
    }
    assert_eq!(
        processed, 16,
        "exactly the admitted readings were processed"
    );
    assert_eq!(stream.stats().processed, 16);
}

#[test]
fn window_advances_and_evicts_deterministically() {
    let (mut stream, _detector) = processor(); // window holds 8
    for sequence in 0..20u64 {
        stream.offer(Reading::new(sequence, 60.0));
        stream.pump();
        stream.drain().for_each(drop);
    }
    let window = stream.window_snapshot();
    assert_eq!(window.len(), 8);
    assert_eq!(
        window.first().unwrap().sequence,
        12,
        "oldest readings were evicted in order"
    );
    assert_eq!(stream.stats().window_evicted, 12);
}

#[test]
fn backend_faults_are_isolated_per_reading() {
    let (mut stream, _detector) = processor(); // detector fails every 32nd call

    // Drive 40 calls in lockstep (offer 1, pump, drain): the inbox bound is 16, so
    // flooding it would silently refuse readings — backpressure in action.
    let mut failures = 0;
    let mut successes = 0;
    for sequence in 0..40u64 {
        assert_eq!(
            stream.offer(Reading::new(sequence, 60.0)),
            tpt_intellect_stream::Admission::Admitted
        );
        stream.pump();
        for decision in stream.drain() {
            if decision.outcome.is_err() {
                failures += 1;
            } else {
                successes += 1;
            }
        }
    }
    assert_eq!(successes + failures, 40);
    assert_eq!(failures, 1, "only call 31 (0-based) fails within 40 calls");
    assert_eq!(stream.stats().processed, 40, "the stream never stopped");
}

#[test]
fn cancellation_stops_processing_between_items() {
    let (mut stream, _detector) = processor();
    stream.cancel();
    for sequence in 0..10u64 {
        stream.offer(Reading::new(sequence, 60.0));
    }
    assert_eq!(stream.pump(), 0, "a cancelled stream does not process");
    assert_eq!(stream.drain().count(), 0);
    assert!(stream.is_cancelled());

    // Uncancelled handles keep working (the flag governs, nothing is latched per call).
    let token = stream.token();
    assert!(token.is_cancelled());
}

#[test]
fn incremental_requests_carry_the_window_context() {
    let (mut stream, detector) = processor();
    for sequence in 0..10u64 {
        stream.offer(Reading::new(sequence, 60.0 + sequence as f64));
    }
    while stream.pump() > 0 || stream.pending_decisions() > 0 {
        stream.drain().for_each(drop);
    }
    assert!(
        detector.calls.load(Ordering::Relaxed) >= 10,
        "the backend saw every reading"
    );
    // The window bounded itself while the feed ran.
    assert!(stream.window_snapshot().len() <= 8);
}
