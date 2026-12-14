//! Integration tests for the Phase 7 orchestration stack, exercised as an external caller
//! would: policies, cascades, gates, budgets, routing and the cache-aside flow composing
//! across the workspace crates.

use core::time::Duration;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, BackendSelector, Health, IntelligenceBackend,
    QualityTier,
};
use tpt_intellect_cache::{BackendIdentity, CacheOrigin, CachePolicy, DecisionCache};
use tpt_intellect_core::{
    AbstentionReason, BackendId, Confidence, Decision, DecisionKind, IntelligenceRequest,
    IntelligenceResponse, ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_policy::{
    AbstentionPolicy, Budget, BudgetExhaustion, BudgetLedger, CachedCascade, Cascade,
    CascadeOutcome, CheapestSufficientSelector, ConfidencePolicy, InformationGain,
    InformationGainGate, InformationPolicy, LatencySelector, PolicyChain, PriorDistributionScorer,
    PrivacySelector, QualityFloorSelector, Ruling, UncertaintyEstimator,
};
use tpt_intellect_reduce::{CandidateSet, StagedReduction};

/// A scripted backend: fixed confidence, fixed cost declaration, optional failure or
/// abstention — the ladder rungs for cascade scenarios.
#[derive(Debug)]
struct Scripted {
    caps: BackendCapabilities,
    health: Health,
    confidence: f64,
    abstain: bool,
    fail: bool,
}

impl Scripted {
    fn rung(name: &str, confidence: f64, cost: f64) -> Self {
        Self {
            caps: BackendCapabilities::new(BackendId::new(name))
                .supporting(DecisionKind::Binary)
                .with_costs(cost, cost)
                .running_locally_if(cost == 0.0),
            health: Health::Ready,
            confidence,
            abstain: false,
            fail: false,
        }
    }

    fn economy(mut self) -> Self {
        self.caps = self.caps.with_quality(QualityTier::Economy);
        self
    }

    fn on_device(mut self) -> Self {
        self.caps = self.caps.running_locally();
        self
    }

    fn declaring_latency(mut self, latency: Duration) -> Self {
        self.caps = self.caps.with_expected_latency(latency);
        self
    }

    fn offline(name: &str, cost: f64) -> Self {
        Self {
            health: Health::Unavailable {
                reason: "offline".into(),
            },
            ..Self::rung(name, 1.0, cost)
        }
    }

    fn abstaining(name: &str, cost: f64) -> Self {
        Self {
            abstain: true,
            ..Self::rung(name, 0.0, cost)
        }
    }
}

trait LocalToggle {
    fn running_locally_if(self, local: bool) -> Self;
}
impl LocalToggle for BackendCapabilities {
    fn running_locally_if(self, local: bool) -> Self {
        if local { self.running_locally() } else { self }
    }
}

impl BackendInfo for Scripted {
    fn id(&self) -> &BackendId {
        &self.caps.backend
    }
    fn capabilities(&self) -> &BackendCapabilities {
        &self.caps
    }
    fn health(&self) -> Health {
        self.health.clone()
    }
}

impl<T> IntelligenceBackend<T> for Scripted {
    fn decide(
        &self,
        _request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        if self.fail || !self.health.is_serving() {
            return Err(BackendError::Unavailable {
                reason: "scripted failure".into(),
            });
        }
        if self.abstain {
            return Ok(IntelligenceResponse::new(
                Decision::<T>::abstain(AbstentionReason::InsufficientInformation),
                ResultMetadata::from_backend(self.caps.backend.clone()),
            ));
        }
        Ok(IntelligenceResponse::new(
            Decision::new(
                tpt_intellect_core::DecisionOutcome::Binary(tpt_intellect_core::BinaryDecision {
                    outcome: tpt_intellect_core::BinaryOutcome::True,
                    probability: tpt_intellect_core::Probability::clamped(self.confidence),
                }),
                Confidence::new(self.confidence).unwrap(),
            ),
            ResultMetadata::from_backend(self.caps.backend.clone()),
        ))
    }
}

fn request() -> IntelligenceRequest<String> {
    IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
}

fn boxes(backends: Vec<Scripted>) -> Vec<Box<dyn IntelligenceBackend<String>>> {
    backends
        .into_iter()
        .map(|backend| Box::new(backend) as Box<dyn IntelligenceBackend<String>>)
        .collect()
}

fn confidence_policy(target: f64) -> PolicyChain<String> {
    PolicyChain::new()
        .with(ConfidencePolicy::finalize_at(
            Confidence::new(target).unwrap(),
        ))
        .with(AbstentionPolicy::escalating())
}

#[test]
fn full_cascade_escalates_until_confident_and_records_the_audit_trail() {
    // Free local deterministic rung, weak commercial rung, strong premium rung.
    let backends = boxes(vec![
        Scripted::rung("free-local", 0.55, 0.0),
        Scripted::rung("commercial", 0.80, 1.0),
        Scripted::rung("premium", 0.97, 5.0),
    ]);
    let policy = confidence_policy(0.9);
    let cascade = Cascade::over(&backends, &policy);

    let outcome = cascade.run(&request());
    let CascadeOutcome::Answer {
        response,
        gate_terminated,
        attempts,
    } = outcome
    else {
        panic!("expected an answer");
    };
    assert!(!gate_terminated);
    assert_eq!(response.metadata.backend.0, "premium");
    assert_eq!(
        attempts.len(),
        3,
        "free (0.55) → commercial (0.80) → premium (0.97)"
    );
    assert!(
        attempts
            .iter()
            .take(2)
            .all(|attempt| matches!(attempt.ruling, Some(Ruling::Escalate { .. })))
    );
}

#[test]
fn local_to_remote_fallback_skips_offline_rungs() {
    let backends = boxes(vec![
        Scripted::offline("local-primary", 0.0),
        Scripted::abstaining("local-backup", 0.0),
        Scripted::rung("remote", 0.99, 2.0),
    ]);
    let policy = confidence_policy(0.9);
    let cascade = Cascade::over(&backends, &policy);

    let outcome = cascade.run(&request());
    assert_eq!(outcome.response().unwrap().metadata.backend.0, "remote");
    assert_eq!(
        outcome.backend_calls(),
        3,
        "offline and abstaining rungs were skipped"
    );
}

#[test]
fn information_gain_gate_terminates_low_uncertainty_escalations() {
    // Cheap rung answers at 0.95: below the 0.99 bar, but the remaining entropy is tiny —
    // the gate declares further escalation not worth its cost and the answer stands.
    let backends = boxes(vec![
        Scripted::rung("cheap", 0.95, 0.0),
        Scripted::rung("expensive", 0.995, 10.0),
    ]);
    let policy = confidence_policy(0.99);
    let estimator = UncertaintyEstimator;
    // A 0.95-confident binary answer carries ~0.29 bits of remaining entropy; a 0.5-bit
    // threshold declares that "not enough uncertainty to be worth escalating".
    let gate = InformationGainGate::new(
        &estimator,
        InformationPolicy::new(InformationGain::new(0.5).unwrap(), 0.0),
    );
    let cascade = Cascade::over(&backends, &policy).with_gate(&gate);

    let outcome = cascade.run(&request());
    let CascadeOutcome::Answer {
        response,
        gate_terminated,
        attempts,
    } = outcome
    else {
        panic!("expected an answer");
    };
    assert!(gate_terminated, "the gate ended the cascade");
    assert_eq!(attempts.len(), 1, "the expensive rung was never spent");
    assert_eq!(response.metadata.backend.0, "cheap");

    // Same ladder without the gate escalates (and still abstains: 0.995 < 0.99 is met —
    // actually it finalizes; the point is the ungated cascade spends the second rung).
    let ungated = Cascade::over(&backends, &policy);
    let outcome = ungated.run(&request());
    assert_eq!(outcome.backend_calls(), 2);
}

#[test]
fn gate_denial_on_an_abstaining_answer_abstains() {
    let backends = boxes(vec![
        Scripted::abstaining("only", 0.0),
        Scripted::rung("next", 0.99, 1.0),
    ]);
    let policy = confidence_policy(0.9);
    let estimator = UncertaintyEstimator;
    // A threshold no gain can meet: H([p, 1-p]) <= 1 bit, so deny at 2 bits.
    let gate = InformationGainGate::new(
        &estimator,
        InformationPolicy::new(InformationGain::new(2.0).unwrap(), 0.0),
    );
    let cascade = Cascade::over(&backends, &policy).with_gate(&gate);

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
        AbstentionReason::InsufficientInformation
    ));
    assert_eq!(attempts.len(), 1);
}

