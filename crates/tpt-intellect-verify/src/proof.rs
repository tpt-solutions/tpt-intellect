//! Decision digests and proofs (todo.md Phase 16, "define proof-generation and
//! proof-verification interfaces").
//!
//! A [`ProofBundle`] is the verifiable attestation of one decision: the canonical request
//! digest, the decision digest (every field of the typed outcome), the provenance digest,
//! and the boundary it was produced under. Issuing is computing the bundle; verifying is
//! recomputing the decision digest from a claimed response and comparing — any tampering
//! with the answer, the probabilities, or the provenance breaks the bundle.
//!
//! ## Cryptographic seam
//!
//! The digests here use `tpt-intellect-cache`'s FNV-1a under its stability contract:
//! collision-resistant *against accidents*, which is the right strength for replay
//! verification and tamper *evidence*. It is **not** adversary-resistant. Cryptographic
//! verification (SHA-256 content digests plus signatures over this exact bundle shape)
//! attaches at [`ProofBundle::attestation_digest`] — the bundle is the message a signer
//! would sign — and lands when the first deployment needs it (see `docs/VERIFICATION.md`).

use tpt_intellect_backend::BackendError;
use tpt_intellect_cache::CanonicalRequest;
use tpt_intellect_cache::digest::Fnv1a;
use tpt_intellect_core::{BackendId, Decision, DecisionOutcome, Probability};

use crate::boundary::{REPLAY_SCHEME, VerificationBoundary};

/// The verifiable attestation of one decision (todo.md Phase 16, "proof-generation
/// interface").
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProofBundle {
    /// The backend that produced the decision.
    pub backend: BackendId,
    /// The replay scheme the proof was issued under.
    pub scheme: &'static str,
    /// The canonical request digest.
    pub request_digest: u64,
    /// The digest over every field of the typed decision.
    pub decision_digest: u64,
    /// The provenance digest (see `tpt-intellect-provenance`), when provenance was recorded.
    pub provenance_digest: Option<u64>,
    /// The boundary the decision was produced under.
    pub boundary: VerificationBoundary,
}

impl ProofBundle {
    /// Issues a proof for `decision` produced from `request`.
    ///
    /// # Errors
    /// [`BackendError::UnsupportedRequest`] when the backend did not declare itself
    /// deterministic — proofs are only issuable inside a verification boundary.
    pub fn issue<T: core::fmt::Debug>(
        backend: &BackendId,
        request: &CanonicalRequest,
        decision: &Decision<T>,
        provenance_digest: Option<u64>,
        boundary: &VerificationBoundary,
    ) -> Result<Self, BackendError> {
        if !boundary.is_replay_verifiable() {
            return Err(BackendError::UnsupportedRequest);
        }
        Ok(Self {
            backend: backend.clone(),
            scheme: REPLAY_SCHEME,
            request_digest: request_digest(request),
            decision_digest: digest_decision(decision),
            provenance_digest,
            boundary: boundary.clone(),
        })
    }

    /// Verifies this proof against a claimed decision.
    ///
    /// # Errors
    /// [`BackendError::ExecutionFailed`] naming the first mismatched component.
    pub fn verify<T: core::fmt::Debug>(
        &self,
        backend: &BackendId,
        request: &CanonicalRequest,
        decision: &Decision<T>,
        provenance_digest: Option<u64>,
    ) -> Result<(), BackendError> {
        if backend != &self.backend {
            return Err(BackendError::ExecutionFailed {
                reason: format!(
                    "proof was issued by {:?}, claim names {:?}",
                    self.backend.0, backend.0
                ),
            });
        }
        if request_digest(request) != self.request_digest {
            return Err(BackendError::ExecutionFailed {
                reason: "request digest mismatch".to_owned(),
            });
        }
        if digest_decision(decision) != self.decision_digest {
            return Err(BackendError::ExecutionFailed {
                reason: "decision digest mismatch — the answer was altered".to_owned(),
            });
        }
        match (provenance_digest, self.provenance_digest) {
            (Some(claimed), Some(issued)) if claimed != issued => {
                return Err(BackendError::ExecutionFailed {
                    reason: "provenance digest mismatch".to_owned(),
                });
            }
            (None, Some(_)) | (Some(_), None) => {
                return Err(BackendError::ExecutionFailed {
                    reason: "provenance presence differs from the proof".to_owned(),
                });
            }
            _ => {}
        }
        Ok(())
    }

