//! Batch dispatch: sequential and parallel execution of independent requests against
//! backends (todo.md Phase 5).
//!
//! ## Design notes (hot-path allocation, spec §15/§29)
//!
//! * Requests are **borrowed, never cloned** — the batch lives in the caller's frame and
//!   shared references cross the scoped threads.
//! * Result storage is **allocated once** up front (a `Vec` of slots) and filled by index;
//!   workers coordinate through a single fetch-add on an atomic counter, so dispatching
//!   N requests costs one slot vector plus N response allocations and nothing else.
//! * Grouping (see [`crate::grouping`]) moves indices, not requests; grouped dispatch
//!   builds one pointer-per-request view per backend group.
//!
//! Deterministic backends produce identical results under sequential and parallel dispatch;
//! this is a tested property, not an accident.

use std::borrow::Borrow;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use tpt_intellect_core::{IntelligenceRequest, IntelligenceResponse};

use crate::grouping::{Grouping, group_compatible};
use tpt_intellect_backend::BackendError;
use tpt_intellect_backend::IntelligenceBackend;

/// Preallocated per-request result slots: `None` until the owning worker fills them.
type Slots<T> = Vec<Option<Result<IntelligenceResponse<T>, BackendError>>>;

/// Tuning knobs for parallel dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelConfig {
    /// Caps the worker count; `Some(1)` forces exactly one worker thread. For inline
    /// (no-thread) dispatch use [`ParallelConfig::sequential_threshold`] instead. `None`
    /// uses [`std::thread::available_parallelism`].
    pub max_threads: Option<usize>,
    /// Batches at or below this size run sequentially: spawning threads costs more than it
    /// saves for tiny batches (the benchmarks in this crate quantify the crossover).
    pub sequential_threshold: usize,
}

impl Default for ParallelConfig {
    fn default() -> Self {
        Self {
            max_threads: None,
            sequential_threshold: 1,
        }
    }
}

impl ParallelConfig {
    /// The default configuration: use all available cores, dispatch tiny batches inline.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Caps the worker count.
    #[must_use]
    pub fn with_max_threads(mut self, max_threads: usize) -> Self {
        self.max_threads = Some(max_threads);
        self
    }

    /// Sets the sequential threshold.
    #[must_use]
    pub fn with_sequential_threshold(mut self, threshold: usize) -> Self {
        self.sequential_threshold = threshold;
        self
    }

    /// The worker count for a batch of `batch_len` requests; `0` means run inline on the
    /// calling thread.
    #[must_use]
    pub fn workers_for(&self, batch_len: usize) -> usize {
        if batch_len <= self.sequential_threshold {
            return 0;
        }
        let available = thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        match self.max_threads {
            Some(max) => max.min(available).min(batch_len),
            None => available.min(batch_len),
        }
    }
}

/// One request's dispatch outcome, aligned with its position in the batch.
#[derive(Debug)]
pub struct BatchEntry<T> {
    /// The request's index in the dispatched batch.
    pub index: usize,
    /// The backend's response, or the backend error for this request alone.
    pub outcome: Result<IntelligenceResponse<T>, BackendError>,
}

/// The outcomes of one batch dispatch, in batch order.
///
/// Failures are per-request: one malformed request in a batch of a thousand yields one
/// failing entry, not a failed dispatch (spec §15).
#[derive(Debug)]
pub struct BatchResult<T> {
    entries: Vec<BatchEntry<T>>,
}

impl<T> BatchResult<T> {
    fn from_slots(slots: Vec<Option<Result<IntelligenceResponse<T>, BackendError>>>) -> Self {
        Self {
            entries: slots
                .into_iter()
                .enumerate()
                .map(|(index, slot)| BatchEntry {
                    index,
                    outcome: slot.expect("every slot is filled before the scope ends"),
                })
                .collect(),
        }
    }

    /// The per-request outcomes, in batch order.
    #[must_use]
    pub fn entries(&self) -> &[BatchEntry<T>] {
        &self.entries
    }

    /// The number of dispatched requests.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the dispatch covered no requests.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` if every request produced a response.
    #[must_use]
    pub fn is_full_success(&self) -> bool {
        self.entries.iter().all(|entry| entry.outcome.is_ok())
    }

