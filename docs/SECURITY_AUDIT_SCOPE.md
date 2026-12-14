# Security Audit: Proposed Scope

Written for: the external reviewer who will be commissioned, and the project owner who
will choose one.

This is a draft scope for a third-party audit. The internal security review, guardrails and
adversarial tests are described in `todo.md`. This document lists the surfaces an outside
reviewer should examine first, and what is already known about each.

## In scope

### 1. Remote protocol parsing (untrusted input)
- `crates/tpt-intellect-remote/src/protocol.rs`: `serve` reads line-delimited JSON requests
  from any input stream and deserialises them.
- **Known issue:** the serve loop calls `read_line` with no size limit. A peer that sends a
  very long line without a newline can make the process allocate without bound. The same
  applies to the client side of the subprocess transport
  (`crates/tpt-intellect-remote/src/transport.rs`). A size limit is not yet chosen. Tracked as
  a housekeeping item in `todo.md`.

### 2. Subprocess transport and `jev_service`
- `SubprocessTransport::spawn` runs a configured program and speaks the protocol over its
  stdio. The reviewer should confirm what the caller controls (program path, arguments,
  environment) and what a malicious child can do to the parent.
- `crates/tpt-intellect-remote/src/bin/jev_service.rs` is the service binary.

### 3. Persistent cache storage
- `DirectoryStore` in `crates/tpt-intellect-cache/src/store.rs` persists decisions to disk.
  Review path handling, file permissions, and behaviour when a stored file is corrupt or
  replaced. The cache's identity check (stored-request verification) is the main defence
  against collisions; it is not a security boundary.

### 4. Guardrails
- `crates/tpt-intellect-guards`: adversarial and reliability tests exist. The reviewer should
  judge whether the guards are sound for their stated purpose, not only whether they pass.

### 5. Digests and provenance (not an adversarial boundary)
- `ProofBundle::attestation_digest` in `crates/tpt-intellect-verify/src/proof.rs` uses FNV-1a.
  It detects accidental corruption, not tampering by an attacker. This is documented in
  `docs/VERIFICATION.md`. The reviewer should confirm no caller treats it as authentication.
- Signing (SHA-256 with Ed25519 or ECDSA) is not implemented. Any claim that a decision was
  authenticated is currently false.

### 6. Dependency surface
- Git dependencies on `tpt-infer` and `tpt-axiom` (optional features). The reviewer should
  review pinning and what these crates can do when enabled.

## Out of scope, or known and accepted

- `crates/tpt-intellect-test-support`: contains the only `unsafe` code in the workspace, a
  counting global allocator. It is internal test tooling and is not a published API. Its
  `unsafe` blocks are small and documented.
- Performance and benchmark code.
- Accelerator and hardware paths: none exist in the core (see `docs/PERFORMANCE.md`).

## Deliverables to ask for

- A findings report ranked by severity, with reproduction steps.
- A check of the protocol size-limit issue above, and of any other unbounded allocation from
  peer input.
- A statement of which guarantees the library makes, and which it does not.

## Before engaging a reviewer

- Choose the size limit for protocol lines (see item 1), so the reviewer tests the fixed
  behaviour rather than the current one.
- Confirm the project owner accepts that FNV digests and missing signatures are known gaps.
