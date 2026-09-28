# tpt-intellect-specialist

**Specialist model support for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect): metadata, calibration, and evaluation gating.**

A specialist model is excellent in one narrow domain and unreliable outside it.
Deploying one without saying what it covers, how well calibrated it is, and what
evidence backs that claim is how narrow models cause quiet production failures.
This crate makes all three required rather than optional.

## Installation

```toml
[dependencies]
tpt-intellect-specialist = "0.1"
```

## Scoped models fail loudly

`SpecialistModel` is a backend explicitly scoped to a domain. Asked a question
outside that scope, it returns a `SpecialistError` rather than a low-confidence
guess. A general model asked about anything produces a plausible answer; a
specialist asked about anything outside its domain produces a *wrong* one with
the same confidence. The error is the feature.

## Metadata that must be declared

| Type | Declares |
| --- | --- |
| `SpecialistMetadata` | The specialist's overall declaration. |
| `CalibrationInfo` | How calibrated it is, and by what method. |
| `CalibrationMethod` | Which calibration method was used. |
| `ModelLineage` | Where the model came from. |
| `ProvenanceStamp` | Provenance of the training or fitting data. |

## Evidence thresholds

`MIN_CALIBRATION_CASES` and `MIN_EVALUATION_SET` are floors on how much evidence
is required before a calibration or evaluation claim is accepted. These are
constants precisely so that "we evaluated it on four examples" cannot quietly
pass as a validated specialist.

`CalibrationReport` with fixed `CALIBRATION_BINS` gives reliability-diagram
reporting; `ObservedCase` and `CalibrationRequirements` are the inputs.

## Deployment gating

`EvaluationSet`, `EvalCase`, and `AcceptanceCriteria` describe what "good enough"
means for a given deployment. `evaluate` returns a `DeploymentDecision`: an
explicit, recorded judgement, not an implicit assumption that passing a test
means ready to ship.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | Derives `Serialize`/`Deserialize` for metadata and reports. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
