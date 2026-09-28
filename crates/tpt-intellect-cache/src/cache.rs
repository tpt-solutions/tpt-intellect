//! The in-memory decision cache (todo.md Phase 2).
//!
//! [`DecisionCache`] memoises [`IntelligenceResponse`]s against deterministic
//! [`CacheKey`]s derived from canonical requests plus backend/model identity. It is bounded
//! ([`CachePolicy::max_entries`]), expires entries by TTL ([`CachePolicy::ttl`]), keeps
//! hit/miss statistics, and is safe to share across threads (`&DecisionCache<T>: Send + Sync`
//! whenever `T: Send`).
//!
//! ## Provenance
//!
//! Entries store whole [`IntelligenceResponse`]s, and lookups return them verbatim: the
//! [`tpt_intellect_core::ResultMetadata`] recorded by the backend that originally produced a result — its
//! backend and model identity, versions, diagnostics, and any Axiom-derived uncertainty
//! metadata added in later phases — is never rewritten or elided by the cache. A caller that
//! needs to know a response came from cache gets that fact from [`CacheHit`] /
//! [`CacheOrigin`], not from mutated metadata.
//!
//! ## Collision safety
//!
//! Keys are 64-bit digests, so two distinct canonical requests can in principle collide.
//! Every entry therefore also stores its canonical request, and a lookup whose canonical
//! request does not match the stored entry is served as a miss and counted in
//! [`CacheStatistics::hash_collisions`] — an occasional avoidable miss, never a wrong hit.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tpt_intellect_core::{IntelligenceRequest, IntelligenceResponse};

use crate::canonical::{CanonicalCandidate, CanonicalRequest};
use crate::key::{BackendIdentity, CacheKey};
use crate::lru::RecencyList;
use crate::policy::{CachePolicy, Clock, EvictionPolicy, SystemClock};
use crate::stats::CacheStatistics;

/// A cache hit: the cached response, returned verbatim, with the facts about its storage.
#[derive(Debug, Clone)]
pub struct CacheHit<T> {
    /// The key the response was found under.
    pub key: CacheKey,
    /// The cached response. Its [`tpt_intellect_core::ResultMetadata`] is exactly as the producing backend wrote
    /// it — the cache never rewrites provenance.
    pub response: IntelligenceResponse<T>,
    /// When the response entered the cache.
    pub stored_at: Instant,
    /// When the entry will expire, if it carries a TTL.
    pub expires_at: Option<Instant>,
}

impl<T> CacheHit<T> {
    /// Consumes the hit, returning the cached response.
    #[must_use]
    pub fn into_response(self) -> IntelligenceResponse<T> {
        self.response
    }
}

/// Whether a [`DecisionCache::get_or_insert_with`] result came from cache or was produced
/// fresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CacheOrigin {
    /// Served from a cached entry.
    Cached,
    /// Produced by the caller-supplied closure and newly inserted.
    Fresh,
}

/// One stored cache entry.
#[derive(Debug)]
struct Entry<T> {
    canonical: CanonicalRequest,
    response: IntelligenceResponse<T>,
    stored_at: Instant,
    expires_at: Option<Instant>,
    slot: usize,
}

/// The mutable state of a [`DecisionCache`], guarded by its mutex.
#[derive(Debug)]
struct CacheInner<T> {
    map: HashMap<CacheKey, Entry<T>>,
    recency: RecencyList,
    statistics: CacheStatistics,
}

