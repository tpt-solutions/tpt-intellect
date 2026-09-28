//! Decision policies (todo.md Phase 7, "decision policies").
//!
//! A policy inspects a produced response against its request and issues a [`Ruling`]:
//! finalize, escalate to a stronger backend, or reject into abstention. Policies are pure,
//! deterministic functions — the same request and response always produce the same ruling —
//! which keeps the cascade (see [`crate::cascade`]) replayable.

use tpt_intellect_core::{
    AbstentionReason, Confidence, DecisionOutcome, IntelligenceRequest, IntelligenceResponse,
};

/// Why a policy wants a stronger backend.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum EscalationReason {
    /// The observed confidence fell below the required confidence.
    InsufficientConfidence {
        /// The confidence the backend reported.
        observed: f64,
        /// The confidence the request or policy demanded.
        required: f64,
    },
    /// The backend abstained instead of answering.
    Abstained {
        /// The backend's own abstention reason.
        reason: AbstentionReason,
    },
    /// A policy rejected the response for a stated reason.
    PolicyRejected {
        /// What was wrong with the response.
        reason: String,
    },
}

impl core::fmt::Display for EscalationReason {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InsufficientConfidence { observed, required } => {
                write!(f, "confidence {observed:.3} below required {required:.3}")
            }
            Self::Abstained { reason } => write!(f, "backend abstained ({reason:?})"),
            Self::PolicyRejected { reason } => write!(f, "policy rejected: {reason}"),
        }
    }
}

/// What a [`DecisionPolicy`] rules on a candidate response.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Ruling {
    /// The response is acceptable; stop here.
    Finalize,
    /// The response is not good enough; try the next backend on the ladder.
    Escalate {
        /// Why escalation is happening, for the audit trail.
        reason: EscalationReason,
    },
    /// The response is unacceptable; abstain without further attempts.
    Reject {
        /// Why the response can never be acceptable.
        reason: AbstentionReason,
    },
}

impl Ruling {
    /// The severity of the ruling: `Reject > Escalate > Finalize`.
    ///
    /// When policies are chained ([`PolicyChain`]), the most severe ruling governs,
    /// independent of chain order.
    #[must_use]
    pub fn severity(&self) -> u8 {
        match self {
            Self::Finalize => 0,
            Self::Escalate { .. } => 1,
            Self::Reject { .. } => 2,
        }
    }
}

/// Judges candidate responses during a cascade.
pub trait DecisionPolicy<T> {
    /// The policy's name, for audit trails.
    fn name(&self) -> &str;

    /// Rules on `response` produced for `request`.
    fn rule(&self, request: &IntelligenceRequest<T>, response: &IntelligenceResponse<T>) -> Ruling;
}

/// Requires a minimum confidence before finalizing (todo.md Phase 7, "confidence
/// thresholds/targets").
///
/// The effective bar is the *maximum* of the policy's target and the request's own
/// [`ConfidenceRequirement`](tpt_intellect_core::ConfidenceRequirement), so a caller may always
/// raise the bar but a policy never silently lowers it. Abstentions are not this policy's
/// concern — pair it with an [`AbstentionPolicy`] in a chain.
#[derive(Debug, Clone)]
pub struct ConfidencePolicy {
    target: Confidence,
}

impl ConfidencePolicy {
    /// Constructs a policy finalizing at `target` confidence or above.
    #[must_use]
    pub fn finalize_at(target: Confidence) -> Self {
        Self { target }
    }
}

impl<T> DecisionPolicy<T> for ConfidencePolicy {
    fn name(&self) -> &str {
        "confidence"
    }

    fn rule(&self, request: &IntelligenceRequest<T>, response: &IntelligenceResponse<T>) -> Ruling {
        if response.decision.is_abstention() {
            return Ruling::Finalize;
        }
        let mut required = self.target;
        if let Some(requirement) = &request.confidence {
            if requirement.minimum > required {
                required = requirement.minimum;
            }
        }
        let observed = response.decision.confidence;
        if observed.meets(required) {
            Ruling::Finalize
        } else {
            Ruling::Escalate {
                reason: EscalationReason::InsufficientConfidence {
                    observed: observed.value(),
                    required: required.value(),
                },
            }
        }
    }
}

