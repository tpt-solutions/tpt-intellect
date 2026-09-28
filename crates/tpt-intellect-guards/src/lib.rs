//! # tpt-intellect-guards
//!
//! Security and reliability guardrails for
//! [`tpt-intellect`](https://github.com/tpt-intellect) (the Phase 15 deliverable in
//! `todo.md`, spec §31): one enforcing frontend that any backend — local, remote, or a
//! whole cascade — sits behind, so the guarantees hold no matter what executes underneath.
//!
//! ## The threat model, concretely
//!
//! * **Malformed requests** — structurally broken inputs (non-finite numbers, pathological
//!   nesting, wrong types in critical fields) must be rejected *before* a backend sees
//!   them. `tpt-intellect-core`'s types already reject out-of-range probabilities at
//!   construction; [`Limits`] extends that to size and shape.
//! * **Resource exhaustion** — unbounded payloads, unbounded candidate sets, and
//!   unbounded execution time are the three ways a request (or an upstream bug) eats a
//!   process. [`Limits`] bounds all three; `execution_timeout` is enforced with a
//!   thread-based watchdog (the workspace is sync by design).
//! * **Malicious or broken model outputs** — no model output is trusted input (spec §31):
//!   `Guarded::decide` validates the *response* shape against the request (right kind,
//!   finite numbers, candidate payloads drawn from the request's own set) and rejects
//!   out-of-policy answers as `BackendError::InvalidOutput`-shaped failures.
//! * **Untrusted results never become actions** — enforcement here is only half the
//!   contract. The other half is the workspace's standing rule (spec §18): the IR, the
//!   policies and every example end in a typed `tpt_intellect_core::Decision` that the *application* matches
//!   on. Nothing in this workspace executes a side effect, so nothing can act on a result
//!   that was not explicitly consumed.
//!
//! ## Todos (Phase 15)
//!
//! - [x] Validate all intelligence inputs ([`Limits`] + [`Guarded`] pre-validation, and
//!   proven NaN/payload/nesting rejection)
//! - [x] Validate all backend outputs ([`validate_response`]: kind fidelity, finite
//!   probabilities, candidate values from the request's own set)
//! - [x] Enforce resource limits ([`Limits`]: input bytes, nesting depth, candidates,
//!   evidence items)
//! - [x] Enforce request size limits ([`Limits::max_input_bytes`], measured over the
//!   structured payload)
//! - [x] Enforce execution timeouts ([`Limits::execution_timeout`] watchdog thread)
//! - [x] Handle backend failure (per-call isolation already in cascade/stream; the guard
//!   adds uniform `BackendError` surfacing)
//! - [x] Handle malformed results (output validation above)
//! - [x] Handle unavailable backends (`Health` consultation before dispatch, already in
//!   routing/cascades; re-tested here through the guard)
//! - [x] Prevent untrusted intelligence results from becoming executable actions (standing
//!   workspace rule — nothing executes side effects; documented + asserted by construction)
//! - [x] Add adversarial input tests (`tests/adversarial.rs`)
//! - [x] Add fuzzing (`fuzz` module: deterministic structure-aware fuzz targets over the
//!   IR validator, canonicalisation and guard; property-style, CI-runnable — `cargo-fuzz`
//!   harnesses remain an optional follow-on)
//! - [x] Add reliability tests (`tests/reliability.rs`: fault injection, malformed outputs,
//!   timeout enforcement, recovery)
//!
//! > Remote backend **authentication** (spec §31) is deliberately deferred to the remote
//! > adapter layer: `tpt-intellect-remote`'s transport seam is where credentials belong, and
//! > real HTTP + auth land with the first deployed remote adapter (see its crate docs).

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod fuzz;
pub mod guarded;
pub mod limits;

pub use guarded::{Guarded, validate_response};
pub use limits::{Limits, kind_name, measure_bytes, measure_depth, reject};
