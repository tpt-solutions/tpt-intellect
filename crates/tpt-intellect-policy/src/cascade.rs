//! Sequential escalation cascades (todo.md Phase 7).
//!
//! A [`Cascade`] walks a *ladder* — backends ordered cheapest/strongest-first — answering
//! the request at each rung and letting the [`DecisionPolicy`]
//! rule on the result. It stops when:
//!
//! * the policy finalizes (e.g. confidence reached — "stop inference when sufficient
//!   confidence is reached");
//! * an optional [`EscalationGate`] denies the next escalation (e.g. the expected
//!   information gain is not worth the cost — early termination);
//! * the budget cannot fund the next rung;
//! * the ladder is exhausted, or a policy rejects outright — both abstain.
//!
//! The invariant, from spec §19: a response becomes final only when something *declared it
//! sufficient* — the policy, or the gate. Ladder exhaustion and budget exhaustion never
//! promote an under-confident answer silently (unless the caller opted into best-effort via
//! [`BudgetExhaustion::AcceptBestEffort`]).
//!
//! Ladder order encodes both cascade shapes: cheap-model → expensive-model is a cost-ordered
//! ladder; local → remote fallback is a locality-ordered one. Backend failures (errors) are
//! skipped: the next rung answers.

use tpt_intellect_cache::{BackendIdentity, CacheOrigin, DecisionCache};
use tpt_intellect_core::{
    Abstention, AbstentionReason, BackendId, IntelligenceRequest, IntelligenceResponse,
};

use crate::budget::{BudgetExhaustion, BudgetLedger};
use crate::policies::{DecisionPolicy, Ruling};

/// Decides whether the *next* escalation is worth its cost, before it happens.
pub trait EscalationGate<T> {
    /// The gate's name, for audit trails.
    fn name(&self) -> &str;

    /// Returns `true` if escalating from `current` to the rung declaring
    /// `next_capabilities` is worth attempting. Denying ends the cascade by accepting
    /// `current` — the gate is declaring that more information is not expected to help, so
    /// the current answer is the best achievable.
    fn permits(
        &self,
        request: &IntelligenceRequest<T>,
        current: &IntelligenceResponse<T>,
        next_capabilities: &tpt_intellect_backend::BackendCapabilities,
    ) -> bool;
}

/// One rung's recorded outcome, for audit trails.
#[derive(Debug)]
pub struct Attempt<T> {
    /// The backend that was asked.
    pub backend: BackendId,
    /// Its response, or the error that skipped it.
    pub outcome: Result<IntelligenceResponse<T>, tpt_intellect_backend::BackendError>,
    /// The policy's ruling, when the backend answered.
    pub ruling: Option<Ruling>,
}

/// How a cascade ended.
#[derive(Debug)]
#[non_exhaustive]
pub enum CascadeOutcome<T> {
    /// A response was declared final.
    Answer {
        /// The final response.
        response: IntelligenceResponse<T>,
        /// `true` when an escalation gate ended the cascade by declaring more information
        /// not worth its cost, rather than the policy finalizing.
        gate_terminated: bool,
        /// Every rung attempted, in order.
        attempts: Vec<Attempt<T>>,
    },
    /// Nothing final was declared; the flow abstains (spec §19).
    Abstained {
        /// Why the flow abstains.
        abstention: Abstention,
        /// Every rung attempted, in order.
        attempts: Vec<Attempt<T>>,
    },
}

impl<T> CascadeOutcome<T> {
    /// The final response, if the cascade ended in one.
    #[must_use]
    pub fn response(&self) -> Option<&IntelligenceResponse<T>> {
        match self {
            Self::Answer { response, .. } => Some(response),
            Self::Abstained { .. } => None,
        }
    }

    /// The attempts made, in order.
    #[must_use]
    pub fn attempts(&self) -> &[Attempt<T>] {
        match self {
            Self::Answer { attempts, .. } | Self::Abstained { attempts, .. } => attempts,
        }
    }

    /// The number of backends that were actually asked.
    #[must_use]
    pub fn backend_calls(&self) -> usize {
        self.attempts().len()
    }
}

