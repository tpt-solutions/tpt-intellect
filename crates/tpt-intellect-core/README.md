# tpt-intellect-core

**The typed value model at the heart of [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

This crate defines what a question is, what an answer is, and what a decision
looks like. Every other crate in the workspace depends on these types; none of
them redefines them.

Its central idea is that a probabilistic result is a **value with a type**, not
text to be parsed. A decision is an enum you can match exhaustively, an
abstention is a value rather than an error, and a probability cannot exist
outside its valid range.

## Installation

```toml
[dependencies]
tpt-intellect-core = "0.1"
```

## The core types

| Type | Role |
| --- | --- |
| `IntelligenceRequest<P>` | The typed question, asked over structured state. |
| `IntelligenceResponse<P>` | The typed answer, carrying a `Decision<P>`. |
| `StructuredInput`, `Value` | The structured state a question is asked over. |
| `DecisionKind` | Which kind of question is being asked. |
| `Decision<T>`, `DecisionOutcome` | The typed result. |
| `Candidate`, `RequestConstraints` | The candidate set and request constraints. |
| `Probability`, `Confidence` | Range-validated numeric values. |

## Quick start

```rust
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput, Value,
};

let request: IntelligenceRequest<String> = IntelligenceRequest::new(
    StructuredInput::new(Value::Fields(vec![
        ("subject".into(), Value::Text("job-17".into())),
        ("priority".into(), Value::Number(2.0)),
    ])),
    DecisionKind::Choice,
)
.with_candidates(vec![
    Candidate::with_id("tech-a", "alice".to_owned()),
    Candidate::with_id("tech-b", "bob".to_owned()),
]);
```

## Design notes

**Validation happens at construction.** `Probability` and `Confidence` have
private fields and validated constructors, so an out-of-range value cannot be
created at all. An attempt returns `InvalidProbability` rather than clamping
silently, because a clamped probability is a wrong answer that looks right.

**Abstention is a value, not an error.** "The backend does not know" is
`DecisionOutcome::Abstain` carrying an `AbstentionReason`. A backend that
*fails* returns a `Result::Err` from the backend layer; the two are deliberately
distinct, so a caller can fall back on a lack of knowledge without swallowing a
genuine failure.

**The payload type is a parameter.** `IntelligenceRequest<P>` is generic over the
caller's payload, so attaching domain data to a request does not require boxing
or serialising it away.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | Derives `Serialize`/`Deserialize` for the wire-facing types. |
| `axiom` | off | Enables the `tpt-axiom-core` integration seam. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
