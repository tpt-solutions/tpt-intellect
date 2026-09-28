# tpt-intellect-guards

**Security and reliability guardrails for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

One enforcing frontend that any backend — local, remote, or a whole cascade —
sits behind, so the guarantees hold no matter what executes underneath.

## Installation

```toml
[dependencies]
tpt-intellect-guards = "0.1"
```

## The threat model, concretely

**Malformed requests.** Structurally broken inputs (non-finite numbers,
pathological nesting, wrong types in critical fields) must be rejected *before* a
backend sees them. `tpt-intellect-core` already rejects out-of-range
probabilities at construction; `Limits` extends that to size and shape.

**Resource exhaustion.** Unbounded payloads, unbounded candidate sets, and
unbounded execution time are the three ways a request — or an upstream bug —
eats a process. `Limits` bounds all three. `execution_timeout` is enforced with
a thread-based watchdog, which is how a synchronous workspace gets a timeout
without pulling in an async runtime.

**Malicious or broken model output.** No model output is trusted input.
`validate_response` checks the *response* against the request: right kind, finite
numbers, and candidate payloads drawn from the request's own set. Out-of-policy
answers are rejected as `InvalidOutput`-shaped failures.

**Untrusted results never become actions.** Enforcement here is only half the
story; the pairing with [`tpt-intellect-verify`](../tpt-intellect-verify) is the
other half.

## Usage

```rust
use tpt_intellect_guards::{Guarded, Limits};

let guarded = Guarded::new(backend, Limits::default());
let response = guarded.decide(&request)?;  // validated in, validated out
```

## Fuzz targets

The `fuzz` module contains adversarial targets, including property tests that try
to smuggle an out-of-policy answer past validation. The integration tests in
`tests/adversarial.rs` and `tests/reliability.rs` cover malformed input,
oversized payloads, and timeout enforcement.

Guardrails that are not tested against an adversary are assumptions. These are
tested against one.

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