#[test]
fn budgets_cap_the_ladder_and_cache_completes_the_flow() {
    let backends = boxes(vec![
        Scripted::rung("cheap", 0.70, 0.0),
        Scripted::rung("strong", 0.97, 1.0),
    ]);
    let policy = confidence_policy(0.9);
    let cache = DecisionCache::new(CachePolicy::new());
    let identity = BackendIdentity::new(BackendId::new("cascade-config")).with_model_version("1");

    // Generous budget: escalates to the strong rung and caches the final answer.
    let generous = BudgetLedger::new(Budget::unbounded());
    let cascade = CachedCascade::new(
        Cascade::over(&backends, &policy).with_budget(&generous),
        &cache,
        identity.clone(),
    );
    let (outcome, origin) = cascade.run(&request());
    assert_eq!(origin, CacheOrigin::Fresh);
    assert_eq!(outcome.response().unwrap().metadata.backend.0, "strong");

    // The identical request is now served from cache without touching any backend.
    let (outcome, origin) = cascade.run(&request());
    assert_eq!(origin, CacheOrigin::Cached);
    assert_eq!(outcome.response().unwrap().metadata.backend.0, "strong");

    // A starved budget abstains: the free rung still answers (it costs nothing), but its
    // below-bar answer must not be promoted, and the paid rung is never spent.
    let starved_ledger = BudgetLedger::new(Budget::unbounded().with_max_compute(0.5));
    let starved = Cascade::over(&backends, &policy)
        .with_budget(&starved_ledger)
        .on_budget_exhaustion(BudgetExhaustion::Abstain);
    let outcome = starved.run(&request());
    assert!(matches!(outcome, CascadeOutcome::Abstained { .. }));
    assert_eq!(outcome.backend_calls(), 1, "only the free rung ran");
}