/// How a policy treats abstaining responses (todo.md Phase 7, "abstention policies").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum AbstentionHandling {
    /// An abstention is a valid final answer (spec §19): pass it through.
    #[default]
    Accept,
    /// An abstention triggers escalation — the next backend may know better.
    Escalate,
}

/// Governs what happens when a backend abstains. Non-abstaining answers always finalize.
#[derive(Debug, Clone, Copy, Default)]
pub struct AbstentionPolicy {
    /// What an abstaining response triggers.
    pub on_abstention: AbstentionHandling,
}

impl AbstentionPolicy {
    /// A policy that escalates whenever a backend abstains.
    #[must_use]
    pub fn escalating() -> Self {
        Self {
            on_abstention: AbstentionHandling::Escalate,
        }
    }
}

impl<T> DecisionPolicy<T> for AbstentionPolicy {
    fn name(&self) -> &str {
        "abstention"
    }

    fn rule(
        &self,
        _request: &IntelligenceRequest<T>,
        response: &IntelligenceResponse<T>,
    ) -> Ruling {
        match (&response.decision.outcome, self.on_abstention) {
            (DecisionOutcome::Abstain(abstention), AbstentionHandling::Escalate) => {
                Ruling::Escalate {
                    reason: EscalationReason::Abstained {
                        reason: abstention.reason.clone(),
                    },
                }
            }
            _ => Ruling::Finalize,
        }
    }
}

/// Composes policies: the most severe ruling governs (todo.md Phase 7, "deterministic
/// decision policies" — the chain is a deterministic pure function of its inputs).
///
/// Severity makes chains order-independent: a `Reject` from any member wins over any
/// `Escalate`, which wins over `Finalize`.
pub struct PolicyChain<T> {
    policies: Vec<Box<dyn DecisionPolicy<T> + Send + Sync>>,
}

impl<T> Default for PolicyChain<T> {
    fn default() -> Self {
        Self {
            policies: Vec::new(),
        }
    }
}

impl<T> core::fmt::Debug for PolicyChain<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PolicyChain")
            .field("policies", &self.policies.len())
            .finish()
    }
}

impl<T> PolicyChain<T> {
    /// Constructs an empty chain (which finalizes everything).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a policy.
    #[must_use]
    pub fn with<P: DecisionPolicy<T> + Send + Sync + 'static>(mut self, policy: P) -> Self {
        self.policies.push(Box::new(policy));
        self
    }

    /// The number of composed policies.
    #[must_use]
    pub fn len(&self) -> usize {
        self.policies.len()
    }

    /// Returns `true` if the chain holds no policies.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.policies.is_empty()
    }
}

impl<T> DecisionPolicy<T> for PolicyChain<T> {
    fn name(&self) -> &str {
        "policy_chain"
    }

