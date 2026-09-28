# tpt-intellect-test-support

**Internal test support for the [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect) workspace.**

> **Not for external use.** This crate is a dev-dependency of other
> `tpt-intellect-*` crates and is not published. Its API carries no stability
> guarantee.

This crate exists so that the workspace's performance and memory claims are
*measured* in CI rather than asserted in prose.

## What it provides

`CountingAllocator` wraps the system allocator and counts allocations, bytes
allocated, and peak live bytes. Alongside it:

| Function | Reports |
| --- | --- |
| `reset_counters` | Zeroes the counters, so one measurement does not pollute the next. |
| `total_allocations` | Allocation calls since the last reset. |
| `current_allocations` | Allocations currently live (allocated but not yet freed). |
| `total_bytes_allocated` | Bytes allocated since the last reset. |
| `peak_live_bytes` | High-water mark of live bytes. |

## Why it exists

Several crates make claims that are easy to assert and hard to prove:

* [`tpt-intellect-stream`](../tpt-intellect-stream) claims **bounded memory** as
  the stream grows. `tests/memory.rs` verifies peak live bytes stays within the
  configured bound.
* [`tpt-intellect-cache`](../tpt-intellect-cache) claims **no work on a hit**.
  Counting allocations distinguishes a hit that does nothing from a hit that
  quietly recomputed.

Without an allocator hook, both claims degrade into comments.

## The `unsafe` exception

Every other crate in the workspace sets `unsafe_code = "forbid"`. This one
deliberately does not: implementing `GlobalAlloc` is not possible in safe Rust.
The unsafe surface is exactly two small blocks — the `unsafe impl GlobalAlloc`
and the forwarding call — both in `src/lib.rs`, and both required to be
documented by the `undocumented_unsafe_blocks` lint. `unsafe_code` is scoped to
`allow` **in this crate only**; the workspace-wide policy is unchanged.

## Usage

As a dev-dependency:

```toml
[dev-dependencies]
tpt-intellect-test-support = { path = "../tpt-intellect-test-support" }
```

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
