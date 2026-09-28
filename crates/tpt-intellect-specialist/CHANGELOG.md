# Changelog for `tpt-intellect-specialist`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Specialist model metadata, calibration reporting, and evaluation gating for models that answer a narrow domain.

### Added

- `SpecialistModel` / `SpecialistError` - a backend explicitly scoped to a domain, failing loudly when asked outside it.
- `SpecialistMetadata`, `CalibrationInfo`, `CalibrationMethod`, `ModelLineage`, and `ProvenanceStamp` - the metadata a specialist must declare.
- `MIN_CALIBRATION_CASES` - the minimum evidence before a calibration claim is accepted.
- `CalibrationReport` / `CalibrationRequirements` / `ObservedCase` / `CALIBRATION_BINS` - reliability-diagram reporting with fixed bins.
- `EvaluationSet` / `EvalCase` / `AcceptanceCriteria` / `DeploymentDecision` - deployment gating against explicit criteria.
- `evaluate` and `MIN_EVALUATION_SET` - the evaluation entry point and its minimum sample size.
- `serde` feature - serialisable metadata and reports (off by default).

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