    /// The message a cryptographic signer would sign: the attestation digest over the
    /// whole bundle including the boundary. The seam where signatures attach (see the
    /// module docs).
    #[must_use]
    pub fn attestation_digest(&self) -> u64 {
        let mut digest = Fnv1a::new();
        digest.write_str("tpt-intellect/attestation/1");
        digest.write_str(self.scheme);
        digest.write_str(&self.backend.0);
        digest.write_u64(self.request_digest);
        digest.write_u64(self.decision_digest);
        if let Some(provenance) = self.provenance_digest {
            digest.write_bool(true);
            digest.write_u64(provenance);
        } else {
            digest.write_bool(false);
        }
        digest.write_bool(self.boundary.deterministic);
        digest.write_bool(self.boundary.local);
        digest.finish()
    }
}

/// The canonical request digest (todo.md Phase 16, "reproducible execution interface" —
/// the input side of reproduction).
#[must_use]
pub fn request_digest(request: &CanonicalRequest) -> u64 {
    request.digest()
}

/// The digest over every field of a typed decision outcome.
///
/// Deterministic by construction: probabilities enter by bit pattern, values through the
/// canonical payload encoding, abstentions through their reason discriminant.
/// The digest over every field of a typed decision outcome.
///
/// Generic over the payload type via its `Debug` rendering: payloads enter the digest
/// through their debug representation, which is deterministic for the workspace's value
/// types. Probabilities and confidences enter by bit pattern.
#[must_use]
pub fn digest_decision<T: core::fmt::Debug>(decision: &Decision<T>) -> u64 {
    let mut digest = Fnv1a::new();
    digest.write_str("tpt-intellect/decision/1");
    digest.write_u64(decision.confidence.value().to_bits());
    feed_outcome(&mut digest, &decision.outcome);
    digest.finish()
}

fn feed_outcome<T: core::fmt::Debug>(digest: &mut Fnv1a, outcome: &DecisionOutcome<T>) {
    match outcome {
        DecisionOutcome::Binary(binary) => {
            digest.write_u8(0);
            digest.write_bool(binary.outcome == tpt_intellect_core::BinaryOutcome::True);
            feed_probability(digest, binary.probability);
        }
        DecisionOutcome::Choice(choice) => {
            digest.write_u8(1);
            feed_payload(digest, &choice.chosen);
            digest.write_len(choice.distribution.len());
            for (value, probability) in &choice.distribution {
                feed_payload(digest, value);
                feed_probability(digest, *probability);
            }
        }
        DecisionOutcome::Ranking(ranking) => {
            digest.write_u8(2);
            digest.write_len(ranking.order.len());
            for value in &ranking.order {
                feed_payload(digest, value);
            }
        }
        DecisionOutcome::Score(score) => {
            digest.write_u8(3);
            digest.write_u64(score.value.to_bits());
            digest.write_u64(score.min.to_bits());
            digest.write_u64(score.max.to_bits());
        }
        DecisionOutcome::Estimate(estimate) => {
            digest.write_u8(4);
            feed_payload(digest, &estimate.value);
            match estimate.margin {
                Some(margin) => {
                    digest.write_bool(true);
                    digest.write_u64(margin.to_bits());
                }
                None => digest.write_bool(false),
            }
        }
        DecisionOutcome::Classification(classification) => {
            digest.write_u8(5);
            digest.write_len(classification.labels.len());
            for (value, probability) in &classification.labels {
                feed_payload(digest, value);
                feed_probability(digest, *probability);
            }
        }
        DecisionOutcome::Prediction(prediction) => {
            digest.write_u8(6);
            feed_payload(digest, &prediction.value);
            match prediction.horizon {
                Some(horizon) => {
                    digest.write_bool(true);
                    digest.write_u64(u64::try_from(horizon.as_nanos()).unwrap_or(u64::MAX));
                }
                None => digest.write_bool(false),
            }
        }
        DecisionOutcome::Comparison(comparison) => {
            digest.write_u8(7);
            digest.write_str(&format!("{:?}", comparison.outcome));
        }
        DecisionOutcome::Abstain(abstention) => {
            digest.write_u8(8);
            digest.write_str(&format!("{:?}", abstention.reason));
        }
        _ => digest.write_u8(u8::MAX),
    }
}

fn feed_probability(digest: &mut Fnv1a, probability: Probability) {
    digest.write_u64(probability.value().to_bits());
}

fn feed_payload<T: core::fmt::Debug>(digest: &mut Fnv1a, value: &T) {
    digest.write_str(&format!("{value:?}"));
}
