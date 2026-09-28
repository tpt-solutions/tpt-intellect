# Changelog for `tpt-intellect-policy`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. Decision policies, escalation cascades, information-gain gating, and budget accounting.

### Added

- `DecisionPolicy` with `ConfidencePolicy`, `AbstentionPolicy`, `AbstentionHandling`, and `PolicyChain` - composable post-decision policies producing a typed `Ruling`.
- `Cascade` / `CachedCascade` / `CascadeOutcome` / `Attempt` / `EscalationGate` - escalate to a more capable backend only when the cheaper one is insufficient; `CachedCascade` memoises cascade decisions too.
- `EscalationReason` and `describe` - why a cascade escalated, in typed form.
- `InformationGain` / `InformationGainGate` / `UncertaintyEstimator` / `PriorDistributionScorer` - gate escalation on expected information gain rather than confidence alone.
- `entropy_bits` / `binary_entropy_bits` / `InvalidInformationGain` / `InformationPolicy` - the entropy vocabulary those gates are built on.
- `Budget` / `BudgetLedger` / `Spent` / `BudgetExhaustion` - explicit spend accounting, with exhaustion as a typed outcome.
- Selector implementations: `CheapestSufficientSelector`, `QualityFloorSelector`, `LatencySelector`, `PrivacySelector`, and `latency_fit`.
- `gain_routing` Criterion benchmark suite.

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
