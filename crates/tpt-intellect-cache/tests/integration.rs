//! Integration tests exercising the cache public API as an external caller would.

use std::sync::Arc;
#[cfg(feature = "serde")]
use std::time::{Duration, SystemTime};

use tpt_intellect_cache::{
    BackendIdentity, CacheOrigin, CachePolicy, CacheStatistics, DecisionCache,
};
#[cfg(feature = "serde")]
use tpt_intellect_cache::{CacheRecord, DirectoryStore, PersistentCacheStore};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata, StructuredInput, Value,
};

fn identity() -> BackendIdentity {
    BackendIdentity::new(BackendId::new("reference"))
        .with_model("reference-model")
        .with_model_version("1.0.0")
}

fn request(question: &str) -> IntelligenceRequest<String> {
    IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("subject".into(), Value::Text(question.into())),
            ("amount".into(), Value::Number(1500.0)),
        ])),
        DecisionKind::Binary,
    )
}

fn approve(confidence: f64) -> IntelligenceResponse<String> {
    IntelligenceResponse::new(
        Decision::new(
            DecisionOutcome::Binary(BinaryDecision {
                outcome: BinaryOutcome::True,
                probability: Probability::clamped(confidence),
            }),
            Confidence::new(confidence).unwrap(),
        ),
        ResultMetadata::from_backend(BackendId::new("reference")),
    )
}

#[test]
fn repeated_request_is_served_from_cache_with_provenance_intact() {
    let cache = DecisionCache::new(CachePolicy::new().with_max_entries(128));
    let backend = identity();
    let req = request("approve-invoice-42");

    let mut produced = approve(0.97);
    produced.metadata.model = Some("reference-model".into());
    produced.metadata.model_version = Some("1.0.0".into());
    produced.metadata.diagnostics =
        Some("axiom seam: Fuzzy<f64> uncertainty retained once axiom-core lands".into());
    let stored_metadata = produced.metadata.clone();

    let (first, origin) = cache.get_or_insert_with(&backend, &req, || produced.clone());
    assert_eq!(origin, CacheOrigin::Fresh);
    let (second, origin) =
        cache.get_or_insert_with(&backend, &req, || unreachable!("produce twice"));
    assert_eq!(origin, CacheOrigin::Cached);

    // The cached response is the stored response, verbatim: backend identity, model
    // identity/version, diagnostics — the provenance Axiom will attach in later phases —
    // are all preserved bit for bit. The cache never rewrites metadata.
    assert_eq!(first, produced);
    assert_eq!(second.metadata, stored_metadata);
    assert_eq!(second.metadata.backend, BackendId::new("reference"));
    assert_eq!(second.metadata.model.as_deref(), Some("reference-model"));
    assert_eq!(second.metadata.model_version.as_deref(), Some("1.0.0"));

    let stats = cache.statistics();
    assert_eq!(stats.lookups, 2);
    assert_eq!(stats.hits, 1);
    assert_eq!(stats.misses, 1);
    assert!(stats.hit_rate().unwrap() > 0.0);
}

#[test]
fn cache_identity_separates_backend_versions() {
    let cache = DecisionCache::new(CachePolicy::new());
    let req = request("routing-check");

    cache.insert(&identity(), &req, approve(0.9));
    let upgraded = BackendIdentity::new(BackendId::new("reference"))
        .with_model("reference-model")
        .with_model_version("2.0.0");

    // The upgraded model version must not be served the old model's answer.
    assert!(cache.get(&upgraded, &req).is_none());
    let (response, origin) = cache.get_or_insert_with(&upgraded, &req, || approve(0.99));
    assert_eq!(origin, CacheOrigin::Fresh);
    assert_eq!(response.decision.confidence.value(), 0.99);
}

#[test]
fn field_order_does_not_change_cache_identity() {
    let cache = DecisionCache::new(CachePolicy::new());
    let backend = identity();

    let first: IntelligenceRequest<String> = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("a".into(), Value::Number(1.0)),
            ("b".into(), Value::Number(2.0)),
        ])),
        DecisionKind::Binary,
    );
    let second: IntelligenceRequest<String> = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("b".into(), Value::Number(2.0)),
            ("a".into(), Value::Number(1.0)),
        ])),
        DecisionKind::Binary,
    );

    cache.insert(&backend, &first, approve(0.9));
    assert!(
        cache.get(&backend, &second).is_some(),
        "field order must not affect cache identity"
    );
}

#[test]
fn bounded_cache_evicts_and_reports_statistics() {
    let cache = DecisionCache::new(CachePolicy::new().with_max_entries(2));
    let backend = identity();
    for name in ["a", "b", "c"] {
        cache.insert(&backend, &request(name), approve(0.9));
    }

    assert_eq!(cache.len(), 2);
    let stats = cache.statistics();
    assert_eq!(stats.insertions, 3);
    assert_eq!(stats.evictions, 1);
    assert_eq!(
        stats,
        CacheStatistics {
            insertions: 3,
            evictions: 1,
            ..CacheStatistics::default()
        }
    );
}

#[cfg(feature = "serde")]
#[test]
fn persistent_store_round_trips_a_record_across_a_simulated_restart() {
    let root = std::env::temp_dir().join(format!(
        "tpt-intellect-cache-it-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = DirectoryStore::new(&root).unwrap();
    let req = request("persisted");
    let canonical = tpt_intellect_cache::CanonicalRequest::from_request(&req);
    let backend = identity();

    let record = CacheRecord {
        scheme_version: tpt_intellect_cache::CacheKey::SCHEME_VERSION,
        identity: backend.clone(),
        request: canonical.clone(),
        response: approve(0.95),
        stored_at: SystemTime::UNIX_EPOCH,
        expires_at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(3_600)),
    };
    let bytes = serde_json::to_vec(&record).unwrap();
    let key = tpt_intellect_cache::CacheKey::new(&backend, &canonical);
    store.put(&key, &bytes).unwrap();

    // "Restart": a fresh handle to the same directory decodes and validates the record.
    let reopened = DirectoryStore::new(&root).unwrap();
    let loaded = reopened.get(&key).unwrap().expect("record persisted");
    let decoded: CacheRecord<String> = serde_json::from_slice(&loaded).unwrap();

    assert_eq!(
        decoded.scheme_version,
        tpt_intellect_cache::CacheKey::SCHEME_VERSION
    );
    assert_eq!(
        decoded.request, canonical,
        "canonical request verifies the key on load"
    );
    assert_eq!(decoded.identity, backend);
    assert_eq!(decoded.response, approve(0.95));
    assert!(!decoded.is_expired_at(SystemTime::UNIX_EPOCH + Duration::from_secs(60)));

    store.remove(&key).unwrap();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn shared_cache_serves_parallel_callers() {
    let cache = Arc::new(DecisionCache::new(CachePolicy::new().with_max_entries(256)));
    let backend = Arc::new(identity());
    let handles: Vec<_> = (0..4)
        .map(|worker| {
            let cache = Arc::clone(&cache);
            let backend = Arc::clone(&backend);
            std::thread::spawn(move || {
                for i in 0..50 {
                    let req = request(&format!("parallel-{worker}-{i}"));
                    let (response, _) = cache.get_or_insert_with(&backend, &req, || approve(0.9));
                    assert!(!response.decision.is_abstention());
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(cache.len(), 200);
}
