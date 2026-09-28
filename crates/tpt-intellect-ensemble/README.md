# tpt-intellect-ensemble

**Ensemble backends and combination strategies for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

When one backend is not enough, ask several and fuse their answers. This crate
provides the fusion, and — more importantly — the discipline around it: an
ensemble that cannot reach a representative answer reports a failure rather
than returning a confident average of members that mostly abstained.

## Installation

```toml
[dependencies]
tpt-intellect-ensemble = "0.1"
```

## An ensemble is a backend

`Ensemble` implements `IntelligenceBackend`, so it nests. A cascade can route to
an ensemble, a cache can memoise one, and an ensemble can be a member of a
larger ensemble. Its derived capabilities are the **intersection** of its
members' (a combination needs every voice to be present), its declared costs
sum, and its expected latency is that of its slowest member.

## Combination strategies

| Strategy | Behaviour |
| --- | --- |
| `WeightedVoting` | Discrete weighted majority over binary and choice outcomes. The winner's weight share becomes both the probability and the confidence. |
| `ProbabilityAveraging` | The weighted mean of members' distributions: binary, choice, classification, and range-normalised scores. |
| `ConfidenceWeightedAveraging` | Averaging where a member's effective weight scales with its self-reported confidence. |
| `LogLinearPooling` | Weighted geometric mean — a log-opinion pool. Sharper than averaging under well-calibrated disagreement. |

Any custom strategy plugs in behind the `CombinationStrategy` trait.
`LogLinearPooling` is also the documented seam for Bayesian combination through
[`tpt-augur`](https://github.com/tpt-solutions/tpt-augur) once it publishes.

## Member discipline

Abstaining and failed members do not vote, and they count against
`QuorumPolicy` rather than being silently dropped. If the quorum is not met, the
ensemble reports an execution failure — it does not return a combination that
looks like a consensus but is an artefact of the members that happened to
answer.

This is the single most important property of the crate. A cache that misses is
slow; an ensemble that reports a fake consensus is wrong, and it is wrong
quietly.

## Benchmarks

```sh
cargo bench -p tpt-intellect-ensemble --bench ensemble
```

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
