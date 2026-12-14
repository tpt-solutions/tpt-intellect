//! End-to-end demonstration: structured request → intelligence backend → typed decision →
//! deterministic application logic, with the decision cache in front.
//!
//! Run with: `cargo run -p tpt-intellect-backend --example reference_pipeline`

use tpt_intellect_backend::{
    BackendSelector, ConstraintSelector, ReferenceBackend, ReferenceConfig,
};
use tpt_intellect_cache::{BackendIdentity, CachePolicy, DecisionCache};
use tpt_intellect_core::{
    DecisionOutcome, IntelligenceRequest, IntelligenceResponse, StructuredInput, Value,
};

fn main() {
    let cache = DecisionCache::new(CachePolicy::new().with_max_entries(64));
    let selector = ConstraintSelector;
    let backends: Vec<Box<dyn tpt_intellect_backend::IntelligenceBackend<String>>> =
        vec![Box::new(ReferenceBackend::new(ReferenceConfig::default()))];

    // 1. The application asks a typed question over structured state.
    let request = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("subject".into(), Value::Text("job-17".into())),
            ("priority".into(), Value::Number(2.0)),
        ])),
        tpt_intellect_core::DecisionKind::Choice,
    )
    .with_candidates(vec![
        tpt_intellect_core::Candidate::with_id("tech-a", "alice".to_owned()),
        tpt_intellect_core::Candidate::with_id("tech-b", "bob".to_owned()),
        tpt_intellect_core::Candidate::with_id("tech-c", "carol".to_owned()),
    ]);

    for round in 1..=2 {
        // 2. Orchestration: select a backend, consult the cache, dispatch on a miss.
        let backend = selector
            .select(&backends, &request)
            .expect("a capable backend is configured");
        let identity = BackendIdentity::new(backend.id().clone())
            .with_model(
                backend
                    .capabilities()
                    .model
                    .clone()
                    .unwrap_or_else(|| "unknown".into()),
            )
            .with_model_version(
                backend
                    .capabilities()
                    .model_version
                    .clone()
                    .unwrap_or_else(|| "unknown".into()),
            );
        let (response, origin): (IntelligenceResponse<String>, _) =
            cache.get_or_insert_with(&identity, &request, || {
                backend
                    .decide(&request)
                    .expect("reference backend answers choice questions")
            });

        println!("round {round}: {origin:?}");
        println!(
            "  provenance: backend={:?} model={:?} version={:?}",
            response.metadata.backend.0, response.metadata.model, response.metadata.model_version,
        );

        // 3. Deterministic application logic consumes the probabilistic result (spec §18).
        match &response.decision.outcome {
            DecisionOutcome::Choice(choice) => {
                let shares: Vec<String> = choice
                    .distribution
                    .iter()
                    .map(|(candidate, probability)| {
                        format!("{candidate}={:.3}", probability.value())
                    })
                    .collect();
                println!(
                    "  dispatching to {} (distribution: {})",
                    choice.chosen,
                    shares.join(" ")
                );
            }
            DecisionOutcome::Abstain(abstention) => {
                println!("  no dispatch: backend abstained ({:?})", abstention.reason);
            }
            _ => println!("  unexpected outcome kind for a choice question"),
        }
    }

    let stats = cache.statistics();
    println!(
        "cache: {} lookups, {} hits, {} misses",
        stats.lookups, stats.hits, stats.misses
    );
}
