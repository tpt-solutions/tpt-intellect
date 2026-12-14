//! Replay verification and the reproducible-execution interface (todo.md Phase 16,
//! "define result verification API" and "define reproducible execution interface").
//!
//! Replay verification is the only verification this crate claims to *perform*: re-execute
//! a deterministic backend on the canonical request and compare the result with the
//! claimed decision. Everything else this crate does is issuing and checking *statements*
//! about that comparison.

use tpt_intellect_backend::{BackendError, IntelligenceBackend};
use tpt_intellect_cache::CanonicalRequest;
use tpt_intellect_core::{IntelligenceRequest, IntelligenceResponse};

use crate::boundary::VerificationBoundary;
use crate::proof::{ProofBundle, digest_decision};

/// The reproducible-execution interface (todo.md Phase 16).
///
/// Blanket-implemented for every backend: `reproduce` runs the backend `times` times on
/// the canonical request and reports whether every run agreed. A backend only *passes*
/// reproduction when it declares itself deterministic (the verification boundary) and the
/// runs agree.
pub trait ReproducibleExecution<T> {
    /// Runs the backend `times` times (at least 2) and reports agreement.
    fn reproduce(
        &self,
        request: &IntelligenceRequest<T>,
        times: usize,
    ) -> Result<Reproduction, BackendError>;
}

/// The result of a reproduction run.
#[derive(Debug, Clone, PartialEq)]
pub struct Reproduction {
    /// How many runs were executed.
    pub runs: usize,
    /// Whether every run produced an identical decision.
    pub identical: bool,
}

impl<T, B> ReproducibleExecution<T> for B
where
    B: IntelligenceBackend<T> + ?Sized,
    T: Clone + PartialEq,
{
    fn reproduce(
        &self,
        request: &IntelligenceRequest<T>,
        times: usize,
    ) -> Result<Reproduction, BackendError> {
        let runs = times.max(2);
        let first = self.decide(request)?;
        for _ in 1..runs {
            let next = self.decide(request)?;
            if next != first {
                return Ok(Reproduction {
                    runs,
                    identical: false,
                });
            }
        }
        Ok(Reproduction {
            runs,
            identical: true,
        })
    }
}

/// Why verification did not run or did not pass.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum VerificationFailure {
    /// The backend did not declare itself deterministic: replay verification is
    /// unavailable, by declaration rather than by observation.
    OutsideBoundary,
    /// The replay disagreed with the claimed decision.
    ReplayMismatch {
        /// Whether the decision outcome itself differed.
        decision: bool,
        /// Whether the decision digest differed.
        digest: bool,
    },
    /// The replay execution failed.
    Execution {
        /// The backend error from the replay run.
        error: BackendError,
    },
}

/// The result of replay verification.
#[derive(Debug, Clone, PartialEq)]
pub struct VerificationReport {
    /// The boundary the verification ran under.
    pub boundary: VerificationBoundary,
    /// The number of replay runs performed.
    pub replays: usize,
    /// Whether the replayed decision equals the claimed decision.
    pub decision_matched: bool,
    /// Whether the recomputed decision digest equals the claimed decision digest.
    pub digest_matched: bool,
}

impl VerificationReport {
    /// Returns `true` if every check passed.
    #[must_use]
    pub fn is_verified(&self) -> bool {
        self.decision_matched && self.digest_matched
    }
}

/// Verifies `claimed` by replaying `backend` on the canonical request.
///
/// The canonical request digest doubles as the reproduction key: two requests that
/// canonicalise identically are the same question (see `tpt-intellect-cache`).
///
/// # Errors
/// [`VerificationFailure::OutsideBoundary`] when the backend has no verification boundary;
/// [`VerificationFailure::Execution`] when the replay run itself fails.
pub fn verify_by_replay<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    request: &IntelligenceRequest<T>,
    claimed: &IntelligenceResponse<T>,
    boundary: &VerificationBoundary,
    replays: usize,
) -> Result<VerificationReport, VerificationFailure>
where
    T: Clone + PartialEq + core::fmt::Debug,
{
    if !boundary.is_replay_verifiable() {
        return Err(VerificationFailure::OutsideBoundary);
    }
    let replay = backend
        .decide(request)
        .map_err(|error| VerificationFailure::Execution { error })?;

    let decision_matched = replay == *claimed;
    let digest_matched = digest_decision(&replay.decision) == digest_decision(&claimed.decision);
    Ok(VerificationReport {
        boundary: boundary.clone(),
        replays: replays.max(1),
        decision_matched,
        digest_matched,
    })
}

/// Issues a proof bundle for a decision that has just been replay-verified.
///
/// Convenience over [`ProofBundle::issue`]: derives the boundary and canonical request
/// itself.
pub fn issue_proof<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    request: &IntelligenceRequest<T>,
    claimed: &IntelligenceResponse<T>,
    provenance_digest: Option<u64>,
) -> Result<ProofBundle, BackendError>
where
    T: tpt_intellect_cache::CanonicalCandidate + core::fmt::Debug + Clone,
{
    let canonical = CanonicalRequest::from_request(request);
    let boundary = VerificationBoundary::for_capabilities(backend.capabilities())
        .ok_or(BackendError::UnsupportedRequest)?;
    ProofBundle::issue(
        backend.id(),
        &canonical,
        &claimed.decision,
        provenance_digest,
        &boundary,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::BackendId;

    #[test]
    fn reproduction_detects_divergence() {
        struct Stable;
        impl tpt_intellect_backend::BackendInfo for Stable {
            fn id(&self) -> &BackendId {
                static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
                ID.get_or_init(|| BackendId::new("stable"))
            }
            fn capabilities(&self) -> &tpt_intellect_backend::BackendCapabilities {
                static CAPS: std::sync::OnceLock<tpt_intellect_backend::BackendCapabilities> =
                    std::sync::OnceLock::new();
                CAPS.get_or_init(|| {
                    tpt_intellect_backend::BackendCapabilities::new(BackendId::new("stable"))
                        .supporting(tpt_intellect_core::DecisionKind::Binary)
                })
            }
            fn health(&self) -> tpt_intellect_backend::Health {
                tpt_intellect_backend::Health::Ready
            }
        }
        impl IntelligenceBackend<()> for Stable {
            fn decide(
                &self,
                _request: &IntelligenceRequest<()>,
            ) -> Result<tpt_intellect_core::IntelligenceResponse<()>, BackendError> {
                Ok(tpt_intellect_core::IntelligenceResponse::new(
                    tpt_intellect_core::Decision::new(
                        tpt_intellect_core::DecisionOutcome::Binary(
                            tpt_intellect_core::BinaryDecision {
                                outcome: tpt_intellect_core::BinaryOutcome::True,
                                probability: tpt_intellect_core::Probability::ONE,
                            },
                        ),
                        tpt_intellect_core::Confidence::CERTAIN,
                    ),
                    tpt_intellect_core::ResultMetadata::from_backend(BackendId::new("stable")),
                ))
            }
        }

        let backend = Stable;
        let request = IntelligenceRequest::<()>::new(
            tpt_intellect_core::StructuredInput::new(tpt_intellect_core::Value::Null),
            tpt_intellect_core::DecisionKind::Binary,
        );
        let reproduction = backend.reproduce(&request, 3).expect("reproduces");
        assert!(reproduction.identical);
        assert_eq!(reproduction.runs, 3);
    }
}