/// An in-memory, bounded, TTL-aware cache of [`IntelligenceResponse`]s (todo.md Phase 2).
///
/// The cache is keyed by [`CacheKey`]: the canonical form of the request together with the
/// [`BackendIdentity`] of the backend the request is directed at. Lookups return stored
/// responses verbatim, preserving the provenance recorded by the producing backend.
///
/// # Example
///
/// ```
/// use tpt_intellect_cache::{BackendIdentity, CacheOrigin, CachePolicy, DecisionCache};
/// use tpt_intellect_core::{BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision,
///     DecisionKind, DecisionOutcome, IntelligenceRequest, IntelligenceResponse, Probability,
///     ResultMetadata, StructuredInput, Value};
///
/// let cache = DecisionCache::new(CachePolicy::new().with_max_entries(64));
/// let identity = BackendIdentity::new(BackendId::new("reference")).with_model_version("1");
/// let request: IntelligenceRequest<String> = IntelligenceRequest::new(
///     StructuredInput::new(Value::Text("invoice-42".into())),
///     DecisionKind::Binary,
/// );
///
/// // In real use this closure would call the actual backend.
/// let produce = || {
///     IntelligenceResponse::new(
///         Decision::new(
///             DecisionOutcome::Binary(BinaryDecision {
///                 outcome: BinaryOutcome::True,
///                 probability: Probability::new(0.97).unwrap(),
///             }),
///             Confidence::new(0.97).unwrap(),
///         ),
///         ResultMetadata::from_backend(BackendId::new("reference")),
///     )
/// };
///
/// let (first, origin) = cache.get_or_insert_with(&identity, &request, produce.clone());
/// assert_eq!(origin, CacheOrigin::Fresh);
/// let (second, origin) = cache.get_or_insert_with(&identity, &request, produce);
/// assert_eq!(origin, CacheOrigin::Cached);
/// assert_eq!(first, second);
/// ```
///
/// A closure passed to `get_or_insert_with` is never invoked while the cache lock is held;
/// concurrent first lookups of the same request may each produce a response, with the last
/// insertion winning — a benign race, because the cache makes no guarantee about which of
/// two concurrent computations' results survives.
#[derive(Debug)]
pub struct DecisionCache<T> {
    policy: CachePolicy,
    clock: Arc<dyn Clock>,
    inner: Mutex<CacheInner<T>>,
}

impl<T: CanonicalCandidate + Clone> DecisionCache<T> {
    /// Constructs a cache governed by `policy`, using the system clock for TTL expiry.
    #[must_use]
    pub fn new(policy: CachePolicy) -> Self {
        Self::with_clock(policy, Arc::new(SystemClock))
    }

    /// Constructs a cache governed by `policy`, using `clock` for TTL expiry.
    #[must_use]
    pub fn with_clock(policy: CachePolicy, clock: Arc<dyn Clock>) -> Self {
        Self {
            policy,
            clock,
            inner: Mutex::new(CacheInner {
                map: HashMap::new(),
                recency: RecencyList::new(),
                statistics: CacheStatistics::default(),
            }),
        }
    }

    /// The policy this cache is governed by.
    #[must_use]
    pub fn policy(&self) -> &CachePolicy {
        &self.policy
    }

    /// Looks up the response cached for `request` as answered by `identity`.
    ///
    /// Returns `None` when no unexpired entry exists under the request's key. The returned
    /// [`CacheHit`] carries the stored response verbatim.
    pub fn get(
        &self,
        identity: &BackendIdentity,
        request: &IntelligenceRequest<T>,
    ) -> Option<CacheHit<T>> {
        let canonical = CanonicalRequest::from_request(request);
        let key = CacheKey::new(identity, &canonical);
        let mut inner = self.lock_inner();
        inner.statistics.lookups = inner.statistics.lookups.saturating_add(1);

        enum Outcome<T> {
            Miss,
            Expired,
            Collision,
            Hit { hit: Box<CacheHit<T>>, slot: usize },
        }

        let now = self.clock.now();
        let outcome = match inner.map.get(&key) {
            None => Outcome::Miss,
            Some(entry) if entry.canonical != canonical => Outcome::Collision,
            Some(entry) if entry.expires_at.is_some_and(|expires_at| now >= expires_at) => {
                Outcome::Expired
            }
            Some(entry) => Outcome::Hit {
                hit: Box::new(CacheHit {
                    key,
                    response: entry.response.clone(),
                    stored_at: entry.stored_at,
                    expires_at: entry.expires_at,
                }),
                slot: entry.slot,
            },
        };

        match outcome {
            Outcome::Hit { hit, slot } => {
                inner.statistics.hits = inner.statistics.hits.saturating_add(1);
                if self.policy.eviction == EvictionPolicy::Lru {
                    inner.recency.move_to_front(slot);
                }
                Some(*hit)
            }
            Outcome::Expired => {
                inner.statistics.expirations = inner.statistics.expirations.saturating_add(1);
                inner.statistics.misses = inner.statistics.misses.saturating_add(1);
                if let Some(entry) = inner.map.remove(&key) {
                    inner.recency.unlink(entry.slot);
                }
                None
            }
            Outcome::Collision => {
                inner.statistics.hash_collisions =
                    inner.statistics.hash_collisions.saturating_add(1);
                inner.statistics.misses = inner.statistics.misses.saturating_add(1);
                None
            }
            Outcome::Miss => {
                inner.statistics.misses = inner.statistics.misses.saturating_add(1);
                None
            }
        }
    }

