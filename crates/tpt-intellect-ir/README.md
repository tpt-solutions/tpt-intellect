# tpt-intellect-ir

**The intelligence IR for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect): plan, validate, optimise, execute.**

A hard-coded decision pipeline is a sequence of backend calls written in Rust.
It works, but it cannot be validated before it runs, optimised, inspected,
shipped to another service, or changed without a recompile. The intelligence IR
is the same pipeline as data.

## Installation

```toml
[dependencies]
tpt-intellect-ir = "0.1"
```

## The IR

| Type | Role |
| --- | --- |
| `IrPipeline` | The whole plan. |
| `IrStep` | One step in the plan. |
| `IrQuestion` | The question a step asks. |
| `IrInput` / `IrEvidence` | Data flowing between steps. |
| `IrCandidateSet` / `IrCandidate` / `IrDecision` / `IrConstraints` | IR-level data structures. |
| `BackendRequirement` | What a step needs from a backend. |

`BackendRequirement` is what makes a pipeline portable: a step declares what it
needs, and the executor resolves it against whichever backends are actually
available.

## Validate, then optimise, then execute

**`validate`** produces a `ValidationReport` of `ValidationIssue`s — statically,
before anything runs. Catching a malformed pipeline at load time rather than
halfway through execution against a paid backend is the whole point.

**`optimize`** rewrites the pipeline for efficiency, such as collapsing redundant
steps.

**`Executor`** runs it, driven by a `BackendResolver`, and reports
`ExecutionOutcome` with a `StepTrace` per step, `StepFailure` for a failed step,
and `PipelineEnd` for termination. The trace is what makes a multi-step decision
debuggable after the fact.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | Makes the IR serialisable, so a pipeline can be stored and shipped. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
