//! Integration tests for external backends (todo.md Phase 9): protocol round-trips,
//! capability discovery, subprocess IPC against the live `jev_service` binary, and the
//! verification that a Jev-pattern backend composes with the whole workspace stack
//! (cache, cascade, ensembles) through the generic abstraction.
#![cfg(feature = "serde")]

use std::sync::Arc;

use tpt_intellect_backend::{BackendInfo, IntelligenceBackend};
use tpt_intellect_cache::{BackendIdentity, CacheOrigin, CachePolicy, DecisionCache};
use tpt_intellect_core::{
    BackendId, Candidate, DecisionKind, IntelligenceRequest, IntelligenceResponse, StructuredInput,
    Value,
};
use tpt_intellect_ensemble::{Ensemble, EnsembleMember};
use tpt_intellect_policy::{
    Cascade, ConfidencePolicy, InformationGain, InformationGainGate, InformationPolicy,
    UncertaintyEstimator,
};
use tpt_intellect_remote::jev::JevStyleBackend;
use tpt_intellect_remote::{
    FnBackend, ModelInfo, ProtocolTransport, RemoteBackend, SubprocessTransport, in_process,
    serve_bytes,
};

fn classification_request() -> IntelligenceRequest<serde_json::Value> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "scene".to_owned(),
            Value::Text("street".to_owned()),
        )])),
        DecisionKind::Classification,
    )
    .with_candidates(vec![
        Candidate::with_id("l0", serde_json::json!("car")),
        Candidate::with_id("l1", serde_json::json!("person")),
        Candidate::with_id("l2", serde_json::json!("bike")),
    ])
}

/// The same question over `tpt_intellect_core::Value` payloads — the type the cache's
/// canonical keys require.
fn classification_request_core() -> IntelligenceRequest<Value> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "scene".to_owned(),
            Value::Text("street".to_owned()),
        )])),
        DecisionKind::Classification,
    )
    .with_candidates(vec![
        Candidate::with_id("l0", Value::Text("car".to_owned())),
        Candidate::with_id("l1", Value::Text("person".to_owned())),
        Candidate::with_id("l2", Value::Text("bike".to_owned())),
    ])
}

#[test]
fn jev_pattern_speaks_the_wire_protocol_end_to_end() {
    let jev: Arc<dyn IntelligenceBackend<serde_json::Value>> = Arc::new(JevStyleBackend::new());
    let remote = in_process(jev, JevStyleBackend::model_info());

    // Discovery: capabilities and model metadata learned over the wire.
    assert_eq!(remote.id().0, "jev-reference");
    assert!(remote.capabilities().supports(DecisionKind::Classification));
    assert!(!remote.capabilities().supports(DecisionKind::Score));
    assert_eq!(
        remote.model_info().architecture.as_deref(),
        Some("edge-detection-style")
    );

    // A typed decision, decoded back into a typed response.
    let response = remote
        .decide(&classification_request())
        .expect("remote answers");
    assert_eq!(response.metadata.backend.0, "jev-reference");
    assert!(!response.decision.is_abstention());
}

#[test]
fn subprocess_transport_speaks_to_the_live_jev_service() {
    let service = env!("CARGO_BIN_EXE_jev_service");
    let transport = SubprocessTransport::spawn(service, Vec::<&std::ffi::OsStr>::new().as_slice())
        .expect("spawn service");
    let remote = RemoteBackend::<serde_json::Value>::connect(Box::new(transport))
        .expect("discovery over the pipe");

    let response = remote
        .decide(&classification_request())
        .expect("decide over the pipe");
    assert_eq!(response.metadata.backend.0, "jev-reference");
    assert!(
        response
            .metadata
            .diagnostics
            .as_deref()
            .is_some_and(|diagnostics| diagnostics.contains("jev-pattern"))
    );
}

