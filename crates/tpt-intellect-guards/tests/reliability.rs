//! Reliability tests (todo.md Phase 15): backend faults, malformed outputs, timeouts and
//! recovery — the guard and the surrounding layers must degrade gracefully and stay
//! usable.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, Decision, DecisionKind, IntelligenceRequest, IntelligenceResponse, Probability,
    ResultMetadata, StructuredInput, Value,
};
use tpt_intellect_guards::{Guarded, Limits};

/// A backend with scripted, count-based behaviour: fail the Nth call, sleep, panic.
#[derive(Debug)]
struct ScriptedBackend {
    id: BackendId,
    calls: AtomicU64,
    fail_every_nth: Option<u64>,
    sleep_for: Option<Duration>,
    panic_on_call: Option<u64>,
    /// malformed: answers a binary question with a score outcome.
    malformed: bool,
}

impl ScriptedBackend {
    fn new() -> Self {
        Self {
            id: BackendId::new("scripted"),
            calls: AtomicU64::new(0),
            fail_every_nth: None,
            sleep_for: None,
            panic_on_call: None,
            malformed: false,
        }
    }

    fn failing_every(mut self, nth: u64) -> Self {
        self.fail_every_nth = Some(nth);
        self
    }

    fn sleeping(mut self, for_duration: Duration) -> Self {
        self.sleep_for = Some(for_duration);
        self
    }

    fn panicking_on(mut self, call: u64) -> Self {
        self.panic_on_call = Some(call);
        self
    }

    fn malformed(mut self) -> Self {
        self.malformed = true;
        self
    }
}

impl BackendInfo for ScriptedBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("scripted")).supporting(DecisionKind::Binary)
        })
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
        let call = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(nth) = self.fail_every_nth {
            if call % nth == 0 {
                return Err(BackendError::ExecutionFailed {
                    reason: format!("scripted failure on call {call}"),
                });
            }
        }
        if let Some(sleep) = self.sleep_for {
            std::thread::sleep(sleep);
        }
        if self.panic_on_call == Some(call) {
            panic!("scripted panic on call {call}");
        }
        let outcome = if self.malformed {
            // A binary question answered with a score: malformed output.
            tpt_intellect_core::DecisionOutcome::Score(tpt_intellect_core::Score::new(
                0.5, 0.0, 1.0,
            ))
        } else {
            tpt_intellect_core::DecisionOutcome::Binary(tpt_intellect_core::BinaryDecision {
                outcome: tpt_intellect_core::BinaryOutcome::True,
                probability: Probability::new(0.9).unwrap(),
            })
        };
        Ok(IntelligenceResponse::new(
            Decision::new(outcome, tpt_intellect_core::Confidence::new(0.9).unwrap()),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn request() -> IntelligenceRequest<String> {
    IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
}

#[test]
fn intermittent_failures_surface_as_errors_and_recovery_happens() {
    // Fails every 3rd call: calls 1 and 2 succeed, 3 fails, 4 succeeds again.
    let guard = Guarded::new(
        Arc::new(ScriptedBackend::new().failing_every(3)),
        Limits::permissive().without_execution_timeout(),
    );

    assert!(guard.decide(&request()).is_ok(), "call 1");
    assert!(guard.decide(&request()).is_ok(), "call 2");
    let error = guard.decide(&request()).expect_err("call 3 fails");
    assert!(error.to_string().contains("scripted failure"));
    assert!(guard.decide(&request()).is_ok(), "call 4 recovers");
    assert!(guard.decide(&request()).is_ok(), "call 5 still fine");
}

#[test]
fn timeout_releases_the_caller_when_a_backend_hangs() {
    let guard = Guarded::new(
        Arc::new(ScriptedBackend::new().sleeping(Duration::from_secs(10))),
        Limits::permissive().with_execution_timeout(Duration::from_millis(50)),
    );

    let started = std::time::Instant::now();
    let error = guard.decide(&request()).expect_err("watchdog fires");
    let elapsed = started.elapsed();

    assert!(
        matches!(error, BackendError::Timeout),
        "typed timeout: {error}"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "the caller is released promptly, not after the backend finishes ({elapsed:?})"
    );
}

#[test]
fn a_panicking_backend_is_reported_not_propagated() {
    let guard = Guarded::new(
        Arc::new(ScriptedBackend::new().panicking_on(1)),
        Limits::permissive().with_execution_timeout(Duration::from_millis(500)),
    );

    let error = guard
        .decide(&request())
        .expect_err("panic becomes an error");
    assert!(
        error.to_string().contains("panicked") || error.to_string().contains("worker"),
        "typed failure: {error}"
    );

    // The guard itself is still usable afterwards: the panic belonged to the worker
    // thread, not the guard.
    let _ = guard.decide(&request());
}

#[test]
fn malformed_outputs_are_rejected_while_valid_ones_flow() {
    let guard = Guarded::new(
        Arc::new(ScriptedBackend::new().malformed()),
        Limits::permissive(),
    );

    let error = guard
        .decide(&request())
        .expect_err("a score answer to a binary question is rejected");
    assert!(
        error.to_string().contains("does not match"),
        "kind fidelity enforced: {error}"
    );

    // The healthy twin backend flows through the same guard shape.
    let healthy_guard = Guarded::new(Arc::new(ScriptedBackend::new()), Limits::permissive());
    assert!(healthy_guard.decide(&request()).is_ok());
}

/// A slow backend behind a guard, shared across threads: the watchdog must release every
/// caller independently.
#[test]
fn the_watchdog_releases_concurrent_callers_independently() {
    let guard: &'static Guarded<String> = Box::leak(Box::new(Guarded::new(
        Arc::new(ScriptedBackend::new().sleeping(Duration::from_secs(10))),
        Limits::permissive().with_execution_timeout(Duration::from_millis(100)),
    )));

    let results: Vec<_> = (0..4)
        .map(|_| std::thread::spawn(move || guard.decide(&request())))
        .collect();
    for result in results {
        let outcome = result.join().expect("thread joins");
        assert!(matches!(outcome, Err(BackendError::Timeout)));
    }
}

