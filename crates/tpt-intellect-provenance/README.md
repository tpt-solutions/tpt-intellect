# tpt-intellect-provenance

**Decision provenance and confidence semantics for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

A decision that cannot be explained cannot be debugged, audited, or defended.
This crate records where a decision came from — which backend, which model,
which version, what execution detail — and makes the *meaning* of a confidence
value explicit rather than assumed.

## Installation

```toml
[dependencies]
tpt-intellect-provenance = "0.1"
```

## Recording provenance

`ProvenanceRecorder` produces `DecisionProvenance` records, each with a `Record`
carrying `ExecutionMetadata` and `ReplayMetadata`. `ModelIdentity` and
`ConfigRecord` pin down which model and which configuration produced the answer,
so "which model was this?" is answerable after the fact rather than by memory.

`LineageRef` links a record to its upstream inputs, so a derived decision can be
traced back through its sources.

## Confidence semantics

This is the part that quietly breaks systems. A confidence of 0.9 from one
backend and 0.9 from another are not automatically comparable — one may mean "90%
of similar historical cases resolved this way", the other "the softmax mass on
the top class". Comparing or thresholding across backends without knowing which
is in use produces confidently wrong routing.

`ConfidenceSemantics` makes that meaning an explicit, declared property, so
thresholds and comparisons are only made between backends that agree about what
the number means.

## Benchmarks

```sh
cargo bench -p tpt-intellect-provenance --bench calibration
```

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | Derives `Serialize`/`Deserialize` for provenance records. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
