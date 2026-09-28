//! IR validation (todo.md Phase 13, "implement IR validation").
//!
//! Validation is structural and cheap — no backends are consulted. A pipeline that
//! validates is *well-formed*: steps have unique ids, state dependencies are satisfiable,
//! candidate counts agree with question kinds, and every threshold is in range. Whether the
//! pipeline is *satisfiable* (a backend exists for every requirement) is a runtime question
//! for the executor's resolver.

use tpt_intellect_core::DecisionKind;

use crate::ir::{IrPipeline, IrStep};

/// A validation issue: the step it concerns (by id, or `"<pipeline>"`) and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    /// The step id concerned, or `"<pipeline>"` for pipeline-level issues.
    pub step: String,
    /// The issue itself.
    pub message: String,
}

impl ValidationIssue {
    fn new(step: &str, message: impl Into<String>) -> Self {
        Self {
            step: step.to_owned(),
            message: message.into(),
        }
    }
}

/// The full validation result.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ValidationReport {
    /// Every issue found, in step order.
    pub issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    /// Returns `true` if no issues were found.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Candidate-count bounds per question kind: `(minimum, maximum)`. Binary, score, estimate
/// and prediction questions take no candidates in the IR; comparison takes exactly two; the
/// other candidate-ranging kinds take at least one.
fn candidate_bounds(question: DecisionKind) -> (usize, usize) {
    match question {
        DecisionKind::Comparison => (2, 2),
        DecisionKind::Choice | DecisionKind::Ranking | DecisionKind::Classification => {
            (1, usize::MAX)
        }
        _ => (0, 0),
    }
}

/// Validates a pipeline.
#[must_use]
pub fn validate(pipeline: &IrPipeline) -> ValidationReport {
    let mut report = ValidationReport::default();
    if pipeline.is_empty() {
        report
            .issues
            .push(ValidationIssue::new("<pipeline>", "pipeline has no steps"));
        return report;
    }

    let mut seen_ids: Vec<&str> = Vec::new();
    let mut has_decided = false;

    for step in &pipeline.steps {
        let id = step.id();
        if seen_ids.contains(&id) {
            report
                .issues
                .push(ValidationIssue::new(id, "duplicate step id"));
        }
        seen_ids.push(id);

        match step {
            IrStep::Decide {
                question,
                candidates,
                minimum_confidence,
                ..
            } => {
                has_decided = true;
                let (minimum, maximum) = candidate_bounds(*question);
                if candidates.len() < minimum {
                    report.issues.push(ValidationIssue::new(
                        id,
                        format!(
                            "{question:?} requires at least {minimum} candidate(s), got {}",
                            candidates.len()
                        ),
                    ));
                } else if candidates.len() > maximum {
                    report.issues.push(ValidationIssue::new(
                        id,
                        format!(
                            "{question:?} takes at most {maximum} candidate(s), got {}",
                            candidates.len()
                        ),
                    ));
                }
                if let Some(confidence) = minimum_confidence {
                    if !(0.0..=1.0).contains(confidence) {
                        report.issues.push(ValidationIssue::new(
                            id,
                            format!("minimum confidence {confidence} outside [0, 1]"),
                        ));
                    }
                }
            }
            IrStep::Reduce { keep, .. } => {
                if !has_decided {
                    report.issues.push(ValidationIssue::new(
                        id,
                        "reduce before any decide has nothing to rank against",
                    ));
                }
                if *keep == 0 {
                    report.issues.push(ValidationIssue::new(
                        id,
                        "reduce must keep at least 1 candidate",
                    ));
                }
            }
            IrStep::Gate {
                minimum_confidence, ..
            } => {
                if !has_decided {
                    report.issues.push(ValidationIssue::new(
                        id,
                        "gate before any decide has nothing to gate",
                    ));
                }
                if !(0.0..=1.0).contains(minimum_confidence) {
                    report.issues.push(ValidationIssue::new(
                        id,
                        format!("gate minimum {minimum_confidence} outside [0, 1]"),
                    ));
                }
            }
        }
    }
    report
}

