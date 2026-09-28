//! The `CandidateSet` and its reduction provenance (todo.md Phase 6).

use tpt_intellect_core::{Candidate, RequestConstraints};

use crate::filter::CandidateFilter;
use crate::rank::CandidateRanker;

/// One recorded reduction operation: what ran, and what it did to the set's size.
///
/// Stages are the set's provenance: together with [`CandidateSet::original_count`] and the
/// surviving candidates' preserved ids, they let an application reconstruct exactly how the
/// candidate set that reached a backend was narrowed from the one it started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReductionStage {
    operation: String,
    before: usize,
    after: usize,
}

impl ReductionStage {
    /// The operation's name (filter or ranker name, or a reduction description).
    #[must_use]
    pub fn operation(&self) -> &str {
        &self.operation
    }

    /// The number of candidates before the operation ran.
    #[must_use]
    pub fn before(&self) -> usize {
        self.before
    }

    /// The number of candidates after the operation ran.
    #[must_use]
    pub fn after(&self) -> usize {
        self.after
    }
}

/// An ordered, reduction-tracking set of candidates (todo.md Phase 6, "candidate provenance").
///
/// The set starts as the full candidate list of a request and is narrowed in place by
/// filters, rankings and bounds (see the `filter`/`rank` modules). Every operation appends a
/// [`ReductionStage`]; candidates keep their [`Candidate::id`] throughout, so whatever
/// survives can always be mapped back to application-side records.
///
/// Order is significant: it is the caller's preferred order until a ranker reorders it, and
/// deterministic reductions preserve relative order within equal treatment.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateSet<T> {
    candidates: Vec<Candidate<T>>,
    original_count: usize,
    stages: Vec<ReductionStage>,
}

impl<T> CandidateSet<T> {
    /// Constructs a set from candidates, in the given order.
    #[must_use]
    pub fn from_candidates(candidates: Vec<Candidate<T>>) -> Self {
        let original_count = candidates.len();
        Self {
            candidates,
            original_count,
            stages: Vec::new(),
        }
    }

    /// Constructs a set from bare values, without ids.
    #[must_use]
    pub fn from_values(values: impl IntoIterator<Item = T>) -> Self {
        Self::from_candidates(values.into_iter().map(Candidate::new).collect())
    }

    /// The number of candidates currently in the set.
    #[must_use]
    pub fn len(&self) -> usize {
        self.candidates.len()
    }

    /// Returns `true` if the set holds no candidates.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    /// The number of candidates the set started with.
    #[must_use]
    pub fn original_count(&self) -> usize {
        self.original_count
    }

    /// The recorded reduction operations, in application order.
    #[must_use]
    pub fn stages(&self) -> &[ReductionStage] {
        &self.stages
    }

    /// Survivors divided by the original count, in `[0.0, 1.0]`; `None` for a set that
    /// started empty.
    #[must_use]
    pub fn reduction_ratio(&self) -> Option<f64> {
        if self.original_count == 0 {
            None
        } else {
            Some(self.candidates.len() as f64 / self.original_count as f64)
        }
    }

    /// The surviving candidates, in current order.
    #[must_use]
    pub fn candidates(&self) -> &[Candidate<T>] {
        &self.candidates
    }

    /// Consumes the set, returning the surviving candidates in current order.
    #[must_use]
    pub fn into_candidates(self) -> Vec<Candidate<T>> {
        self.candidates
    }