    fn rule(&self, request: &IntelligenceRequest<T>, response: &IntelligenceResponse<T>) -> Ruling {
        let mut governing = Ruling::Finalize;
        for policy in &self.policies {
            let ruling = policy.rule(request, response);
            if ruling.severity() > governing.severity() {
                governing = ruling;
            }
        }
        governing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{
        BackendId, BinaryDecision, BinaryOutcome, Decision, DecisionKind, Probability,
        ResultMetadata, StructuredInput, Value,
    };

    fn binary_response(confidence: f64) -> IntelligenceResponse<String> {
        IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::True,
                    probability: Probability::clamped(confidence),
                }),
                Confidence::new(confidence).unwrap(),
            ),
            ResultMetadata::from_backend(BackendId::new("test")),
        )
    }

    fn abstaining_response() -> IntelligenceResponse<String> {
        IntelligenceResponse::new(
            Decision::<String>::abstain(AbstentionReason::InsufficientInformation),
            ResultMetadata::from_backend(BackendId::new("test")),
        )
    }

    fn request() -> IntelligenceRequest<String> {
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
    }

    #[test]
    fn confidence_policy_uses_target_and_request_bar() {
        let policy = ConfidencePolicy::finalize_at(Confidence::new(0.8).unwrap());

        let confident = binary_response(0.9);
        assert_eq!(policy.rule(&request(), &confident), Ruling::Finalize);

        let weak = binary_response(0.7);
        assert!(matches!(
            policy.rule(&request(), &weak),
            Ruling::Escalate {
                reason: EscalationReason::InsufficientConfidence {
                    observed: 0.7,
                    required: 0.8
                }
            }
        ));

        // The request can raise the bar above the policy target, never lower it.
        let mut demanding = request();
        demanding.confidence = Some(tpt_intellect_core::ConfidenceRequirement::at_least(
            Confidence::new(0.99).unwrap(),
        ));
        assert!(matches!(
            policy.rule(&demanding, &confident),
            Ruling::Escalate {
                reason: EscalationReason::InsufficientConfidence {
                    observed: 0.9,
                    required: 0.99
                }
            }
        ));
        let mut laxer = request();
        laxer.confidence = Some(tpt_intellect_core::ConfidenceRequirement::at_least(
            Confidence::new(0.1).unwrap(),
        ));
        assert_eq!(
            policy.rule(&laxer, &weak),
            Ruling::Escalate {
                reason: EscalationReason::InsufficientConfidence {
                    observed: 0.7,
                    required: 0.8
                }
            },
            "the request bar does not lower the policy target"
        );
    }

    #[test]
    fn abstention_policy_by_handling() {
        let accepting = AbstentionPolicy::default();
        assert_eq!(
            accepting.rule(&request(), &abstaining_response()),
            Ruling::Finalize
        );
        assert_eq!(
            accepting.rule(&request(), &binary_response(0.5)),
            Ruling::Finalize,
            "non-abstentions always finalize"
        );

        let escalating = AbstentionPolicy::escalating();
        assert!(matches!(
            escalating.rule(&request(), &abstaining_response()),
            Ruling::Escalate {
                reason: EscalationReason::Abstained { .. }
            }
        ));
    }

    #[test]
    fn policy_chain_is_severity_ordered() {
        // Order-independent: rejection wins over escalation regardless of chain order.
        struct RejectAll;
        impl<T> DecisionPolicy<T> for RejectAll {
            fn name(&self) -> &str {
                "reject_all"
            }
            fn rule(
                &self,
                _request: &IntelligenceRequest<T>,
                _response: &IntelligenceResponse<T>,
            ) -> Ruling {
                Ruling::Reject {
                    reason: AbstentionReason::Other("never".into()),
                }
            }
        }

        let chain = PolicyChain::new()
            .with(RejectAll)
            .with(AbstentionPolicy::escalating())
            .with(ConfidencePolicy::finalize_at(Confidence::NONE));
        assert_eq!(chain.len(), 3);
        let ruling = chain.rule(&request(), &binary_response(0.99));
        assert!(matches!(ruling, Ruling::Reject { .. }));

        let mild = PolicyChain::new()
            .with(ConfidencePolicy::finalize_at(Confidence::new(0.9).unwrap()))
            .with(AbstentionPolicy::escalating());
        assert!(matches!(
            mild.rule(&request(), &binary_response(0.5)),
            Ruling::Escalate { .. }
        ));
        assert!(matches!(
            mild.rule(&request(), &binary_response(0.99)),
            Ruling::Finalize
        ));
    }

    #[test]
    fn ruling_severity_orders() {
        assert!(
            Ruling::Finalize.severity()
                < Ruling::Escalate {
                    reason: EscalationReason::PolicyRejected { reason: "x".into() }
                }
                .severity()
        );
        assert!(
            Ruling::Escalate {
                reason: EscalationReason::PolicyRejected { reason: "x".into() }
            }
            .severity()
                < Ruling::Reject {
                    reason: AbstentionReason::UnsupportedRequest
                }
                .severity()
        );
    }
}
