//! # tpt-intellect-verify
//!
//! Verification for [`tpt-intellect`](https://github.com/tpt-intellect) decisions (the
//! Phase 16 deliverable in `todo.md`, spec §22): what can be verified about a typed
//! decision, how to verify it, and the interfaces future verification mechanisms attach to.
//!
//! The honest scope: this crate performs **replay verification** — re-executing a
//! deterministic backend on the canonical request and comparing with the claimed decision —
//! and issues/verifies [`ProofBundle`]s, the verifiable attestation of one decision.
//! Formal, cryptographic and zero-knowledge verification are investigated in
//! `docs/VERIFICATION.md`; the interfaces here are their attachment points.
//!
//! ## Todos (Phase 16)
//!
//! - [x] Define deterministic verification boundaries ([`boundary::VerificationBoundary`]
//!   derived from the backend's own `deterministic` capability declaration — no
//!   declaration, no verification)
//! - [x] Define result verification API ([`replay::verify_by_replay`] +
//!   [`replay::VerificationReport`])
//! - [x] Define reproducible execution interface ([`replay::ReproducibleExecution`] +
//!   [`replay::Reproduction`], blanket-implemented for every backend)
//! - [~] Investigate formal verification (see `docs/VERIFICATION.md`: Kani/Prusti assessed;
//!   `forbid(unsafe)` + constructor-enforced invariants already eliminate several classes;
//!   full contracts are gated on toolchain maturity)
//! - [~] Investigate cryptographic verification (see `docs/VERIFICATION.md`: FNV digests
//!   are accident-resistant, not adversary-resistant; SHA-256 + signatures attach at
//!   [`proof::ProofBundle::attestation_digest`], deferred per the dependency policy)
//! - [~] Investigate zero-knowledge verification (see `docs/VERIFICATION.md`: the
//!   proof-generation/verification trait pair is the attachment point; circuits per
//!   backend are research-grade today)
//! - [x] Define proof-generation interface ([`proof::ProofBundle::issue`])
//! - [x] Define proof-verification interface ([`proof::ProofBundle::verify`])
//! - [x] Keep verification mechanisms optional (proving requires an explicit boundary
//!   declaration; the serde feature is opt-in; nothing in the pipeline verifies unless
//!   asked)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod boundary;
pub mod proof;
pub mod replay;

pub use boundary::{REPLAY_SCHEME, VerificationBoundary};
pub use proof::{ProofBundle, digest_decision, request_digest};
pub use replay::{
    ReproducibleExecution, Reproduction, VerificationFailure, VerificationReport, issue_proof,
    verify_by_replay,
};
