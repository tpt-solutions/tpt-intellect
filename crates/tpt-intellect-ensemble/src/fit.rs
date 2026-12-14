//! Offline fitting of [`LogLinearPooling`](crate::strategy::LogLinearPooling) weights
//! (todo.md "Add offline log-loss fitting of ensemble pooling weights"; docs/RESEARCH.md §9).
//!
//! The binary branch of `LogLinearPooling` pools each member's probability of `True` as a
//! weighted geometric mean with normalised weights `u_m = w_m / Σw`:
//!
//! ```text
//! p = exp(Σ u_m · ln p_m),   u ∈ simplex
//! ```
//!
//! For a fixed labelled example, the log loss `L(s)` of `p = exp(s)` is convex in `s`
//! (`L(s) = −y·s − (1−y)·ln(1 − eˢ)`, with `s ≤ 0`), and `s` is linear in `u`. The loss is
//! therefore convex over the simplex, so projected gradient descent with a backtracking step
//! reaches the global optimum. The procedure is deterministic: the same examples always give
//! the same weights.
//!
//! Fitting is offline and the result is configuration. Fit on one split, check calibration on
//! a held-out split with [`expected_calibration_error`], and only then ship the weights.

use core::fmt;

/// Probabilities are clamped into `[PROB_FLOOR, 1 − PROB_FLOOR]` before taking logarithms.
const PROB_FLOOR: f64 = 1e-12;

/// One labelled decision, as the members saw it.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelledPool {
    /// Each member's probability that the outcome is `True`, in member order.
    pub member_p_true: Vec<f64>,
    /// The true outcome.
    pub label: bool,
}

/// Settings for [`fit_log_linear_weights`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitConfig {
    /// Maximum projected-gradient iterations.
    pub max_iterations: usize,
    /// Initial step size for each iteration; backtracking may shrink it.
    pub initial_step: f64,
    /// Stop when the largest change in any weight falls below this.
    pub tolerance: f64,
}

impl Default for FitConfig {
    fn default() -> Self {
        Self {
            max_iterations: 5_000,
            initial_step: 1.0,
            tolerance: 1e-10,
        }
    }
}

/// The result of a fit.
#[derive(Debug, Clone, PartialEq)]
pub struct FitReport {
    /// Fitted normalised weights (non-negative, sum to 1), in member order. Pass these as
    /// member weights to `LogLinearPooling`; that strategy normalises them again, which is a
    /// no-op.
    pub weights: Vec<f64>,
    /// Mean log loss on the training examples at the fitted weights.
    pub log_loss: f64,
    /// Iterations used before convergence (or `max_iterations`).
    pub iterations: usize,
}

/// Why a fit could not run.
#[derive(Debug, Clone, PartialEq)]
pub enum FitError {
    /// No examples were supplied.
    NoExamples,
    /// The examples have no members.
    NoMembers,
    /// An example has a different number of member probabilities than the first.
    MemberCountMismatch {
        /// The member count of the first example.
        expected: usize,
        /// The member count of the offending example.
        found: usize,
        /// The index of the offending example.
        example: usize,
    },
    /// A member probability is not a finite number in `[0, 1]`.
    InvalidProbability {
        /// The index of the offending example.
        example: usize,
    },
}

impl fmt::Display for FitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoExamples => write!(f, "no labelled examples to fit"),
            Self::NoMembers => write!(f, "examples have no member probabilities"),
            Self::MemberCountMismatch {
                expected,
                found,
                example,
            } => write!(
                f,
                "example {example} has {found} member probabilities, expected {expected}"
            ),
            Self::InvalidProbability { example } => write!(
                f,
                "example {example} has a member probability outside [0, 1]"
            ),
        }
    }
}

impl std::error::Error for FitError {}

/// The pooled probability of `True` that `LogLinearPooling` produces for these member
/// probabilities and weights (weights are normalised internally).
#[must_use]
pub fn pooled_p_true(weights: &[f64], member_p_true: &[f64]) -> f64 {
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let log_mean: f64 = weights
        .iter()
        .zip(member_p_true)
        .map(|(w, p)| (w / total) * clamp_prob(*p).ln())
        .sum();
    log_mean.exp()
}

/// Mean log loss of the pooled prediction over `examples`, at the given weights.
#[must_use]
pub fn log_loss(weights: &[f64], examples: &[LabelledPool]) -> f64 {
    if examples.is_empty() {
        return 0.0;
    }
    let total: f64 = examples
        .iter()
        .map(|example| {
            let p = clamp_prob(pooled_p_true(weights, &example.member_p_true));
            if example.label {
                -p.ln()
            } else {
                -(1.0 - p).ln()
            }
        })
        .sum();
    total / examples.len() as f64
}

