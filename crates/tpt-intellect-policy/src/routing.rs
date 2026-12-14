//! Backend routing policies (todo.md Phase 7, backend selection).
//!
//! These selectors extend `tpt-intellect-backend`'s [`BackendSelector`] seam with the Phase 7
//! policies: cost-ranked ("prefer the cheapest backend"), quality floors, latency bounds and
//! privacy constraints. Every selector composes with the canonical eligibility rule —
//! healthy, capable of the request's decision kind, and satisfying its constraints — and
//! keeps the caller's priority order except where its policy dictates another (cost ranking).
//!
//! "Prefer the cheapest backend satisfying the required confidence" is a *pair*: the
//! [`CheapestSufficientSelector`] orders the ladder cheapest-first, and the
//! [`crate::policies::ConfidencePolicy`] in a [`crate::cascade::Cascade`] escalates off it when
//! the answer falls below the required confidence. Selection finds the cheap backend; the
//! cascade guarantees the confidence.

use tpt_intellect_backend::{BackendSelector, IntelligenceBackend};
use tpt_intellect_core::{BackendId, IntelligenceRequest, RequestConstraints};

/// The eligibility every selector in this module starts from: serving health, decision-kind
/// support, and the request's constraint satisfaction.
pub(crate) fn canonically_eligible<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    request: &IntelligenceRequest<T>,
) -> bool {
    backend.health().is_serving()
        && backend
            .capabilities()
            .capability_check(&request.constraints)
            .is_eligible()
        && backend.capabilities().supports(request.question)
}

/// Orders the eligible ladder by ascending declared cost (todo.md Phase 7, "prefer the
/// cheapest backend satisfying the required confidence").
///
/// Ties keep the caller's priority order (stable sort). Pair with a confidence policy in a
/// cascade: the cheapest rung answers first and the policy escalates off it when the answer
/// is below bar.
#[derive(Debug, Clone, Copy, Default)]
pub struct CheapestSufficientSelector;

impl<T> BackendSelector<T> for CheapestSufficientSelector {
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        let mut eligible: Vec<&'a dyn IntelligenceBackend<T>> = backends
            .iter()
            .map(|backend| backend.as_ref())
            .filter(|backend| canonically_eligible(*backend, request))
            .collect();
        eligible.sort_by(|a, b| {
            a.capabilities()
                .cost_units
                .total_cmp(&b.capabilities().cost_units)
        });
        eligible
    }
}

/// Requires a minimum declared answer quality (todo.md Phase 7, "quality-constrained
/// backend selection").
#[derive(Debug, Clone, Copy)]
pub struct QualityFloorSelector {
    /// The minimum quality tier a backend must declare.
    pub minimum: tpt_intellect_backend::QualityTier,
}

impl<T> BackendSelector<T> for QualityFloorSelector {
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        backends
            .iter()
            .map(|backend| backend.as_ref())
            .filter(|backend| {
                canonically_eligible(*backend, request)
                    && backend.capabilities().quality >= self.minimum
            })
            .collect()
    }
}

/// Enforces the request's latency bound against declared latencies (todo.md Phase 7,
/// "latency-constrained backend selection").
///
/// When the request carries `max_latency`, only backends that *declare* an
/// `expected_latency` within the bound are eligible — an undeclared latency cannot be
/// certified against a hard bound, so it is excluded. Without a latency bound, declarations
/// are informational and every eligible backend passes.
#[derive(Debug, Clone, Copy, Default)]
pub struct LatencySelector;

impl<T> BackendSelector<T> for LatencySelector {
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        backends
            .iter()
            .map(|backend| backend.as_ref())
            .filter(|backend| {
                canonically_eligible(*backend, request)
                    && match (
                        request.constraints.max_latency,
                        backend.capabilities().expected_latency,
                    ) {
                        (Some(bound), Some(expected)) => expected <= bound,
                        (Some(_), None) => false,
                        (None, _) => true,
                    }
            })
            .collect()
    }
}

/// Keeps answers on-device unless remote backends are explicitly allowed (todo.md Phase 7,
/// "privacy-constrained backend selection").
///
/// Stricter than `RequestConstraints::local_only`: it applies even when the *request* did
/// not ask for locality, because the *deployment* forbids egress. Remote-capable backends
/// may still be listed for other flows; this selector simply never picks them.
#[derive(Debug, Clone, Copy)]
pub struct PrivacySelector {
    /// Whether networked backends may serve at all.
    pub allow_remote: bool,
}

impl<T> BackendSelector<T> for PrivacySelector {
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        backends
            .iter()
            .map(|backend| backend.as_ref())
            .filter(|backend| {
                canonically_eligible(*backend, request)
                    && (self.allow_remote || backend.capabilities().runs_locally)
            })
            .collect()
    }
}