    /// Returns the cached response for `request`, producing and inserting a fresh one with
    /// `produce` on a miss.
    ///
    /// `produce` is invoked outside the cache lock, so it may itself consult the cache
    /// (for example through an escalation policy in later phases) without deadlocking.
    /// Abstaining responses are only cached when [`CachePolicy::cache_abstentions`] is set.
    pub fn get_or_insert_with(
        &self,
        identity: &BackendIdentity,
        request: &IntelligenceRequest<T>,
        produce: impl FnOnce() -> IntelligenceResponse<T>,
    ) -> (IntelligenceResponse<T>, CacheOrigin) {
        if let Some(hit) = self.get(identity, request) {
            return (hit.response, CacheOrigin::Cached);
        }
        let response = produce();
        self.insert(identity, request, response.clone());
        (response, CacheOrigin::Fresh)
    }

    /// Caches `response` as the answer to `request` by `identity`, under the policy's
    /// default TTL.
    ///
    /// Inserting under an existing key replaces the stored response. Abstaining responses
    /// are ignored unless [`CachePolicy::cache_abstentions`] is set.
    pub fn insert(
        &self,
        identity: &BackendIdentity,
        request: &IntelligenceRequest<T>,
        response: IntelligenceResponse<T>,
    ) {
        self.insert_with_ttl(identity, request, response, self.policy.ttl);
    }

    /// Caches `response` with an explicit TTL, overriding [`CachePolicy::ttl`]. A `ttl` of
    /// `None` stores the entry without an expiry.
    pub fn insert_with_ttl(
        &self,
        identity: &BackendIdentity,
        request: &IntelligenceRequest<T>,
        response: IntelligenceResponse<T>,
        ttl: Option<Duration>,
    ) {
        let canonical = CanonicalRequest::from_request(request);
        let expires_at = ttl.and_then(|ttl| {
            // A TTL longer than `Instant` can represent is treated as no expiry.
            self.clock.now().checked_add(ttl)
        });
        let key = CacheKey::new(identity, &canonical);

        if !self.policy.cache_abstentions && response.decision.is_abstention() {
            return;
        }

        let mut inner = self.lock_inner();
        if let Some(existing) = inner.map.remove(&key) {
            // Unlink the replaced entry's recency node: otherwise a stale node for this key
            // would linger in the list and eventually evict the fresh entry.
            inner.recency.unlink(existing.slot);
            inner.statistics.replacements = inner.statistics.replacements.saturating_add(1);
        } else {
            inner.statistics.insertions = inner.statistics.insertions.saturating_add(1);
        }

        // Both eviction policies insert at the front of the recency list; they differ only
        // in whether lookups refresh recency (LRU) or not (FIFO). The back of the list is
        // therefore always the eviction victim.
        let slot = inner.recency.push_front(key);
        inner.map.insert(
            key,
            Entry {
                canonical,
                response,
                stored_at: self.clock.now(),
                expires_at,
                slot,
            },
        );

        if let Some(max_entries) = self.policy.max_entries {
            while inner.map.len() > max_entries {
                let Some(victim) = inner.recency.pop_back() else {
                    break;
                };
                if inner.map.remove(&victim).is_some() {
                    inner.statistics.evictions = inner.statistics.evictions.saturating_add(1);
                }
            }
        }
        debug_assert_eq!(
            inner.recency.len(),
            inner.map.len(),
            "recency list and map must stay in lockstep"
        );
    }

    /// Invalidates the entry cached for `request` by `identity`, returning whether one
    /// existed.
    pub fn remove(&self, identity: &BackendIdentity, request: &IntelligenceRequest<T>) -> bool {
        let canonical = CanonicalRequest::from_request(request);
        let key = CacheKey::new(identity, &canonical);
        let mut inner = self.lock_inner();
        Self::remove_key_locked(&mut inner, key)
    }