/// Fits normalised log-linear pooling weights by minimising mean log loss over `examples`.
///
/// # Errors
/// [`FitError`] when the examples are empty, have no members, disagree on member count, or
/// contain a probability outside `[0, 1]`.
pub fn fit_log_linear_weights(
    examples: &[LabelledPool],
    config: FitConfig,
) -> Result<FitReport, FitError> {
    let members = validate(examples)?;
    // Per-example log-probabilities and labels, precomputed once.
    let rows: Vec<(Vec<f64>, bool)> = examples
        .iter()
        .map(|example| {
            let logs = example
                .member_p_true
                .iter()
                .map(|p| clamp_prob(*p).ln())
                .collect();
            (logs, example.label)
        })
        .collect();

    let mut u = vec![1.0 / members as f64; members];
    let mut iterations = 0;
    let mut step = config.initial_step;
    while iterations < config.max_iterations {
        iterations += 1;
        let (value, gradient) = loss_and_gradient(&rows, &u);

        // Backtracking projected step: shrink until the sufficient-decrease condition holds.
        let mut next;
        loop {
            next = project_to_simplex(
                &u.iter()
                    .zip(&gradient)
                    .map(|(ui, gi)| ui - step * gi)
                    .collect::<Vec<_>>(),
            );
            let (next_value, _) = loss_and_gradient(&rows, &next);
            let (dot, dist_sq) = next
                .iter()
                .zip(&u)
                .zip(&gradient)
                .fold((0.0, 0.0), |(dot, dist), ((n, o), g)| {
                    (dot + g * (n - o), dist + (n - o) * (n - o))
                });
            if next_value <= value + dot + dist_sq / (2.0 * step) + 1e-15 || step < 1e-12 {
                break;
            }
            step *= 0.5;
        }

        let largest_change = next
            .iter()
            .zip(&u)
            .map(|(n, o)| (n - o).abs())
            .fold(0.0, f64::max);
        u = next;
        // Allow the step to grow again after a successful iteration.
        step = (step * 2.0).min(config.initial_step);
        if largest_change < config.tolerance {
            break;
        }
    }

    let log_loss = log_loss(&u, examples);
    Ok(FitReport {
        weights: u,
        log_loss,
        iterations,
    })
}

/// Expected calibration error of binary probability predictions, over `bins` equal-width
/// bins: the count-weighted mean of `|mean predicted − observed frequency|` per bin.
///
/// Returns `0.0` for an empty input. `bins` of zero is treated as one bin.
#[must_use]
pub fn expected_calibration_error(predictions: &[(f64, bool)], bins: usize) -> f64 {
    if predictions.is_empty() {
        return 0.0;
    }
    let bins = bins.max(1);
    let mut count = vec![0usize; bins];
    let mut predicted_sum = vec![0.0; bins];
    let mut observed_sum = vec![0.0; bins];
    for (p, label) in predictions {
        let p = p.clamp(0.0, 1.0);
        let index = ((p * bins as f64) as usize).min(bins - 1);
        count[index] += 1;
        predicted_sum[index] += p;
        observed_sum[index] += if *label { 1.0 } else { 0.0 };
    }
    let total = predictions.len() as f64;
    (0..bins)
        .filter(|&i| count[i] > 0)
        .map(|i| {
            let n = count[i] as f64;
            (n / total) * ((predicted_sum[i] / n) - (observed_sum[i] / n)).abs()
        })
        .sum()
}

/// A two-parameter logistic recalibration of a pooled probability: `q = σ(a·logit(p) + b)`.
///
/// A normalised pool cannot sharpen beyond its most confident member, so it can be
/// miscalibrated even when its ranking is good. Fit [`Platt`] on a split the pooling weights
/// did not see, and apply it to the pool's output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Platt {
    /// Slope `a` on the logit scale.
    pub slope: f64,
    /// Intercept `b` on the logit scale.
    pub intercept: f64,
}

impl Platt {
    /// The identity recalibration (leaves probabilities unchanged).
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            slope: 1.0,
            intercept: 0.0,
        }
    }

    /// Recalibrates one probability.
    #[must_use]
    pub fn apply(&self, p: f64) -> f64 {
        sigmoid(self.slope * logit(p) + self.intercept)
    }
}

