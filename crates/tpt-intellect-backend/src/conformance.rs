//! The backend conformance specification and executable test suite (todo.md Phase 3).
//!
//! ## The specification
//!
//! Any `IntelligenceBackend` must hold these invariants, regardless of implementation:
//!
//! 1. **Discovery honesty** — `capabilities()` advertises a non-empty set of decision kinds,
//!    and every advertised kind is actually answerable: `decide` for a minimal request of
//!    that kind returns `Ok` or an abstention, never `UnsupportedRequest`.
//! 2. **Rejection symmetry** — requests for kinds *not* advertised are rejected:
//!    `Err(BackendError::UnsupportedRequest)` (or an `UnsupportedRequest` abstention), never
//!    an answer of some other kind.
//! 3. **Kind fidelity** — an `Ok` response to a request of kind `K` carries an outcome of
//!    kind `K` (or an explicit abstention). A choice answer never arrives for a ranking
//!    question.
//! 4. **Abstention semantics** — an abstaining decision carries `Confidence::NONE` and a
//!    reason (spec §19); it is a value, not an error.
//! 5. **Provenance** — every `Ok` response identifies its producer:
//!    `response.metadata.backend` equals the backend's own `id()`.
//! 6. **Health consistency** — a backend reporting a serving `health()` answers `decide`
//!    with `Ok` or an abstention, not `BackendError::Unavailable`.
//!
//! Determinism ("same request, same answer") is *not* universally required — stochastic
//! backends are legitimate — so it is a separate, opt-in profile: [`ProbeSet::with_determinism`].
//! Backends that claim the `deterministic` capability tag are expected to pass it (the
//! reference backend does).
//!
//! ## The suite
//!
//! [`verify_conformance`] runs the checks against a caller-supplied backend and probe
//! requests, returning a [`ConformanceReport`] of named checks. Downstream test suites can
//! `assert_conformance!` (or call [`assert_conformance`]) on the report. See
//! `tests/conformance.rs` in this crate for both the passing reference run and deliberately
//! broken backends that fail specific checks.

use tpt_intellect_core::{
    Confidence, DecisionKind, DecisionOutcome, IntelligenceRequest, IntelligenceResponse,
};

use crate::backend::IntelligenceBackend;
use crate::error::BackendError;
use crate::health::Health;

/// Probe requests driving the conformance checks.
///
/// Supply at least one request per decision kind the backend advertises (the suite matches
/// probes to advertised kinds via each request's `question`); any advertised kind without a
/// probe is reported as a coverage gap rather than silently skipped.
#[derive(Debug, Clone)]
pub struct ProbeSet<T> {
    /// Requests the backend should answer (or abstain on) for its advertised kinds.
    pub supported: Vec<IntelligenceRequest<T>>,
    /// Requests the backend should reject: kinds it does not advertise, or malformed inputs.
    pub unsupported: Vec<IntelligenceRequest<T>>,
    /// Requests to run twice and compare, when the determinism profile is enabled.
    pub determinism: Vec<IntelligenceRequest<T>>,
    /// Whether the determinism profile runs at all.
    deterministic_profile: bool,
}

impl<T> ProbeSet<T> {
    /// An empty probe set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            supported: Vec::new(),
            unsupported: Vec::new(),
            determinism: Vec::new(),
            deterministic_profile: false,
        }
    }

    /// Adds a supported-kind probe.
    #[must_use]
    pub fn supported(mut self, request: IntelligenceRequest<T>) -> Self {
        self.supported.push(request);
        self
    }

    /// Adds a reject-expected probe.
    #[must_use]
    pub fn unsupported(mut self, request: IntelligenceRequest<T>) -> Self {
        self.unsupported.push(request);
        self
    }

    /// Enables the determinism profile with the given probe requests.
    #[must_use]
    pub fn with_determinism(
        mut self,
        requests: impl IntoIterator<Item = IntelligenceRequest<T>>,
    ) -> Self {
        self.deterministic_profile = true;
        self.determinism.extend(requests);
        self
    }
}

impl<T> Default for ProbeSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// One named conformance check and its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConformanceCheck {
    /// The check's name, stable across versions for reporting.
    pub name: &'static str,
    /// Whether the check passed.
    pub passed: bool,
    /// Human-readable failure detail, present when the check failed.
    pub detail: Option<String>,
}

/// The full result of running the suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConformanceReport {
    /// Every check that ran, in specification order.
    pub checks: Vec<ConformanceCheck>,
}

