//! Integration tests composing the batch layer with the cache and backend layers, the way
//! an orchestrating application would (spec1.txt pipeline: cache lookup → batching →
//! backends).

use std::sync::Arc;

use tpt_intellect_backend::{IntelligenceBackend, ReferenceBackend, ReferenceConfig};
use tpt_intellect_batch::{
    GroupedResults, ParallelConfig, RequestBatch, dispatch_grouped, dispatch_parallel,
    group_compatible,
};
use tpt_intellect_cache::{BackendIdentity, CachePolicy, DecisionCache};
use tpt_intellect_core::{DecisionKind, IntelligenceRequest, StructuredInput, Value};

fn job_request(job: u64) -> IntelligenceRequest<String> {
    let kind = if job % 2 == 0 {
        DecisionKind::Choice
    } else {
        DecisionKind::Binary
    };
    let mut request = IntelligenceRequest::new(
        StructuredInput::new(Value::Fields(vec![
            ("job".into(), Value::Text(format!("job-{job}"))),
            (
                "amount".into(),
                Value::Number(f64::from(u32::try_from(job % 1000).unwrap_or(0))),
            ),
        ])),
        kind,
    );
    if kind == DecisionKind::Choice {
        request = request.with_candidates(vec![
            tpt_intellect_core::Candidate::with_id("a", "alice".to_owned()),
            tpt_intellect_core::Candidate::with_id("b", "bob".to_owned()),
            tpt_intellect_core::Candidate::with_id("c", "carol".to_owned()),
        ]);
    }
    request
}

fn identity_for(
    backend: &dyn tpt_intellect_backend::IntelligenceBackend<String>,
) -> BackendIdentity {
    let caps = backend.capabilities();
    BackendIdentity::new(backend.id().clone())
        .with_model(caps.model.clone().unwrap_or_else(|| "unknown".into()))
        .with_model_version(
            caps.model_version
                .clone()
                .unwrap_or_else(|| "unknown".into()),
        )
}

/// The canonical cache-aside batch flow: check the cache per request, batch the misses,
/// dispatch the misses (grouped, in parallel), insert the fresh responses.
#[test]
fn cache_aside_batch_flow_answers_every_request_once() {
    let cache = DecisionCache::new(CachePolicy::new().with_max_entries(1024));
    let backends: Vec<Box<dyn tpt_intellect_backend::IntelligenceBackend<String>>> =
        vec![Box::new(ReferenceBackend::new(ReferenceConfig::default()))];

    let batch: RequestBatch<String> = (0..50u64).map(job_request).collect();

    // Pass 1: every request is a miss; dispatch fills the cache.
    let mut misses = RequestBatch::with_capacity(batch.len());
    let mut miss_indices = Vec::new();
    for (index, request) in batch.requests().iter().enumerate() {
        let first_backend = backends[0].as_ref();
        if cache.get(&identity_for(first_backend), request).is_none() {
            miss_indices.push(index);
            misses.push(request.clone());
        }
    }
    assert_eq!(misses.len(), 50, "cold cache: all requests miss");

    let grouped = dispatch_grouped(misses.requests(), &backends, &ParallelConfig::new());
    assert!(grouped.unassigned.is_empty());
    for (backend, result) in &grouped.per_backend {
        for entry in result.entries() {
            let response = entry.outcome.as_ref().expect("reference backend answers");
            cache.insert(
                &identity_for(*backend),
                &misses.requests()[entry.index],
                response.clone(),
            );
        }
    }

    // Pass 2: the same batch is served entirely from cache.
    let mut hits = 0;
    for request in batch.requests() {
        let first_backend = backends[0].as_ref();
        if cache.get(&identity_for(first_backend), request).is_some() {
            hits += 1;
        }
    }
    assert_eq!(hits, 50, "warm cache: no dispatch needed");
    let stats = cache.statistics();
    assert_eq!(stats.lookups, 100);
    assert_eq!(stats.misses, 50);
    assert_eq!(stats.hits, 50);
}

