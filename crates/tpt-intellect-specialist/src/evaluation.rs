//! Evaluation of distilled specialists against ground truth (todo.md Phase 10,
//! "evaluation requirements for distilled models").
//!
//! A specialist is deployable only if an evaluation set says so. [`evaluate`] runs a
//! backend over ground-truth cases and produces an [`EvaluationReport`] (accuracy,
//! abstention rate, errors, and the per-case confidence observations feeding the
//! `crate::calibration` checks); [`AcceptanceCriteria`] turns report plus calibration into
//! an explicit [`DeploymentDecision`] — the gate between "trained" and "deployed".

use tpt_intellect_backend::{BackendError, IntelligenceBackend};
use tpt_intellect_core::{Confidence, IntelligenceRequest};

use crate::calibration::{CalibrationReport, CalibrationRequirements, ObservedCase};

/// One ground-truth case: a request and the yes/no expectation for a binary decision.
///
/// Evaluation is defined over binary expectations because they are what acceptance gates
/// can state unambiguously; multiclass specialists are evaluated as one-vs-rest binary
/// cases by the tooling that produces the set.
#[derive(Debug, Clone)]
pub struct EvalCase<T> {
    /// The request to answer.
    pub request: IntelligenceRequest<T>,
    /// Whether the correct answer is the positive (`True`) outcome. Abstention is never
    /// "correct": a gate counts it separately.
    pub expected_true: bool,
    /// The confidence the specialist should report on an in-domain case; feeds
    /// calibration.
    pub expected_confidence: Confidence,
}

impl<T> EvalCase<T> {
    /// Constructs an evaluation case.
    #[must_use]
    pub fn new(
        request: IntelligenceRequest<T>,
        expected_true: bool,
        expected_confidence: Confidence,
    ) -> Self {
        Self {
            request,
            expected_true,
            expected_confidence,
        }
    }
}

/// An ordered set of ground-truth cases.
#[derive(Debug, Clone)]
pub struct EvaluationSet<T> {
    cases: Vec<EvalCase<T>>,
}

impl<T> Default for EvaluationSet<T> {
    fn default() -> Self {
        Self { cases: Vec::new() }
    }
}

impl<T> EvaluationSet<T> {
    /// Constructs an empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a case.
    pub fn push(&mut self, case: EvalCase<T>) {
        self.cases.push(case);
    }

    /// Builds a set from an iterator of cases.
    #[must_use]
    pub fn from_cases(cases: impl IntoIterator<Item = EvalCase<T>>) -> Self {
        Self {
            cases: cases.into_iter().collect(),
        }
    }

    /// The number of cases.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cases.len()
    }

    /// Returns `true` if the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cases.is_empty()
    }
}

/// The outcome of running a specialist over an evaluation set.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluationReport {
    /// The number of cases evaluated.
    pub cases: usize,
    /// Cases answered with the expected outcome.
    pub correct: usize,
    /// Cases the specialist abstained on (spec §19: counted, never scored as correct).
    pub abstentions: usize,
    /// Cases that failed (backend errors).
    pub errors: usize,
    /// `correct / (cases − errors)`; `None` when every case errored.
    pub accuracy: Option<f64>,
    /// `abstentions / cases`.
    pub abstention_rate: f64,
    /// The calibration observations gathered during the run.
    pub observations: Vec<ObservedCase>,
}

impl EvaluationReport {}

/// The smallest evaluation set a deployment gate should be run against (a gate on three
/// cases proves nothing); callers validate before calling [`evaluate`].
pub const MIN_EVALUATION_SET: usize = crate::metadata::MIN_CALIBRATION_CASES;

