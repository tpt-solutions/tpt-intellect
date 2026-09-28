# tpt-intellect-batch

**Batching and parallel dispatch for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

When an application asks many questions, the cost is usually per-call overhead,
not per-question work. This crate reduces that overhead two ways: by grouping
requests a single backend invocation can serve, and by dispatching independent
work across scoped threads.

## Installation

```toml
[dependencies]
tpt-intellect-batch = "0.1"
```

## Grouping

`group_compatible` partitions a set of requests by whether they are compatible —
same question kind, same constraints, same shape — so a backend that supports
batch invocation can serve each group in one call. Grouping is what turns
"many calls" into "few calls"; parallelising calls that could have been merged
just uses more cores for the same total work.

`canonical_rule` is the default compatibility rule and
`group_compatible_with` accepts a custom one.

## Parallel dispatch

```rust
use tpt_intellect_batch::{ParallelConfig, dispatch_parallel};

let results = dispatch_parallel(&backend, &requests, ParallelConfig::default());
```

`dispatch_sequential` is the single-threaded equivalent, and `dispatch_grouped`
combines grouping with dispatch and returns `GroupedResults`.

Dispatch is scoped-thread based: no `'static` bound on the payload, and no
detached threads outliving the call.

## Failure isolation

`BatchResult` and `BatchEntry` are per-request. One request failing does not
fail the batch — a batch of a thousand questions where one times out still
returns 999 answers, each tagged with its own outcome. This matters in
practice: with any real backend, partial results are the normal case, not the
exception.

## Benchmarks

Five Criterion suites cover the performance claims:

```sh
cargo bench -p tpt-intellect-batch                    # all suites
cargo bench -p tpt-intellect-batch --bench latency
cargo bench -p tpt-intellect-batch --bench throughput
cargo bench -p tpt-intellect-batch --bench scaling
cargo bench -p tpt-intellect-batch --bench bandwidth
cargo bench -p tpt-intellect-batch --bench simd_probe
```

Results are recorded in [`docs/BENCHMARKS.md`](../../docs/BENCHMARKS.md).

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
