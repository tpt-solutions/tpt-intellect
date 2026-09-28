# Changelog for `tpt-intellect-test-support`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Internal, unpublished test support for the `tpt-intellect` workspace: an allocation-counting global allocator and deterministic measurement helpers. Not intended for external use.

### Added

- `CountingAllocator` - a `GlobalAlloc` wrapper counting allocations, bytes, and peak live bytes, which is what makes the streaming and cache memory-bound claims testable rather than asserted.
- `reset_counters` / `total_allocations` / `current_allocations` / `total_bytes_allocated` / `peak_live_bytes` - the measurement surface.
- Deterministic helpers so allocation and memory claims are reproducible in CI.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