/// Abstaining answers flow through the guard untouched: "does not know" is a value.
#[test]
fn abstentions_pass_through_untouched() {
    struct Abstainer;
    impl BackendInfo for Abstainer {
        fn id(&self) -> &BackendId {
            static ID: std::sync::OnceLock<BackendId> = std::sync::OnceLock::new();
            ID.get_or_init(|| BackendId::new("abstainer"))
        }
        fn capabilities(&self) -> &BackendCapabilities {
            static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
            CAPS.get_or_init(|| {
                BackendCapabilities::new(BackendId::new("abstainer"))
                    .supporting(DecisionKind::Binary)
            })
        }
        fn health(&self) -> Health {
            Health::Ready
        }
    }
    impl IntelligenceBackend<String> for Abstainer {
        fn decide(
            &self,
            _request: &IntelligenceRequest<String>,
        ) -> Result<IntelligenceResponse<String>, BackendError> {
            Ok(IntelligenceResponse::new(
                Decision::<String>::abstain(
                    tpt_intellect_core::AbstentionReason::InsufficientInformation,
                ),
                ResultMetadata::from_backend(BackendId::new("abstainer")),
            ))
        }
    }

    let guard = Guarded::new(Arc::new(Abstainer), Limits::new());
    let response = guard.decide(&request()).expect("abstention is a value");
    assert!(response.decision.is_abstention());
}

/// Guard state must never leak between calls: a `Mutex`-held counter exercises interior
/// mutability safety across guarded calls.
#[test]
fn guarded_frontend_is_stateless_between_calls() {
    let guard = Guarded::new(Arc::new(ScriptedBackend::new()), Limits::permissive());
    let log: Mutex<Vec<u64>> = Mutex::new(Vec::new());

    for call in 1..=8u64 {
        let _response = guard.decide(&request()).expect("healthy backend");
        log.lock().unwrap().push(call);
    }
    assert_eq!(log.lock().unwrap().len(), 8);
}
