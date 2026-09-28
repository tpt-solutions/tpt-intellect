# Changelog for `tpt-intellect-reduce`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Provenance-tracking candidate sets with deterministic filters, top-K and constraint-based reduction, backend-driven scoring, and staged pipelines.

### Added

- `CandidateSet<T>` - a candidate set that tracks where every surviving member came from.
- `CandidateFilter` with `PredicateFilter` and `IdFilter` - deterministic, backend-free filtering.
- `CandidateScorer` with `ScoreRanker`, `FunctionScorer`, and `BackendScorer` - scoring, where `BackendScorer` delegates the score to a real backend.
- `CandidateRanker` - ordering and top-K reduction.
- `StagedReduction` and `ReductionStage` - compose filter, score, rank, and reduce stages into a funnel.
- `reduction` Criterion benchmark suite.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
