# Verification: Investigations and Findings

Phase 16 (spec §22) requires three investigations — formal verification, cryptographic
verification, and zero-knowledge verification — plus the interfaces they would attach to.
This document records the findings honestly: what the workspace does today, what each
approach would require, and what is deliberately deferred.

## What the workspace verifies today

**Replay verification** (`tpt-intellect-verify`): for a backend that declares itself
deterministic (the `deterministic` capability tag), any decision can be re-executed on the
canonical request and compared with the claimed answer — outcome equality and a digest over
every field of the typed decision. A [`ProofBundle`](../crates/tpt-intellect-verify/src/proof.rs)
attests one decision: canonical request digest + decision digest + provenance digest +
boundary, with tamper detection tested field by field.

This is honest verification with a precise guarantee: *the same deterministic backend, on
the same request, produces the same answer.* It says nothing about whether the answer is
*correct* — that is evaluation's job (`tpt-intellect-specialist`), not verification's.

## Formal verification — investigated, deferred

* **Options assessed**: Kani (Rust model checking via CBMC), Prusti (Viper-based
  annotation-driven verification), MIRAI (abstract interpretation).
* **What the workspace already buys without them**: `#![forbid(unsafe_code)]` everywhere;
  constructor-enforced invariants (`Probability`/`Confidence` cannot exist out of range —
  whole bug classes are unrepresentable); capacity-bounded data structures; the
  deterministic-boundary rule (no side effects in the intelligence path) trivially proves
  the absence of action-execution bugs by construction.
* **What a proof effort would add**: machine-checked proofs that e.g. `Limits` rejection
  implies the property being bounded, or that `RecencyList` maintains its link invariants.
  Feasible targets: `tpt-intellect-cache::lru` (the most intricate safe code in the workspace)
  and `tpt-intellect-specialist`'s calibration arithmetic.
* **Why deferred**: proof tooling is nightly-gated (Kani) or requires annotation
  investment across fourteen crates whose public API is still pre-1.0. The cost/benefit
  flips at production hardening (todo.md Phase 19).

## Cryptographic verification — partially implemented, seam documented

* **Implemented**: content *attestation* — every decision can carry a `ProofBundle` whose
  `attestation_digest` binds backend identity, request, answer, and provenance under one
  digest, with the replay scheme versioned so upgrades are visible.
* **The honest limit**: the digest is FNV-1a — collision-resistant *against accidents*,
  not adversaries. It is tamper *evidence*, not tamper *proof*.
* **The seam**: `ProofBundle::attestation_digest` is exactly the message a signer would
  sign. Cryptographic verification = SHA-256 content digests + an Ed25519/ECDSA signature
  over that digest, plus a key-distribution story (who signs, whose keys are trusted).
  Deferred on the dependency policy (no crypto crates in the workspace) and on a real
  deployment requiring it. The bundle shape is stable so signatures added later verify
  bundles issued today.

## Zero-knowledge verification — investigated, out of scope

* ZK would let a backend prove "this decision was computed correctly by model X on input Y"
  without revealing the model. Today that means: a circuit per model architecture,
  proof-system tooling (halo2/Bellman-sized dependencies), and per-decision proving costs
  measured in seconds-to-minutes.
* **The finding**: ZK for ML inference is research-grade, not production-grade, for any
  model large enough to be worth distilling. The attachment point is defined so nothing
  changes when it matures: a ZK backend implements the same
  proof-generation/verification pair as `ProofBundle::issue`/`verify`, with the bundle
  carrying a ZK proof instead of (or alongside) the replay attestation.
* **Why this is the right posture**: the workspace's deterministic-boundary rule means ZK
  verification of *execution* is only meaningful for deterministic backends anyway — the
  same `VerificationBoundary` gates it.

## Optional by construction

Verification is opt-in at every layer: proving requires an explicit boundary declaration;
nothing in the pipeline, cache, cascade or ensemble verifies unless asked; the `serde`
feature is opt-in. A workspace that never touches `tpt-intellect-verify` behaves identically
to one that verifies every decision.