    /// The indices and errors of failed requests, in batch order.
    pub fn failures(&self) -> impl Iterator<Item = (usize, &BackendError)> {
        self.entries.iter().filter_map(|entry| {
            entry
                .outcome
                .as_ref()
                .err()
                .map(|error| (entry.index, error))
        })
    }

    /// Consumes the result, keeping only successful responses in batch order.
    #[must_use]
    pub fn into_ok_responses(self) -> Vec<IntelligenceResponse<T>> {
        self.entries
            .into_iter()
            .filter_map(|entry| entry.outcome.ok())
            .collect()
    }
}

/// The sequential dispatch core. `R` is either `IntelligenceRequest<T>` (direct batch) or
/// `&IntelligenceRequest<T>` (grouped view); both borrow, neither clones. No thread-safety
/// bounds: sequential dispatch runs anywhere.
fn run_sequential<T, R>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    requests: &[R],
) -> BatchResult<T>
where
    R: Borrow<IntelligenceRequest<T>>,
{
    BatchResult {
        entries: requests
            .iter()
            .enumerate()
            .map(|(index, request)| BatchEntry {
                index,
                outcome: backend.decide(request.borrow()),
            })
            .collect(),
    }
}

/// The parallel dispatch core: the same borrow-only view, filled by scoped workers.
fn run_scoped<T, R>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    requests: &[R],
    workers: usize,
) -> BatchResult<T>
where
    T: Send + Sync,
    R: Borrow<IntelligenceRequest<T>> + Sync,
{
    let slots: Mutex<Slots<T>> = Mutex::new((0..requests.len()).map(|_| None).collect());
    let next_index = AtomicUsize::new(0);

    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    // Work-sharing: each worker pulls the next unclaimed index, so skewed
                    // request costs do not strand work behind a static partition.
                    let index = next_index.fetch_add(1, Ordering::Relaxed);
                    if index >= requests.len() {
                        break;
                    }
                    let outcome = backend.decide(requests[index].borrow());
                    let mut slots = slots.lock().unwrap_or_else(PoisonError::into_inner);
                    slots[index] = Some(outcome);
                }
            });
        }
    });

    BatchResult::from_slots(slots.into_inner().unwrap_or_else(PoisonError::into_inner))
}

/// Dispatches every request to `backend` in batch order, on the calling thread.
pub fn dispatch_sequential<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    requests: &[IntelligenceRequest<T>],
) -> BatchResult<T> {
    run_sequential(backend, requests)
}

/// Dispatches every request to `backend`, running independent requests concurrently with
/// scoped worker threads (spec §15: parallelism without unbounded resources).
///
/// Batches at or below [`ParallelConfig::sequential_threshold`], and single-threaded
/// configurations, fall back to inline sequential dispatch, so small batches pay no thread
/// spawn cost.
pub fn dispatch_parallel<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    requests: &[IntelligenceRequest<T>],
    config: &ParallelConfig,
) -> BatchResult<T>
where
    T: Send + Sync,
{
    let workers = config.workers_for(requests.len());
    if workers == 0 {
        run_sequential(backend, requests)
    } else {
        run_scoped(backend, requests, workers)
    }
}

/// The per-backend results of a grouped batch dispatch.
pub struct GroupedResults<'a, T> {
    /// One result set per non-empty group, in backend priority order.
    pub per_backend: Vec<(&'a (dyn IntelligenceBackend<T> + 'a), BatchResult<T>)>,
    /// Indices of requests that had no compatible backend, ascending.
    pub unassigned: Vec<usize>,
}

impl<T> core::fmt::Debug for GroupedResults<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GroupedResults")
            .field(
                "per_backend",
                &self
                    .per_backend
                    .iter()
                    .map(|(backend, result)| (backend.id().0.clone(), result.len()))
                    .collect::<Vec<_>>(),
            )
            .field("unassigned", &self.unassigned)
            .finish()
    }
}

