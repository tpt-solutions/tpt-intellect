//! Provenance integrity tests (todo.md Phase 12, "add provenance integrity tests").
//!
//! The integrity contract, enforced here from both directions:
//!
//! 1. **Sensitivity** — changing *any* deterministic field of a provenance record changes
//!    its replay digest (mutations that would silently alias an audit trail fail loudly);
//! 2. **Stability** — identical provenance yields identical digests, across construction
//!    order and serialization round-trips;
//! 3. **Fidelity** — the recorder captures what the backend actually did (identity,
//!    attempts, cache origin, latency presence) and stamping preserves the response.

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_provenance::{
    ConfidenceSemantics, ConfigRecord, DecisionProvenance, ExecutionMetadata, LineageRef,
    ModelIdentity, ProvenanceRecorder, ReplayMetadata,
};

fn fixture() -> DecisionProvenance {
    DecisionProvenance {
        backend: BackendId::new("reference"),
        model: ModelIdentity::new("reference-model", "1.0.0").with_architecture("deterministic"),
        configuration: ConfigRecord::new()
            .with_entry("confidence.target", "0.9")
            .with_entry("cascade.gate", "information_gain"),
        execution: ExecutionMetadata {
            latency: Some(core::time::Duration::from_millis(5)),
            attempts: 1,
            cached: false,
        },
        confidence_semantics: ConfidenceSemantics::Calibrated {
            method: "post-hoc".to_owned(),
            expected_accuracy: Probability::new(0.94).unwrap(),
            evaluated_on: 4_096,
        },
        lineage: Some(LineageRef {
            version: "1.2.0".to_owned(),
            teacher: Some("teacher-v3".to_owned()),
            method: "logit-distillation".to_owned(),
            dataset_snapshot: "snap-09".to_owned(),
        }),
        replay: ReplayMetadata {
            deterministic: true,
            digest: 0,
        },
    }
}

fn mutations() -> Vec<(&'static str, DecisionProvenance)> {
    let mut list = Vec::new();
    let mut backend = fixture();
    backend.backend = BackendId::new("other");
    list.push(("backend", backend));

    let mut model = fixture();
    model.model.version = "2.0.0".to_owned();
    list.push(("model version", model));

    let mut architecture = fixture();
    architecture.model.architecture = None;
    list.push(("model architecture", architecture));

    let mut config = fixture();
    config
        .configuration
        .set_entry("confidence.target".into(), "0.95".into());
    list.push(("config value", config));

    let mut extra_config = fixture();
    extra_config
        .configuration
        .set_entry("cascade.path".into(), "local-then-remote".into());
    list.push(("config entry added", extra_config));

    let mut semantics = fixture();
    semantics.confidence_semantics = ConfidenceSemantics::Raw;
    list.push(("confidence semantics", semantics));

    let mut method = fixture();
    if let ConfidenceSemantics::Calibrated {
        method: calibration_method,
        ..
    } = &mut method.confidence_semantics
    {
        *calibration_method = "during-training".to_owned();
    }
    list.push(("calibration method", method));

    let mut evaluated = fixture();
    if let ConfidenceSemantics::Calibrated { evaluated_on, .. } =
        &mut evaluated.confidence_semantics
    {
        *evaluated_on = 8_192;
    }
    list.push(("calibration cases", evaluated));

    let mut lineage = fixture();
    lineage.lineage.as_mut().unwrap().dataset_snapshot = "snap-10".to_owned();
    list.push(("lineage snapshot", lineage));

    let mut deterministic = fixture();
    deterministic.replay.deterministic = false;
    list.push(("determinism declaration", deterministic));

    list
}

#[test]
fn digest_is_sensitive_to_every_field() {
    let baseline = fixture().digest();
    for (name, mutated) in mutations() {
        assert_ne!(
            mutated.digest(),
            baseline,
            "mutating the {name} must change the digest"
        );
    }
}

#[test]
fn execution_observations_are_deliberately_outside_the_digest() {
    // Attempts, cache origin and latency are observations about *how* the decision was
    // reached, not determinants of the decision itself. They are recorded for audit but
    // excluded from the replay digest, exactly like latency.
    let baseline = fixture().digest();

    let mut attempts = fixture();
    attempts.execution.attempts = 7;
    assert_eq!(attempts.digest(), baseline, "attempts are observational");

    let mut cached = fixture();
    cached.execution.cached = true;
    assert_eq!(cached.digest(), baseline, "cache origin is observational");

    let mut latency = fixture();
    latency.execution.latency = Some(core::time::Duration::from_secs(9));
    assert_eq!(latency.digest(), baseline, "latency is observational");
}

