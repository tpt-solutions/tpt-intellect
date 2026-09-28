//! Confidence calibration checking (todo.md Phase 10, "confidence/calibration
//! requirements" — the measured half).
//!
//! A specialist's confidence must mean something: a case answered at 0.9 confidence should
//! be right about 90% of the time. This module measures that from an evaluation run:
//!
//! * **declared error** — the gap between the metadata's `expected_accuracy` and the
//!   observed accuracy;
//! * **expected calibration error (ECE)** — the confidence-weighted gap between mean
//!   confidence and accuracy across confidence bins; a perfectly calibrated model has an
//!   ECE of zero, an overconfident model a large one.

use tpt_intellect_core::Confidence;

/// The number of equal-width confidence bins used for the ECE. Ten bins ([0.0, 0.1), …,
/// [0.9, 1.0]) is the standard choice.
pub const CALIBRATION_BINS: usize = 10;

/// One observed case: the confidence the model reported and whether it was right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObservedCase {
    /// The confidence the model reported for the case.
    pub confidence: Confidence,
    /// Whether the answer was correct.
    pub correct: bool,
}

impl ObservedCase {
    /// Constructs an observation.
    #[must_use]
    pub fn new(confidence: Confidence, correct: bool) -> Self {
        Self {
            confidence,
            correct,
        }
    }
}

/// The measured calibration of a specialist over an evaluation run.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationReport {
    /// The accuracy the metadata declared.
    pub declared_accuracy: f64,
    /// The accuracy actually observed.
    pub observed_accuracy: f64,
    /// `|declared − observed|`.
    pub declared_error: f64,
    /// The expected calibration error in `[0.0, 1.0]`: the size-weighted mean of
    /// `|bin accuracy − bin mean confidence|` over [`CALIBRATION_BINS`] bins. Lower is
    /// better; zero is perfect.
    pub expected_calibration_error: f64,
    /// The number of observed cases the report is based on.
    pub cases: usize,
}

impl CalibrationReport {
    /// Computes a report from observed `(confidence, correct)` pairs against the declared
    /// accuracy. An empty observation set yields a report of zeros.
    #[must_use]
    pub fn compute(declared_accuracy: f64, observations: &[ObservedCase]) -> Self {
        if observations.is_empty() {
            return Self {
                declared_accuracy,
                observed_accuracy: 0.0,
                declared_error: declared_accuracy,
                expected_calibration_error: 0.0,
                cases: 0,
            };
        }

        let total = observations.len() as f64;
        let correct = observations.iter().filter(|case| case.correct).count() as f64;
        let observed_accuracy = correct / total;

        // Binned ECE: bin by confidence, compare each bin's mean confidence with its
        // accuracy, weight by bin size.
        let mut bin_confidence = [0.0; CALIBRATION_BINS];
        let mut bin_correct = [0.0; CALIBRATION_BINS];
        let mut bin_count = [0usize; CALIBRATION_BINS];
        for case in observations {
            let value = case.confidence.value();
            let bin = ((value * CALIBRATION_BINS as f64) as usize).min(CALIBRATION_BINS - 1);
            bin_confidence[bin] += value;
            bin_correct[bin] += u8::from(case.correct) as f64;
            bin_count[bin] += 1;
        }
        let mut ece = 0.0;
        for bin in 0..CALIBRATION_BINS {
            let count = bin_count[bin];
            if count == 0 {
                continue;
            }
            let share = count as f64 / total;
            let mean_confidence = bin_confidence[bin] / count as f64;
            let bin_accuracy = bin_correct[bin] / count as f64;
            ece += share * (mean_confidence - bin_accuracy).abs();
        }

        Self {
            declared_accuracy,
            observed_accuracy,
            declared_error: (declared_accuracy - observed_accuracy).abs(),
            expected_calibration_error: ece,
            cases: observations.len(),
        }
    }
}

/// The calibration requirements a specialist must satisfy to be deployable (todo.md
/// Phase 10, "confidence/calibration requirements").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalibrationRequirements {
    /// The largest tolerated gap between declared and observed accuracy.
    pub max_declared_error: f64,
    /// The largest tolerated expected calibration error.
    pub max_ece: f64,
}

impl Default for CalibrationRequirements {
    fn default() -> Self {
        Self {
            // A specialist may miss its declared accuracy by five points, and its
            // confidence may miscalibrate by ten points of ECE — tight enough for policy
            // to trust confidence thresholds, loose enough for small distilled models.
            max_declared_error: 0.05,
            max_ece: 0.10,
        }
    }
}

impl CalibrationRequirements {
    /// Constructs explicit requirements.
    #[must_use]
    pub fn new(max_declared_error: f64, max_ece: f64) -> Self {
        Self {
            max_declared_error,
            max_ece,
        }
    }

    /// Returns `true` if the report satisfies these requirements.
    #[must_use]
    pub fn satisfied_by(&self, report: &CalibrationReport) -> bool {
        report.declared_error <= self.max_declared_error
            && report.expected_calibration_error <= self.max_ece
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observation(confidence: f64, correct: bool) -> ObservedCase {
        ObservedCase::new(Confidence::new(confidence).unwrap(), correct)
    }

    #[test]
    fn perfectly_calibrated_constant_confidence_has_zero_ece() {
        // Every case at exactly 0.8 confidence, 80% of them correct: the bin's mean
        // confidence equals its accuracy exactly.
        let mut observations = Vec::new();
        for index in 0..100 {
            observations.push(observation(0.8, index % 5 != 4));
        }
        let report = CalibrationReport::compute(0.8, &observations);
        assert!(report.expected_calibration_error < 1e-9);
        assert!((report.observed_accuracy - 0.8).abs() < 1e-9);
        assert!((report.declared_error).abs() < 1e-9);
    }

    #[test]
    fn overconfidence_produces_high_ece() {
        // Always claims 0.99 confidence, always wrong: worst case.
        let observations: Vec<_> = (0..50).map(|_| observation(0.99, false)).collect();
        let report = CalibrationReport::compute(0.99, &observations);
        assert!(report.expected_calibration_error > 0.9);
        assert!((report.observed_accuracy - 0.0).abs() < 1e-9);
        assert!((report.declared_error - 0.99).abs() < 1e-9);
    }

    #[test]
    fn empty_observations_yield_a_zero_report() {
        let report = CalibrationReport::compute(0.9, &[]);
        assert_eq!(report.cases, 0);
        assert_eq!(report.observed_accuracy, 0.0);
        assert!((report.declared_error - 0.9).abs() < 1e-12);
    }

    #[test]
    fn requirements_gate_the_report() {
        let requirements = CalibrationRequirements::default();
        let good = CalibrationReport {
            declared_accuracy: 0.94,
            observed_accuracy: 0.92,
            declared_error: 0.02,
            expected_calibration_error: 0.03,
            cases: 1_000,
        };
        assert!(requirements.satisfied_by(&good));

        let drifted = CalibrationReport {
            declared_accuracy: 0.94,
            observed_accuracy: 0.80,
            declared_error: 0.14,
            expected_calibration_error: 0.03,
            cases: 1_000,
        };
        assert!(!requirements.satisfied_by(&drifted));

        let miscalibrated = CalibrationReport {
            declared_accuracy: 0.94,
            observed_accuracy: 0.92,
            declared_error: 0.02,
            expected_calibration_error: 0.40,
            cases: 1_000,
        };
        assert!(!requirements.satisfied_by(&miscalibrated));
        assert!(!requirements.satisfied_by(&CalibrationReport::compute(0.9, &[])));
    }
}
