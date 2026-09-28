//! IR optimisation (todo.md Phase 13, "investigate IR optimisation").
//!
//! ## What is implemented: a peephole pass
//!
//! [`optimize`] applies three local, provably-equivalent rewrites until fixpoint:
//!
//! 1. **No-op reduction removal** — a `Reduce` step whose `keep` is at least the candidate
//!    count of the decide step whose output it consumes keeps everything; it is deleted.
//! 2. **Trivial gate removal** — a `Gate` with a floor of 0.0 always passes; it is deleted.
//! 3. **Consecutive-reduction merging** — two adjacent `Reduce` steps collapse into one
//!    keeping the smaller count.
//!
//! Each rewrite is validated again afterwards; `optimize` returns the pipeline unchanged if
//! any rewrite would make it invalid.
//!
//! ## What is investigated but deliberately not implemented
//!
//! * **Prior-based reduction** — pruning candidates whose probability mass in a *previous*
//!   decision is negligible saves backend cost but changes results; it is a policy, not an
//!   equivalence, and belongs to the caller (the executor's `Reduce` already supports it at
//!   runtime).
//! * **Backend-selection hoisting** — choosing one backend for a whole pipeline requires
//!   intersection analysis of requirements; deferred until real deployments show the need.
//! * **Cache placement** — inserting cache lookups between steps interacts with
//!   `tpt-intellect-policy`'s `CachedCascade`; the pipeline form makes this a mechanical
//!   rewrite once demand exists.
//! * **DAG/branching plans** — branching invalidates the linear-execution fold and the
//!   peephole model; a planner, not an optimiser, would own it.

use crate::ir::{IrPipeline, IrStep};
use crate::validate;

/// Applies the peephole rewrites until fixpoint, returning the optimised pipeline.
///
/// The input pipeline is assumed valid (see [`crate::validate::validate()`]); the result is re-validated
/// and returned unchanged if a rewrite would break validity.
#[must_use]
pub fn optimize(pipeline: &IrPipeline) -> IrPipeline {
    let mut current = pipeline.clone();
    loop {
        let next = peephole(&current);
        if next == current {
            return current;
        }
        if !validate::is_valid(&next) {
            return current;
        }
        current = next;
    }
}

fn peephole(pipeline: &IrPipeline) -> IrPipeline {
    let mut steps: Vec<IrStep> = Vec::with_capacity(pipeline.steps.len());
    for step in pipeline.steps.clone() {
        // Trivial gate removal.
        if let IrStep::Gate {
            id,
            minimum_confidence,
        } = &step
        {
            if *minimum_confidence <= 0.0 {
                continue;
            }
            let _ = id;
        }

        // Consecutive-reduction merging.
        if let IrStep::Reduce {
            id: next_id,
            keep: next_keep,
        } = &step
        {
            if let Some(IrStep::Reduce {
                keep: previous_keep,
                ..
            }) = steps.last()
            {
                let merged_keep = (*previous_keep).min(*next_keep);
                let merged = IrStep::Reduce {
                    id: next_id.clone(),
                    keep: merged_keep,
                };
                steps.pop();
                steps.push(merged);
                continue;
            }
        }

        // No-op reduction removal: `keep` at or above the immediately preceding decide's
        // candidate count keeps everything.
        if let IrStep::Reduce { keep, .. } = &step {
            if let Some(IrStep::Decide { candidates, .. }) = steps.last() {
                if *keep >= candidates.candidates.len() {
                    continue;
                }
            }
        }

        steps.push(step);
    }
    IrPipeline {
        name: pipeline.name.clone(),
        steps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{BackendRequirement, IrCandidate, IrCandidateSet, IrConstraints, IrEvidence};
    use tpt_intellect_core::{DecisionKind, Value};

    fn decide(id: &str, candidate_count: usize) -> IrStep {
        IrStep::Decide {
            id: id.to_owned(),
            question: DecisionKind::Choice,
            input: Value::Null,
            candidates: IrCandidateSet {
                candidates: (0..candidate_count)
                    .map(|index| IrCandidate::with_id(format!("c{index}"), Value::Null))
                    .collect(),
            },
            evidence: IrEvidence::default(),
            constraints: IrConstraints::default(),
            requirement: BackendRequirement::supports(DecisionKind::Choice),
            minimum_confidence: None,
        }
    }

    #[test]
    fn no_op_reduction_is_removed() {
        let pipeline = IrPipeline::new(
            "p",
            vec![
                decide("d", 4),
                IrStep::Reduce {
                    id: "r".to_owned(),
                    keep: 4,
                },
            ],
        );
        let optimized = optimize(&pipeline);
        assert_eq!(optimized.len(), 1);
        assert_eq!(optimized.steps[0].id(), "d");
    }

    #[test]
    fn meaningful_reduction_survives() {
        let pipeline = IrPipeline::new(
            "p",
            vec![
                decide("d", 4),
                IrStep::Reduce {
                    id: "r".to_owned(),
                    keep: 2,
                },
            ],
        );
        assert_eq!(optimize(&pipeline).len(), 2);
    }

    #[test]
    fn trivial_gate_is_removed() {
        let pipeline = IrPipeline::new(
            "p",
            vec![
                decide("d", 4),
                IrStep::Gate {
                    id: "g".to_owned(),
                    minimum_confidence: 0.0,
                },
            ],
        );
        assert_eq!(optimize(&pipeline).len(), 1);
    }

    #[test]
    fn consecutive_reductions_merge_to_the_smaller_keep() {
        let pipeline = IrPipeline::new(
            "p",
            vec![
                decide("d", 8),
                IrStep::Reduce {
                    id: "r1".to_owned(),
                    keep: 6,
                },
                IrStep::Reduce {
                    id: "r2".to_owned(),
                    keep: 3,
                },
            ],
        );
        let optimized = optimize(&pipeline);
        assert_eq!(optimized.len(), 2);
        let IrStep::Reduce { keep, .. } = &optimized.steps[1] else {
            panic!("expected reduce");
        };
        assert_eq!(*keep, 3);
    }

    #[test]
    fn fixpoint_and_validity_are_preserved() {
        let pipeline = IrPipeline::new(
            "p",
            vec![
                decide("d", 4),
                IrStep::Reduce {
                    id: "r1".to_owned(),
                    keep: 4,
                },
                IrStep::Reduce {
                    id: "r2".to_owned(),
                    keep: 2,
                },
                IrStep::Gate {
                    id: "g".to_owned(),
                    minimum_confidence: 0.0,
                },
            ],
        );
        let optimized = optimize(&pipeline);
        assert!(crate::validate::is_valid(&optimized));
        assert_eq!(optimized, optimize(&optimized), "fixpoint reached");
        assert_eq!(optimized.len(), 2);
    }
}