#[test]
fn routing_selectors_build_policy_shaped_ladders() {
    let backends = boxes(vec![
        Scripted::rung("remote-premium", 0.99, 5.0),
        Scripted::rung("local-cheap", 0.70, 0.0).economy(),
        Scripted::rung("local-slow", 0.95, 1.0).on_device(),
    ]);
    let mut request = request();
    request.constraints.max_latency = Some(Duration::from_millis(50));

    // Cheapest-first: the free local rung answers first.
    let ladder = CheapestSufficientSelector.eligible(&backends, &request);
    let names: Vec<&str> = ladder
        .iter()
        .map(|backend| backend.id().0.as_str())
        .collect();
    assert_eq!(names.first(), Some(&"local-cheap"));

    // Privacy: only local rungs survive, cost order preserved.
    let ladder = PrivacySelector {
        allow_remote: false,
    }
    .eligible(&backends, &request);
    let names: Vec<&str> = ladder
        .iter()
        .map(|backend| backend.id().0.as_str())
        .collect();
    assert_eq!(names, ["local-cheap", "local-slow"]);

    // Quality floor: the economy cheap rung is excluded.
    let ladder = QualityFloorSelector {
        minimum: QualityTier::Standard,
    }
    .eligible(&backends, &request);
    let names: Vec<&str> = ladder
        .iter()
        .map(|backend| backend.id().0.as_str())
        .collect();
    assert!(!names.contains(&"local-cheap"));

    // Latency: only the rung that *declares* a fitting latency is certifiable.
    let backends = boxes(vec![
        Scripted::rung("fast", 0.9, 1.0).declaring_latency(Duration::from_millis(20)),
        Scripted::rung("slow", 0.9, 1.0).declaring_latency(Duration::from_millis(500)),
        Scripted::rung("undeclared", 0.9, 1.0),
    ]);
    let ladder = LatencySelector.eligible(&backends, &request);
    let names: Vec<&str> = ladder
        .iter()
        .map(|backend| backend.id().0.as_str())
        .collect();
    assert_eq!(
        names,
        ["fast"],
        "undeclared latencies cannot certify a hard bound"
    );
}

/// The Phase 7 story end to end: reduce candidates, route by constraints, cascade with a
/// confidence policy under a budget, cache the result.
#[test]
fn reduction_routing_cascade_and_cache_compose() {
    let backend = tpt_intellect_backend::ReferenceBackend::new(
        tpt_intellect_backend::ReferenceConfig::default(),
    );
    let backends: Vec<Box<dyn IntelligenceBackend<String>>> = vec![Box::new(backend)];
    let cache = DecisionCache::new(CachePolicy::new());
    let identity = BackendIdentity::new(BackendId::new("reference")).with_model_version("0.1.0");

    // Reduction: 100 candidates down to 10 by prior-distribution scoring.
    let prior = PriorDistributionScorer::new(
        (0..100u32)
            .map(|index| (format!("candidate-{index:03}"), 1.0 / f64::from(index + 1)))
            .collect(),
    );
    let set = CandidateSet::from_values((0..100u32).map(|index| format!("candidate-{index:03}")));
    let reduced = StagedReduction::new(set)
        .top_k(&tpt_intellect_reduce::ScoreRanker::new(prior), 10)
        .finish();
    assert_eq!(
        reduced.len(),
        10,
        "top candidates by prior probability mass"
    );

    let request = IntelligenceRequest::new(
        StructuredInput::new(Value::Text("dispatch".into())),
        DecisionKind::Choice,
    )
    .with_candidates(reduced.into_candidates());

    // Confidence::NONE: the deterministic reference answer is sufficient, so the cascade
    // finalizes and the answer is cached.
    let policy = confidence_policy(0.0);
    let cascade = CachedCascade::new(Cascade::over(&backends, &policy), &cache, identity.clone());
    let (first, origin) = cascade.run(&request);
    assert_eq!(origin, CacheOrigin::Fresh);
    let (second, origin) = cascade.run(&request);
    assert_eq!(origin, CacheOrigin::Cached);
    assert_eq!(first.response(), second.response());
}
