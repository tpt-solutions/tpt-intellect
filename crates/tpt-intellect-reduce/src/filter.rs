//! The candidate filtering interface and the built-in deterministic filters (todo.md
//! Phase 6).
//!
//! ## Determinism contract
//!
//! A *deterministic* filter is a pure function of the candidate: the same candidate is kept
//! or dropped identically on every evaluation, with no randomness, no shared mutable state
//! and no dependence on iteration order. All built-in filters here are deterministic in that
//! sense, and every filter applied to a [`CandidateSet`](crate::CandidateSet) is recorded in
//! its provenance regardless of implementation — so a non-deterministic filter is visible in
//! the set's history even though the type system cannot forbid one.

use std::collections::BTreeSet;

use tpt_intellect_core::Candidate;

/// Decides which candidates survive a reduction stage.
pub trait CandidateFilter<T> {
    /// The filter's name, recorded in the set's provenance.
    fn name(&self) -> &str;

    /// Returns `true` if the candidate survives.
    fn keeps(&self, candidate: &Candidate<T>) -> bool;
}

/// Wraps any `Candidate -> bool` closure as a named, chainable filter.
#[derive(Debug, Clone)]
pub struct PredicateFilter<T, F> {
    name: String,
    predicate: F,
    _candidate: std::marker::PhantomData<fn(&T)>,
}

impl<T, F> PredicateFilter<T, F>
where
    F: Fn(&Candidate<T>) -> bool,
{
    /// Constructs a named filter from a predicate.
    #[must_use]
    pub fn new(name: impl Into<String>, predicate: F) -> Self {
        Self {
            name: name.into(),
            predicate,
            _candidate: std::marker::PhantomData,
        }
    }
}

impl<T, F> CandidateFilter<T> for PredicateFilter<T, F>
where
    F: Fn(&Candidate<T>) -> bool,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn keeps(&self, candidate: &Candidate<T>) -> bool {
        (self.predicate)(candidate)
    }
}

/// Keeps only candidates whose id appears in the allow-list. Candidates without an id are
/// dropped: they cannot be addressed by the allow-list.
#[derive(Debug, Clone)]
pub struct IdFilter {
    allowed: BTreeSet<String>,
}

impl IdFilter {
    /// Constructs an allow-list filter from the given ids.
    #[must_use]
    pub fn allow(allowed: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowed: allowed.into_iter().map(Into::into).collect(),
        }
    }

    /// The ids this filter keeps.
    #[must_use]
    pub fn allowed(&self) -> &BTreeSet<String> {
        &self.allowed
    }
}

impl<T> CandidateFilter<T> for IdFilter {
    fn name(&self) -> &str {
        "id_allowlist"
    }

    fn keeps(&self, candidate: &Candidate<T>) -> bool {
        candidate
            .id
            .as_deref()
            .is_some_and(|id| self.allowed.contains(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidates() -> Vec<Candidate<String>> {
        vec![
            Candidate::with_id("a", "alice".to_owned()),
            Candidate::with_id("b", "bob".to_owned()),
            Candidate::new("no-id".to_owned()),
        ]
    }

    #[test]
    fn predicate_filters_keep_by_predicate() {
        let starts_with_a =
            PredicateFilter::new("starts_with_a", |candidate: &Candidate<String>| {
                candidate.value.starts_with('a')
            });
        let all = candidates();
        let kept: Vec<_> = all
            .iter()
            .filter(|candidate| starts_with_a.keeps(candidate))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].value, "alice");
        assert_eq!(starts_with_a.name(), "starts_with_a");
    }

    #[test]
    fn id_filter_keeps_only_listed_ids() {
        let filter = IdFilter::allow(["a", "c"]);
        let all = candidates();
        let kept: Vec<_> = all
            .iter()
            .filter(|candidate| filter.keeps(candidate))
            .map(|candidate| candidate.value.clone())
            .collect();
        assert_eq!(
            kept,
            ["alice"],
            "id-less candidates cannot match an allow-list"
        );
    }
}
