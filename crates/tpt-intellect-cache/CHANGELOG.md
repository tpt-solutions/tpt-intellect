# Changelog for `tpt-intellect-cache`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Canonical request identity, deterministic cache keys, and bounded in-memory memoisation of typed decisions.

### Added

- `CanonicalRequest` / `CanonicalValue` / `CanonicalCandidate` / `CanonicalNumber` - the canonical form of a request, with deterministic ordering and normalisation so that logically identical requests hash identically.
- `CacheKey` and `digest` - a deterministic, content-addressed key derived from the canonical request plus `BackendIdentity`.
- `BackendIdentity` - backend id, model, and model version, so a model swap cannot serve stale entries.
- `DecisionCache` / `CacheHit` / `CacheOrigin` - `get_or_insert_with` memoisation reporting whether the answer was a hit, a miss, or a stale/absent entry.
- `CachePolicy` with `EvictionPolicy` and an injectable `Clock` - LRU and TTL bounds, with deterministic tests via a test clock.
- `CacheStatistics` - hit rate, hit/miss counts, and eviction counts.
- `PersistentCacheStore` / `DirectoryStore` / `CacheRecord` - optional on-disk persistence behind a trait, so the cache is not tied to a storage engine.
- `serde` feature - serialisable keys, records, and store payloads (off by default).

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