/// Groups `requests` across `backends` and dispatches each group to its backend, with the
/// requests of a group running in parallel. Groups themselves are visited in priority
/// order; every [`BatchEntry`] index refers back to the original `requests` slice.
pub fn dispatch_grouped<'a, T>(
    requests: &[IntelligenceRequest<T>],
    backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
    config: &ParallelConfig,
) -> GroupedResults<'a, T>
where
    T: Send + Sync,
{
    let Grouping { groups, unassigned } = group_compatible(requests, backends);
    let per_backend = groups
        .into_iter()
        .map(|group| {
            let view: Vec<&IntelligenceRequest<T>> = group
                .request_indices
                .iter()
                .map(|index| &requests[*index])
                .collect();
            let mut result = if view.len() <= config.sequential_threshold {
                run_sequential(group.backend, &view)
            } else {
                run_scoped(group.backend, &view, config.workers_for(view.len()))
            };
            // Within a group, entries are numbered by view position; re-align them with the
            // original batch so callers index results uniformly.
            for (entry, original) in result.entries.iter_mut().zip(&group.request_indices) {
                entry.index = *original;
            }
            (group.backend, result)
        })
        .collect();
    GroupedResults {
        per_backend,
        unassigned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_backend::{ReferenceBackend, ReferenceConfig};
    use tpt_intellect_core::{DecisionKind, StructuredInput, Value};
    use std::sync::Arc;

    fn backend() -> ReferenceBackend {
        ReferenceBackend::new(ReferenceConfig::default())
    }

    fn request(tag: u64, kind: DecisionKind, candidates: usize) -> IntelligenceRequest<String> {
        IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![
                (
                    "tag".into(),
                    Value::Number(f64::from(u32::try_from(tag % 10_000).unwrap_or(0))),
                ),
                ("payload".into(), Value::Text(format!("request-{tag}"))),
            ])),
            kind,
        )
        .with_candidates(
            (0..candidates)
                .map(|index| {
                    tpt_intellect_core::Candidate::with_id(
                        format!("c{index}"),
                        format!("candidate-{index}"),
                    )
                })
                .collect(),
        )
    }

    fn mixed_batch(len: usize) -> Vec<IntelligenceRequest<String>> {
        (0..len)
            .map(|index| match index % 5 {
                0 => request(index as u64, DecisionKind::Binary, 0),
                1 => request(index as u64, DecisionKind::Score, 0),
                2 => request(index as u64, DecisionKind::Choice, 3),
                3 => request(index as u64, DecisionKind::Ranking, 4),
                // Every fifth request is malformed for its kind: an empty ranking.
                _ => request(index as u64, DecisionKind::Ranking, 0),
            })
            .collect()
    }

    fn outcome_text(result: &BatchResult<String>) -> Vec<String> {
        result
            .entries()
            .iter()
            .map(|entry| match &entry.outcome {
                Ok(response) => format!("{:?}", response.decision),
                Err(error) => format!("{error}"),
            })
            .collect()
    }

    #[test]
    fn sequential_dispatch_preserves_order_and_isolates_failures() {
        let backend = backend();
        let requests = mixed_batch(10);
        let result = dispatch_sequential(&backend, &requests);

        assert_eq!(result.len(), 10);
        assert!(
            !result.is_full_success(),
            "empty rankings fail individually"
        );
        let failures: Vec<usize> = result.failures().map(|(index, _)| index).collect();
        assert_eq!(failures, [4, 9]);

        for (position, entry) in result.entries().iter().enumerate() {
            assert_eq!(entry.index, position);
            if let Ok(response) = &entry.outcome {
                assert_eq!(response.metadata.backend.0, "reference");
            }
        }

        let ok_only = result.into_ok_responses();
        assert_eq!(ok_only.len(), 8);
    }

    #[test]
    fn parallel_matches_sequential_exactly() {
        let backend = backend();
        for len in [0, 1, 2, 3, 8, 33] {
            let requests = mixed_batch(len);
            let sequential = dispatch_sequential(&backend, &requests);
            let parallel = dispatch_parallel(&backend, &requests, &ParallelConfig::new());
            assert_eq!(
                outcome_text(&sequential),
                outcome_text(&parallel),
                "batch length {len}"
            );
        }
    }

    #[test]
    fn thread_caps_and_thresholds_are_respected() {
        let backend = backend();
        let requests = mixed_batch(16);
        let sequential = dispatch_sequential(&backend, &requests);

        // A cap of one thread is just sequential dispatch with extra steps — same results.
        let single_thread = dispatch_parallel(
            &backend,
            &requests,
            &ParallelConfig::new().with_max_threads(1),
        );
        assert_eq!(outcome_text(&single_thread), outcome_text(&sequential));

        // At or below the threshold, dispatch runs inline (no threads spawned).
        let inline = dispatch_parallel(
            &backend,
            &requests,
            &ParallelConfig::new().with_sequential_threshold(100),
        );
        assert_eq!(outcome_text(&inline), outcome_text(&sequential));
    }

    #[test]
    fn workers_for_derives_worker_counts() {
        let config = ParallelConfig::new();
        assert_eq!(config.workers_for(0), 0);
        assert_eq!(config.workers_for(1), 0, "below the default threshold");
        assert!(config.workers_for(64) > 0);
        assert_eq!(
            config.workers_for(64),
            config.workers_for(1000),
            "worker count is capped, not per-request"
        );
        let capped = ParallelConfig::new().with_max_threads(2);
        assert!(capped.workers_for(64) <= 2);
        assert_eq!(
            capped.workers_for(64),
            2.min(thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get))
        );
    }

    #[test]
    fn grouped_dispatch_routes_and_aligns_indices() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> = vec![
            Box::new(ReferenceBackend::new(ReferenceConfig {
                id: "reference-core".into(),
                supported_kinds: [DecisionKind::Binary, DecisionKind::Score]
                    .into_iter()
                    .collect(),
                ..ReferenceConfig::default()
            })),
            Box::new(ReferenceBackend::new(ReferenceConfig {
                id: "reference-choice".into(),
                supported_kinds: [DecisionKind::Choice, DecisionKind::Ranking]
                    .into_iter()
                    .collect(),
                ..ReferenceConfig::default()
            })),
        ];
        let requests = vec![
            request(0, DecisionKind::Binary, 0),
            request(1, DecisionKind::Choice, 3),
            request(2, DecisionKind::Score, 0),
            request(3, DecisionKind::Ranking, 2),
        ];
        let grouped = dispatch_grouped(&requests, &backends, &ParallelConfig::new());

        assert!(grouped.unassigned.is_empty());
        assert_eq!(grouped.per_backend.len(), 2);
        assert_eq!(grouped.per_backend[0].0.id().0, "reference-core");
        let first_indices: Vec<usize> = grouped.per_backend[0]
            .1
            .entries()
            .iter()
            .map(|entry| entry.index)
            .collect();
        assert_eq!(
            first_indices,
            [0, 2],
            "binary and score stay with the first backend"
        );
        let second_indices: Vec<usize> = grouped.per_backend[1]
            .1
            .entries()
            .iter()
            .map(|entry| entry.index)
            .collect();
        assert_eq!(second_indices, [1, 3]);

        // Each response still names its producing backend.
        for (backend, result) in &grouped.per_backend {
            for entry in result.entries() {
                if let Ok(response) = &entry.outcome {
                    assert_eq!(response.metadata.backend, *backend.id());
                }
            }
        }
    }

    #[test]
    fn parallel_dispatch_shares_a_backend_across_threads() {
        let backend = Arc::new(backend());
        let requests = mixed_batch(64);
        let result = dispatch_parallel(backend.as_ref(), &requests, &ParallelConfig::new());
        assert_eq!(result.len(), 64);
        assert_eq!(result.failures().count(), 64 / 5);
    }

    proptest::proptest! {
        #[test]
        fn parallel_is_bit_identical_to_sequential(len in 0usize..12, seed in 0u64..1000) {
            let backend = backend();
            let requests: Vec<_> = (0..len)
                .map(|index| {
                    let tag = seed.wrapping_mul(7919).wrapping_add(index as u64);
                    if index % 2 == 0 {
                        request(tag, DecisionKind::Choice, (index % 4) + 1)
                    } else {
                        request(tag, DecisionKind::Binary, 0)
                    }
                })
                .collect();
            let sequential = dispatch_sequential(&backend, &requests);
            let parallel = dispatch_parallel(&backend, &requests, &ParallelConfig::new());
            for (s, p) in sequential.entries().iter().zip(parallel.entries()) {
                proptest::prop_assert_eq!(&s.outcome, &p.outcome);
                proptest::prop_assert_eq!(s.index, p.index);
            }
        }
    }
}