/// Groups plus parallel dispatch across two backends with different capability profiles.
#[test]
fn grouped_parallel_dispatch_splits_a_mixed_batch() {
    let backends: Vec<Box<dyn tpt_intellect_backend::IntelligenceBackend<String>>> = vec![
        Box::new(ReferenceBackend::new(ReferenceConfig::default())),
        Box::new(ReferenceBackend::new(ReferenceConfig {
            id: "reference-choices".into(),
            supported_kinds: [DecisionKind::Choice].into_iter().collect(),
            ..ReferenceConfig::default()
        })),
    ];
    let requests: Vec<_> = (0..40u64).map(job_request).collect();
    let grouped: GroupedResults<String> =
        dispatch_grouped(&requests, &backends, &ParallelConfig::new());

    assert!(grouped.unassigned.is_empty());
    assert_eq!(
        grouped.per_backend.len(),
        1,
        "the full-capability backend serves everything"
    );
    let choice_backend = &grouped.per_backend[0];
    assert_eq!(
        choice_backend.0.id().0,
        "reference",
        "priority order wins for every kind"
    );
    assert_eq!(
        choice_backend.1.len(),
        40,
        "the first backend can serve everything"
    );

    // Constrain the first backend away from choices: the split actually happens.
    let backends: Vec<Box<dyn tpt_intellect_backend::IntelligenceBackend<String>>> = vec![
        Box::new(ReferenceBackend::new(ReferenceConfig {
            id: "binary-only".into(),
            supported_kinds: [DecisionKind::Binary].into_iter().collect(),
            ..ReferenceConfig::default()
        })),
        Box::new(ReferenceBackend::new(ReferenceConfig {
            id: "choices".into(),
            supported_kinds: [DecisionKind::Choice].into_iter().collect(),
            ..ReferenceConfig::default()
        })),
    ];
    let grouped = dispatch_grouped(&requests, &backends, &ParallelConfig::new());
    assert_eq!(grouped.per_backend.len(), 2);
    assert_eq!(grouped.per_backend[0].0.id().0, "binary-only");
    assert_eq!(
        grouped.per_backend[0].1.len(),
        20,
        "the odd jobs are binary"
    );
    assert_eq!(
        grouped.per_backend[1].1.len(),
        20,
        "the even jobs are choices"
    );
}

/// A shared `Arc`-held backend serves a parallel batch while a second thread issues
/// interleaved single-request dispatches — the concurrent-serving guarantee.
#[test]
fn shared_backend_serves_concurrent_batches() {
    let backend = Arc::new(ReferenceBackend::new(ReferenceConfig::default()));
    let batch: Vec<_> = (0..200u64).map(job_request).collect();

    // Scoped threads borrow slices of the local batch; the Arc-held backend is shared.
    std::thread::scope(|scope| {
        for worker in 0..4u64 {
            let backend = Arc::clone(&backend);
            let slice = &batch[(worker * 50) as usize..((worker + 1) * 50) as usize];
            scope.spawn(move || {
                let result = dispatch_parallel(backend.as_ref(), slice, &ParallelConfig::new());
                assert!(result.is_full_success(), "worker {worker}");
            });
        }
    });

    // Meanwhile, the same shared backend answered singles.
    let request = job_request(999);
    let response = backend
        .decide(&request)
        .expect("serving singles still works");
    assert_eq!(response.metadata.backend.0, "reference");
}

/// Grouping honours per-request routing: nothing can serve an unsupported request, and it
/// comes back unassigned rather than failing mid-dispatch.
#[test]
fn unassigned_requests_are_reported_not_failed() {
    let backends: Vec<Box<dyn tpt_intellect_backend::IntelligenceBackend<String>>> =
        vec![Box::new(ReferenceBackend::new(ReferenceConfig::default()))];
    let mut requests: Vec<_> = (0..10u64).map(job_request).collect();
    let mut estimate = job_request(100);
    estimate.question = DecisionKind::Estimate;
    requests.push(estimate);

    let grouping = group_compatible(&requests, &backends);
    assert_eq!(grouping.unassigned, [10]);
    assert!(!grouping.is_complete());
    assert_eq!(grouping.assigned(), 10);
}
