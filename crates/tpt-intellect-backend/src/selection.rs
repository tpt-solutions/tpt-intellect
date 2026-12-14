//! The backend selection interface (todo.md Phase 3, "backend selection interface").
//!
//! Phase 3 defines the *interface* and one capability-based default. The actual routing
//! policies — confidence targets, latency/privacy/quality constraints, cheapest-sufficient-
//! backend preference — are Phase 7 and implement the same [`BackendSelector`] trait, so
//! orchestration code written against selection today keeps working unchanged.

use tpt_intellect_core::IntelligenceRequest;

use crate::backend::IntelligenceBackend;
use crate::error::BackendError;

/// Chooses which backend serves a request from a priority-ordered candidate list.
///
/// The list's order is the caller's priority order (e.g. cheap local backends first);
/// selectors filter and pick within it. Selection must be deterministic and side-effect
/// free: the same backends, request and selector state must always produce the same choice.
pub trait BackendSelector<T> {
    /// The backends that are currently eligible to serve `request`, in priority order.
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>>;

    /// The single backend that should serve `request`, in priority order.
    ///
    /// # Errors
    /// Returns `BackendError::Unavailable` when no backend is eligible.
    fn select<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Result<&'a dyn IntelligenceBackend<T>, BackendError> {
        self.eligible(backends, request)
            .into_iter()
            .next()
            .ok_or(BackendError::Unavailable {
                reason: "no eligible backend for this request".to_owned(),
            })
    }
}

/// The default selector: keep backends that are serving and capable of the request, in the
/// caller's priority order.
///
/// "Capable" is [`crate::BackendCapabilities::capability_check`] — decision kind, candidate bound,
/// locality, capability tags. Latency and quality are Phase 7 concerns.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConstraintSelector;

impl<T> BackendSelector<T> for ConstraintSelector {
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        backends
            .iter()
            .filter(|backend| backend.health().is_serving())
            .filter(|backend| {
                backend
                    .capabilities()
                    .capability_check(&request.constraints)
                    .is_eligible()
            })
            .filter(|backend| backend.capabilities().supports(request.question))
            .map(|backend| backend.as_ref())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::BackendInfo;
    use crate::capability::BackendCapabilities;
    use crate::error::BackendError;
    use crate::health::Health;
    use crate::reference::{ReferenceBackend, ReferenceConfig};
    use std::sync::{Arc, Mutex};
    use tpt_intellect_core::{
        BackendId, DecisionKind, IntelligenceResponse, StructuredInput, Value,
    };

    /// A minimal configurable stub for selector behaviour.
    #[derive(Debug)]
    struct StubBackend {
        caps: BackendCapabilities,
        health: Health,
    }

    impl StubBackend {
        fn new(name: &str, kind: DecisionKind, health: Health, runs_locally: bool) -> Self {
            let mut caps = BackendCapabilities::new(BackendId::new(name)).supporting(kind);
            if runs_locally {
                caps = caps.running_locally();
            }
            Self { caps, health }
        }
    }

    impl BackendInfo for StubBackend {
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

    impl IntelligenceBackend<String> for StubBackend {
        fn decide(
            &self,
            _request: &IntelligenceRequest<String>,
        ) -> Result<IntelligenceResponse<String>, BackendError> {
            unreachable!("stub never decides in selector tests")
        }
    }

    fn binary_request() -> IntelligenceRequest<String> {
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
    }

    fn boxes(backends: Vec<StubBackend>) -> Vec<Box<dyn IntelligenceBackend<String>>> {
        backends
            .into_iter()
            .map(|backend| Box::new(backend) as Box<dyn IntelligenceBackend<String>>)
            .collect()
    }

    #[test]
    fn selector_prefers_first_capable_healthy_backend() {
        let backends = boxes(vec![
            StubBackend::new(
                "offline",
                DecisionKind::Binary,
                Health::Unavailable {
                    reason: "not started".into(),
                },
                true,
            ),
            StubBackend::new("local", DecisionKind::Binary, Health::Ready, true),
        ]);
        let selector = ConstraintSelector;
        let picked = selector.select(&backends, &binary_request()).unwrap();
        assert_eq!(picked.id().0, "local");
    }

    #[test]
    fn selector_filters_on_kind_locality_and_capabilities() {
        let backends = boxes(vec![
            StubBackend::new("wrong-kind", DecisionKind::Ranking, Health::Ready, true),
            StubBackend::new("remote-only", DecisionKind::Binary, Health::Ready, false),
        ]);
        let selector = ConstraintSelector;
        let mut request = binary_request();
        request.constraints.local_only = true;

        assert!(selector.eligible(&backends, &request).is_empty());
        assert!(matches!(
            selector.select(&backends, &request),
            Err(BackendError::Unavailable { .. })
        ));
    }

    #[test]
    fn reference_backends_flow_through_selection() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> =
            vec![Box::new(ReferenceBackend::new(ReferenceConfig::default()))];
        let selector = ConstraintSelector;
        let picked = selector.select(&backends, &binary_request()).unwrap();
        assert_eq!(picked.id().0, "reference");
    }

    #[test]
    fn health_can_fluctuate_between_selections() {
        // A health that flips between calls proves selection consults health each time.
        struct FlipBackend {
            calls: Arc<Mutex<u32>>,
        }
        impl BackendInfo for FlipBackend {
            fn id(&self) -> &BackendId {
                static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
                ID.get_or_init(|| BackendId::new("flip"))
            }

            fn capabilities(&self) -> &BackendCapabilities {
                static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
                CAPS.get_or_init(|| {
                    BackendCapabilities::new(BackendId::new("flip"))
                        .supporting(DecisionKind::Binary)
                })
            }

            fn health(&self) -> Health {
                let mut calls = self.calls.lock().unwrap();
                *calls += 1;
                if *calls % 2 == 1 {
                    Health::Ready
                } else {
                    Health::Unavailable {
                        reason: "flipped".into(),
                    }
                }
            }
        }

        impl IntelligenceBackend<String> for FlipBackend {
            fn decide(
                &self,
                _request: &IntelligenceRequest<String>,
            ) -> Result<IntelligenceResponse<String>, BackendError> {
                unreachable!("stub never decides in selector tests")
            }
        }

        let calls = Arc::new(Mutex::new(0));
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> = vec![Box::new(FlipBackend {
            calls: Arc::clone(&calls),
        })];
        let selector = ConstraintSelector;
        let request = binary_request();

        // One health probe per backend per eligible() pass.
        assert!(selector.eligible(&backends, &request).len() == 1);
        assert!(selector.eligible(&backends, &request).is_empty());
        assert_eq!(*calls.lock().unwrap(), 2);
    }
}
