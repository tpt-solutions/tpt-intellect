# tpt-intellect-verify

**Decision verification and proofs for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

A decision that cannot be independently re-derived is an assertion. This crate
provides the means to re-derive one: replay a decision against a deterministic
backend and check that it comes out the same, and package the result as a
verifiable attestation.

## Installation

```toml
[dependencies]
tpt-intellect-verify = "0.1"
```

## Verification boundaries

`VerificationBoundary` is derived from the backend's own `deterministic`
capability declaration. **No declaration, no verification** — a backend that
does not declare itself deterministic cannot be verified, and the library will
not pretend otherwise by replaying a stochastic answer and comparing strings.

`REPLAY_SCHEME` names the scheme a boundary was derived under.

## Replay verification

`verify_by_replay` re-executes a request and compares the result against the
claimed decision, returning a `VerificationReport` or a
`VerificationFailure` describing precisely what diverged.

`ReproducibleExecution` and `Reproduction` provide the underlying reproducible
execution interface, blanket-implemented for every backend so no per-backend
plumbing is needed.

## Proof bundles

`ProofBundle::issue` produces the verifiable attestation of a single decision and
`ProofBundle::verify` checks one. The bundle is built from `request_digest` and
`digest_decision`.

## Honest scope

`REPLAY_SCHEME`'s digests are accident-resistant, **not**
adversary-resistant. Formal, cryptographic, and zero-knowledge verification are
investigated in [`docs/VERIFICATION.md`](../../docs/VERIFICATION.md); the traits
here are their attachment points, so those mechanisms can be added without
redesigning the interface. The crate docs and that document state exactly which
properties hold today.

## Verification is opt-in

Nothing in the pipeline verifies unless you ask. A backend must declare a
boundary, the `serde` feature is off by default, and replay verification costs a
second execution. Verification that is always on and always paid for tends to get
switched off; verification that is requested is verification that happens.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | Derives `Serialize`/`Deserialize` for proof bundles. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
