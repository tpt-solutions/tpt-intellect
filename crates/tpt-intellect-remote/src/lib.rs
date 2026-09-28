//! # tpt-intellect-remote
//!
//! External intelligence backends for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 9 deliverable
//! in `todo.md`): how intelligence that lives *outside* this process — a local model handle,
//! a child process, a network service, a future `tpt-infer`/`tpt-augur`/Jev integration —
//! becomes an ordinary [`tpt_intellect_backend::IntelligenceBackend`].
//!
//! The public surface:
//!
//! 1. **Local adapter** — [`FnBackend`], wrapping any `request → response` function (a
//!    local model, rule engine, or embedded runtime handle) behind the full backend
//!    contract.
//! 2. **The protocol** ([`protocol`]) — a versioned, line-delimited JSON envelope with
//!    `capabilities` (discovery), `health` and `decide` operations. The `decide` payload is
//!    exactly `tpt-intellect-backend`'s JSON codec envelope, so remote and in-process backends
//!    speak one language.
//! 3. **Transports** ([`transport`]) — [`transport::ProtocolTransport`] (in-process
//!    loopback), [`transport::SubprocessTransport`] (child-process IPC over stdio). HTTP is
//!    the documented seam: [`transport::RemoteTransport`] is all an HTTP adapter needs.
//! 4. **The remote backend** ([`RemoteBackend`]) — connects through any transport,
//!    *discovers* the remote's capabilities and [`ModelInfo`] before first use, and serves
//!    typed decisions to the rest of the workspace.
//! 5. **The Jev pattern** ([`jev`]) — an in-repo reference expressing the Jev style of
//!    non-generative structured intelligence through the generic abstraction, plus the
//!    `jev_service` binary that serves it over the protocol.
//!
//! ## Ecosystem seams (todo.md Phase 9; see `docs/ECOSYSTEM.md`)
//!
//! The TPT ecosystem crates are unpublished; each integration here is a documented seam
//! rather than a dependency, following the same policy as the Axiom seam in
//! `tpt-intellect-core`:
//!
//! * **`tpt-infer`** — a local model runtime. Its bridge is [`FnBackend`]: wrap the
//!   runtime's session in a function, declare capabilities, done. A published `tpt-infer`
//!   may also ship a native `IntelligenceBackend` impl against this same contract.
//! * **`tpt-augur`** — a probability/information runtime. Its bridge is likewise
//!   [`FnBackend`] (for scoring backends) and the entropy seam in `tpt-intellect-policy` (for
//!   information-theoretic calculations).
//! * **Jev** — the external *reference* backend (spec §34), never a core dependency. The
//!   pattern is expressed and verified in [`jev`]; the real bridge is [`FnBackend`] or
//!   [`RemoteBackend`] against a published Jev.
//!
//! ## Todos (Phase 9)
//!
//! - [x] Define generic remote backend protocol ([`protocol`]; versioned, transport-agnostic)
//! - [x] Define model metadata interface ([`ModelInfo`], reported at discovery)
//! - [x] Define remote capability discovery ([`RemoteBackend::connect`])
//! - [x] Implement generic HTTP/IPC adapter where appropriate (IPC via
//!   [`transport::SubprocessTransport`], loopback via [`transport::ProtocolTransport`]; HTTP
//!   is the documented transport seam, needing a client dependency this crate
//!   deliberately lacks)
//! - [x] Implement local model adapter ([`FnBackend`])
//! - [~] Implement `tpt-infer` adapter (blocked: `tpt-infer` is an unpublished skeleton;
//!   [`FnBackend`] is the documented bridge)
//! - [~] Implement `tpt-augur` adapter (blocked: `tpt-augur` is an unpublished skeleton;
//!   [`FnBackend`] and the `tpt-intellect-policy` entropy seam are the documented bridges)
//! - [x] Implement experimental Jev adapter ([`jev::JevStyleBackend`] + the `jev_service`
//!   protocol binary; the real bridge attaches to a published Jev through [`FnBackend`] or
//!   [`RemoteBackend`])
//! - [x] Verify Jev can be expressed cleanly through the generic abstraction (protocol
//!   round-trip, discovery, composition with cache/cascade/ensembles — see
//!   `tests/remote_protocol.rs`)
//! - [x] Document Jev as an external reference backend rather than a core dependency
//!   ([`jev`] module docs, spec §34)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

#[cfg(feature = "infer")]
pub mod infer_backend;
pub mod jev;
pub mod local;
#[cfg(feature = "serde")]
pub mod protocol;
#[cfg(feature = "serde")]
pub mod remote;
#[cfg(feature = "serde")]
pub mod transport;

#[cfg(feature = "infer")]
pub use infer_backend::InferClassificationBackend;
pub use local::FnBackend;
#[cfg(feature = "serde")]
pub use protocol::{decode_decide, encode_decide, serve_bytes, serve_stream};
#[cfg(feature = "serde")]
pub use remote::{RemoteBackend, in_process};
#[cfg(feature = "serde")]
pub use transport::{ProtocolTransport, RemoteTransport, SubprocessTransport};

/// The metadata a served model declares about itself (todo.md Phase 9, "model metadata
/// interface").
///
/// Reported during capability discovery, stored by [`RemoteBackend`], and surfaced in
/// response provenance — the answer to "which model, at which version, in which shape,
/// actually produced this?".
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModelInfo {
    /// The model's name (e.g. `jev-reference`).
    pub name: String,
    /// The model's version.
    pub version: String,
    /// The model family or architecture, where meaningful (e.g. `edge-detection-style`).
    pub architecture: Option<String>,
}

impl ModelInfo {
    /// Constructs model metadata.
    #[must_use]
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            architecture: None,
        }
    }

    /// Declares the architecture.
    #[must_use]
    pub fn with_architecture(mut self, architecture: impl Into<String>) -> Self {
        self.architecture = Some(architecture.into());
        self
    }
}