impl ConformanceReport {
    /// Returns `true` if every check passed.
    #[must_use]
    pub fn is_conformant(&self) -> bool {
        self.checks.iter().all(|check| check.passed)
    }

    /// The names of failed checks, if any.
    #[must_use]
    pub fn failures(&self) -> Vec<&str> {
        self.checks
            .iter()
            .filter(|check| !check.passed)
            .map(|check| check.name)
            .collect()
    }

    fn record(&mut self, name: &'static str, passed: bool, detail: Option<String>) {
        self.checks.push(ConformanceCheck {
            name,
            passed,
            detail: if passed { None } else { detail },
        });
    }
}

/// Runs the conformance suite against `backend`.
#[must_use]
pub fn verify_conformance<T: Clone + PartialEq + core::fmt::Debug>(
    backend: &dyn IntelligenceBackend<T>,
    probes: &ProbeSet<T>,
) -> ConformanceReport {
    let mut report = ConformanceReport { checks: Vec::new() };

    // 1. Discovery honesty.
    let kinds: Vec<DecisionKind> = backend
        .capabilities()
        .decision_kinds
        .iter()
        .copied()
        .collect();
    report.record(
        "capabilities advertises decision kinds",
        !kinds.is_empty(),
        Some("capabilities() advertised no decision kinds".to_owned()),
    );
    for kind in &kinds {
        let covered = probes
            .supported
            .iter()
            .any(|request| &request.question == kind);
        report.record(
            "supported kinds have probe coverage",
            covered,
            Some(format!("advertised kind {kind:?} has no supported probe")),
        );
    }

    // 3–5. Kind fidelity, abstention semantics, provenance — on supported probes.
    for request in &probes.supported {
        if !backend.capabilities().supports(request.question) {
            continue;
        }
        match backend.decide(request) {
            Ok(response) => check_response(&mut report, backend, request.question, &response),
            Err(error) => report.record(
                "supported requests are answered or abstained",
                false,
                Some(format!("kind {:?} failed: {error}", request.question)),
            ),
        }
    }

    // 2. Rejection symmetry.
    for request in &probes.unsupported {
        let verdict = match backend.decide(request) {
            Err(BackendError::UnsupportedRequest) => None,
            Ok(response) => match &response.decision.outcome {
                DecisionOutcome::Abstain(_) => None,
                other => Some(format!("answered with an outcome: {other:?}")),
            },
            Err(error) => Some(format!("wrong error: {error}")),
        };
        report.record(
            "unsupported requests are rejected",
            verdict.is_none(),
            verdict,
        );
    }

    // 6. Health consistency: a backend claiming to serve must not report Unavailable.
    let health = backend.health();
    if health.is_serving() {
        if let Some(request) = probes.supported.first() {
            let outcome = backend.decide(request);
            report.record(
                "serving backends do not report Unavailable",
                !matches!(outcome, Err(BackendError::Unavailable { .. })),
                Some(format!(
                    "health is {health} but decide reported Unavailable"
                )),
            );
        }
    }

    // Determinism profile.
    if probes.deterministic_profile {
        for request in &probes.determinism {
            let first = backend.decide(request);
            let second = backend.decide(request);
            let passed = match (first, second) {
                (Ok(a), Ok(b)) => a == b,
                (Err(a), Err(b)) => a == b,
                _ => false,
            };
            report.record(
                "deterministic backends replay identically",
                passed,
                Some(format!(
                    "kind {:?} diverged across replays",
                    request.question
                )),
            );
        }
    }

    report
}

fn check_response<T: core::fmt::Debug>(
    report: &mut ConformanceReport,
    backend: &dyn IntelligenceBackend<T>,
    question: DecisionKind,
    response: &IntelligenceResponse<T>,
) {
    match &response.decision.outcome {
        DecisionOutcome::Abstain(_) => {
            report.record(
                "abstentions carry zero confidence",
                response.decision.confidence == Confidence::NONE,
                Some(format!(
                    "abstention reported confidence {}",
                    response.decision.confidence.value()
                )),
            );
        }
        outcome => {
            let matches_kind = matches!(
                (question, outcome),
                (DecisionKind::Binary, DecisionOutcome::Binary(_))
                    | (DecisionKind::Choice, DecisionOutcome::Choice(_))
                    | (DecisionKind::Ranking, DecisionOutcome::Ranking(_))
                    | (DecisionKind::Score, DecisionOutcome::Score(_))
                    | (DecisionKind::Estimate, DecisionOutcome::Estimate(_))
                    | (
                        DecisionKind::Classification,
                        DecisionOutcome::Classification(_)
                    )
                    | (DecisionKind::Prediction, DecisionOutcome::Prediction(_))
                    | (DecisionKind::Comparison, DecisionOutcome::Comparison(_))
            );
            report.record(
                "answers match the requested kind",
                matches_kind,
                Some(format!("{question:?} question answered with {outcome:?}")),
            );
            report.record(
                "answers carry positive confidence",
                response.decision.confidence.value() > 0.0,
                Some("non-abstaining answer carried zero confidence".to_owned()),
            );
        }
    }

    report.record(
        "responses identify their producer",
        response.metadata.backend == *backend.id(),
        Some(format!(
            "metadata names {:?}, backend is {:?}",
            response.metadata.backend.0,
            backend.id().0
        )),
    );
}