#[test]
fn a_jev_pattern_backend_composes_with_cache_cascade_and_ensembles() {
    // The payload type is `tpt_intellect_core::Value`: canonicalisable for the cache's keys and
    // serialisable for the wire.
    // As a cache-aside cascade rung...
    let jev: Arc<dyn IntelligenceBackend<Value>> = Arc::new(JevStyleBackend::new());
    let remote = in_process(Arc::clone(&jev), JevStyleBackend::model_info());
    let backends: Vec<Box<dyn IntelligenceBackend<Value>>> = vec![Box::new(remote)];
    let cache = DecisionCache::new(CachePolicy::new());
    let identity =
        BackendIdentity::new(BackendId::new("jev-reference")).with_model_version("0.1.0");
    let policy = ConfidencePolicy::finalize_at(tpt_intellect_core::Confidence::NONE);
    let estimator = UncertaintyEstimator;
    let gate = InformationGainGate::new(
        &estimator,
        InformationPolicy::new(InformationGain::new(0.5).unwrap(), 0.0),
    );
    let cascade = Cascade::over(&backends, &policy).with_gate(&gate);
    let cached = tpt_intellect_policy::CachedCascade::new(cascade, &cache, identity);

    let (first, origin) = cached.run(&classification_request_core());
    assert_eq!(origin, CacheOrigin::Fresh);
    let (second, origin) = cached.run(&classification_request_core());
    assert_eq!(origin, CacheOrigin::Cached);
    assert_eq!(first.response(), second.response());

    // ...and as an ensemble member (the ensemble itself is a backend, so the pattern
    // nests cleanly).
    let peer: Arc<dyn IntelligenceBackend<Value>> = Arc::new(JevStyleBackend::with_id("jev-peer"));
    let remote_peer = in_process(peer, JevStyleBackend::model_info());
    // Classification questions need an averaging strategy; voting is binary/choice only.
    let strategy = tpt_intellect_ensemble::ProbabilityAveraging;
    let ensemble = Ensemble::new(
        "edge-panel",
        vec![
            EnsembleMember::new(&*backends[0]).with_weight(2.0),
            EnsembleMember::new(&remote_peer),
        ],
        &strategy,
    );
    let response = ensemble
        .decide(&classification_request_core())
        .expect("the panel answers");
    assert_eq!(response.metadata.backend.0, "edge-panel");
}

#[test]
fn fn_backend_adapts_a_local_model_and_serves_over_the_protocol() {
    // A stand-in "local model": a threshold rule over the numeric input.
    let model = FnBackend::new(
        "threshold-rule",
        tpt_intellect_backend::BackendCapabilities::new(BackendId::new("threshold-rule"))
            .supporting(DecisionKind::Binary)
            .running_locally()
            .with_costs(0.0, 0.0),
        |request: &IntelligenceRequest<serde_json::Value>| {
            let amount = match &request.input.value {
                Value::Fields(fields) => fields.iter().find(|(key, _)| key == "amount").and_then(
                    |(_, value)| match value {
                        Value::Number(number) => Some(*number),
                        _ => None,
                    },
                ),
                _ => None,
            }
            .unwrap_or(0.0);
            Ok(IntelligenceResponse::new(
                tpt_intellect_core::Decision::new(
                    tpt_intellect_core::DecisionOutcome::Binary(
                        tpt_intellect_core::BinaryDecision {
                            outcome: if amount >= 100.0 {
                                tpt_intellect_core::BinaryOutcome::True
                            } else {
                                tpt_intellect_core::BinaryOutcome::False
                            },
                            probability: tpt_intellect_core::Probability::ONE,
                        },
                    ),
                    tpt_intellect_core::Confidence::CERTAIN,
                ),
                tpt_intellect_core::ResultMetadata::from_backend(BackendId::new("threshold-rule")),
            ))
        },
    );

    // The local model is a backend...
    let approve = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![(
            "amount".to_owned(),
            Value::Number(250.0),
        )])),
        DecisionKind::Binary,
    );
    let response = model.decide(&approve).unwrap();
    assert!(!response.decision.is_abstention());

    // ...and it serves the wire protocol like any other backend.
    let hosted: Arc<dyn IntelligenceBackend<serde_json::Value>> = Arc::new(model);
    let remote = in_process(hosted, ModelInfo::new("threshold-rule", "1.0.0"));
    let served = remote.decide(&approve).expect("served over the protocol");
    assert!(!served.decision.is_abstention());
}

#[test]
fn raw_serve_bytes_is_the_whole_service_semantics() {
    let jev: Arc<dyn IntelligenceBackend<serde_json::Value>> = Arc::new(JevStyleBackend::new());
    let transport = ProtocolTransport::new(move |bytes| {
        serve_bytes(jev.as_ref(), &JevStyleBackend::model_info(), bytes)
    });
    let remote = RemoteBackend::<serde_json::Value>::connect(Box::new(transport)).unwrap();
    assert_eq!(remote.model_info().name, "jev-reference");
    assert!(remote.decide(&classification_request()).is_ok());
}