/// Runs `backend` over `set`, producing the evaluation report.
///
/// The set should hold at least [`MIN_EVALUATION_SET`] cases; callers can check
/// [`EvaluationSet::len`] themselves — the harness evaluates whatever it is given.
pub fn evaluate<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    set: &EvaluationSet<T>,
) -> Result<EvaluationReport, BackendError>
where
    T: Clone,
{
    let mut report = EvaluationReport {
        cases: set.len(),
        correct: 0,
        abstentions: 0,
        errors: 0,
        accuracy: None,
        abstention_rate: 0.0,
        observations: Vec::with_capacity(set.len()),
    };

    for case in &set.cases {
        match backend.decide(&case.request) {
            Ok(response) => {
                let outcome = match &response.decision.outcome {
                    tpt_intellect_core::DecisionOutcome::Binary(binary) => {
                        Some(binary.outcome == tpt_intellect_core::BinaryOutcome::True)
                    }
                    _ => None,
                };
                match outcome {
                    Some(answer) => {
                        if answer == case.expected_true {
                            report.correct += 1;
                        }
                        report.observations.push(ObservedCase::new(
                            response.decision.confidence,
                            answer == case.expected_true,
                        ));
                    }
                    None => {
                        // Abstentions (and any non-binary outcome, which makes no
                        // positive claim) are counted, never scored as correct.
                        report.abstentions += 1;
                    }
                }
            }
            Err(_) => report.errors += 1,
        }
    }
    let answered = report.cases - report.errors;
    report.accuracy = if answered > 0 {
        Some(report.correct as f64 / answered as f64)
    } else {
        None
    };
    report.abstention_rate = if report.cases > 0 {
        report.abstentions as f64 / report.cases as f64
    } else {
        0.0
    };
    Ok(report)
}

/// The deployment gate (todo.md Phase 10, "evaluation requirements").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptanceCriteria {
    /// The minimum acceptable observed accuracy.
    pub min_accuracy: f64,
    /// The maximum acceptable abstention rate.
    pub max_abstention_rate: f64,
    /// The calibration requirements applied to the run's observations.
    pub calibration: CalibrationRequirements,
}

impl Default for AcceptanceCriteria {
    fn default() -> Self {
        Self {
            min_accuracy: 0.90,
            max_abstention_rate: 0.10,
            calibration: CalibrationRequirements::default(),
        }
    }
}

/// The decision of the deployment gate.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DeploymentDecision {
    /// The specialist may be deployed.
    Approved,
    /// The specialist is held back; every failed requirement is listed.
    Rejected {
        /// Why deployment was refused.
        reasons: Vec<String>,
    },
}

impl AcceptanceCriteria {
    /// Constructs explicit criteria.
    #[must_use]
    pub fn new(
        min_accuracy: f64,
        max_abstention_rate: f64,
        calibration: CalibrationRequirements,
    ) -> Self {
        Self {
            min_accuracy,
            max_abstention_rate,
            calibration,
        }
    }

    /// Gates a specialist for deployment: evaluation report + calibration report +
    /// metadata declaration all have to agree.
    pub fn decide<T>(
        &self,
        backend: &(dyn IntelligenceBackend<T> + '_),
        metadata_declared_accuracy: f64,
        set: &EvaluationSet<T>,
    ) -> Result<DeploymentDecision, BackendError>
    where
        T: Clone,
    {
        let report = evaluate(backend, set)?;
        let calibration =
            CalibrationReport::compute(metadata_declared_accuracy, &report.observations);

        let mut reasons = Vec::new();
        match report.accuracy {
            Some(accuracy) if accuracy < self.min_accuracy => reasons.push(format!(
                "accuracy {accuracy:.3} below the required {:.3}",
                self.min_accuracy
            )),
            None => reasons.push("no case was answered".to_owned()),
            _ => {}
        }
        if report.abstention_rate > self.max_abstention_rate {
            reasons.push(format!(
                "abstention rate {:.3} above the tolerated {:.3}",
                report.abstention_rate, self.max_abstention_rate
            ));
        }
        if report.errors > 0 {
            reasons.push(format!("{} case(s) errored", report.errors));
        }
        if !self.calibration.satisfied_by(&calibration) {
            reasons.push(format!(
                "calibration out of tolerance (declared error {:.3}, ECE {:.3})",
                calibration.declared_error, calibration.expected_calibration_error
            ));
        }
        if reasons.is_empty() {
            Ok(DeploymentDecision::Approved)
        } else {
            Ok(DeploymentDecision::Rejected { reasons })
        }
    }
}
