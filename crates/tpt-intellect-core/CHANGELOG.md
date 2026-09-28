# Changelog for `tpt-intellect-core`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. The foundational typed value model of the `tpt-intellect` workspace: requests, responses, decisions, and validated probability values.

### Added

- `IntelligenceRequest<P>` / `IntelligenceResponse<P>` - the typed question and answer pair, parameterised over the caller's payload type.
- `StructuredInput` and `Value` - the structured state a question is asked over, with no text round-trip.
- `DecisionKind` - the supported question kinds: classify, choose, rank, score, estimate, predict, compare, and more.
- `Candidate` / `RequestConstraints` - candidate sets and per-request constraint vocabulary.
- `Decision<T>` and `DecisionOutcome` - typed results including `Abstain`, so "the backend does not know" is a value, never an error.
- `BinaryDecision`, `CategoricalChoice`, `Classification`, `Ranking`, `Score`, `Estimate`, `Prediction`, `Comparison` - per-kind typed outcomes.
- `Abstention` / `AbstentionReason` - the explicit abstention vocabulary.
- `Probability` / `Confidence` / `ConfidenceRequirement` - range-validated values; out-of-range values cannot be constructed (`InvalidProbability`).
- `BackendId` and `ResultMetadata` - backend identity and per-result execution metadata.
- `serde` feature - `Serialize`/`Deserialize` for all wire-facing types (off by default).
- `axiom` feature - integration seam for `tpt-axiom-core` uncertainty types (off by default).

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
