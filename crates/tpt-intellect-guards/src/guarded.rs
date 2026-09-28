//! The guarded backend frontend: input validation, output validation, timeouts
//! (todo.md Phase 15).
//!
//! [`Guarded`] wraps any [`IntelligenceBackend`] and enforces, in order:
//!
//! 1. **Input validation** — limits ([`crate::limits`]) over the request payload,
//!    candidates and evidence, plus content rules: non-finite numbers are rejected
//!    outright (they corrupt aggregations and serialize losslessly nowhere), and
//!    candidate-ranging questions must carry their candidates.
//! 2. **Execution** — under the watchdog when [`Limits::execution_timeout`] is set: a
//!    watchdog thread sleeps for the timeout; the worker call races it and the guard
//!    returns `BackendError::Timeout` if the backend loses. The backend thread keeps
//!    running to completion in the background (the workspace is sync; cancellation is
//!    cooperative and documented), but the *caller* is released on time.
//! 3. **Output validation** — [`validate_response`] checks the response against the
//!    request: right decision kind, finite probabilities, and — for distributional
//!    outcomes — candidate payloads drawn from the request's own candidate values. A
//!    backend that answers a different question, or invents candidates, is treated as
//!    malicious/broken and rejected (spec §31, "protection against malicious model
//!    outputs").
//!
//! Guarding is frontend composition: the wrapped backend may itself be a cascade, an
//! ensemble, or a remote adapter.

use std::sync::{Arc, mpsc};

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, DecisionKind, DecisionOutcome, IntelligenceRequest, IntelligenceResponse, Value,
};

use crate::limits::{Limits, reject};

