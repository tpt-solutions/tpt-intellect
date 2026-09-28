//! The candidate ranking interface, scorers, and the top-K / constraint-based reductions
//! (todo.md Phase 6).
//!
//! A [`CandidateRanker`] imposes a preferred order on candidates; a [`CandidateScorer`]
//! assigns each candidate a number. [`ScoreRanker`] turns the latter into the former (stable
//! descending sort with precomputed scores, so expensive scorers run once per candidate).
//! [`BackendScorer`] is the backend-driven scorer: it asks an `IntelligenceBackend` to score
//! each candidate, which is how a cheap model narrows a huge candidate set before an
//! expensive decision (the spec's specialist-model escalation story).
//!
//! All built-in rankers are deterministic: identical input slices rank identically, and
//! equal scores preserve input order (stable sort).

use tpt_intellect_backend::IntelligenceBackend;
use tpt_intellect_cache::{CanonicalCandidate, CanonicalValue};
use tpt_intellect_core::{DecisionKind, DecisionOutcome, IntelligenceRequest, StructuredInput};

use tpt_intellect_core::Candidate;

/// Orders candidates most-preferred first, in place.
///
/// Implementations must be deterministic and must not drop candidates — ranking only
/// reorders; reduction (top-K, constraint caps) is a separate, provenance-recorded step.
pub trait CandidateRanker<T> {
    /// The ranker's name, recorded in the set's provenance.
    fn name(&self) -> &str;

    /// Ranks `candidates` in place, most preferred first.
    fn rank(&self, candidates: &mut Vec<Candidate<T>>);
}

/// Assigns each candidate a score; higher is better.
///
/// Deterministic scorers are pure functions of the candidate. A score of
/// [`f64::NEG_INFINITY`] is the convention for "could not be scored" — such candidates lose
/// any top-K race deterministically.
pub trait CandidateScorer<T> {
    /// The scorer's name, recorded in the set's provenance (through [`ScoreRanker`]).
    fn name(&self) -> &str;

    /// The candidate's score; higher is better.
    fn score(&self, candidate: &Candidate<T>) -> f64;
}

/// Ranks candidates by descending [`CandidateScorer`] score.
///
/// Scores are computed once per candidate and the sort is stable, so candidates with equal
/// scores keep their input order.
#[derive(Debug, Clone)]
pub struct ScoreRanker<S> {
    scorer: S,
}

impl<S> ScoreRanker<S> {
    /// Wraps a scorer as a ranker.
    #[must_use]
    pub fn new(scorer: S) -> Self {
        Self { scorer }
    }
}

impl<T, S> CandidateRanker<T> for ScoreRanker<S>
where
    S: CandidateScorer<T>,
{
    fn name(&self) -> &str {
        self.scorer.name()
    }

    fn rank(&self, candidates: &mut Vec<Candidate<T>>) {
        // Decorate–sort–undecorate: one score computation per candidate, stable order for
        // ties.
        let mut scored: Vec<(f64, Candidate<T>)> = candidates
            .drain(..)
            .map(|candidate| (self.scorer.score(&candidate), candidate))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        candidates.extend(scored.into_iter().map(|(_, candidate)| candidate));
    }
}

/// Wraps any `Candidate -> f64` closure as a named scorer.
#[derive(Debug, Clone)]
pub struct FunctionScorer<T, F> {
    name: String,
    score: F,
    _candidate: std::marker::PhantomData<fn(&T)>,
}

impl<T, F> FunctionScorer<T, F>
where
    F: Fn(&Candidate<T>) -> f64,
{
    /// Constructs a named scorer from a scoring function.
    #[must_use]
    pub fn new(name: impl Into<String>, score: F) -> Self {
        Self {
            name: name.into(),
            score,
            _candidate: std::marker::PhantomData,
        }
    }
}

impl<T, F> CandidateScorer<T> for FunctionScorer<T, F>
where
    F: Fn(&Candidate<T>) -> f64,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn score(&self, candidate: &Candidate<T>) -> f64 {
        (self.score)(candidate)
    }
}

/// Backend-driven scoring: each candidate is scored by asking an
/// [`IntelligenceBackend`] a `Score`-kind question derived from the base request
/// (todo.md Phase 6, "backend-driven candidate reduction").
///
/// The scoring request is the base request with the candidate merged in as a
/// `"candidate"` field of the structured input (via [`CanonicalCandidate`], the
/// workspace's canonical `T → Value` conversion) and `question` set to
/// [`DecisionKind::Score`]. Backends answer with a normalised `[0.0, 1.0]` score
/// (`Score::normalized`); execution errors, abstentions and non-score outcomes score as
/// [`f64::NEG_INFINITY`] so they deterministically lose top-K races.
///
/// This is the cheap-model pass of the escalation story: score 10,000 candidates with a
/// local deterministic backend, keep the top 100, escalate only those.
pub struct BackendScorer<'a, T> {
    backend: &'a (dyn IntelligenceBackend<T> + 'a),
    base: &'a IntelligenceRequest<T>,
    _candidate: std::marker::PhantomData<fn(&T)>,
}