/// A sequential escalation cascade over an ordered backend ladder.
pub struct Cascade<'a, T> {
    ladder: Vec<&'a (dyn tpt_intellect_backend::IntelligenceBackend<T> + 'a)>,
    policy: &'a dyn DecisionPolicy<T>,
    gate: Option<&'a dyn EscalationGate<T>>,
    budget: Option<&'a BudgetLedger>,
    on_budget_exhaustion: BudgetExhaustion,
}

impl<'a, T> Cascade<'a, T> {
    /// Constructs a cascade over `backends` (the ladder, cheapest-first by convention)
    /// governed by `policy`.
    #[must_use]
    pub fn over(
        backends: &'a [Box<dyn tpt_intellect_backend::IntelligenceBackend<T> + 'a>],
        policy: &'a dyn DecisionPolicy<T>,
    ) -> Self {
        Self {
            ladder: backends.iter().map(|backend| backend.as_ref()).collect(),
            policy,
            gate: None,
            budget: None,
            on_budget_exhaustion: BudgetExhaustion::default(),
        }
    }

    /// Attaches an escalation gate for early termination.
    #[must_use]
    pub fn with_gate<G: EscalationGate<T> + 'a>(mut self, gate: &'a G) -> Self {
        self.gate = Some(gate);
        self
    }

    /// Attaches a budget ledger enforced before each rung.
    #[must_use]
    pub fn with_budget(mut self, ledger: &'a BudgetLedger) -> Self {
        self.budget = Some(ledger);
        self
    }

    /// Sets what happens when the budget cannot fund the next escalation.
    #[must_use]
    pub fn on_budget_exhaustion(mut self, exhaustion: BudgetExhaustion) -> Self {
        self.on_budget_exhaustion = exhaustion;
        self
    }

    /// Runs the cascade for one request.
    pub fn run(&self, request: &IntelligenceRequest<T>) -> CascadeOutcome<T>
    where
        T: Clone,
    {
        let mut attempts: Vec<Attempt<T>> = Vec::with_capacity(self.ladder.len());
        let mut strongest: Option<IntelligenceResponse<T>> = None;

        for (position, backend) in self.ladder.iter().enumerate() {
            // Budget enforcement before dispatch (todo.md Phase 7, budgets).
            if let Some(ledger) = self.budget {
                let capabilities = backend.capabilities();
                let affordable = ledger.can_afford(
                    capabilities.cost_units,
                    capabilities.compute_units,
                    capabilities.expected_latency.unwrap_or_default(),
                );
                if !affordable {
                    return self.exhaust_by_budget(strongest, attempts);
                }
            }

            let outcome = backend.decide(request);
            if let Some(ledger) = self.budget {
                let capabilities = backend.capabilities();
                ledger.charge(
                    capabilities.cost_units,
                    capabilities.compute_units,
                    capabilities.expected_latency.unwrap_or_default(),
                );
            }

            match outcome {
                Ok(response) => {
                    if !response.decision.is_abstention() {
                        strongest = Some(response.clone());
                    }
                    let ruling = self.policy.rule(request, &response);
                    attempts.push(Attempt {
                        backend: backend.id().clone(),
                        outcome: Ok(response.clone()),
                        ruling: Some(ruling.clone()),
                    });

                    match ruling {
                        Ruling::Finalize => {
                            return CascadeOutcome::Answer {
                                response,
                                gate_terminated: false,
                                attempts,
                            };
                        }
                        Ruling::Reject { reason } => {
                            return CascadeOutcome::Abstained {
                                abstention: Abstention { reason },
                                attempts,
                            };
                        }
                        Ruling::Escalate { .. } => {
                            // Consult the gate before spending the next rung: if it denies,
                            // the current answer is the best achievable — early termination
                            // ("insufficient expected value of more information").
                            if let (Some(gate), Some(next)) =
                                (self.gate, self.ladder.get(position + 1))
                            {
                                if !gate.permits(request, &response, next.capabilities()) {
                                    return match &response.decision.outcome {
                                        tpt_intellect_core::DecisionOutcome::Abstain(
                                            abstention,
                                        ) => CascadeOutcome::Abstained {
                                            abstention: abstention.clone(),
                                            attempts,
                                        },
                                        _ => CascadeOutcome::Answer {
                                            response,
                                            gate_terminated: true,
                                            attempts,
                                        },
                                    };
                                }
                            }
                        }
                    }
                }
                Err(error) => {
                    // A failed rung is skipped: the next rung answers (spec §15).
                    attempts.push(Attempt {
                        backend: backend.id().clone(),
                        outcome: Err(error),
                        ruling: None,
                    });
                }
            }
        }

        // Ladder exhausted without a finalized answer: abstain (spec §19) — never promote
        // an answer the policy deemed insufficient.
        CascadeOutcome::Abstained {
            abstention: Abstention {
                reason: AbstentionReason::InsufficientConfidence,
            },
            attempts,
        }
    }

    fn exhaust_by_budget(
        &self,
        strongest: Option<IntelligenceResponse<T>>,
        attempts: Vec<Attempt<T>>,
    ) -> CascadeOutcome<T> {
        match (self.on_budget_exhaustion, strongest) {
            (BudgetExhaustion::AcceptBestEffort, Some(response)) => CascadeOutcome::Answer {
                response,
                gate_terminated: false,
                attempts,
            },
            _ => CascadeOutcome::Abstained {
                abstention: Abstention {
                    reason: AbstentionReason::Other("budget exhausted".to_owned()),
                },
                attempts,
            },
        }
    }
}

