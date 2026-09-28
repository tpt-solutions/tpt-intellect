//! The typed decision model (spec §6, §7, §19).
//!
//! `Decision<T>` is the canonical typed result of an intelligence primitive: a
//! [`DecisionOutcome`] paired with the backend's [`Confidence`] in that outcome. Abstention is
//! represented as an ordinary [`DecisionOutcome`] variant rather than as an error, so that
//! "the backend does not know" is always a value the caller can pattern-match on instead of a
//! failure they must handle out-of-band.

use crate::confidence::{Confidence, Probability};

/// The typed result of an intelligence primitive, together with the backend's confidence in it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Decision<T> {
    /// The decided outcome.
    pub outcome: DecisionOutcome<T>,
    /// The backend's confidence in `outcome`.
    pub confidence: Confidence,
}

impl<T> Decision<T> {
    /// Constructs a decision from an outcome and a confidence.
    #[must_use]
    pub fn new(outcome: DecisionOutcome<T>, confidence: Confidence) -> Self {
        Self {
            outcome,
            confidence,
        }
    }

    /// Constructs an abstaining decision. Confidence in an abstention is always [`Confidence::NONE`]:
    /// there is no result to be confident about.
    #[must_use]
    pub fn abstain(reason: AbstentionReason) -> Self {
        Self {
            outcome: DecisionOutcome::Abstain(Abstention { reason }),
            confidence: Confidence::NONE,
        }
    }

    /// Returns `true` if this decision is an abstention.
    #[must_use]
    pub fn is_abstention(&self) -> bool {
        matches!(self.outcome, DecisionOutcome::Abstain(_))
    }
}

/// The class of outcome produced by an intelligence primitive (spec §6).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum DecisionOutcome<T> {
    /// A binary decision: `YES`/`NO`, `TRUE`/`FALSE`, `ACCEPT`/`REJECT`, ...
    Binary(BinaryDecision),
    /// A choice among candidates.
    Choice(CategoricalChoice<T>),
    /// A ranking of candidates.
    Ranking(Ranking<T>),
    /// A numerical score.
    Score(Score),
    /// An estimate of a value.
    Estimate(Estimate<T>),
    /// A single- or multi-label classification.
    Classification(Classification<T>),
    /// A prediction of a future or unknown state.
    Prediction(Prediction<T>),
    /// A comparison between two alternatives.
    Comparison(Comparison<T>),
    /// Explicit insufficient-confidence abstention (spec §19).
    Abstain(Abstention),
}

/// A boolean-valued outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BinaryOutcome {
    /// `YES` / `TRUE` / `ACCEPT` / `SAFE`.
    True,
    /// `NO` / `FALSE` / `REJECT` / `UNSAFE`.
    False,
}

/// A binary decision: an outcome and the probability assigned to it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BinaryDecision {
    /// The chosen outcome.
    pub outcome: BinaryOutcome,
    /// The probability assigned to `outcome`.
    pub probability: Probability,
}

/// A choice of one candidate among `N`, with the probability distribution over all of them.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CategoricalChoice<T> {
    /// The selected candidate.
    pub chosen: T,
    /// The probability assigned to every candidate that was considered, `chosen` included.
    pub distribution: Vec<(T, Probability)>,
}

/// A ranking of candidates from most to least preferred.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Ranking<T> {
    /// Candidates in ranked order, most preferred first.
    pub order: Vec<T>,
}

/// A numerical score, together with the range it was drawn from.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Score {
    /// The score value.
    pub value: f64,
    /// The minimum value the scale can take.
    pub min: f64,
    /// The maximum value the scale can take.
    pub max: f64,
}

impl Score {
    /// Constructs a score, clamping `value` into `[min, max]`.
    #[must_use]
    pub fn new(value: f64, min: f64, max: f64) -> Self {
        Self {
            value: value.clamp(min, max),
            min,
            max,
        }
    }

    /// Returns the score normalised into `[0.0, 1.0]`.
    #[must_use]
    pub fn normalized(self) -> f64 {
        if (self.max - self.min).abs() < f64::EPSILON {
            0.0
        } else {
            (self.value - self.min) / (self.max - self.min)
        }
    }
}

/// An estimate of a value, with an optional symmetric margin of error.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Estimate<T> {
    /// The estimated value.
    pub value: T,
    /// The symmetric margin of error around `value`, in the same units, if known.
    pub margin: Option<f64>,
}

/// A single- or multi-label classification: every assigned category with its probability.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Classification<T> {
    /// Assigned categories with the probability of each.
    pub labels: Vec<(T, Probability)>,
}

/// A prediction of a future or otherwise unknown state, with an optional forecast horizon.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Prediction<T> {
    /// The predicted value.
    pub value: T,
    /// How far ahead the prediction looks, if applicable.
    pub horizon: Option<core::time::Duration>,
}

/// The outcome of comparing two alternatives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ComparisonOutcome {
    /// The left-hand alternative is preferred.
    Left,
    /// The right-hand alternative is preferred.
    Right,
    /// Neither alternative is preferred over the other.
    Equivalent,
}

/// A comparison between two alternatives.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Comparison<T> {
    /// The left-hand alternative.
    pub left: T,
    /// The right-hand alternative.
    pub right: T,
    /// Which alternative, if any, is preferred.
    pub outcome: ComparisonOutcome,
}

/// Why a backend abstained rather than returning a result (spec §19).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum AbstentionReason {
    /// The backend produced a result but it did not meet the requested confidence.
    InsufficientConfidence,
    /// The backend did not have enough information to answer at all.
    InsufficientInformation,
    /// The request describes an operation the backend does not support.
    UnsupportedRequest,
    /// The backend failed during execution.
    BackendFailure,
    /// A reason not covered by the other variants.
    Other(String),
}

/// An explicit abstention: a valid result meaning "insufficient confidence to decide"
/// (spec §19), never an error disguised as a prediction.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Abstention {
    /// Why the backend abstained.
    pub reason: AbstentionReason,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abstain_carries_no_confidence() {
        let decision: Decision<()> = Decision::abstain(AbstentionReason::InsufficientInformation);
        assert!(decision.is_abstention());
        assert_eq!(decision.confidence, Confidence::NONE);
    }

    #[test]
    fn non_abstaining_decision_is_not_abstention() {
        let decision: Decision<()> = Decision::new(
            DecisionOutcome::Binary(BinaryDecision {
                outcome: BinaryOutcome::True,
                probability: Probability::ONE,
            }),
            Confidence::CERTAIN,
        );
        assert!(!decision.is_abstention());
    }

    #[test]
    fn score_clamps_and_normalizes() {
        let s = Score::new(15.0, 0.0, 10.0);
        assert_eq!(s.value, 10.0);
        assert!((s.normalized() - 1.0).abs() < f64::EPSILON);
    }

    proptest::proptest! {
        #[test]
        fn score_normalized_stays_in_unit_interval(value in -1000.0f64..1000.0, min in -1000.0f64..0.0, max in 0.1f64..1000.0) {
            let s = Score::new(value, min, max);
            let n = s.normalized();
            proptest::prop_assert!((0.0..=1.0).contains(&n));
        }
    }
}
