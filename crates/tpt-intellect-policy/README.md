# tpt-intellect-policy

**Policies, cascades, information-aware escalation, and budgets for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

Real systems do not just ask a question and use the answer. They have rules
about when to trust it, when to try something more capable, when to stop, and
how much they are willing to spend. This crate is where those rules live, and
where they are typed rather than scattered through application code.

## Installation

```toml
[dependencies]
tpt-intellect-policy = "0.1"
```

## Decision policies

`DecisionPolicy` turns a raw decision into a `Ruling`. `ConfidencePolicy`
requires a minimum confidence, `AbstentionPolicy` decides what to do when a
backend abstains, and `AbstentionHandling` covers the options. `PolicyChain`
composes several policies so that the rules are declarative and testable
independently of any backend.

## Cascades

`Cascade` tries a cheap backend first and escalates to a more capable one only
when the cheap one is insufficient. `EscalationGate` is the escalation
condition and `EscalationReason` records *why* it escalated, so a decision
chain is auditable after the fact.

`CachedCascade` wraps a cascade in the decision cache. Without it, every request
re-runs the whole cascade — paying for the cheap backend and then paying again
on the next identical request.

## Information-aware escalation

Confidence alone is a poor escalation signal: a backend can be confidently
wrong, and a moderate confidence over a sharply peaked distribution is not the
same as a moderate confidence over a flat one. `InformationGain`,
`InformationGainGate`, and `UncertaintyEstimator` let escalation be gated on
the information a more capable backend is expected to add.

The entropy vocabulary underneath is `entropy_bits` and `binary_entropy_bits`,
with `InvalidInformationGain` for out-of-range values.

## Budgets

`Budget`, `BudgetLedger`, and `Spent` make spending explicit and accounted.
`BudgetExhaustion` is a typed outcome rather than a panic or a silent
truncation, so "we ran out of budget" is a case the caller handles on purpose.

## Selectors

`CheapestSufficientSelector`, `QualityFloorSelector`, `LatencySelector`, and
`PrivacySelector` implement the `BackendSelector` trait from
[`tpt-intellect-backend`](../tpt-intellect-backend) along different axes, with
`latency_fit` as the latency model. These are where "use the smallest thing that
can answer this" actually gets implemented.

## Benchmarks

```sh
cargo bench -p tpt-intellect-policy --bench gain_routing
```

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