/// A cascade behind the decision cache: check first, cascade on a miss, cache the final
/// answer (todo.md Phase 7, "prefer cached results where valid").
///
/// The cache key uses the `identity` handed in — the serving configuration, not any single
/// rung — so a cached answer produced by a stronger rung is served for identical requests
/// regardless of which backend produced it.
pub struct CachedCascade<'a, T> {
    cascade: Cascade<'a, T>,
    cache: &'a DecisionCache<T>,
    identity: BackendIdentity,
}

impl<'a, T> CachedCascade<'a, T>
where
    T: tpt_intellect_cache::CanonicalCandidate + Clone,
{
    /// Wraps `cascade` with `cache`, keyed under `identity`.
    #[must_use]
    pub fn new(
        cascade: Cascade<'a, T>,
        cache: &'a DecisionCache<T>,
        identity: BackendIdentity,
    ) -> Self {
        Self {
            cascade,
            cache,
            identity,
        }
    }

    /// Runs the cache-aside cascade.
    pub fn run(&self, request: &IntelligenceRequest<T>) -> (CascadeOutcome<T>, CacheOrigin) {
        if let Some(hit) = self.cache.get(&self.identity, request) {
            let attempts = vec![Attempt {
                backend: hit.response.metadata.backend.clone(),
                outcome: Ok(hit.response.clone()),
                ruling: Some(Ruling::Finalize),
            }];
            return (
                CascadeOutcome::Answer {
                    response: hit.response,
                    gate_terminated: false,
                    attempts,
                },
                CacheOrigin::Cached,
            );
        }
        let outcome = self.cascade.run(request);
        if let CascadeOutcome::Answer { response, .. } = &outcome {
            self.cache.insert(&self.identity, request, response.clone());
        }
        (outcome, CacheOrigin::Fresh)
    }
}

