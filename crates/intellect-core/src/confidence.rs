//! Confidence and probability primitives.
//!
//! `tpt-intellect` is designed to consume and produce [`tpt-axiom`](https://github.com/tpt-solutions/tpt-axiom)
//! uncertainty types (`Fuzzy<T>`, `Distribution<T>`) rather than inventing a competing
//! probability type system (see spec §23). As of this writing `axiom-core` is itself an
//! unpublished skeleton crate, so [`Confidence`] and [`Probability`] here are a minimal,
//! dependency-free stand-in that mirror the shape Axiom integration will take: a bounded
//! `[0.0, 1.0]` scalar. When `axiom-core` stabilises, these types are the seam where a
//! `From<axiom_core::Fuzzy<f64>>` conversion (or an outright replacement) will land without
//! disturbing the rest of the request/response API.

use core::fmt;

/// A probability value constrained to the closed interval `[0.0, 1.0]`.
///
/// Construction is fallible: [`Probability::new`] rejects `NaN` and out-of-range values so
/// that every [`Probability`] in the system is a valid probability by construction.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Probability(f64);

/// The error returned when constructing a [`Probability`] from an out-of-range value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidProbability(pub f64);

impl fmt::Display for InvalidProbability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is not a valid probability in [0.0, 1.0]", self.0)
    }
}

impl core::error::Error for InvalidProbability {}

impl Probability {
    /// Certainty that the event does not occur.
    pub const ZERO: Probability = Probability(0.0);
    /// Certainty that the event occurs.
    pub const ONE: Probability = Probability(1.0);

