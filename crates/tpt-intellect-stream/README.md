# tpt-intellect-stream

**Bounded streaming intelligence for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

Applying intelligence to a stream means the same question applies to every
prefix of the data. The engineering problem is not the inference; it is that
naive implementations accumulate the whole stream in memory and then decide,
which is exactly what a streaming API is supposed to prevent.

## Installation

```toml
[dependencies]
tpt-intellect-stream = "0.1"
```

## Bounded by construction

`StreamBuffer` is explicitly bounded, and when it is full the overflow policy is
a typed decision (`Admission` / `Overflow`) — never silent truncation. A bounded
stream processor that quietly drops the oldest data produces decisions computed
from a subset of the truth while appearing to have seen everything; making
overflow explicit means that failure mode is impossible to reach by accident.

`StreamConfig` sets the window size, batch size, and bounds.

## Incremental in, incremental out

`Reading` is an incremental reading of the stream so far, and `StreamDecision`
carries the running result. `StreamStats` reports throughput and timing as the
stream runs, so a long-running stream is observable while it runs rather than
only at the end.

`CancellationToken` provides cooperative cancellation. Because the workspace is
synchronous by design, cancellation is explicit and deterministic — a long
stream stops when you say so, not when a runtime decides to.

## Example

```sh
cargo run -p tpt-intellect-stream --example telemetry_monitor
```

A sensor-style workload that demonstrates incremental decisions over a
continuous input.

## The memory claim is tested, not asserted

The integration tests in `tests/memory.rs` use the allocation-counting allocator
from [`tpt-intellect-test-support`](../tpt-intellect-test-support) to verify that
peak live memory stays bounded as the stream grows. This is the difference
between a bounded-memory design and a bounded-memory claim.

## Benchmarks

```sh
cargo bench -p tpt-intellect-stream --bench stream
```

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