/// Checks a response against the request it claims to answer.
///
/// Rules:
/// * the outcome kind must match the requested question (no cross-question answers);
/// * binary probabilities must be finite and in range (type-guaranteed in memory, but
///   re-checked here so adapters decoding from wires stay honest);
/// * choice and classification outcomes must draw their payloads from the request's own
///   candidate values — a backend inventing candidates is rejected.
///
/// # Errors
/// [`BackendError::ExecutionFailed`] describing the first violated rule.
pub fn validate_response<T: PartialEq + core::fmt::Debug>(
    request: &IntelligenceRequest<T>,
    response: &IntelligenceResponse<T>,
) -> Result<(), BackendError> {
    match (&response.decision.outcome, request.question) {
        (DecisionOutcome::Binary(_), DecisionKind::Binary)
        | (DecisionOutcome::Choice(_), DecisionKind::Choice)
        | (DecisionOutcome::Ranking(_), DecisionKind::Ranking)
        | (DecisionOutcome::Score(_), DecisionKind::Score)
        | (DecisionOutcome::Classification(_), DecisionKind::Classification)
        | (DecisionOutcome::Abstain(_), _) => {}
        (outcome, question) => {
            return Err(BackendError::ExecutionFailed {
                reason: format!(
                    "response outcome does not match the requested question {question:?}: got {outcome:?}"
                ),
            });
        }
    }

    // Probabilities are type-enforced at construction, but wire-decoded values re-enter
    // through deserializers; re-check the ones a request can act on.
    let probability = match &response.decision.outcome {
        DecisionOutcome::Binary(binary) => Some(binary.probability.value()),
        _ => None,
    };
    if let Some(probability) = probability {
        if !(probability.is_finite() && (0.0..=1.0).contains(&probability)) {
            return Err(BackendError::ExecutionFailed {
                reason: format!("binary probability {probability} is not a finite [0, 1] value"),
            });
        }
    }

    match &response.decision.outcome {
        DecisionOutcome::Choice(choice) => {
            if request.candidates.is_empty() && choice.distribution.is_empty() {
                return Ok(());
            }
            for (value, _) in &choice.distribution {
                if !request
                    .candidates
                    .iter()
                    .any(|candidate| &candidate.value == value)
                {
                    return Err(BackendError::ExecutionFailed {
                        reason: "choice distribution names a candidate the request never offered"
                            .to_owned(),
                    });
                }
            }
        }
        DecisionOutcome::Classification(classification) => {
            for (value, _) in &classification.labels {
                if !request
                    .candidates
                    .iter()
                    .any(|candidate| &candidate.value == value)
                {
                    return Err(BackendError::ExecutionFailed {
                        reason: "classification labels a candidate the request never offered"
                            .to_owned(),
                    });
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// The result of a guarded call: the response, plus whether the watchdog fired.
#[derive(Debug)]
pub struct GuardOutcome<T> {
    /// The validated response.
    pub response: IntelligenceResponse<T>,
    /// `true` when the call completed *after* the watchdog had already given up; the
    /// response is still validated and returned, but the flag says the limit was exceeded
    /// and should be recorded (an orchestration layer would count it).
    pub late: bool,
}

/// A backend behind input/output validation and resource limits.
///
/// The wrapped backend is shared by `Arc` because the watchdog worker must own it: on
/// timeout the caller is released while the worker keeps running detached. This requires
/// the payload type to be `Send + Sync + 'static` — the same shape every other
/// cross-thread backend consumer in the workspace already has.
pub struct Guarded<T>
where
    T: Send + Sync + 'static,
{
    backend: Arc<dyn IntelligenceBackend<T>>,
    limits: Limits,
}

impl<T> Guarded<T>
where
    T: PartialEq + Clone + Send + Sync + core::fmt::Debug + 'static,
{
    /// Wraps `backend` with `limits`.
    #[must_use]
    pub fn new(backend: Arc<dyn IntelligenceBackend<T>>, limits: Limits) -> Self {
        Self { backend, limits }
    }

    /// The limits in force.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    fn validate_input(&self, request: &IntelligenceRequest<T>) -> Result<(), BackendError> {
        reject(&request.input.value, &self.limits)?;
        for evidence in &request.evidence {
            reject(&evidence.value, &self.limits)?;
        }
        if let Some(reason) = self.limits.candidate_rejection(request.candidates.len()) {
            return Err(BackendError::MalformedRequest { reason });
        }
        if let Some(reason) = self.limits.evidence_rejection(request.evidence.len()) {
            return Err(BackendError::MalformedRequest { reason });
        }
        // Content rule: non-finite numbers are rejected before any backend sees them.
        let non_finite = find_non_finite(&request.input.value)
            || request
                .evidence
                .iter()
                .any(|item| find_non_finite(&item.value));
        if non_finite {
            return Err(BackendError::MalformedRequest {
                reason: "input contains a non-finite number".to_owned(),
            });
        }
        // Candidate-ranging questions must carry their candidates.
        let needs_candidates = matches!(
            request.question,
            DecisionKind::Choice
                | DecisionKind::Ranking
                | DecisionKind::Comparison
                | DecisionKind::Classification
        );
        if needs_candidates && request.candidates.is_empty() {
            return Err(BackendError::MalformedRequest {
                reason: format!("{:?} requires candidates", request.question),
            });
        }
        Ok(())
    }

    fn call_with_watchdog(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<(IntelligenceResponse<T>, bool), BackendError>
    where
        T: Clone,
    {
        let Some(timeout) = self.limits.execution_timeout else {
            return Ok((self.backend.decide(request)?, false));
        };

        // The call runs on a worker thread; the caller races a watchdog. The workspace is
        // synchronous, so the worker cannot be preempted — on timeout the caller is
        // released with `Timeout` and the worker's result (if it eventually lands) is
        // dropped. Cooperative cancellation lives in `tpt-intellect-stream`'s token.
        let (sender, receiver) = mpsc::channel();
        let worker_backend = Arc::clone(&self.backend);
        let worker_request = request.clone();
        std::thread::spawn(move || {
            let _ = sender.send(worker_backend.decide(&worker_request));
        });

        match receiver.recv_timeout(timeout) {
            Ok(outcome) => Ok((outcome?, false)),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(BackendError::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(BackendError::ExecutionFailed {
                reason: "guarded backend worker panicked".to_owned(),
            }),
        }
    }
}

impl<T> BackendInfo for Guarded<T>
where
    T: PartialEq + Clone + Send + Sync + core::fmt::Debug + 'static,
{
    fn id(&self) -> &BackendId {
        self.backend.id()
    }

    fn capabilities(&self) -> &BackendCapabilities {
        self.backend.capabilities()
    }

    fn health(&self) -> Health {
        self.backend.health()
    }
}

impl<T> IntelligenceBackend<T> for Guarded<T>
where
    T: PartialEq + Clone + Send + Sync + core::fmt::Debug + 'static,
{
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        self.validate_input(request)?;
        let (response, _late) = self.call_with_watchdog(request)?;
        validate_response(request, &response)?;
        Ok(response)
    }
}

/// Depth-first search for a non-finite number in a payload.
fn find_non_finite(value: &Value) -> bool {
    match value {
        tpt_intellect_core::Value::Number(number) => !number.is_finite(),
        tpt_intellect_core::Value::List(items) => items.iter().any(find_non_finite),
        tpt_intellect_core::Value::Fields(fields) => {
            fields.iter().any(|(_, value)| find_non_finite(value))
        }
        _ => false,
    }
}

/// Re-exported alias so hosts can share one guarded frontend across threads.
pub type SharedGuarded<T> = Arc<Guarded<T>>;
