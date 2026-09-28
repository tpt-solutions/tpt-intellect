# Changelog for `tpt-intellect-backend`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. The backend contract, capability vocabulary, conformance suite, and a deterministic reference backend.

### Added

- `IntelligenceBackend<P>` - the single contract: `&self` dispatch, `decide` / `decide_all`, and declared `capabilities`, making started backends freely shareable.
- `BackendCapabilities` and `QualityTier` - the canonical meaning behind the `required_capabilities` strings in requests.
- `BackendInfo` - identity, model, and version reported by a backend.
- `BackendError` - the execution-failure model, kept strictly separate from abstention.
- `Health` - runtime health reporting, distinct from capability.
- `BackendConfig` - backend configuration vocabulary.
- `BackendSelector` / `ConstraintSelector` - capability-driven backend selection against a request's requirements.
- `RequestEncoder` / `ResponseDecoder` - pluggable wire conversion seams.
- `ConformanceReport` / `verify_conformance` / `assert_conformance` / `ProbeSet` - a reusable suite any backend can be held to.
- `ReferenceBackend` / `ReferenceConfig` - a fully deterministic, vendor-free backend demonstrating the complete request to inference to typed-result pipeline.
- `serde` feature - JSON request/response encoding and decoding (off by default).

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