/// Fits [`Platt`] scaling to `(predicted probability, label)` pairs by Newton's method.
///
/// The negative log likelihood is convex in `(a, b)`, so Newton's method converges quickly on
/// non-separable data. The ridge term keeps the Hessian invertible.
///
/// # Errors
/// [`FitError::NoExamples`] when `predictions` is empty.
pub fn fit_platt(predictions: &[(f64, bool)]) -> Result<Platt, FitError> {
    if predictions.is_empty() {
        return Err(FitError::NoExamples);
    }
    let mut theta = [1.0, 0.0];
    for _ in 0..100 {
        let mut gradient = [0.0; 2];
        let mut hessian = [[1e-6, 0.0], [0.0, 1e-6]];
        for (p, label) in predictions {
            let x = logit(*p);
            let q = sigmoid(theta[0] * x + theta[1]);
            let y = if *label { 1.0 } else { 0.0 };
            gradient[0] += (q - y) * x;
            gradient[1] += q - y;
            let w = q * (1.0 - q);
            hessian[0][0] += w * x * x;
            hessian[0][1] += w * x;
            hessian[1][0] += w * x;
            hessian[1][1] += w;
        }
        let det = hessian[0][0] * hessian[1][1] - hessian[0][1] * hessian[1][0];
        if det.abs() < 1e-300 {
            break;
        }
        let step0 = (hessian[1][1] * gradient[0] - hessian[0][1] * gradient[1]) / det;
        let step1 = (hessian[0][0] * gradient[1] - hessian[1][0] * gradient[0]) / det;
        theta[0] -= step0;
        theta[1] -= step1;
        if step0.abs().max(step1.abs()) < 1e-10 {
            break;
        }
    }
    Ok(Platt {
        slope: theta[0],
        intercept: theta[1],
    })
}

fn logit(p: f64) -> f64 {
    let p = clamp_prob(p);
    (p / (1.0 - p)).ln()
}

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}

fn clamp_prob(p: f64) -> f64 {
    p.clamp(PROB_FLOOR, 1.0 - PROB_FLOOR)
}

fn validate(examples: &[LabelledPool]) -> Result<usize, FitError> {
    let first = examples.first().ok_or(FitError::NoExamples)?;
    let members = first.member_p_true.len();
    if members == 0 {
        return Err(FitError::NoMembers);
    }
    for (index, example) in examples.iter().enumerate() {
        if example.member_p_true.len() != members {
            return Err(FitError::MemberCountMismatch {
                expected: members,
                found: example.member_p_true.len(),
                example: index,
            });
        }
        if example
            .member_p_true
            .iter()
            .any(|p| !p.is_finite() || !(0.0..=1.0).contains(p))
        {
            return Err(FitError::InvalidProbability { example: index });
        }
    }
    Ok(members)
}

/// Mean loss and its gradient with respect to the simplex weights `u`.
///
/// For each example, `s = Σ u_m ln p_m ≤ 0` and `L(s) = −y·s − (1−y)·ln(1 − eˢ)`, so
/// `∂L/∂u_m = ln p_m · L'(s)` with `L'(s) = −y + (1−y)·eˢ / (1 − eˢ)`.
fn loss_and_gradient(rows: &[(Vec<f64>, bool)], u: &[f64]) -> (f64, Vec<f64>) {
    let mut value = 0.0;
    let mut gradient = vec![0.0; u.len()];
    for (logs, label) in rows {
        let s = u
            .iter()
            .zip(logs)
            .map(|(ui, li)| ui * li)
            .sum::<f64>()
            .min(-PROB_FLOOR);
        let one_minus_exp = -s.exp_m1();
        let y = if *label { 1.0 } else { 0.0 };
        value += -y * s - (1.0 - y) * one_minus_exp.ln();
        let derivative = -y + (1.0 - y) * s.exp() / one_minus_exp;
        for (g, li) in gradient.iter_mut().zip(logs) {
            *g += li * derivative;
        }
    }
    let n = rows.len() as f64;
    for g in &mut gradient {
        *g /= n;
    }
    (value / n, gradient)
}