/// Convenience: the audit-trail summary of a cascade outcome, useful in logs.
pub fn describe<T>(outcome: &CascadeOutcome<T>) -> String {
    match outcome {
        CascadeOutcome::Answer {
            response,
            gate_terminated,
            attempts,
        } => format!(
            "answer from {} after {} call(s){}",
            response.metadata.backend.0,
            attempts.len(),
            if *gate_terminated {
                " (gate terminated)"
            } else {
                ""
            }
        ),
        CascadeOutcome::Abstained {
            abstention,
            attempts,
        } => {
            format!(
                "abstained after {} call(s): {:?}",
                attempts.len(),
                abstention.reason
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{Budget, BudgetLedger};
    use crate::policies::{AbstentionPolicy, ConfidencePolicy, EscalationReason, PolicyChain};
    use tpt_intellect_backend::{
        BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
    };
    use tpt_intellect_core::{BackendId, Decision, DecisionKind, StructuredInput, Value};

    /// A stub backend that answers every request with a fixed confidence binary decision.
    #[derive(Debug)]
    struct ScriptedBackend {
        caps: BackendCapabilities,
        fail_with: Option<BackendError>,
        confidence: f64,
        abstain: bool,
    }

    impl ScriptedBackend {
        fn rung(name: &str, confidence: f64) -> Self {
            Self {
                caps: BackendCapabilities::new(BackendId::new(name))
                    .supporting(DecisionKind::Binary)
                    .with_costs(1.0, 1.0),
                fail_with: None,
                confidence,
                abstain: false,
            }
        }

        fn failing(name: &str, error: BackendError) -> Self {
            Self {
                caps: BackendCapabilities::new(BackendId::new(name))
                    .supporting(DecisionKind::Binary)
                    .with_costs(1.0, 1.0),
                fail_with: Some(error),
                confidence: 0.0,
                abstain: false,
            }
        }

        #[allow(dead_code)]
        fn abstaining(name: &str) -> Self {
            Self {
                caps: BackendCapabilities::new(BackendId::new(name))
                    .supporting(DecisionKind::Binary)
                    .with_costs(1.0, 1.0),
                fail_with: None,
                confidence: 0.0,
                abstain: true,
            }
        }
    }

    impl BackendInfo for ScriptedBackend {
        fn id(&self) -> &BackendId {
            &self.caps.backend
        }
        fn capabilities(&self) -> &BackendCapabilities {
            &self.caps
        }
        fn health(&self) -> Health {
            Health::Ready
        }
    }

    impl IntelligenceBackend<String> for ScriptedBackend {
        fn decide(
            &self,
            _request: &IntelligenceRequest<String>,
        ) -> Result<IntelligenceResponse<String>, BackendError> {
            if let Some(error) = &self.fail_with {
                return Err(error.clone());
            }
            if self.abstain {
                return Ok(IntelligenceResponse::new(
                    Decision::<String>::abstain(AbstentionReason::InsufficientInformation),
                    tpt_intellect_core::ResultMetadata::from_backend(self.caps.backend.clone()),
                ));
            }
            Ok(IntelligenceResponse::new(
                Decision::new(
                    tpt_intellect_core::DecisionOutcome::Binary(
                        tpt_intellect_core::BinaryDecision {
                            outcome: tpt_intellect_core::BinaryOutcome::True,
                            probability: tpt_intellect_core::Probability::clamped(self.confidence),
                        },
                    ),
                    tpt_intellect_core::Confidence::new(self.confidence).unwrap(),
                ),
                tpt_intellect_core::ResultMetadata::from_backend(self.caps.backend.clone()),
            ))
        }
    }

    fn request() -> IntelligenceRequest<String> {
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
    }

    fn boxes(backends: Vec<ScriptedBackend>) -> Vec<Box<dyn IntelligenceBackend<String>>> {
        backends
            .into_iter()
            .map(|backend| Box::new(backend) as Box<dyn IntelligenceBackend<String>>)
            .collect()
    }

    #[test]
    fn cheap_to_expensive_cascade_stops_at_sufficient_confidence() {
        let backends = boxes(vec![
            ScriptedBackend::rung("cheap", 0.6),
            ScriptedBackend::rung("strong", 0.95),
        ]);
        let policy = PolicyChain::new()
            .with(ConfidencePolicy::finalize_at(
                tpt_intellect_core::Confidence::new(0.9).unwrap(),
            ))
            .with(AbstentionPolicy::default());
        let cascade = Cascade::over(&backends, &policy);

        let outcome = cascade.run(&request());
        let CascadeOutcome::Answer {
            response,
            gate_terminated,
            attempts,
        } = &outcome
        else {
            panic!("expected an answer");
        };
        assert!(!gate_terminated);
        assert_eq!(
            response.metadata.backend.0, "strong",
            "escalated past the weak answer"
        );
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].backend.0, "cheap");
        assert!(matches!(
            attempts[0].ruling,
            Some(Ruling::Escalate {
                reason: EscalationReason::InsufficientConfidence { .. }
            })
        ));
        assert_eq!(outcome.backend_calls(), 2);
    }

    #[test]
    fn sufficient_first_rung_costs_one_call() {
        let backends = boxes(vec![
            ScriptedBackend::rung("cheap", 0.99),
            ScriptedBackend::rung("strong", 0.99),
        ]);
        let policy =
            ConfidencePolicy::finalize_at(tpt_intellect_core::Confidence::new(0.9).unwrap());
        let cascade = Cascade::over(&backends, &policy);
        let outcome = cascade.run(&request());
        assert_eq!(outcome.backend_calls(), 1);
        assert_eq!(outcome.response().unwrap().metadata.backend.0, "cheap");
    }

    #[test]
    fn exhausted_ladder_abstains_instead_of_promoting() {
        let backends = boxes(vec![
            ScriptedBackend::rung("cheap", 0.5),
            ScriptedBackend::rung("strong", 0.7),
        ]);
        let policy =
            ConfidencePolicy::finalize_at(tpt_intellect_core::Confidence::new(0.9).unwrap());
        let cascade = Cascade::over(&backends, &policy);
        let outcome = cascade.run(&request());
        let CascadeOutcome::Abstained {
            abstention,
            attempts,
        } = outcome
        else {
            panic!("expected abstention");
        };
        assert!(matches!(
            abstention.reason,
            AbstentionReason::InsufficientConfidence
        ));
        assert_eq!(attempts.len(), 2, "every rung was tried");
    }

    #[test]
    fn failing_rungs_are_skipped() {
        let backends = boxes(vec![
            ScriptedBackend::failing(
                "broken",
                BackendError::Unavailable {
                    reason: "offline".into(),
                },
            ),
            ScriptedBackend::rung("fallback", 0.99),
        ]);
        let policy =
            ConfidencePolicy::finalize_at(tpt_intellect_core::Confidence::new(0.9).unwrap());
        let cascade = Cascade::over(&backends, &policy);
        let outcome = cascade.run(&request());
        assert_eq!(outcome.response().unwrap().metadata.backend.0, "fallback");
        assert!(outcome.attempts()[0].outcome.is_err());
    }

    #[test]
    fn rejection_aborts_the_cascade_immediately() {
        struct RejectEverything;
        impl<T> DecisionPolicy<T> for RejectEverything {
            fn name(&self) -> &str {
                "reject_all"
            }
            fn rule(
                &self,
                _request: &IntelligenceRequest<T>,
                _response: &IntelligenceResponse<T>,
            ) -> Ruling {
                Ruling::Reject {
                    reason: AbstentionReason::Other("out of scope".into()),
                }
            }
        }
        let backends = boxes(vec![
            ScriptedBackend::rung("cheap", 0.99),
            ScriptedBackend::rung("strong", 0.99),
        ]);
        let cascade = Cascade::over(&backends, &RejectEverything);
        let outcome = cascade.run(&request());
        let CascadeOutcome::Abstained {
            abstention,
            attempts,
        } = outcome
        else {
            panic!("expected abstention");
        };
        assert!(matches!(abstention.reason, AbstentionReason::Other(_)));
        assert_eq!(attempts.len(), 1, "rejection does not escalate");
    }

    #[test]
    fn budget_stops_escalation_and_defaults_to_abstaining() {
        let backends = boxes(vec![
            ScriptedBackend::rung("cheap", 0.6),
            ScriptedBackend::rung("strong", 0.95),
        ]);
        let policy =
            ConfidencePolicy::finalize_at(tpt_intellect_core::Confidence::new(0.9).unwrap());
        let ledger = BudgetLedger::new(Budget::unbounded().with_max_cost(1.5));
        let cascade = Cascade::over(&backends, &policy).with_budget(&ledger);

        let outcome = cascade.run(&request());
        assert!(
            matches!(outcome, CascadeOutcome::Abstained { .. }),
            "default is abstain"
        );
        assert_eq!(
            ledger.spent().cost_units,
            1.0,
            "only the affordable rung was charged"
        );

        // Best-effort mode returns the strongest answer seen so far instead (fresh ledger:
        // the run must start within budget to reach the rungs at all).
        let fresh = BudgetLedger::new(Budget::unbounded().with_max_cost(1.5));
        let best_effort = Cascade::over(&backends, &policy)
            .with_budget(&fresh)
            .on_budget_exhaustion(BudgetExhaustion::AcceptBestEffort);
        let outcome = best_effort.run(&request());
        assert_eq!(outcome.response().unwrap().metadata.backend.0, "cheap");
    }
}
