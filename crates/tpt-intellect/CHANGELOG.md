# Changelog for `tpt-intellect`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. The umbrella crate: a structured intelligence runtime for high-performance software, re-exporting the public preludes of every `tpt-intellect-*` crate.

### Added

- Re-exports of `tpt-intellect-core`, `-cache`, `-backend`, `-batch`, `-reduce`, `-policy`, `-ensemble`, `-remote`, `-specialist`, `-stream`, `-provenance`, `-ir`, `-guards`, and `-verify`, so a typical application depends on exactly one crate.
- `serde`, `axiom`, and `infer` features, forwarding to the underlying crates' own features.
- Eight runnable examples: `choice`, `classification`, `confidence_routing`, `edge_iot`, `ensemble`, `erp_decision`, `model_cascade`, and `ranking`.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