    /// The surviving values, in current order.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.candidates.iter().map(|candidate| &candidate.value)
    }

    /// The position of the candidate with `id`, if it survived all reductions so far.
    #[must_use]
    pub fn index_of_id(&self, id: &str) -> Option<usize> {
        self.candidates
            .iter()
            .position(|candidate| candidate.id.as_deref() == Some(id))
    }

    pub(crate) fn record(&mut self, operation: String, after: usize) {
        let before = self
            .stages
            .last()
            .map_or(self.original_count, ReductionStage::after);
        self.stages.push(ReductionStage {
            operation,
            before,
            after,
        });
    }

    /// Keeps only the candidates the filter accepts, recording a provenance stage.
    ///
    /// The filter must satisfy the determinism contract in [`crate::filter`]; the stage is
    /// recorded either way.
    pub fn retain<F: CandidateFilter<T>>(&mut self, filter: &F) -> &mut Self {
        self.candidates.retain(|candidate| filter.keeps(candidate));
        let operation = format!("filter:{}", filter.name());
        self.record(operation, self.candidates.len());
        self
    }

    /// Reorders the candidates most-preferred first, recording a provenance stage.
    pub fn ranked<R: CandidateRanker<T>>(&mut self, ranker: &R) -> &mut Self {
        ranker.rank(&mut self.candidates);
        let operation = format!("rank:{}", ranker.name());
        self.record(operation, self.candidates.len());
        self
    }

    /// Ranks the candidates with `ranker` and keeps the `k` most preferred (todo.md Phase 6,
    /// "top-K reduction"), recording a provenance stage.
    ///
    /// `k` of zero leaves an empty set; `k` at or above [`CandidateSet::len`] only ranks.
    pub fn top_k<R: CandidateRanker<T>>(&mut self, ranker: &R, k: usize) -> &mut Self {
        ranker.rank(&mut self.candidates);
        self.candidates.truncate(k);
        let operation = format!("top_k({k}):{}", ranker.name());
        self.record(operation, self.candidates.len());
        self
    }

    /// Enforces `RequestConstraints::max_candidates` (todo.md Phase 6,
    /// "constraint-based reduction"): when the set exceeds the bound a request's backends
    /// may consider, it is ranked and cut to the bound. Without a bound the set is unchanged
    /// and a no-op stage is recorded, so the provenance always shows the constraint was
    /// checked.
    pub fn capped_by_constraints<R: CandidateRanker<T>>(
        &mut self,
        ranker: &R,
        constraints: &RequestConstraints,
    ) -> &mut Self {
        match constraints.max_candidates {
            Some(max) if self.candidates.len() > max => {
                self.top_k(ranker, max);
                let stage = self.stages.last_mut().expect("top_k recorded a stage");
                stage.operation = format!("constraint(max_candidates={max})");
            }
            Some(max) => self.record(
                format!("constraint(max_candidates={max}, within bound)"),
                self.candidates.len(),
            ),
            None => self.record(
                "constraint(no candidate bound)".to_owned(),
                self.candidates.len(),
            ),
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rank::{FunctionScorer, ScoreRanker};

    fn set() -> CandidateSet<String> {
        CandidateSet::from_candidates(vec![
            Candidate::with_id("a", "alice".to_owned()),
            Candidate::with_id("b", "bob".to_owned()),
            Candidate::with_id("c", "carol".to_owned()),
        ])
    }

    #[test]
    fn construction_records_original_count_without_stages() {
        let s = set();
        assert_eq!(s.len(), 3);
        assert_eq!(s.original_count(), 3);
        assert!(s.stages().is_empty());
        assert_eq!(s.reduction_ratio(), Some(1.0));
    }

    #[test]
    fn stage_lineage_accumulates_through_real_reductions() {
        use crate::filter::PredicateFilter;

        let mut s = set();
        let drop_b = PredicateFilter::new("drop-b", |candidate: &Candidate<String>| {
            candidate.value != "bob"
        });
        let ranker = ScoreRanker::new(FunctionScorer::new(
            "prefer-late",
            |candidate: &Candidate<String>| {
                if candidate.value == "carol" { 1.0 } else { 0.0 }
            },
        ));

        s.retain(&drop_b).top_k(&ranker, 1);
        let stages = s.stages();
        assert_eq!(stages.len(), 2);
        assert_eq!((stages[0].before(), stages[0].after()), (3, 2));
        assert_eq!((stages[1].before(), stages[1].after()), (2, 1));
        assert_eq!(stages[0].operation(), "filter:drop-b");
        assert_eq!(stages[1].operation(), "top_k(1):prefer-late");
        assert_eq!(s.len(), 1);
        assert_eq!(s.reduction_ratio(), Some(1.0 / 3.0));
        assert_eq!(s.candidates()[0].value, "carol");
    }

    #[test]
    fn ids_and_values_stay_addressable() {
        let s = set();
        assert_eq!(s.index_of_id("b"), Some(1));
        assert_eq!(s.index_of_id("missing"), None);
        assert_eq!(s.values().count(), 3);
        let values: Vec<&String> = s.values().collect();
        assert_eq!(values[2], "carol");
    }

    #[test]
    fn into_candidates_preserves_order() {
        let candidates = s_values();
        let set = CandidateSet::from_candidates(candidates);
        let restored = set.into_candidates();
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].value, 1);
        assert_eq!(restored[1].value, 2);
    }

    fn s_values() -> Vec<Candidate<i32>> {
        vec![Candidate::new(1), Candidate::new(2)]
    }

    #[test]
    fn empty_set_has_no_ratio() {
        let set: CandidateSet<String> = CandidateSet::from_candidates(Vec::new());
        assert!(set.is_empty());
        assert_eq!(set.reduction_ratio(), None);
    }

    proptest::proptest! {
        #[test]
        fn top_k_keeps_exactly_the_k_highest(
            scores in proptest::collection::vec(-100.0f64..100.0, 1..64),
            k in 0usize..64,
        ) {
            let candidate_scores = scores.clone();
            let ranker = ScoreRanker::new(FunctionScorer::new("from-list", move |candidate: &Candidate<i32>| {
                candidate_scores[usize::try_from(candidate.value).expect("values are indices")]
            }));
            let mut set = CandidateSet::from_candidates(
                (0..scores.len()).map(|index| Candidate::new(index as i32)).collect(),
            );
            set.top_k(&ranker, k);

            let mut expected: Vec<(i32, f64)> =
                scores.iter().enumerate().map(|(index, score)| (index as i32, *score)).collect();
            // Same stable comparator as the ranker, so ties resolve identically.
            expected.sort_by(|a, b| b.1.total_cmp(&a.1));
            expected.truncate(k);
            let expected_values: Vec<i32> = expected.into_iter().map(|(value, _)| value).collect();
            let got: Vec<i32> = set.values().copied().collect();
            proptest::prop_assert_eq!(got, expected_values);
        }
    }
}
