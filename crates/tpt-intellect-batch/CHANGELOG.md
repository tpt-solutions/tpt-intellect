# Changelog for `tpt-intellect-batch`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Request batching, compatible-request grouping, and scoped-thread parallel dispatch with per-request failure isolation.

### Added

- `RequestBatch` - a batch of requests with shared metadata and uniform handling.
- `BackendGroup` / `Grouping` / `group_compatible` / `group_compatible_with` / `canonical_rule` - grouping requests that a single backend invocation can serve, the precondition for real batching wins.
- `dispatch_parallel` / `dispatch_sequential` - scoped-thread parallel and sequential dispatch.
- `ParallelConfig` - worker count and dispatch tuning.
- `BatchEntry` / `BatchResult` / `GroupedResults` - per-request results, where one request's failure never fails the batch.
- Criterion benchmark suites: `latency`, `throughput`, `scaling`, `bandwidth`, and `simd_probe`.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
