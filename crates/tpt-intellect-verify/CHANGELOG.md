# Changelog for `tpt-intellect-verify`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Decision verification: verification boundaries, replay verification, reproducible execution, and proof bundles.

### Added

- `VerificationBoundary` and `REPLAY_SCHEME` - deterministic verification boundaries, derived from a backend's own `deterministic` capability declaration. No declaration, no verification.
- `verify_by_replay` / `VerificationReport` / `VerificationFailure` - replay a request and compare against the claimed decision.
- `ReproducibleExecution` / `Reproduction` - a reproducible execution interface, blanket-implemented for every backend.
- `ProofBundle::issue` / `ProofBundle::verify` - the verifiable attestation of a single decision.
- `request_digest` / `digest_decision` - the digests a proof bundle is built from.
- `serde` feature - serialisable proof bundles (off by default).
- Verification is opt-in end to end: nothing in the pipeline verifies unless asked.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
