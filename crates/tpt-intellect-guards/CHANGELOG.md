# Changelog for `tpt-intellect-guards`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Security and reliability guardrails: request limits, input and output validation, execution timeouts, and adversarial fuzz targets.

### Added

- `Limits` - size, depth, candidate-count, and `execution_timeout` bounds, so resource exhaustion has no path.
- `Guarded` - an enforcing frontend that any backend (local, remote, or a whole cascade) sits behind, so the guarantees hold regardless of what executes underneath.
- `validate_response` - validates the response against the request: right kind, finite numbers, and candidate payloads drawn from the request's own set. No model output is trusted input.
- `measure_bytes` / `measure_depth` / `kind_name` / `reject` - the measurement and rejection helpers `Limits` is built from.
- `fuzz` - adversarial fuzz targets, including property tests that try to smuggle an out-of-policy answer past validation.
- Reliability and adversarial integration tests covering malformed input, oversized payloads, and timeout enforcement.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