    /// Constructs a [`Probability`], rejecting `NaN` and values outside `[0.0, 1.0]`.
    pub fn new(value: f64) -> Result<Self, InvalidProbability> {
        if value.is_finite() && (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidProbability(value))
        }
    }

    /// Constructs a [`Probability`] by clamping `value` into `[0.0, 1.0]`.
    ///
    /// `NaN` clamps to `0.0`.
    #[must_use]
    pub fn clamped(value: f64) -> Self {
        Self(if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, 1.0)
        })
    }

    /// Returns the underlying `f64` value.
    #[must_use]
    pub fn value(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for Probability {
    type Error = InvalidProbability;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Confidence that a [`crate::decision::Decision`] result is correct.
///
/// Distinct from [`Probability`] in intent, not representation: a probability describes the
/// likelihood assigned to an outcome, while confidence describes how much the backend trusts
/// its own result. The two are kept as separate types so request/response code cannot
/// accidentally conflate them (spec §20, calibration).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Confidence(Probability);

impl Confidence {
    /// No confidence in the result.
    pub const NONE: Confidence = Confidence(Probability::ZERO);
    /// Full confidence in the result.
    pub const CERTAIN: Confidence = Confidence(Probability::ONE);

    /// Constructs a [`Confidence`], rejecting `NaN` and values outside `[0.0, 1.0]`.
    pub fn new(value: f64) -> Result<Self, InvalidProbability> {
        Probability::new(value).map(Self)
    }

    /// Returns the underlying `f64` value.
    #[must_use]
    pub fn value(self) -> f64 {
        self.0.value()
    }

    /// Returns `true` if this confidence meets or exceeds `threshold`.
    #[must_use]
    pub fn meets(self, threshold: Confidence) -> bool {
        self.0 >= threshold.0
    }
}

impl TryFrom<f64> for Confidence {
    type Error = InvalidProbability;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// A requirement placed on the confidence of a returned [`crate::decision::Decision`].
///
/// Backends that cannot meet the requirement should abstain (spec §19) rather than return a
/// result below the caller's stated bar.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConfidenceRequirement {
    /// The minimum acceptable confidence.
    pub minimum: Confidence,
}

impl ConfidenceRequirement {
    /// Constructs a requirement with the given minimum confidence.
    #[must_use]
    pub fn at_least(minimum: Confidence) -> Self {
        Self { minimum }
    }

    /// Returns `true` if `confidence` satisfies this requirement.
    #[must_use]
    pub fn is_satisfied_by(self, confidence: Confidence) -> bool {
        confidence.meets(self.minimum)
    }
}

/// The realised `tpt-axiom` seam (todo.md Phase 1/17; spec §23).
///
/// A [`tpt_axiom_core::Fuzzy<f64>`] carries a measured quantity — a mean plus variance
/// with first-order error propagation. When that mean is a trust score or outcome
/// likelihood in `[0.0, 1.0]`, it converts into this crate's validated types; the
/// one-sigma spread stays available on the `Fuzzy` for callers who want the uncertainty
/// band alongside the point value.
#[cfg(feature = "axiom")]
pub mod axiom {
    use super::{Confidence, InvalidProbability, Probability};
    use tpt_axiom_core::Fuzzy;

    /// Converts a fuzzy quantity into a confidence: the mean is the trust value and must
    /// land in `[0.0, 1.0]`.
    ///
    /// # Errors
    /// [`InvalidProbability`] when the fuzzy mean is outside `[0.0, 1.0]` or non-finite.
    impl TryFrom<Fuzzy<f64>> for Confidence {
        type Error = InvalidProbability;

        fn try_from(fuzzy: Fuzzy<f64>) -> Result<Self, Self::Error> {
            Confidence::new(fuzzy.mean())
        }
    }

    /// Converts a fuzzy quantity into a probability: the mean is the likelihood and must
    /// land in `[0.0, 1.0]`.
    ///
    /// # Errors
    /// [`InvalidProbability`] when the fuzzy mean is outside `[0.0, 1.0]` or non-finite.
    impl TryFrom<Fuzzy<f64>> for Probability {
        type Error = InvalidProbability;

        fn try_from(fuzzy: Fuzzy<f64>) -> Result<Self, Self::Error> {
            Probability::new(fuzzy.mean())
        }
    }
}

#[cfg(all(test, feature = "axiom"))]
mod axiom_tests {
    use super::*;
    use tpt_axiom_core::Fuzzy;

    #[test]
    fn fuzzy_mean_converts_to_confidence_and_probability() {
        let measurement = Fuzzy::new(0.85, 0.01);
        let confidence = Confidence::try_from(Fuzzy::new(0.85, 0.01)).unwrap();
        assert!((confidence.value() - 0.85).abs() < 1e-12);

        let _ = measurement;
        let probability = Probability::try_from(Fuzzy::new(0.3, 0.02)).unwrap();
        assert!((probability.value() - 0.3).abs() < 1e-12);
    }

    #[test]
    fn fuzzy_mean_out_of_range_is_rejected() {
        assert!(Confidence::try_from(Fuzzy::new(1.5, 0.0)).is_err());
        assert!(Probability::try_from(Fuzzy::new(f64::NAN, 0.0)).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probability_rejects_out_of_range() {
        assert!(Probability::new(1.5).is_err());
        assert!(Probability::new(-0.1).is_err());
        assert!(Probability::new(f64::NAN).is_err());
    }

    #[test]
    fn probability_accepts_bounds() {
        assert_eq!(Probability::new(0.0).unwrap(), Probability::ZERO);
        assert_eq!(Probability::new(1.0).unwrap(), Probability::ONE);
    }

    #[test]
    fn clamped_handles_nan_and_out_of_range() {
        assert_eq!(Probability::clamped(f64::NAN), Probability::ZERO);
        assert_eq!(Probability::clamped(2.0), Probability::ONE);
        assert_eq!(Probability::clamped(-2.0), Probability::ZERO);
    }

    #[test]
    fn confidence_requirement_is_satisfied() {
        let req = ConfidenceRequirement::at_least(Confidence::new(0.8).unwrap());
        assert!(req.is_satisfied_by(Confidence::new(0.9).unwrap()));
        assert!(!req.is_satisfied_by(Confidence::new(0.5).unwrap()));
    }

    proptest::proptest! {
        #[test]
        fn probability_new_roundtrips_within_range(v in 0.0f64..=1.0) {
            let p = Probability::new(v).unwrap();
            proptest::prop_assert!((p.value() - v).abs() < f64::EPSILON);
        }

        #[test]
        fn clamped_is_always_in_range(v in -1000.0f64..1000.0) {
            let p = Probability::clamped(v);
            proptest::prop_assert!(p.value() >= 0.0 && p.value() <= 1.0);
        }
    }
}
