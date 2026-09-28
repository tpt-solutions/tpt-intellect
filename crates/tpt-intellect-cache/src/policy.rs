//! Cache sizing, eviction and expiry policy, and the clock abstraction used for expiry
//! (todo.md Phase 2).

use core::time::Duration;
use std::time::Instant;

/// How a bounded cache chooses which entry to evict when it is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum EvictionPolicy {
    /// Evict the least recently used entry: every lookup refreshes an entry's recency.
    /// The default, and the right choice when recent requests are likely to repeat.
    #[default]
    Lru,
    /// Evict the oldest-inserted entry: lookups do not refresh recency.
    Fifo,
}

/// The policy governing a [`crate::cache::DecisionCache`]: how large it may grow, how long
/// entries stay valid, and what happens when it is full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachePolicy {
    /// The maximum number of entries the cache may hold. `None` means unbounded — only
    /// appropriate for workloads with a small, closed set of distinct requests.
    pub max_entries: Option<usize>,
    /// The default time-to-live applied to every insertion, unless overridden per insertion.
    /// `None` means entries never expire on their own.
    pub ttl: Option<Duration>,
    /// Which entry to evict when the cache is full.
    pub eviction: EvictionPolicy,
    /// Whether abstaining decisions may be cached.
    ///
    /// Defaults to `false`: an abstention can stand for a transient condition (for example
    /// `AbstentionReason::BackendFailure`), and pinning it into the cache would serve the
    /// failure to every future identical request without retrying. Enable this only when
    /// abstentions are known to be deterministic properties of the request.
    pub cache_abstentions: bool,
}

impl Default for CachePolicy {
    fn default() -> Self {
        Self {
            max_entries: Some(1024),
            ttl: None,
            eviction: EvictionPolicy::Lru,
            cache_abstentions: false,
        }
    }
}

impl CachePolicy {
    /// Constructs a policy with the defaults documented on [`CachePolicy`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the entry bound.
    #[must_use]
    pub fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = Some(max_entries);
        self
    }

    /// Removes the entry bound.
    #[must_use]
    pub fn unbounded(mut self) -> Self {
        self.max_entries = None;
        self
    }

    /// Sets the default time-to-live.
    #[must_use]
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.ttl = Some(ttl);
        self
    }

    /// Sets the eviction policy.
    #[must_use]
    pub fn with_eviction(mut self, eviction: EvictionPolicy) -> Self {
        self.eviction = eviction;
        self
    }

    /// Allows abstaining decisions to be cached.
    #[must_use]
    pub fn caching_abstentions(mut self) -> Self {
        self.cache_abstentions = true;
        self
    }
}

/// The source of time used for TTL expiry. Abstracted so tests can drive expiry
/// deterministically instead of sleeping.
pub trait Clock: core::fmt::Debug + Send + Sync {
    /// The current instant.
    fn now(&self) -> Instant;
}

/// The production clock: the monotonic wall clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_is_bounded_lru_without_ttl() {
        let policy = CachePolicy::default();
        assert_eq!(policy.max_entries, Some(1024));
        assert_eq!(policy.eviction, EvictionPolicy::Lru);
        assert!(policy.ttl.is_none());
        assert!(!policy.cache_abstentions);
    }

    #[test]
    fn builder_methods_set_fields() {
        let policy = CachePolicy::new()
            .with_max_entries(16)
            .with_ttl(Duration::from_secs(30))
            .with_eviction(EvictionPolicy::Fifo)
            .caching_abstentions();
        assert_eq!(policy.max_entries, Some(16));
        assert_eq!(policy.ttl, Some(Duration::from_secs(30)));
        assert_eq!(policy.eviction, EvictionPolicy::Fifo);
        assert!(policy.cache_abstentions);

        assert_eq!(CachePolicy::new().unbounded().max_entries, None);
    }

    #[test]
    fn system_clock_advances() {
        let before = SystemClock.now();
        std::thread::sleep(Duration::from_millis(1));
        let after = SystemClock.now();
        assert!(after > before);
    }
}