#[test]
fn digest_is_stable_across_construction_and_serialization() {
    let baseline = fixture().digest();
    assert_eq!(fixture().digest(), baseline, "same fields, same digest");

    // Field order in the configuration record does not matter: canonical sorting.
    let reordered = DecisionProvenance {
        configuration: ConfigRecord::new()
            .with_entry("cascade.gate", "information_gain")
            .with_entry("confidence.target", "0.9"),
        ..fixture()
    };
    assert_eq!(reordered.digest(), baseline, "config order is canonical");

    #[cfg(feature = "serde")]
    {
        let encoded = serde_json::to_vec(&fixture()).expect("serialize");
        let decoded: DecisionProvenance = serde_json::from_slice(&encoded).expect("deserialize");
        assert_eq!(
            decoded.digest(),
            baseline,
            "survives a serialization round trip"
        );
    }
}

/// A stub backend whose responses are predictable enough to audit.
#[derive(Debug)]
struct Stub {
    id: BackendId,
}

impl BackendInfo for Stub {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("stub")).supporting(DecisionKind::Binary)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for Stub {
    fn decide(
        &self,
        _request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::True,
                    probability: Probability::new(0.9).unwrap(),
                }),
                Confidence::new(0.9).unwrap(),
            ),
            ResultMetadata::from_backend(BackendId::new("stub")),
        ))
    }
}

fn binary_request() -> IntelligenceRequest<String> {
    IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
}

#[test]
fn the_recorder_captures_execution_and_declared_facts() {
    let stub = Stub {
        id: BackendId::new("stub"),
    };
    let recorder = ProvenanceRecorder::new(&stub, ModelIdentity::new("stub-model", "2.1.0"))
        .with_configuration(ConfigRecord::new().with_entry("cascade.gate", "information_gain"))
        .with_calibration(ConfidenceSemantics::Calibrated {
            method: "post-hoc".to_owned(),
            expected_accuracy: Probability::new(0.9).unwrap(),
            evaluated_on: 2_048,
        })
        .with_lineage(LineageRef {
            version: "3.0.0".to_owned(),
            teacher: Some("teacher".to_owned()),
            method: "distillation".to_owned(),
            dataset_snapshot: "snap".to_owned(),
        })
        .deterministic();

    let record = recorder
        .record_with_attempts(&binary_request(), 3, true)
        .expect("records");
    let provenance = &record.provenance;
    assert_eq!(provenance.backend.0, "stub", "backend identity recorded");
    assert_eq!(provenance.model.name, "stub-model");
    assert_eq!(provenance.model.version, "2.1.0");
    assert_eq!(provenance.execution.attempts, 3);
    assert!(provenance.execution.cached);
    assert!(provenance.execution.latency.is_some(), "latency observed");
    assert!(provenance.replay.deterministic);
    assert_ne!(provenance.replay.digest, 0);

    // Two records of the same backend+config carry identical digests — latency excluded.
    let again = recorder
        .record_with_attempts(&binary_request(), 3, true)
        .unwrap();
    assert_eq!(again.provenance.digest(), provenance.digest());
}

#[test]
fn stamping_renders_provenance_into_the_response() {
    let stub = Stub {
        id: BackendId::new("stub"),
    };
    let recorder = ProvenanceRecorder::new(&stub, ModelIdentity::new("stub-model", "2.1.0"))
        .with_configuration(ConfigRecord::new().with_entry("cascade.gate", "information_gain"))
        .deterministic();

    let record = recorder.record(&binary_request()).unwrap();
    let response = record.into_stamped_response();
    let diagnostics = response.metadata.diagnostics.as_deref().unwrap();
    assert!(diagnostics.contains("provenance: backend=stub"));
    assert!(diagnostics.contains("model=stub-model:2.1.0"));
    assert!(diagnostics.contains("cascade.gate=information_gain"));
    assert!(diagnostics.contains("replay=deterministic"));

    // A response that already carried diagnostics keeps them ahead of the stamp.
    let second = recorder.record(&binary_request()).unwrap();
    let mut attributed = second;
    attributed.response.metadata.diagnostics = Some("model-internal".to_owned());
    let stamped = attributed.into_stamped_response();
    let diagnostics = stamped.metadata.diagnostics.as_deref().unwrap();
    assert!(diagnostics.starts_with("model-internal | provenance:"));
}