impl<T> core::fmt::Debug for BackendScorer<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BackendScorer")
            .field("backend", &self.backend.id().0)
            .finish_non_exhaustive()
    }
}

impl<'a, T> BackendScorer<'a, T> {
    /// Constructs a scorer over `backend`, using `base` as the request template.
    #[must_use]
    pub fn new(
        backend: &'a (dyn IntelligenceBackend<T> + 'a),
        base: &'a IntelligenceRequest<T>,
    ) -> Self {
        Self {
            backend,
            base,
            _candidate: std::marker::PhantomData,
        }
    }

    fn scoring_request(&self, candidate: &Candidate<T>) -> IntelligenceRequest<T>
    where
        T: CanonicalCandidate + Clone,
    {
        let mut request = self.base.clone();
        let candidate_value: CanonicalValue = candidate.value.canonical_form();
        let merged = match &request.input.value {
            tpt_intellect_core::Value::Fields(fields) => {
                let mut fields = fields.clone();
                fields.push(("candidate".to_owned(), candidate_value.to_value()));
                tpt_intellect_core::Value::Fields(fields)
            }
            other => tpt_intellect_core::Value::Fields(vec![
                ("input".to_owned(), other.clone()),
                ("candidate".to_owned(), candidate_value.to_value()),
            ]),
        };
        request.input = StructuredInput::new(merged);
        request.question = DecisionKind::Score;
        request.candidates = vec![Candidate {
            id: candidate.id.clone(),
            value: candidate.value.clone(),
        }];
        // The base request's confidence bar is about the final decision, not per-candidate
        // probes; scoring never abstains on its account.
        request.confidence = None;
        request
    }
}

impl<T> CandidateScorer<T> for BackendScorer<'_, T>
where
    T: CanonicalCandidate + Clone,
{
    fn name(&self) -> &str {
        "backend_score"
    }

    fn score(&self, candidate: &Candidate<T>) -> f64 {
        let request = self.scoring_request(candidate);
        match self.backend.decide(&request) {
            Ok(response) => match response.decision.outcome {
                DecisionOutcome::Score(score) => score.normalized(),
                _ => f64::NEG_INFINITY,
            },
            Err(_) => f64::NEG_INFINITY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_backend::{ReferenceBackend, ReferenceConfig};

    fn candidates() -> Vec<Candidate<u32>> {
        (0..5)
            .map(|index| Candidate::with_id(format!("c{index}"), index))
            .collect()
    }

    #[test]
    fn score_ranker_orders_descending_and_stably() {
        let ranker = ScoreRanker::new(FunctionScorer::new(
            "by_id",
            |candidate: &Candidate<u32>| {
                // Lower id = higher score, but ids 1 and 3 tie at zero.
                match candidate.value {
                    0 => 4.0,
                    1 => 0.0,
                    2 => 3.0,
                    3 => 0.0,
                    _ => 1.0,
                }
            },
        ));
        let mut candidates = candidates();
        ranker.rank(&mut candidates);
        let values: Vec<u32> = candidates.iter().map(|candidate| candidate.value).collect();
        assert_eq!(
            values,
            [0, 2, 4, 1, 3],
            "descending by score; tied 1 and 3 keep input order"
        );
    }

    #[test]
    fn ranker_never_drops_or_duplicates() {
        let ranker = ScoreRanker::new(FunctionScorer::new("constant", |_candidate| 0.5));
        let mut candidates = candidates();
        ranker.rank(&mut candidates);
        assert_eq!(candidates.len(), 5);
        let mut values: Vec<u32> = candidates.iter().map(|candidate| candidate.value).collect();
        values.sort_unstable();
        assert_eq!(values, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn backend_scorer_produces_deterministic_normalized_scores() {
        let backend = ReferenceBackend::new(ReferenceConfig::default());
        let base: IntelligenceRequest<u32> = IntelligenceRequest::new(
            StructuredInput::new(tpt_intellect_core::Value::Text("scoring".into())),
            DecisionKind::Score,
        );
        let scorer = BackendScorer::new(&backend, &base);

        let first = scorer.score(&Candidate::with_id("c1", 1u32));
        let second = scorer.score(&Candidate::with_id("c1", 1u32));
        assert_eq!(first, second, "deterministic backend, deterministic score");
        assert!(
            (0.0..=1.0).contains(&first),
            "normalized score, got {first}"
        );
        assert!(
            scorer.score(&Candidate::with_id("c2", 2u32)) != first || first == 0.0,
            "distinct candidates are not forced to the same score"
        );
    }
}