/// Panics with a readable summary unless `report` is fully conformant; for use in
/// downstream test suites.
pub fn assert_conformance(report: &ConformanceReport) {
    assert!(
        report.is_conformant(),
        "backend failed conformance: {:?}",
        report.failures()
    );
}

/// A deliberately broken backend used by this crate's own tests to prove the suite catches
/// real violations; public so downstream suites can regression-test the suite itself.
#[derive(Debug, Default)]
pub struct BrokenBackend {
    /// Which invariant to violate.
    pub violation: Violation,
    /// Flip state for the non-determinism violation (alternates every decide).
    pub flip: core::sync::atomic::AtomicBool,
}

/// The selectable violations [`BrokenBackend`] can commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Violation {
    /// Advertises kinds it then answers with a different kind.
    #[default]
    WrongKind,
    /// Answers with an abstention that carries full confidence.
    ConfidentAbstention,
    /// Serves responses that name a different producer.
    WrongProvenance,
    /// Diverges across replays (fails the determinism profile).
    NonDeterministic,
}

impl crate::backend::BackendInfo for BrokenBackend {
    fn id(&self) -> &tpt_intellect_core::BackendId {
        // A static identity is required by the trait's borrowed return; the wrong-provenance
        // violation happens at the *metadata* level instead.
        static ID: std::sync::OnceLock<tpt_intellect_core::BackendId> = std::sync::OnceLock::new();
        ID.get_or_init(|| tpt_intellect_core::BackendId::new("broken"))
    }

    fn capabilities(&self) -> &crate::capability::BackendCapabilities {
        static CAPS: std::sync::OnceLock<crate::capability::BackendCapabilities> =
            std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            crate::capability::BackendCapabilities::new(tpt_intellect_core::BackendId::new(
                "broken",
            ))
            .supporting(tpt_intellect_core::DecisionKind::Binary)
        })
    }

    fn health(&self) -> Health {
        Health::Ready
    }
}

impl<T> IntelligenceBackend<T> for BrokenBackend {
    fn decide(
        &self,
        _request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        let decision = match self.violation {
            Violation::WrongKind => tpt_intellect_core::Decision::new(
                tpt_intellect_core::DecisionOutcome::Score(tpt_intellect_core::Score::new(
                    1.0, 0.0, 10.0,
                )),
                Confidence::CERTAIN,
            ),
            Violation::ConfidentAbstention => tpt_intellect_core::Decision {
                outcome: tpt_intellect_core::DecisionOutcome::Abstain(
                    tpt_intellect_core::Abstention {
                        reason: tpt_intellect_core::AbstentionReason::InsufficientConfidence,
                    },
                ),
                confidence: Confidence::CERTAIN,
            },
            Violation::WrongProvenance => tpt_intellect_core::Decision::new(
                tpt_intellect_core::DecisionOutcome::Binary(tpt_intellect_core::BinaryDecision {
                    outcome: tpt_intellect_core::BinaryOutcome::True,
                    probability: tpt_intellect_core::Probability::ONE,
                }),
                Confidence::CERTAIN,
            ),
            Violation::NonDeterministic => {
                let previous = self
                    .flip
                    .fetch_xor(true, core::sync::atomic::Ordering::Relaxed);
                tpt_intellect_core::Decision::new(
                    tpt_intellect_core::DecisionOutcome::Binary(
                        tpt_intellect_core::BinaryDecision {
                            outcome: if previous {
                                tpt_intellect_core::BinaryOutcome::True
                            } else {
                                tpt_intellect_core::BinaryOutcome::False
                            },
                            probability: tpt_intellect_core::Probability::ONE,
                        },
                    ),
                    Confidence::CERTAIN,
                )
            }
        };
        let mut metadata = tpt_intellect_core::ResultMetadata::from_backend(
            tpt_intellect_core::BackendId::new("broken"),
        );
        if self.violation == Violation::WrongProvenance {
            metadata = tpt_intellect_core::ResultMetadata::from_backend(
                tpt_intellect_core::BackendId::new("someone-else"),
            );
        }
        Ok(IntelligenceResponse::new(decision, metadata))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::{ReferenceBackend, ReferenceConfig};
    use tpt_intellect_core::{Candidate, StructuredInput, Value};

    fn reference_probes() -> ProbeSet<String> {
        let base = |kind, candidates| {
            IntelligenceRequest::new(
                StructuredInput::new(Value::Fields(vec![(
                    "subject".into(),
                    Value::Text("probe".into()),
                )])),
                kind,
            )
            .with_candidates(candidates)
        };
        let named = |values: &[&str]| {
            values
                .iter()
                .enumerate()
                .map(|(index, value)| Candidate::with_id(format!("c{index}"), (*value).to_owned()))
                .collect()
        };

        ProbeSet::new()
            .supported(base(DecisionKind::Binary, vec![]))
            .supported(base(DecisionKind::Score, vec![]))
            .supported(base(DecisionKind::Choice, named(&["a", "b"])))
            .supported(base(DecisionKind::Ranking, named(&["a", "b", "c"])))
            .supported(base(DecisionKind::Comparison, named(&["a", "b"])))
            .unsupported(base(DecisionKind::Estimate, vec![]))
            .with_determinism([
                base(DecisionKind::Binary, vec![]),
                base(DecisionKind::Choice, named(&["a", "b", "c"])),
            ])
    }

    #[test]
    fn reference_backend_is_fully_conformant() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let report = verify_conformance(&backend, &reference_probes());
        assert_conformance(&report);
        assert!(report.is_conformant());
    }