    /// Invalidates every entry whose canonical request does not satisfy `keep`, returning
    /// the number of entries removed. This is O(n) in the number of cached entries.
    pub fn retain_where(&self, keep: impl FnMut(&CanonicalRequest) -> bool) -> usize {
        let mut keep = keep;
        let mut inner = self.lock_inner();
        let removed: Vec<CacheKey> = inner
            .map
            .iter()
            .filter(|(_, entry)| !keep(&entry.canonical))
            .map(|(key, _)| *key)
            .collect();
        removed
            .into_iter()
            .filter(|key| Self::remove_key_locked(&mut inner, *key))
            .count()
    }

    /// Invalidates every entry, returning how many were removed.
    pub fn clear(&self) -> usize {
        let mut inner = self.lock_inner();
        let removed = inner.map.len();
        let keys: Vec<CacheKey> = inner.map.keys().copied().collect();
        for key in keys {
            Self::remove_key_locked(&mut inner, key);
        }
        removed
    }

    /// Removes every expired entry, returning how many were removed.
    pub fn purge_expired(&self) -> usize {
        let now = self.clock.now();
        let mut inner = self.lock_inner();
        let expired: Vec<CacheKey> = inner
            .map
            .iter()
            .filter(|(_, entry)| entry.expires_at.is_some_and(|expires_at| now >= expires_at))
            .map(|(key, _)| *key)
            .collect();
        let mut removed = 0;
        for key in expired {
            if let Some(entry) = inner.map.remove(&key) {
                inner.recency.unlink(entry.slot);
                inner.statistics.expirations = inner.statistics.expirations.saturating_add(1);
                removed += 1;
            }
        }
        removed
    }

