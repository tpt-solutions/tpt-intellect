# Changelog

All notable changes to the `tpt-intellect` workspace are documented in this file.
For changes to an individual crate, see that crate's own `CHANGELOG.md` in
`crates/<crate>/CHANGELOG.md`.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the project is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](docs/API_STABILITY.md).

## [Unreleased]

### Changed

- **Every crate now carries the `tpt-intellect-` prefix.** The 15 component
  crates were renamed from `intellect-*` to `tpt-intellect-*` (directories,
  package names, dependency keys, and the corresponding `intellect_*` module
  paths). This is a breaking change for anyone depending on the old crate names;
  update your `Cargo.toml` and `use` statements accordingly.
- Each crate now has its own README and CHANGELOG, and declares per-crate
  `keywords` and `categories` (within the crates.io limit of five each) plus a
  crate-scoped docs.rs `documentation` URL, so each crate is independently
  discoverable and publishable.

## [0.1.0] - Unreleased

Initial workspace. Foundational / experimental, pre-`0.1.0`; phases 0–19 are
complete. Phased progress is tracked in [`todo.md`](todo.md) and the full design
in [`spec.txt`](spec.txt).

### Added

- **Phase 1 — Core intelligence model** (`tpt-intellect-core`): typed requests,
  responses, decisions, and validated probability values.
- **Phase 2 — Intelligence cache** (`tpt-intellect-cache`): canonical request
  identity, deterministic keys, bounded memoisation with TTL, optional
  persistence.
- **Phases 3–4 — Backend architecture** (`tpt-intellect-backend`): the
  `IntelligenceBackend` contract, capability vocabulary, selection, a
  conformance suite, and a deterministic reference backend demonstrating the
  full pipeline.
- **Phase 5 — Parallel intelligence** (`tpt-intellect-batch`): request batching,
  compatible-request grouping, scoped-thread parallel dispatch with per-request
  failure isolation.
- **Phase 6 — Candidate reduction** (`tpt-intellect-reduce`): provenance-tracking
  candidate sets, deterministic filters, top-K and constraint-based reduction,
  backend-driven scoring, staged pipelines.
- **Phase 7 — Policies and cascades** (`tpt-intellect-policy`): decision policies,
  escalation cascades, information-gain gating, budget accounting.
- **Phase 8 — Ensembles** (`tpt-intellect-ensemble`): an ensemble that is itself a
  backend, with weighted voting, probability averaging, confidence-weighted
  averaging, and log-linear pooling.
- **Phase 9 — External backends** (`tpt-intellect-remote`): the remote protocol,
  transports, adapters, and the Jev reference service.
- **Phase 10 — Specialist models** (`tpt-intellect-specialist`): metadata,
  calibration reporting, and evaluation gating.
- **Phase 11 — Streaming** (`tpt-intellect-stream`): bounded-memory stream
  processing with backpressure and cancellation.
- **Phase 12 — Provenance** (`tpt-intellect-provenance`): decision provenance,
  confidence semantics, replay digests.
- **Phase 13 — Intelligence IR** (`tpt-intellect-ir`): plan, validate, optimise,
  execute.
- **Phase 14 — Performance**: Criterion benchmark suites across the workspace,
  recorded in [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) and
  [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).
- **Phase 15 — Guardrails** (`tpt-intellect-guards`): request limits, input and
  output validation, execution timeouts, adversarial fuzz targets.
- **Phase 16 — Verification** (`tpt-intellect-verify`): replay verification,
  reproducible execution, proof bundles.
- **Phases 18–19 — Demonstration and readiness**: eight umbrella-crate examples
  and the production-readiness work described in the per-crate changelogs.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
