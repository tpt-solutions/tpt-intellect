# tpt-intellect

**Structured Intelligence Primitive for High-Performance Software.**

`tpt-intellect` turns probabilistic intelligence into a first-class computational
primitive. Instead of prompting a generative model and parsing text back out, an
application asks a typed question over structured input and gets back a typed
decision it can match on directly.

This is the umbrella crate. It re-exports the public preludes of every
`tpt-intellect-*` crate, so a typical application depends on exactly one crate.
If you only need one slice of the system, depend on that slice directly.

| Concern | Crate |
| --- | --- |
| Typed requests, responses, decisions | [`tpt-intellect-core`](../tpt-intellect-core) |
| Decision memoisation | [`tpt-intellect-cache`](../tpt-intellect-cache) |
| The backend contract | [`tpt-intellect-backend`](../tpt-intellect-backend) |
| Batching and parallelism | [`tpt-intellect-batch`](../tpt-intellect-batch) |
| Candidate reduction | [`tpt-intellect-reduce`](../tpt-intellect-reduce) |
| Policies and cascades | [`tpt-intellect-policy`](../tpt-intellect-policy) |
| Ensembles | [`tpt-intellect-ensemble`](../tpt-intellect-ensemble) |
| Remote backends | [`tpt-intellect-remote`](../tpt-intellect-remote) |
| Specialist models | [`tpt-intellect-specialist`](../tpt-intellect-specialist) |
| Streaming | [`tpt-intellect-stream`](../tpt-intellect-stream) |
| Provenance and calibration | [`tpt-intellect-provenance`](../tpt-intellect-provenance) |
| The intelligence IR | [`tpt-intellect-ir`](../tpt-intellect-ir) |
| Security and reliability | [`tpt-intellect-guards`](../tpt-intellect-guards) |
| Verification and proofs | [`tpt-intellect-verify`](../tpt-intellect-verify) |

## Installation

```toml
[dependencies]
tpt-intellect = "0.1"
```

## Quick start

```rust
use tpt_intellect::{IntelligenceBackend, ReferenceBackend, ReferenceConfig};
use tpt_intellect_core::{
    Candidate, DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput, Value,
};

let backend = ReferenceBackend::new(ReferenceConfig::default());

let request: IntelligenceRequest<String> = IntelligenceRequest::new(
    StructuredInput::new(Value::Fields(vec![(
        "job".into(),
        Value::Text("dispatch-17".into()),
    )])),
    DecisionKind::Choice,
)
.with_candidates(vec![
    Candidate::with_id("tech-a", "alice".to_owned()),
    Candidate::with_id("tech-b", "bob".to_owned()),
    Candidate::with_id("tech-c", "carol".to_owned()),
]);

let response: tpt_intellect_core::IntelligenceResponse<String> =
    backend.decide(&request).expect("answers");

match &response.decision.outcome {
    DecisionOutcome::Choice(choice) => {
        println!("chosen: {} (confidence {:.2})", choice.chosen, response.decision.confidence.value());
    }
    DecisionOutcome::Abstain(abstention) => {
        println!("abstained: {:?}", abstention.reason);
    }
Three properties make the result usable in production code:

* **Typed, not textual.** `DecisionOutcome` is an enum you can exhaustively match.
  There is no string parsing anywhere in the path.
* **Abstention is a value.** "The backend does not know" is
  `DecisionOutcome::Abstain`, not an error, so it can be handled explicitly
  rather than caught.
* **Probabilities are validated at construction.** `Probability` and `Confidence`
  cannot hold an out-of-range value; there is no such thing as an unchecked
  probability flowing through the system.

## Features

All features are off by default; the default build pulls in no optional
dependencies.

| Feature | Effect |
| --- | --- |
| `serde` | Enables `Serialize`/`Deserialize` and the JSON wire encoding across every crate that has a serialisable surface. |
| `axiom` | Enables the [`tpt-axiom`](https://github.com/tpt-solutions/tpt-axiom) integration seam in `tpt-intellect-core`. |
| `infer` | Enables the [`tpt-infer`](https://github.com/tpt-solutions/tpt-infer) backend adapter in `tpt-intellect-remote`. |

```toml
[dependencies]
tpt-intellect = { version = "0.1", features = ["serde"] }
```

## Examples

Eight runnable examples live in `examples/`:

```sh
cargo run -p tpt-intellect --example choice             # minimal choice
cargo run -p tpt-intellect --example classification     # classification
cargo run -p tpt-intellect --example ranking            # ranking
cargo run -p tpt-intellect --example erp_decision       # an approval workflow
cargo run -p tpt-intellect --example model_cascade      # escalating cascades
cargo run -p tpt-intellect --example confidence_routing # confidence-based routing
cargo run -p tpt-intellect --example ensemble           # multi-backend fusion
cargo run -p tpt-intellect --example edge_iot           # an edge/IoT workload
```

## What this is not

`tpt-intellect` is not a chatbot, an LLM replacement, or an agent framework, and
it is not tied to any model vendor. Backends are pluggable and the reference
backend is fully deterministic and vendor-free. See `spec.txt` §4 in the
repository root for the full list of non-goals.

## Minimum supported Rust version

Rust 1.85 (edition 2024). See [`docs/MSRV.md`](../../docs/MSRV.md).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.

    _ => println!("unexpected outcome kind"),
}
```
