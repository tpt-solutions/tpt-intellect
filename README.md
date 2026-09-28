# tpt-intellect

**Structured Intelligence Primitive for High-Performance Software.**

`tpt-intellect` is a Rust-native structured intelligence runtime designed to make
probabilistic intelligence a first-class computational primitive:

```
structured state
    ↓
intelligence primitive
    ↓
typed probabilistic result
    ↓
deterministic application logic
```

Instead of prompting a generative model and parsing text back out, an application asks a
typed question — classify, choose, rank, score, estimate, predict, compare — over structured
input, and gets back a typed [`Decision<T>`](crates/intellect-core/src/decision.rs) it can
match on directly. The full design is in [`spec.txt`](spec.txt); phased implementation
progress is tracked in [`todo.md`](todo.md).

`tpt-intellect` is not a chatbot, an LLM replacement, an agent framework, or tied to any
specific model vendor. See `spec.txt` §4 for the full list of non-goals.

## Status

Foundational / experimental, pre-`0.1.0`. Phases 0–19 are complete: repository foundation,
core request/response/decision types, the intelligence cache (canonical request identity,
deterministic keys, bounded in-memory memoisation with TTL, optional persistence), the
backend architecture (`IntelligenceBackend` contract, capability vocabulary, selection,
conformance suite), the first working backend — a deterministic reference backend
demonstrating the full request → inference → typed-result pipeline — parallel intelligence
(request batching, compatible-request grouping, scoped-thread parallel dispatch with
per-request failure isolation), and candidate reduction (provenance-tracking candidate sets,
deterministic filters, top-K and constraint-based reduction, backend-driven scoring, staged
pipelines). Criterion benchmark suites cover all of it (`docs/BENCHMARKS.md`). See
`todo.md` for what's next.

## Workspace layout

```
crates/intellect-core    — IntelligenceRequest / IntelligenceResponse / Decision<T> and friends
crates/intellect-cache   — canonical request identity + deterministic-key decision cache
crates/intellect-backend — backend contract, conformance suite, deterministic reference backend
crates/intellect-batch   — request batches, compatible-request grouping, parallel dispatch
crates/intellect-reduce  — provenance-tracking candidate sets, filtering, top-K, staged reduction
crates/intellect-policy  — policies, escalation cascades, information-gain gating, budgets
crates/intellect-ensemble — ensemble backends + pluggable combination strategies
crates/intellect-remote  — remote protocol, transports, adapters, Jev reference
crates/intellect-specialist — specialist metadata, calibration, evaluation gating
crates/intellect-stream  — bounded streaming intelligence with backpressure
crates/intellect-provenance — decision provenance, confidence semantics, replay digests
crates/intellect-ir      — intelligence IR: plan, validate, optimise, execute
crates/intellect-guards  — request limits, validation, timeouts, fuzz targets
crates/intellect-verify  — replay verification, proof bundles, attestation
crates/intellect-test-support — internal allocation-counting test helpers
crates/tpt-intellect     — umbrella crate re-exporting the public prelude
```

Try the end-to-end pipeline:

```sh
cargo run -p intellect-backend --example reference_pipeline
cargo run -p intellect-remote --features serde --bin jev_service   # Jev-pattern service
cargo run -p intellect-stream --example telemetry_monitor          # sensor workload
cargo run -p tpt-intellect --example erp_decision                  # ERP approval demo
cargo bench -p intellect-batch      # latency / throughput / scaling suites
```

Further crates (`intellect-backend`, `intellect-runtime`, `intellect-batch`, ...) are added
only when an actual architectural boundary justifies them (spec §33).

## Building

```sh
cargo build --workspace
cargo test --workspace
cargo bench --workspace
```

MSRV is 1.85 (Rust 2024 edition); see [`docs/MSRV.md`](docs/MSRV.md). API stability
expectations for the `0.x` series are in [`docs/API_STABILITY.md`](docs/API_STABILITY.md).

## Relationship to the TPT ecosystem

`tpt-intellect` is designed to consume [`tpt-axiom`](https://github.com/tpt-solutions/tpt-axiom)'s
uncertainty types and to use [`tpt-augur`](https://github.com/tpt-solutions/tpt-augur) and
[`tpt-infer`](https://github.com/tpt-solutions/tpt-infer) as intelligence backends, without
depending on or duplicating their internals (spec §23–§25). See `intellect-core`'s crate docs
for the current state of the Axiom integration seam.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