/// Convenience: `validate(pipeline).is_valid()`.
#[must_use]
pub fn is_valid(pipeline: &IrPipeline) -> bool {
    validate(pipeline).is_valid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{
        BackendRequirement, IrCandidate, IrCandidateSet, IrConstraints, IrEvidence, IrStep,
    };

    fn decide(id: &str, question: DecisionKind, candidate_count: usize) -> IrStep {
        IrStep::Decide {
            id: id.to_owned(),
            question,
            input: crate::ir::IrInput::Null,
            candidates: IrCandidateSet {
                candidates: (0..candidate_count)
                    .map(|index| {
                        IrCandidate::with_id(format!("c{index}"), crate::ir::IrInput::Null)
                    })
                    .collect(),
            },
            evidence: IrEvidence::default(),
            constraints: IrConstraints::default(),
            requirement: BackendRequirement::supports(question),
            minimum_confidence: None,
        }
    }

    #[test]
    fn a_sane_pipeline_validates() {
        let pipeline = IrPipeline::new(
            "screen",
            vec![
                decide("d1", DecisionKind::Choice, 5),
                IrStep::Reduce {
                    id: "r1".to_owned(),
                    keep: 2,
                },
                decide("d2", DecisionKind::Choice, 5),
                IrStep::Gate {
                    id: "g1".to_owned(),
                    minimum_confidence: 0.9,
                },
            ],
        );
        assert!(is_valid(&pipeline));
    }

    #[test]
    fn structural_problems_are_reported() {
        let empty = IrPipeline::new("empty", vec![]);
        let report = validate(&empty);
        assert!(report.issues[0].message.contains("no steps"));

        let duplicated = IrPipeline::new(
            "dup",
            vec![
                decide("same", DecisionKind::Binary, 0),
                decide("same", DecisionKind::Binary, 0),
            ],
        );
        assert!(
            validate(&duplicated)
                .issues
                .iter()
                .any(|issue| issue.message.contains("duplicate"))
        );

        let orphan_reduce = IrPipeline::new(
            "orphan",
            vec![IrStep::Reduce {
                id: "r".to_owned(),
                keep: 2,
            }],
        );
        assert!(
            validate(&orphan_reduce)
                .issues
                .iter()
                .any(|issue| issue.message.contains("nothing to rank"))
        );

        let orphan_gate = IrPipeline::new(
            "orphan-gate",
            vec![IrStep::Gate {
                id: "g".to_owned(),
                minimum_confidence: 0.5,
            }],
        );
        assert!(
            validate(&orphan_gate)
                .issues
                .iter()
                .any(|issue| issue.message.contains("nothing to gate"))
        );
    }

    #[test]
    fn candidate_count_rules_follow_the_question_kind() {
        let binary_with_candidates =
            IrPipeline::new("bad-binary", vec![decide("d", DecisionKind::Binary, 2)]);
        assert!(
            !is_valid(&binary_with_candidates),
            "binary with candidates is flagged"
        );

        let one_sided_comparison = IrPipeline::new(
            "bad-comparison",
            vec![decide("d", DecisionKind::Comparison, 1)],
        );
        assert!(
            validate(&one_sided_comparison)
                .issues
                .iter()
                .any(|issue| issue.message.contains("at least 2"))
        );
    }

    #[test]
    fn ranges_are_validated() {
        let out_of_range = IrPipeline::new(
            "range",
            vec![
                decide("d", DecisionKind::Binary, 0),
                IrStep::Gate {
                    id: "g".to_owned(),
                    minimum_confidence: 1.5,
                },
            ],
        );
        assert!(
            validate(&out_of_range)
                .issues
                .iter()
                .any(|issue| issue.message.contains("outside [0, 1]"))
        );

        let keep_zero = IrPipeline::new(
            "zero",
            vec![
                decide("d", DecisionKind::Choice, 3),
                IrStep::Reduce {
                    id: "r".to_owned(),
                    keep: 0,
                },
            ],
        );
        assert!(
            validate(&keep_zero)
                .issues
                .iter()
                .any(|issue| issue.message.contains("at least 1"))
        );
    }
}
