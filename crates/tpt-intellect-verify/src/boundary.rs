//! The verification boundary: what is verifiable, and how (todo.md Phase 16, "define
//! deterministic verification boundaries").
//!
//! A decision is *verifiable by replay* only when everything that determined it is
//! reproducible: a deterministic backend, a canonical request, and a stable configuration.
//! This module turns that into a checkable declaration — [`VerificationBoundary`] — derived
//! from the backend's own capability declarations (the `deterministic` tag) rather than
//! from trust.

use tpt_intellect_backend::BackendCapabilities;

/// The replay scheme identifier baked into every proof and report this crate produces.
///
/// Bumped whenever what a replay verifies changes, so verification results from different
/// schemes never compare equal.
pub const REPLAY_SCHEME: &str = "replay-v1";

/// Declares the extent to which a backend's decisions are verifiable.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VerificationBoundary {
    /// The scheme this boundary was derived under.
    pub scheme: &'static str,
    /// Whether the backend declared itself deterministic (the `deterministic` capability
    /// tag). Only deterministic backends are replay-verifiable.
    pub deterministic: bool,
    /// Whether the backend declared itself local — replay results are only meaningful on
    /// the same deployment that produced the original decision.
    pub local: bool,
}

impl VerificationBoundary {
    /// Derives the boundary from declared capabilities.
    ///
    /// Returns `None` when the backend did not declare itself deterministic: such a
    /// backend's decisions cannot be verified by replay, and pretending otherwise would be
    /// the verification theatre this crate exists to avoid.
    #[must_use]
    pub fn for_capabilities(capabilities: &BackendCapabilities) -> Option<Self> {
        if !capabilities.tags.contains("deterministic") {
            return None;
        }
        Some(Self {
            scheme: REPLAY_SCHEME,
            deterministic: true,
            local: capabilities.runs_locally,
        })
    }

    /// Whether decisions under this boundary are replay-verifiable.
    #[must_use]
    pub fn is_replay_verifiable(&self) -> bool {
        self.deterministic && self.scheme == REPLAY_SCHEME
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::BackendId;

    fn capabilities(tags: &[&str]) -> BackendCapabilities {
        let mut capabilities = tpt_intellect_backend::BackendCapabilities::new(BackendId::new("b"))
            .with_tags(tags.to_owned());
        capabilities.runs_locally = true;
        capabilities
    }

    #[test]
    fn boundary_requires_the_deterministic_declaration() {
        let deterministic =
            VerificationBoundary::for_capabilities(&capabilities(&["deterministic"]));
        assert!(deterministic.is_some());
        assert!(deterministic.unwrap().is_replay_verifiable());

        let stochastic = VerificationBoundary::for_capabilities(&capabilities(&["gpu"]));
        assert!(
            stochastic.is_none(),
            "undeclared determinism is not verifiable"
        );
    }

    #[test]
    fn boundary_records_locality() {
        let boundary =
            VerificationBoundary::for_capabilities(&capabilities(&["deterministic"])).unwrap();
        assert!(boundary.local);
    }
}
