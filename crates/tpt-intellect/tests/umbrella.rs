//! Integration tests for the umbrella crate's re-exports: the whole public prelude reachable
//! through `tpt_intellect` alone.

#[test]
fn umbrella_crate_exposes_core_and_cache_preludes() {
    let cache = tpt_intellect::DecisionCache::new(tpt_intellect::CachePolicy::new());
    let backend = tpt_intellect::BackendIdentity::new(tpt_intellect::BackendId::new("reference"));
    let req: tpt_intellect::IntelligenceRequest<String> = tpt_intellect::IntelligenceRequest::new(
        tpt_intellect::StructuredInput::new(tpt_intellect::Value::Text("umbrella".into())),
        tpt_intellect::DecisionKind::Binary,
    );
    cache.insert(&backend, &req, {
        tpt_intellect::IntelligenceResponse::new(
            tpt_intellect::Decision::<String>::new(
                tpt_intellect::DecisionOutcome::Binary(tpt_intellect::BinaryDecision {
                    outcome: tpt_intellect::BinaryOutcome::True,
                    probability: tpt_intellect::Probability::ONE,
                }),
                tpt_intellect::Confidence::CERTAIN,
            ),
            tpt_intellect::ResultMetadata::from_backend(tpt_intellect::BackendId::new("reference")),
        )
    });
    assert!(cache.get(&backend, &req).is_some());
    assert_eq!(cache.statistics().insertions, 1);
}