    /// The number of entries currently held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock_inner().map.len()
    }

    /// Returns `true` if the cache holds no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A snapshot of the cache's counters.
    #[must_use]
    pub fn statistics(&self) -> CacheStatistics {
        self.lock_inner().statistics
    }

    /// Resets all counters to zero, returning the previous snapshot.
    pub fn reset_statistics(&self) -> CacheStatistics {
        let mut inner = self.lock_inner();
        std::mem::take(&mut inner.statistics)
    }

    fn lock_inner(&self) -> MutexGuard<'_, CacheInner<T>> {
        // A panic in another thread's `produce` closure cannot poison anything but
        // bookkeeping; recovering the guard keeps the (always consistent) map usable.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remove_key_locked(inner: &mut CacheInner<T>, key: CacheKey) -> bool {
        if let Some(entry) = inner.map.remove(&key) {
            inner.recency.unlink(entry.slot);
            inner.statistics.invalidations = inner.statistics.invalidations.saturating_add(1);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::{CanonicalRequest, CanonicalValue};
    use tpt_intellect_core::{
        AbstentionReason, BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision,
        DecisionKind, DecisionOutcome, Probability, ResultMetadata, StructuredInput, Value,
    };
    use std::sync::Mutex as StdMutex;

    fn identity() -> BackendIdentity {
        BackendIdentity::new(BackendId::new("reference")).with_model_version("1.0.0")
    }

    #[derive(Debug)]
    struct ManualClock(StdMutex<Instant>);

    impl ManualClock {
        fn advance(&self, by: Duration) {
            *self.0.lock().unwrap() += by;
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> Instant {
            *self.0.lock().unwrap()
        }
    }

    fn binary_request(input: &str) -> IntelligenceRequest<String> {
        IntelligenceRequest::new(
            StructuredInput::new(Value::Text(input.into())),
            DecisionKind::Binary,
        )
    }

    fn binary_response(yes: bool, confidence: f64) -> IntelligenceResponse<String> {
        IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if yes {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability: Probability::clamped(confidence),
                }),
                Confidence::new(confidence).unwrap(),
            ),
            ResultMetadata::from_backend(BackendId::new("reference")),
        )
    }

    fn abstaining_response() -> IntelligenceResponse<String> {
        IntelligenceResponse::new(
            Decision::<String>::abstain(AbstentionReason::InsufficientConfidence),
            ResultMetadata::from_backend(BackendId::new("reference")),
        )
    }

    fn cache_with_clock(policy: CachePolicy, clock: Arc<dyn Clock>) -> Arc<DecisionCache<String>> {
        Arc::new(DecisionCache::with_clock(policy, clock))
    }

    #[test]
    fn hit_returns_response_with_provenance_intact() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        let request = binary_request("invoice-42");
        let mut response = binary_response(true, 0.97);
        response.metadata.model = Some("reference-model".into());
        response.metadata.model_version = Some("1.0.0".into());
        response.metadata.diagnostics = Some("axiom-seam: distribution retained".into());

        cache.insert(&identity, &request, response.clone());
        let hit = cache.get(&identity, &request).expect("hit after insert");

        assert_eq!(hit.response, response);
        assert_eq!(hit.response.metadata, response.metadata);
        assert_eq!(hit.response.metadata.backend.0, "reference");
        assert_eq!(
            hit.response.metadata.model.as_deref(),
            Some("reference-model")
        );
        assert!(hit.expires_at.is_none());
    }

    #[test]
    fn miss_for_unknown_request() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        assert!(cache.get(&identity, &binary_request("unknown")).is_none());
    }

    #[test]
    fn backend_identity_participates_in_lookup() {
        let cache = DecisionCache::new(CachePolicy::new());
        let request = binary_request("same");
        cache.insert(&identity(), &request, binary_response(true, 0.9));

        let other_version =
            BackendIdentity::new(BackendId::new("reference")).with_model_version("2.0.0");
        assert!(cache.get(&other_version, &request).is_none());
        let other_backend = BackendIdentity::new(BackendId::new("fallback"));
        assert!(cache.get(&other_backend, &request).is_none());
        assert!(cache.get(&identity(), &request).is_some());
    }

    #[test]
    fn entries_expire_by_ttl_according_to_the_clock() {
        let clock = Arc::new(ManualClock(StdMutex::new(Instant::now())));
        let cache = cache_with_clock(
            CachePolicy::new().with_ttl(Duration::from_secs(10)),
            clock.clone(),
        );
        let identity = identity();
        let request = binary_request("expiring");

        cache.insert(&identity, &request, binary_response(true, 0.9));
        clock.advance(Duration::from_secs(5));
        assert!(cache.get(&identity, &request).is_some());

        clock.advance(Duration::from_secs(5));
        assert!(cache.get(&identity, &request).is_none());
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.statistics().expirations, 1);
    }

    #[test]
    fn per_insert_ttl_overrides_policy_ttl() {
        let clock = Arc::new(ManualClock(StdMutex::new(Instant::now())));
        let cache = cache_with_clock(
            CachePolicy::new().with_ttl(Duration::from_secs(5)),
            clock.clone(),
        );
        let identity = identity();

        cache.insert_with_ttl(
            &identity,
            &binary_request("long-lived"),
            binary_response(true, 0.9),
            Some(Duration::from_secs(100)),
        );
        cache.insert_with_ttl(
            &identity,
            &binary_request("short-lived"),
            binary_response(false, 0.9),
            None,
        );

        clock.advance(Duration::from_secs(50));
        assert!(
            cache
                .get(&identity, &binary_request("long-lived"))
                .is_some()
        );
        assert!(
            cache
                .get(&identity, &binary_request("short-lived"))
                .is_some()
        );
    }

    #[test]
    fn lru_eviction_spares_recently_used_entries() {
        let cache = DecisionCache::new(CachePolicy::new().with_max_entries(2));
        let identity = identity();
        let (a, b, c) = (
            binary_request("a"),
            binary_request("b"),
            binary_request("c"),
        );

        cache.insert(&identity, &a, binary_response(true, 0.9));
        cache.insert(&identity, &b, binary_response(true, 0.9));
        cache.get(&identity, &a).expect("a cached");
        cache.insert(&identity, &c, binary_response(true, 0.9));

        assert!(
            cache.get(&identity, &a).is_some(),
            "recently used entry survives"
        );
        assert!(
            cache.get(&identity, &b).is_none(),
            "least recently used entry evicted"
        );
        assert!(cache.get(&identity, &c).is_some());
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.statistics().evictions, 1);
    }

    #[test]
    fn fifo_eviction_ignores_lookups() {
        let cache = DecisionCache::new(
            CachePolicy::new()
                .with_max_entries(2)
                .with_eviction(EvictionPolicy::Fifo),
        );
        let identity = identity();
        let (a, b, c) = (
            binary_request("a"),
            binary_request("b"),
            binary_request("c"),
        );

        cache.insert(&identity, &a, binary_response(true, 0.9));
        cache.insert(&identity, &b, binary_response(true, 0.9));
        cache.get(&identity, &a).expect("a cached");
        cache.insert(&identity, &c, binary_response(true, 0.9));

        assert!(
            cache.get(&identity, &a).is_none(),
            "oldest insertion evicted despite lookup"
        );
        assert!(cache.get(&identity, &b).is_some());
        assert!(cache.get(&identity, &c).is_some());
    }

    #[test]
    fn replacement_does_not_count_as_eviction() {
        let cache = DecisionCache::new(CachePolicy::new().with_max_entries(1));
        let identity = identity();
        let request = binary_request("same");

        cache.insert(&identity, &request, binary_response(true, 0.9));
        cache.insert(&identity, &request, binary_response(false, 0.9));

        assert_eq!(cache.len(), 1);
        assert_eq!(cache.statistics().replacements, 1);
        assert_eq!(cache.statistics().evictions, 0);
        assert!(
            !cache
                .get(&identity, &request)
                .expect("hit")
                .response
                .decision
                .is_abstention()
        );
    }

    #[test]
    fn zero_capacity_cache_stays_empty() {
        let cache = DecisionCache::new(CachePolicy::new().with_max_entries(0));
        let identity = identity();
        cache.insert(&identity, &binary_request("a"), binary_response(true, 0.9));
        assert!(cache.is_empty());
    }

    #[test]
    fn abstentions_are_not_cached_by_default() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        let request = binary_request("uncertain");

        cache.insert(&identity, &request, abstaining_response());
        assert!(cache.get(&identity, &request).is_none());
        assert_eq!(cache.statistics().insertions, 0);
    }

    #[test]
    fn abstentions_cached_when_policy_allows() {
        let cache = DecisionCache::new(CachePolicy::new().caching_abstentions());
        let identity = identity();
        let request = binary_request("uncertain");

        cache.insert(&identity, &request, abstaining_response());
        let hit = cache.get(&identity, &request).expect("abstention cached");
        assert!(hit.response.decision.is_abstention());
    }

    #[test]
    fn get_or_insert_with_produces_only_on_miss() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        let request = binary_request("produce");
        let produced = StdMutex::new(0);

        let produce = || {
            *produced.lock().unwrap() += 1;
            binary_response(true, 0.9)
        };
        let (first, origin) = cache.get_or_insert_with(&identity, &request, produce);
        assert_eq!(origin, CacheOrigin::Fresh);
        let (second, origin) = cache.get_or_insert_with(&identity, &request, produce);
        assert_eq!(origin, CacheOrigin::Cached);
        assert_eq!(first, second);
        assert_eq!(*produced.lock().unwrap(), 1);
    }

    #[test]
    fn get_or_insert_with_skips_caching_abstentions() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        let request = binary_request("abstaining-producer");

        let (response, origin) = cache.get_or_insert_with(&identity, &request, abstaining_response);
        assert_eq!(origin, CacheOrigin::Fresh);
        assert!(response.decision.is_abstention());
        assert!(cache.is_empty());

        // The next call produces again instead of serving the pinned abstention.
        let (_, origin) = cache.get_or_insert_with(&identity, &request, abstaining_response);
        assert_eq!(origin, CacheOrigin::Fresh);
    }

    #[test]
    fn invalidation_by_request_predicate_and_clear() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        for name in ["a", "b", "c"] {
            cache.insert(&identity, &binary_request(name), binary_response(true, 0.9));
        }

        assert!(cache.remove(&identity, &binary_request("b")));
        assert!(!cache.remove(&identity, &binary_request("b")));

        let removed = cache.retain_where(|canonical| {
            canonical.input() != &CanonicalValue::from_value(&Value::Text("a".into()))
        });
        assert_eq!(removed, 1);
        assert_eq!(cache.len(), 1);

        assert_eq!(cache.clear(), 1);
        assert!(cache.is_empty());
        assert_eq!(cache.statistics().invalidations, 1 + 1 + 1);
    }

    #[test]
    fn purge_expired_removes_only_stale_entries() {
        let clock = Arc::new(ManualClock(StdMutex::new(Instant::now())));
        let cache = cache_with_clock(CachePolicy::new(), clock.clone());
        let identity = identity();

        cache.insert_with_ttl(
            &identity,
            &binary_request("stale"),
            binary_response(true, 0.9),
            Some(Duration::from_secs(1)),
        );
        cache.insert_with_ttl(
            &identity,
            &binary_request("fresh"),
            binary_response(true, 0.9),
            Some(Duration::from_secs(100)),
        );

        clock.advance(Duration::from_secs(2));
        assert_eq!(cache.purge_expired(), 1);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.purge_expired(), 0);
    }

    #[test]
    fn statistics_track_the_full_lifecycle() {
        let cache = DecisionCache::new(CachePolicy::new().with_max_entries(1));
        let identity = identity();
        let (a, b) = (binary_request("a"), binary_request("b"));

        let _ = cache.get(&identity, &a);
        cache.insert(&identity, &a, binary_response(true, 0.9));
        let _ = cache.get(&identity, &a);
        cache.insert(&identity, &b, binary_response(true, 0.9));

        let stats = cache.statistics();
        assert_eq!(stats.lookups, 2);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.insertions, 2);
        assert_eq!(stats.evictions, 1);
        assert!((stats.hit_rate().unwrap() - 0.5).abs() < 1e-12);

        let reset = cache.reset_statistics();
        assert_eq!(reset.lookups, 2);
        assert_eq!(cache.statistics(), CacheStatistics::default());
    }

    #[test]
    fn hash_collision_is_served_as_a_miss_not_a_wrong_hit() {
        let cache = DecisionCache::new(CachePolicy::new());
        let identity = identity();
        let request = binary_request("victim");
        cache.insert(&identity, &request, binary_response(true, 0.9));

        // Simulate a second request that hashes to the same key but differs canonically.
        let impostor = binary_request("impostor");
        let impostor_canonical = CanonicalRequest::from_request(&impostor);
        let colliding_key = CacheKey::new(&identity, &CanonicalRequest::from_request(&request));
        {
            let mut inner = cache.lock_inner();
            if let Some(existing) = inner.map.remove(&colliding_key) {
                inner.recency.unlink(existing.slot);
            }
            let slot = inner.recency.push_front(colliding_key);
            inner.map.insert(
                colliding_key,
                Entry {
                    canonical: impostor_canonical,
                    response: binary_response(false, 0.1),
                    stored_at: Instant::now(),
                    expires_at: None,
                    slot,
                },
            );
        }

        assert!(
            cache.get(&identity, &request).is_none(),
            "collision must not serve the impostor"
        );
        // A second lookup of the same request collides again and is again a plain miss —
        // the impostor's response is never served for the victim's question.
        assert!(cache.get(&identity, &request).is_none());
        assert_eq!(cache.statistics().hash_collisions, 2);
    }

    #[test]
    fn cache_is_shareable_across_threads() {
        let cache = cache_with_clock(
            CachePolicy::new().with_max_entries(64),
            Arc::new(SystemClock),
        );
        let identity = Arc::new(identity());
        let handles: Vec<_> = (0..4)
            .map(|worker| {
                let cache = Arc::clone(&cache);
                let identity = Arc::clone(&identity);
                std::thread::spawn(move || {
                    for i in 0..100u32 {
                        let request = binary_request(&format!("worker-{worker}-{i}"));
                        let (response, _) = cache
                            .get_or_insert_with(&identity, &request, || binary_response(true, 0.9));
                        assert!(!response.decision.is_abstention());
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("worker thread");
        }
        // Every distinct request was inserted once (4 workers × 100 requests); the bound
        // then holds and the surplus was evicted.
        assert_eq!(cache.statistics().insertions, 400);
        assert!(cache.len() <= 64);
        assert_eq!(
            u64::try_from(cache.len()).expect("len fits u64"),
            400 - cache.statistics().evictions
        );
    }
}