/// The declared-latency fit of one backend against one request's constraints: the shared
/// check behind [`LatencySelector`], exposed for policies that need it standalone.
#[must_use]
pub fn latency_fit(
    backend_id: &BackendId,
    constraints: &RequestConstraints,
    declared: Option<core::time::Duration>,
) -> bool {
    let _ = backend_id;
    match (constraints.max_latency, declared) {
        (Some(bound), Some(expected)) => expected <= bound,
        (Some(_), None) => false,
        (None, _) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::time::Duration;
    use tpt_intellect_backend::{
        BackendCapabilities, BackendError, BackendInfo, Health, QualityTier,
    };
    use tpt_intellect_core::{DecisionKind, IntelligenceResponse, StructuredInput, Value};

    #[derive(Debug)]
    struct Stub {
        caps: BackendCapabilities,
        health: Health,
    }

    impl Stub {
        fn new(
            name: &str,
            cost: f64,
            quality: QualityTier,
            local: bool,
            latency: Option<Duration>,
        ) -> Self {
            let caps = BackendCapabilities::new(BackendId::new(name))
                .supporting(DecisionKind::Binary)
                .with_quality(quality)
                .with_costs(cost, cost)
                .running_locally_if(local);
            let caps = match latency {
                Some(latency) => caps.with_expected_latency(latency),
                None => caps,
            };
            Self {
                caps,
                health: Health::Ready,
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

    impl BackendInfo for Stub {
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

    impl<T> IntelligenceBackend<T> for Stub {
        fn decide(
            &self,
            _request: &IntelligenceRequest<T>,
        ) -> Result<IntelligenceResponse<T>, BackendError> {
            unreachable!("routing tests never dispatch")
        }
    }

    fn binary_request() -> IntelligenceRequest<String> {
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
    }

    fn boxes(backends: Vec<Stub>) -> Vec<Box<dyn IntelligenceBackend<String>>> {
        backends
            .into_iter()
            .map(|backend| Box::new(backend) as Box<dyn IntelligenceBackend<String>>)
            .collect()
    }

    fn ids<'a, T>(eligible: &[&'a dyn IntelligenceBackend<T>]) -> Vec<&'a str> {
        eligible
            .iter()
            .map(|backend| backend.id().0.as_str())
            .collect()
    }

    #[test]
    fn cheapest_sufficient_orders_by_cost_with_stable_ties() {
        let backends = boxes(vec![
            Stub::new("premium", 5.0, QualityTier::Premium, true, None),
            Stub::new("free", 0.0, QualityTier::Economy, true, None),
            Stub::new("mid", 2.0, QualityTier::Standard, true, None),
            Stub::new("mid-twin", 2.0, QualityTier::Standard, true, None),
        ]);
        let selector = CheapestSufficientSelector;
        let eligible = selector.eligible(&backends, &binary_request());
        assert_eq!(ids(&eligible), ["free", "mid", "mid-twin", "premium"]);
    }

    #[test]
    fn quality_floor_filters_tiers() {
        let backends = boxes(vec![
            Stub::new("economy", 1.0, QualityTier::Economy, true, None),
            Stub::new("standard", 2.0, QualityTier::Standard, true, None),
            Stub::new("premium", 3.0, QualityTier::Premium, true, None),
        ]);
        let selector = QualityFloorSelector {
            minimum: QualityTier::Standard,
        };
        let eligible = selector.eligible(&backends, &binary_request());
        assert_eq!(ids(&eligible), ["standard", "premium"]);
    }

    #[test]
    fn latency_selector_enforces_declared_latencies() {
        let backends = boxes(vec![
            Stub::new(
                "slow",
                1.0,
                QualityTier::Standard,
                true,
                Some(Duration::from_millis(500)),
            ),
            Stub::new(
                "fast",
                2.0,
                QualityTier::Standard,
                true,
                Some(Duration::from_millis(10)),
            ),
            Stub::new("undeclared", 0.5, QualityTier::Standard, true, None),
        ]);

        // No bound: declarations are informational.
        let selector = LatencySelector;
        assert_eq!(
            ids(&selector.eligible(&backends, &binary_request())).len(),
            3
        );

        // Hard bound: undeclared latencies cannot be certified and are excluded.
        let mut bounded = binary_request();
        bounded.constraints.max_latency = Some(Duration::from_millis(100));
        assert_eq!(ids(&selector.eligible(&backends, &bounded)), ["fast"]);
    }

    #[test]
    fn privacy_selector_never_picks_remote_when_disallowed() {
        let backends = boxes(vec![
            Stub::new("remote", 0.1, QualityTier::Premium, false, None),
            Stub::new("local", 1.0, QualityTier::Standard, true, None),
        ]);
        // Even when the request does not ask for locality, the deployment can.
        assert!(!binary_request().constraints.local_only);
        let selector = PrivacySelector {
            allow_remote: false,
        };
        assert_eq!(
            ids(&selector.eligible(&backends, &binary_request())),
            ["local"]
        );

        let permissive = PrivacySelector { allow_remote: true };
        assert_eq!(
            ids(&permissive.eligible(&backends, &binary_request())),
            ["remote", "local"]
        );
    }

    #[test]
    fn selectors_compose_with_the_canonical_eligibility() {
        // A backend that cannot serve the kind is excluded by every selector.
        let mut wrong_kind = Stub::new("wrong", 0.0, QualityTier::Premium, true, None);
        wrong_kind.caps.decision_kinds.remove(&DecisionKind::Binary);
        let backends = boxes(vec![wrong_kind]);
        assert!(
            CheapestSufficientSelector
                .eligible(&backends, &binary_request())
                .is_empty()
        );
        assert!(latency_fit(
            &BackendId::new("x"),
            &RequestConstraints::default(),
            None
        ));
    }
}
