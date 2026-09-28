//! Cache statistics (todo.md Phase 2).
//!
/// Counters describing the behaviour of a [`crate::cache::DecisionCache`] since construction
/// (or the last [`crate::cache::DecisionCache::reset_statistics`]). Every counter saturates
/// rather than overflowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStatistics {
    /// Lookups issued against the cache. Every `get` counts exactly once, whatever the
    /// outcome.
    pub lookups: u64,
    /// Lookups served from a cached entry.
    pub hits: u64,
    /// Lookups not served from a cached entry (absent, expired, or collided).
    pub misses: u64,
    /// Entries inserted that did not previously exist under their key.
    pub insertions: u64,
    /// Entries whose insertion overwrote an existing entry under the same key.
    pub replacements: u64,
    /// Entries evicted to keep the cache within its bound.
    pub evictions: u64,
    /// Entries removed because their TTL had elapsed.
    pub expirations: u64,
    /// Entries removed by explicit invalidation (`remove`, `retain_where`, `clear`).
    pub invalidations: u64,
    /// Lookups whose key collided with a different canonical request. Nonzero values are
    /// expected to stay at zero for any realistic workload; the collision guard turns what
    /// would otherwise be a wrong result into a miss.
    pub hash_collisions: u64,
}

impl CacheStatistics {
    /// The fraction of lookups served from cache, in `[0.0, 1.0]`, or `None` before the
    /// first lookup.
    #[must_use]
    pub fn hit_rate(&self) -> Option<f64> {
        if self.lookups == 0 {
            None
        } else {
            Some(self.hits as f64 / self.lookups as f64)
        }
    }

    /// The fraction of lookups *not* served from cache, in `[0.0, 1.0]`, or `None` before
    /// the first lookup.
    #[must_use]
    pub fn miss_rate(&self) -> Option<f64> {
        if self.lookups == 0 {
            None
        } else {
            Some(self.misses as f64 / self.lookups as f64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_are_none_before_any_lookup() {
        let stats = CacheStatistics::default();
        assert_eq!(stats.hit_rate(), None);
        assert_eq!(stats.miss_rate(), None);
    }

    #[test]
    fn rates_are_consistent() {
        let stats = CacheStatistics {
            lookups: 10,
            hits: 7,
            misses: 3,
            ..CacheStatistics::default()
        };
        let hit = stats.hit_rate().unwrap();
        let miss = stats.miss_rate().unwrap();
        assert!((hit - 0.7).abs() < 1e-12);
        assert!((miss - 0.3).abs() < 1e-12);
        assert!((hit + miss - 1.0).abs() < 1e-12);
    }
}
