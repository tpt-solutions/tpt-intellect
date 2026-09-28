# Changelog for `tpt-intellect-stream`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Bounded-memory stream processing with incremental requests, incremental results, backpressure, and cancellation.

### Added

- `StreamProcessor` - turns a token stream into incremental typed decisions without unbounded buffering.
- `StreamConfig` - window size, batch size, and bound configuration.
- `StreamBuffer` with `Admission` and `Overflow` - an explicitly bounded buffer whose overflow policy is a typed decision, never silent truncation.
- `Reading` - an incremental reading of the stream so far.
- `StreamDecision` and `StreamStats` - incremental results and running telemetry.
- `CancellationToken` - cooperative cancellation, so a long stream can be stopped deterministically.
- `telemetry_monitor` example - a bounded-memory sensor workload.
- `stream` Criterion benchmark suite plus memory-bound and telemetry integration tests.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
