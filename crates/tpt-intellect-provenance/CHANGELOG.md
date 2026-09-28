# Changelog for `tpt-intellect-provenance`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Decision provenance, confidence semantics, and replay digests so a decision can be explained and reproduced.

### Added

- `DecisionProvenance` and `ProvenanceRecorder` - record where a decision came from.
- `Record` / `ExecutionMetadata` / `ReplayMetadata` - the recorded execution detail.
- `ModelIdentity` / `ConfigRecord` - stable model and configuration identity, so "which model" is answerable after the fact.
- `ConfidenceSemantics` - the declared meaning of a confidence value, so 0.9 is not silently compared across backends that mean different things by it.
- `LineageRef` - references to upstream provenance records.
- `serde` feature - serialisable provenance records (off by default).
- `calibration` Criterion benchmark suite.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
