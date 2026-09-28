# tpt-intellect-backend

**The backend contract for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect), plus a deterministic reference backend.**

A backend is anything that can answer a typed question. This crate defines that
contract in one trait, the vocabulary a backend uses to describe itself, a
conformance suite any implementation can be held to, and a fully deterministic
reference implementation that demonstrates the complete pipeline.

## Installation

```toml
[dependencies]
tpt-intellect-backend = "0.1"
```

## The contract

```rust
pub trait IntelligenceBackend<P> {
    fn decide(&self, request: &IntelligenceRequest<P>) -> Result<IntelligenceResponse<P>, BackendError>;
    fn capabilities(&self) -> &BackendCapabilities;
    fn id(&self) -> &BackendId;
    // plus decide_all, info, and health
}
```

Three properties of the signature are deliberate:

* **`&self`, not `&mut self`.** A started backend is freely shareable across
  threads, so it can be used in a static or shared behind an `Arc` without
  locking.
* **One question, one typed answer.** No partial results and no text.
* **Capabilities are declared, not probed.** Selection can reason about a
  backend before calling it.

## The reference backend

`ReferenceBackend` is a complete, deterministic, vendor-free implementation of
the full request → inference → typed-result pipeline. It is the fastest way to
run an end-to-end pipeline, a conformance test subject, and the thing every
example in this workspace is built on. Because it is deterministic, it is also
the natural target for the replay verification in
[`tpt-intellect-verify`](../tpt-intellect-verify).

```sh
cargo run -p tpt-intellect-backend --example reference_pipeline
```

That example wires the whole system together: structured request → backend
selection → cache lookup → dispatch → typed decision, with the decision cache in
front and the origin (hit or miss) reported each round.

## Conformance

`verify_conformance` runs a `ProbeSet` against a backend and returns a
`ConformanceReport`; `assert_conformance` is the panicking form for tests. Any
backend — local, remote, ensemble, or cascade — can be held to the same suite,
which is what keeps a pluggable backend system from drifting.

## Failure versus abstention

`BackendError` models *execution* failure: the request was understood but could
not be answered. "The backend does not know" is not an error at all; it is a
`DecisionOutcome::Abstain` value. Keeping these separate is what lets a caller
distinguish "try a different backend" from "this is broken".

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | JSON request encoding and response decoding. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
