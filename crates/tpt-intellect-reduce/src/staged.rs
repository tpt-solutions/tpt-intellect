//! Staged candidate reduction: a chainable builder over [`CandidateSet`] reductions
//! (todo.md Phase 6, "staged candidate reduction").
//!
//! This is the spec's funnel as code: a wide candidate set flows through deterministic
//! filters, a top-K cut, and a constraint cap — each stage recorded in the set's provenance —
//! before the survivors become the candidate list of the request a backend actually answers.
//!
//! ```
//! use tpt_intellect_core::{Candidate, RequestConstraints};
//! use tpt_intellect_reduce::{
//!     CandidateSet, FunctionScorer, IdFilter, ScoreRanker, StagedReduction,
//! };
//!
//! let set = CandidateSet::from_candidates(vec![
//!     Candidate::with_id("a", "alice".to_owned()),
//!     Candidate::with_id("b", "bob".to_owned()),
//!     Candidate::with_id("c", "carol".to_owned()),
//! ]);
//! let ranker = ScoreRanker::new(FunctionScorer::new("name-length", |candidate: &Candidate<String>| {
//!     -(candidate.value.len() as f64)
//! }));
//!
//! let reduced = StagedReduction::new(set)
//!     .filtered(&IdFilter::allow(["a", "b", "c"]))
//!     .top_k(&ranker, 2)
//!     .finish();
//!
//! assert_eq!(reduced.len(), 2);
//! assert_eq!(reduced.stages().len(), 2, "every stage is in the provenance");
//! assert_eq!(reduced.candidates()[0].value, "bob");
//! ```

use tpt_intellect_core::RequestConstraints;

use crate::filter::CandidateFilter;
use crate::rank::CandidateRanker;
use crate::set::CandidateSet;

/// A chainable sequence of reductions applied to one [`CandidateSet`].
///
/// Each step mutates the set and records its provenance stage; [`StagedReduction::finish`]
/// hands back the reduced set. The builder is a convenience over the set's own methods —
/// both forms record identical stages.
#[derive(Debug, Clone)]
pub struct StagedReduction<T> {
    set: CandidateSet<T>,
}

impl<T> StagedReduction<T> {
    /// Starts a staged reduction over `set`.
    #[must_use]
    pub fn new(set: CandidateSet<T>) -> Self {
        Self { set }
    }

    /// Applies a filter stage.
    #[must_use]
    pub fn filtered<F: CandidateFilter<T>>(mut self, filter: &F) -> Self {
        self.set.retain(filter);
        self
    }

    /// Applies a ranking stage (reorders without dropping).
    #[must_use]
    pub fn ranked<R: CandidateRanker<T>>(mut self, ranker: &R) -> Self {
        self.set.ranked(ranker);
        self
    }

    /// Applies a top-K stage.
    #[must_use]
    pub fn top_k<R: CandidateRanker<T>>(mut self, ranker: &R, k: usize) -> Self {
        self.set.top_k(ranker, k);
        self
    }

    /// Applies a constraint-cap stage for `constraints.max_candidates`.
    #[must_use]
    pub fn capped_by<R: CandidateRanker<T>>(
        mut self,
        ranker: &R,
        constraints: &RequestConstraints,
    ) -> Self {
        self.set.capped_by_constraints(ranker, constraints);
        self
    }

    /// Finishes the staged reduction, returning the reduced set.
    #[must_use]
    pub fn finish(self) -> CandidateSet<T> {
        self.set
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::IdFilter;
    use crate::rank::{FunctionScorer, ScoreRanker};
    use tpt_intellect_core::{Candidate, RequestConstraints};

    #[test]
    fn stages_compose_and_record_everything() {
        let set = CandidateSet::from_candidates(
            (0..10)
                .map(|index| Candidate::with_id(format!("c{index}"), index))
                .collect::<Vec<_>>(),
        );
        let ranker = ScoreRanker::new(FunctionScorer::new(
            "prefer-high",
            |candidate: &Candidate<u32>| f64::from(candidate.value),
        ));
        let constraints = RequestConstraints {
            max_candidates: Some(3),
            ..RequestConstraints::default()
        };

        let reduced = StagedReduction::new(set)
            .filtered(&IdFilter::allow((0..10).map(|index| format!("c{index}"))))
            .top_k(&ranker, 5)
            .capped_by(&ranker, &constraints)
            .finish();

        assert_eq!(reduced.len(), 3);
        assert_eq!(reduced.original_count(), 10);
        assert_eq!(reduced.stages().len(), 3);
        let operations: Vec<&str> = reduced
            .stages()
            .iter()
            .map(|stage| stage.operation())
            .collect();
        assert_eq!(operations[0], "filter:id_allowlist");
        assert_eq!(operations[1], "top_k(5):prefer-high");
        assert_eq!(operations[2], "constraint(max_candidates=3)");
        // Top-K of prefer-high kept 9..=5; the cap keeps 9..=7.
        let values: Vec<u32> = reduced.values().copied().collect();
        assert_eq!(values, [9, 8, 7]);
    }

    #[test]
    fn caps_within_bound_record_a_no_op_stage() {
        let set = CandidateSet::from_candidates(vec![Candidate::new(1), Candidate::new(2)]);
        let ranker = ScoreRanker::new(FunctionScorer::new("const", |_: &Candidate<i32>| 1.0));
        let constraints = RequestConstraints {
            max_candidates: Some(8),
            ..RequestConstraints::default()
        };
        let reduced = StagedReduction::new(set)
            .capped_by(&ranker, &constraints)
            .finish();
        assert_eq!(reduced.len(), 2);
        assert_eq!(reduced.stages().len(), 1);
        assert_eq!(
            reduced.stages()[0].operation(),
            "constraint(max_candidates=8, within bound)"
        );
    }
}