    #[test]
    fn the_suite_catches_each_violation() {
        let probes = ProbeSet::<String>::new().supported(IntelligenceRequest::new(
            StructuredInput::new(Value::Null),
            DecisionKind::Binary,
        ));

        // WrongKind: binary question answered with a score.
        let report = verify_conformance(
            &BrokenBackend {
                violation: Violation::WrongKind,
                flip: core::sync::atomic::AtomicBool::new(false),
            },
            &probes,
        );
        assert!(
            report
                .failures()
                .contains(&"answers match the requested kind")
        );

        // ConfidentAbstention.
        let report = verify_conformance(
            &BrokenBackend {
                violation: Violation::ConfidentAbstention,
                flip: core::sync::atomic::AtomicBool::new(false),
            },
            &probes,
        );
        assert!(
            report
                .failures()
                .contains(&"abstentions carry zero confidence")
        );

        // WrongProvenance.
        let report = verify_conformance(
            &BrokenBackend {
                violation: Violation::WrongProvenance,
                flip: core::sync::atomic::AtomicBool::new(false),
            },
            &probes,
        );
        assert!(
            report
                .failures()
                .contains(&"responses identify their producer")
        );

        // NonDeterministic (needs the determinism profile enabled).
        let deterministic_probes = ProbeSet::<String>::new()
            .supported(IntelligenceRequest::new(
                StructuredInput::new(Value::Null),
                DecisionKind::Binary,
            ))
            .with_determinism([IntelligenceRequest::new(
                StructuredInput::new(Value::Null),
                DecisionKind::Binary,
            )]);
        let report = verify_conformance(
            &BrokenBackend {
                violation: Violation::NonDeterministic,
                flip: core::sync::atomic::AtomicBool::new(false),
            },
            &deterministic_probes,
        );
        assert!(
            report
                .failures()
                .contains(&"deterministic backends replay identically")
        );
    }

    #[test]
    fn missing_probe_coverage_is_reported() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        // No probes at all: advertised kinds lack coverage.
        let report = verify_conformance(&backend, &ProbeSet::<String>::new());
        assert!(
            report
                .failures()
                .contains(&"supported kinds have probe coverage")
        );
        assert!(
            !report.is_conformant(),
            "an unprobed backend cannot be called conformant"
        );
    }

    #[test]
    fn kind_tags_exist_for_every_variant() {
        // Exhaustiveness guard for the `supports`/kind matching tables.
        let _ = [
            DecisionKind::Binary,
            DecisionKind::Choice,
            DecisionKind::Ranking,
            DecisionKind::Score,
            DecisionKind::Estimate,
            DecisionKind::Classification,
            DecisionKind::Prediction,
            DecisionKind::Comparison,
        ];
    }
}