/// Euclidean projection onto the probability simplex (Duchi et al., 2008).
fn project_to_simplex(v: &[f64]) -> Vec<f64> {
    let mut sorted = v.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let mut cumulative = 0.0;
    let mut theta = 0.0;
    for (i, value) in sorted.iter().enumerate() {
        cumulative += value;
        let candidate = (cumulative - 1.0) / (i as f64 + 1.0);
        if value - candidate > 0.0 {
            theta = candidate;
        }
    }
    v.iter().map(|x| (x - theta).max(0.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{CombinationStrategy, LogLinearPooling, MemberResponse};
    use tpt_intellect_core::{
        BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionOutcome,
        IntelligenceResponse, Probability, ResultMetadata,
    };

    /// Deterministic xorshift generator, so the synthetic data is reproducible.
    struct Rng(u64);

    impl Rng {
        fn next_unit(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Member 0 is informative (its probability tracks the label); member 1 is noise.
    fn synthetic(count: usize, seed: u64) -> Vec<LabelledPool> {
        let mut rng = Rng(seed);
        (0..count)
            .map(|_| {
                let label = rng.next_unit() < 0.5;
                let u = rng.next_unit();
                let informative = if label { 0.5 + 0.5 * u } else { 0.5 * u };
                let noise = 0.01 + 0.98 * rng.next_unit();
                LabelledPool {
                    member_p_true: vec![informative.clamp(0.001, 0.999), noise],
                    label,
                }
            })
            .collect()
    }

    fn uniform(members: usize) -> Vec<f64> {
        vec![1.0 / members as f64; members]
    }

    fn assert_on_simplex(weights: &[f64]) {
        assert!(weights.iter().all(|w| *w >= -1e-12), "non-negative");
        let total: f64 = weights.iter().sum();
        assert!((total - 1.0).abs() < 1e-9, "sums to one, got {total}");
    }

    #[test]
    fn fitted_weights_lie_on_the_simplex() {
        let report = fit_log_linear_weights(&synthetic(500, 7), FitConfig::default()).unwrap();
        assert_on_simplex(&report.weights);
    }

    #[test]
    fn informative_member_receives_more_weight_than_noise() {
        let report = fit_log_linear_weights(&synthetic(2000, 11), FitConfig::default()).unwrap();
        assert!(
            report.weights[0] > report.weights[1] + 0.5,
            "informative {:?} should dominate noise",
            report.weights
        );
    }

    #[test]
    fn fit_beats_uniform_weights_on_training_data() {
        let examples = synthetic(2000, 3);
        let report = fit_log_linear_weights(&examples, FitConfig::default()).unwrap();
        let baseline = log_loss(&uniform(2), &examples);
        assert!(
            report.log_loss < baseline,
            "fitted {} should beat uniform {baseline}",
            report.log_loss
        );
        assert!((report.log_loss - log_loss(&report.weights, &examples)).abs() < 1e-12);
    }

    #[test]
    fn fit_generalises_to_held_out_split() {
        let train = synthetic(2000, 21);
        let held_out = synthetic(2000, 22);
        let report = fit_log_linear_weights(&train, FitConfig::default()).unwrap();
        let fitted = log_loss(&report.weights, &held_out);
        let baseline = log_loss(&uniform(2), &held_out);
        assert!(
            fitted < baseline,
            "held-out fitted {fitted} vs uniform {baseline}"
        );
    }

    #[test]
    fn fitted_weights_match_the_pooling_strategy() {
        let examples = synthetic(200, 5);
        let report = fit_log_linear_weights(&examples, FitConfig::default()).unwrap();
        for example in examples.iter().take(20) {
            let members: Vec<MemberResponse<String>> = example
                .member_p_true
                .iter()
                .enumerate()
                .zip(&report.weights)
                .map(|((i, p), weight)| MemberResponse {
                    backend: BackendId::new(format!("m{i}")),
                    weight: *weight,
                    response: IntelligenceResponse::new(
                        Decision::new(
                            DecisionOutcome::Binary(BinaryDecision {
                                outcome: BinaryOutcome::True,
                                probability: Probability::new(*p).unwrap(),
                            }),
                            Confidence::new(0.5).unwrap(),
                        ),
                        ResultMetadata::from_backend(BackendId::new(format!("m{i}"))),
                    ),
                })
                .collect();
            let combined = LogLinearPooling.combine(&members).unwrap();
            let DecisionOutcome::Binary(binary) = combined.outcome else {
                panic!("binary outcome expected");
            };
            let expected = pooled_p_true(&report.weights, &example.member_p_true);
            assert!(
                (binary.probability.value() - expected).abs() < 1e-9,
                "strategy {} vs formula {expected}",
                binary.probability.value()
            );
        }
    }

    #[test]
    fn errors_are_reported_not_panicked() {
        assert_eq!(
            fit_log_linear_weights(&[], FitConfig::default()),
            Err(FitError::NoExamples)
        );
        let empty_members = vec![LabelledPool {
            member_p_true: vec![],
            label: true,
        }];
        assert_eq!(
            fit_log_linear_weights(&empty_members, FitConfig::default()),
            Err(FitError::NoMembers)
        );
        let mismatch = vec![
            LabelledPool {
                member_p_true: vec![0.5, 0.5],
                label: true,
            },
            LabelledPool {
                member_p_true: vec![0.5],
                label: false,
            },
        ];
        assert_eq!(
            fit_log_linear_weights(&mismatch, FitConfig::default()),
            Err(FitError::MemberCountMismatch {
                expected: 2,
                found: 1,
                example: 1
            })
        );
        let invalid = vec![LabelledPool {
            member_p_true: vec![1.5],
            label: true,
        }];
        assert_eq!(
            fit_log_linear_weights(&invalid, FitConfig::default()),
            Err(FitError::InvalidProbability { example: 0 })
        );
    }

    #[test]
    fn fit_is_deterministic() {
        let examples = synthetic(300, 9);
        let a = fit_log_linear_weights(&examples, FitConfig::default()).unwrap();
        let b = fit_log_linear_weights(&examples, FitConfig::default()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn calibration_error_is_zero_for_a_calibrated_predictor() {
        // Predict 0.8 everywhere; exactly 80% of outcomes are True.
        let predictions: Vec<(f64, bool)> = (0..1000).map(|i| (0.8, i % 5 != 0)).collect();
        assert!(expected_calibration_error(&predictions, 10) < 1e-12);
    }

    #[test]
    fn calibration_error_detects_overconfidence() {
        // Predict 0.95 but only half are True.
        let predictions: Vec<(f64, bool)> = (0..1000).map(|i| (0.95, i % 2 == 0)).collect();
        let ece = expected_calibration_error(&predictions, 10);
        assert!((ece - 0.45).abs() < 1e-9, "ece {ece}");
    }

    /// Three splits: weights are fitted on one, Platt recalibration on a second, and the
    /// calibration is checked on a third that neither saw.
    #[test]
    fn recalibration_repairs_a_normalised_pool_on_held_out_data() {
        let fit_split = synthetic(4000, 31);
        let calibration_split = synthetic(4000, 33);
        let held_out = synthetic(4000, 32);
        let report = fit_log_linear_weights(&fit_split, FitConfig::default()).unwrap();
        let pooled = |set: &[LabelledPool]| -> Vec<(f64, bool)> {
            set.iter()
                .map(|e| (pooled_p_true(&report.weights, &e.member_p_true), e.label))
                .collect()
        };

        // Finding: the normalised pool alone is miscalibrated on this data, because it
        // cannot sharpen beyond its most confident member.
        let raw_ece = expected_calibration_error(&pooled(&held_out), 10);
        assert!(
            raw_ece > 0.15,
            "raw pool should be miscalibrated, ECE {raw_ece}"
        );

        let platt = fit_platt(&pooled(&calibration_split)).unwrap();
        let recalibrated: Vec<(f64, bool)> = pooled(&held_out)
            .into_iter()
            .map(|(p, label)| (platt.apply(p), label))
            .collect();
        let ece = expected_calibration_error(&recalibrated, 10);
        assert!(
            ece < 0.05,
            "recalibrated held-out ECE {ece} should be small"
        );
        assert!(
            platt.slope > 1.0,
            "recalibration sharpens the pool: {platt:?}"
        );
    }

    #[test]
    fn platt_identity_leaves_probabilities_unchanged() {
        for p in [0.01, 0.3, 0.5, 0.9] {
            assert!((Platt::identity().apply(p) - p).abs() < 1e-12);
        }
    }

    #[test]
    fn platt_fit_on_calibrated_predictions_is_near_identity() {
        // Predictions that are already calibrated should need almost no correction.
        let predictions: Vec<(f64, bool)> = (0..4000)
            .map(|i| {
                let p = 0.05 + 0.9 * ((i % 100) as f64 / 99.0);
                let label = (i as f64 * 0.618_033_988) % 1.0 < p;
                (p, label)
            })
            .collect();
        let platt = fit_platt(&predictions).unwrap();
        assert!((platt.slope - 1.0).abs() < 0.2, "slope {platt:?}");
        assert!(platt.intercept.abs() < 0.2, "intercept {platt:?}");
    }

    #[test]
    fn platt_rejects_empty_input() {
        assert_eq!(fit_platt(&[]), Err(FitError::NoExamples));
    }
}
