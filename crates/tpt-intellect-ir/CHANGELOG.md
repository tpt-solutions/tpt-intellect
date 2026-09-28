# Changelog for `tpt-intellect-ir`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. An intelligence IR: a serialisable, composable representation of an intelligence task that can be validated, optimised, and executed.

### Added

- `IrPipeline` / `IrStep` / `IrQuestion` / `IrInput` / `IrEvidence` - the IR node vocabulary.
- `IrCandidateSet` / `IrCandidate` / `IrDecision` / `IrConstraints` - IR-level data structures mirroring the core types.
- `BackendRequirement` - what a step needs from a backend, so a pipeline is portable across backends.
- `validate` / `ValidationReport` / `ValidationIssue` - static validation with precise issue reporting, before anything executes.
- `optimize` - pipeline optimisation, such as collapsing redundant steps.
- `Executor` / `BackendResolver` / `ExecutionOutcome` / `StepTrace` / `StepFailure` / `PipelineEnd` - the backend-executing compiler and its trace.
- `serde` feature - serialisable IR, so a pipeline can be stored and shipped (off by default).

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
