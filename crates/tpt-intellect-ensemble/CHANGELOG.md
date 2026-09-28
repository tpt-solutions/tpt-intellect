# Changelog for `tpt-intellect-ensemble`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. An ensemble backend that fuses several backends' answers into one typed decision through pluggable combination strategies.

### Added

- `Ensemble` - a backend that *is* a backend, so it nests: cascades can route to it, caches can memoise it, and it can be a member of a larger ensemble.
- `EnsembleMember` and `QuorumPolicy` - member declaration and quorum rules.
- `CombinationStrategy` - the pluggable combination trait.
- `WeightedVoting` - discrete weighted majority over binary and choice outcomes; the winner's weight share becomes probability and confidence.
- `ProbabilityAveraging` - the weighted mean of member distributions, including range-normalised scores.
- `ConfidenceWeightedAveraging` - averaging where effective weight scales with each member's self-reported confidence.
- `LogLinearPooling` - weighted geometric-mean (log-opinion) pooling, and the documented seam for Bayesian combination through `tpt-augur`.
- `EnsembleError` - a non-representative combination is reported as a failure, never returned as a result.
- `ensemble` Criterion benchmark suite.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
