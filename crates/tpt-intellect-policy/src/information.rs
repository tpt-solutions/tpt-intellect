//! Information-aware escalation (todo.md Phase 7, "information-aware escalation").
//!
//! The question the gate answers: *is the next, more expensive backend worth its cost?* The
//! estimate used here is the standard value-of-information approximation — the expected
//! information an ideal oracle could add over the current answer is the **remaining
//! uncertainty** in that answer, measured in bits of Shannon entropy over the answer's
//! distribution. A near-deterministic answer has almost nothing left to learn; a flat
//! distribution has plenty. Escalation is worth it when that expected gain clears a minimum
//! useful threshold *and* the gain-per-cost of the next rung clears a floor.
//!
//! ## Augur seam
//!
//! Per the workspace's ecosystem rules, `tpt-intellect` should consume `tpt-augur`'s
//! information-theoretic primitives rather than duplicate them. As with the Axiom seam in
//! `tpt-intellect-core`, the entropy functions below are a small, well-specified, dependency-free
//! stand-in written as the seam where Augur integration lands: `entropy_bits` /
//! `binary_entropy_bits` are the functions a `From<augur::...>` conversion (or outright
//! replacement) will take over without disturbing the gate or estimator APIs.

use tpt_intellect_core::{
    Decision, DecisionOutcome, IntelligenceRequest, IntelligenceResponse, Probability,
};

use tpt_intellect_reduce::CandidateScorer;

/// The expected information an escalation could add, in bits.
///
/// Non-negative by construction: [`InformationGain::new`] rejects negative and `NaN` values.
#[derive(Debug, Clone, Copy, PartialOrd)]
pub struct InformationGain(f64);

/// The error for an invalid information gain (negative or `NaN`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidInformationGain(pub f64);

impl core::fmt::Display for InvalidInformationGain {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "{} is not a valid information gain (must be >= 0)",
            self.0
        )
    }
}

impl core::error::Error for InvalidInformationGain {}

impl InformationGain {
    /// No expected information at all: escalation cannot change anything.
    pub const ZERO: InformationGain = InformationGain(0.0);

    /// Constructs a gain in bits, rejecting negative and `NaN` values.
    pub fn new(bits: f64) -> Result<Self, InvalidInformationGain> {
        if bits.is_finite() && bits >= 0.0 {
            Ok(Self(bits))
        } else {
            Err(InvalidInformationGain(bits))
        }
    }

    /// Constructs a gain by clamping into `[0.0, +inf)`. `NaN` clamps to zero.
    #[must_use]
    pub fn clamped(bits: f64) -> Self {
        Self(if bits.is_nan() { 0.0 } else { bits.max(0.0) })
    }

    /// The gain in bits.
    #[must_use]
    pub fn bits(self) -> f64 {
        self.0
    }

    /// Returns `true` if this gain meets or exceeds `threshold`.
    #[must_use]
    pub fn meets(self, threshold: InformationGain) -> bool {
        self.0 >= threshold.0
    }
}

impl PartialEq for InformationGain {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for InformationGain {}

/// Shannon entropy of a distribution, in bits (todo.md Phase 7, "information-aware
/// escalation" — the Augur seam; see the module docs).
///
/// The input is treated as an unnormalised probability mass: zero-mass terms contribute
/// nothing, and the result is the entropy of the mass after normalisation (an all-zero mass
/// has zero entropy). Deterministic and allocation-free.
#[must_use]
pub fn entropy_bits(distribution: &[Probability]) -> f64 {
    let total: f64 = distribution.iter().map(|p| p.value()).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let bits: f64 = distribution
        .iter()
        .map(|p| {
            let p = p.value() / total;
            if p <= 0.0 { 0.0 } else { -p * p.log2() }
        })
        .sum();
    bits.max(0.0)
}

/// Binary entropy `H([p, 1-p])`, in bits: 1 bit at `p = 0.5`, 0 bits at 0 or 1.
#[must_use]
pub fn binary_entropy_bits(p: Probability) -> f64 {
    entropy_bits(&[p, Probability::clamped(1.0 - p.value())])
}

/// Estimates the expected information an ideal escalation could add (todo.md Phase 7,
/// "expected information gain request" / "estimate expected information gain before
/// escalation").
pub trait GainEstimator<T> {
    /// The estimator's name.
    fn name(&self) -> &str;

    /// The expected gain, in bits, of asking a stronger backend about the same question,
    /// given `current`.
    fn expected_information_gain(&self, current: &Decision<T>) -> InformationGain;
}

/// Estimates gain as the remaining uncertainty in the current answer: the Shannon entropy of
/// its outcome distribution when one exists, and the binary entropy of its confidence
/// otherwise (a Score, Estimate or Ranking answer carries its confidence as a Bernoulli
/// belief in the answer's correctness).
#[derive(Debug, Clone, Copy, Default)]
pub struct UncertaintyEstimator;

impl<T> GainEstimator<T> for UncertaintyEstimator {
    fn name(&self) -> &str {
        "uncertainty"
    }

    fn expected_information_gain(&self, current: &Decision<T>) -> InformationGain {
        let bits = match &current.outcome {
            DecisionOutcome::Choice(choice) => entropy_bits(
                &choice
                    .distribution
                    .iter()
                    .map(|(_, p)| *p)
                    .collect::<Vec<_>>(),
            ),
            DecisionOutcome::Classification(classification) => entropy_bits(
                &classification
                    .labels
                    .iter()
                    .map(|(_, p)| *p)
                    .collect::<Vec<_>>(),
            ),
            DecisionOutcome::Binary(binary) => binary_entropy_bits(binary.probability),
            // No distribution to be uncertain over: the confidence in the answer itself is
            // the uncertainty.
            _ => binary_entropy_bits(Probability::clamped(current.confidence.value())),
        };
        InformationGain::clamped(bits)
    }
}

/// The compute-cost versus information-gain trade-off (todo.md Phase 7, "compute-cost
/// versus information-gain policy" and "minimum useful information threshold").
#[derive(Debug, Clone, Copy)]
pub struct InformationPolicy {
    /// Escalation below this expected gain is never worth it: the remaining uncertainty is
    /// too small to matter.
    pub minimum_useful_gain: InformationGain,
    /// Escalation below this gain-per-cost-unit ratio is never worth it (bits per relative
    /// cost unit). Free escalations (`cost <= 0`) skip the ratio test.
    pub minimum_gain_per_cost: f64,
}

impl Default for InformationPolicy {
    fn default() -> Self {
        Self {
            // 0.05 bits ≈ a 3.5% shift of a coin flip: below that, the answer is already
            // near-deterministic and no backend will meaningfully change it.
            minimum_useful_gain: InformationGain::new(0.05).expect("constant is valid"),
            minimum_gain_per_cost: 0.0,
        }
    }
}

impl InformationPolicy {
    /// Constructs a policy from its thresholds.
    #[must_use]
    pub fn new(minimum_useful_gain: InformationGain, minimum_gain_per_cost: f64) -> Self {
        Self {
            minimum_useful_gain,
            minimum_gain_per_cost,
        }
    }

    /// Whether escalating at `escalation_cost_units` for an expected `gain` is worth it.
    #[must_use]
    pub fn worth_escalating(&self, gain: InformationGain, escalation_cost_units: f64) -> bool {
        if !gain.meets(self.minimum_useful_gain) {
            return false;
        }
        if escalation_cost_units <= 0.0 {
            return true;
        }
        gain.bits() / escalation_cost_units >= self.minimum_gain_per_cost
    }
}

/// The escalation gate for [`crate::cascade::Cascade`]: escalate only when the expected
/// information gain of doing so clears the policy (todo.md Phase 7,
/// "information-gain-based backend escalation" and "early termination when additional
/// information has insufficient expected value").
pub struct InformationGainGate<'a, T> {
    estimator: &'a dyn GainEstimator<T>,
    policy: InformationPolicy,
}

impl<'a, T> InformationGainGate<'a, T> {
    /// Constructs a gate from an estimator and a policy.
    #[must_use]
    pub fn new(estimator: &'a dyn GainEstimator<T>, policy: InformationPolicy) -> Self {
        Self { estimator, policy }
    }
}

impl<T> crate::cascade::EscalationGate<T> for InformationGainGate<'_, T> {
    fn name(&self) -> &str {
        "information_gain"
    }

    fn permits(
        &self,
        _request: &IntelligenceRequest<T>,
        current: &IntelligenceResponse<T>,
        next_capabilities: &tpt_intellect_backend::BackendCapabilities,
    ) -> bool {
        let gain = self.estimator.expected_information_gain(&current.decision);
        self.policy
            .worth_escalating(gain, next_capabilities.cost_units)
    }
}

/// Scores candidates by their probability mass in a prior decision's distribution
/// (todo.md Phase 7, "information-gain-based candidate selection").
///
/// Pair with `tpt-intellect-reduce`'s top-K: candidates carrying negligible probability mass
/// contribute almost no information to the decision, so pruning them first loses (almost)
/// nothing while cutting the expensive decision's cost. A candidate absent from the prior
/// scores zero. Prior masses need not sum to one; scores are the raw masses.
pub struct PriorDistributionScorer<T> {
    prior: Vec<(T, f64)>,
}

impl<T> PriorDistributionScorer<T> {
    /// Constructs a scorer from a prior distribution of `(candidate, probability mass)`.
    #[must_use]
    pub fn new(prior: Vec<(T, f64)>) -> Self {
        Self { prior }
    }
}

impl<T: PartialEq> CandidateScorer<T> for PriorDistributionScorer<T> {
    fn name(&self) -> &str {
        "prior_distribution"
    }

    fn score(&self, candidate: &tpt_intellect_core::Candidate<T>) -> f64 {
        self.prior
            .iter()
            .find(|(value, _)| *value == candidate.value)
            .map_or(0.0, |(_, mass)| *mass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{BackendId, Candidate, Confidence};

    fn probs(values: &[f64]) -> Vec<Probability> {
        values
            .iter()
            .map(|value| Probability::new(*value).expect("test values are valid"))
            .collect()
    }

    #[test]
    fn entropy_basics() {
        // Deterministic: zero bits. Uniform coin: one bit. Uniform four-way: two bits.
        assert!((entropy_bits(&probs(&[1.0, 0.0]))).abs() < 1e-12);
        assert!((entropy_bits(&probs(&[0.5, 0.5])) - 1.0).abs() < 1e-12);
        assert!((entropy_bits(&probs(&[0.25, 0.25, 0.25, 0.25])) - 2.0).abs() < 1e-12);

        // Sub-total masses are normalised internally: [0.3, 0.3] is a uniform coin.
        assert!((entropy_bits(&probs(&[0.3, 0.3])) - 1.0).abs() < 1e-12);
        assert_eq!(entropy_bits(&probs(&[0.0, 0.0])), 0.0);

        // Monotone toward the uniform: flatter is more uncertain.
        assert!(entropy_bits(&probs(&[0.9, 0.1])) < entropy_bits(&probs(&[0.6, 0.4])));
        assert!((binary_entropy_bits(Probability::ONE)).abs() < 1e-12);
        assert!((binary_entropy_bits(Probability::new(0.5).unwrap()) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn gain_validation() {
        assert!(InformationGain::new(-0.1).is_err());
        assert!(InformationGain::new(f64::NAN).is_err());
        assert_eq!(
            InformationGain::new(2.0).unwrap(),
            InformationGain::clamped(2.0)
        );
        assert_eq!(InformationGain::clamped(-5.0), InformationGain::ZERO);
        assert!(
            InformationGain::new(0.5)
                .unwrap()
                .meets(InformationGain::ZERO)
        );
    }

    #[test]
    fn estimator_reads_distributions_and_confidence() {
        let estimator = UncertaintyEstimator;

        // A uniform choice over four candidates has two bits of remaining uncertainty.
        let uniform: Decision<String> = Decision::new(
            tpt_intellect_core::DecisionOutcome::Choice(tpt_intellect_core::CategoricalChoice {
                chosen: "a".to_owned(),
                distribution: vec![
                    ("a".to_owned(), Probability::new(0.25).unwrap()),
                    ("b".to_owned(), Probability::new(0.25).unwrap()),
                    ("c".to_owned(), Probability::new(0.25).unwrap()),
                    ("d".to_owned(), Probability::new(0.25).unwrap()),
                ],
            }),
            Confidence::new(0.25).unwrap(),
        );
        assert!((estimator.expected_information_gain(&uniform).bits() - 2.0).abs() < 1e-12);

        // A confident binary answer has almost none.
        let confident: Decision<String> = Decision::new(
            tpt_intellect_core::DecisionOutcome::Binary(tpt_intellect_core::BinaryDecision {
                outcome: tpt_intellect_core::BinaryOutcome::True,
                probability: Probability::new(0.999).unwrap(),
            }),
            Confidence::new(0.999).unwrap(),
        );
        assert!(estimator.expected_information_gain(&confident).bits() < 0.05);

        // Non-distributional outcomes fall back to the confidence.
        let scored: Decision<String> = Decision::new(
            tpt_intellect_core::DecisionOutcome::Score(tpt_intellect_core::Score::new(
                0.5, 0.0, 1.0,
            )),
            Confidence::new(0.5).unwrap(),
        );
        assert!((estimator.expected_information_gain(&scored).bits() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn information_policy_trade_off() {
        let policy = InformationPolicy::new(InformationGain::new(0.1).unwrap(), 0.5);

        // Below the useful-gain threshold: never.
        assert!(!policy.worth_escalating(InformationGain::new(0.05).unwrap(), 0.0));
        // Above threshold, free escalation: yes.
        assert!(policy.worth_escalating(InformationGain::new(0.2).unwrap(), 0.0));
        // Gain per cost below the floor: no.
        assert!(!policy.worth_escalating(InformationGain::new(0.2).unwrap(), 1.0));
        // Gain per cost above the floor: yes.
        assert!(policy.worth_escalating(InformationGain::new(1.0).unwrap(), 1.0));
    }

    #[test]
    fn prior_distribution_scorer_ranks_by_mass() {
        let scorer = PriorDistributionScorer::new(vec![
            ("a".to_owned(), 0.7),
            ("b".to_owned(), 0.2),
            ("c".to_owned(), 0.1),
        ]);
        assert_eq!(scorer.score(&Candidate::new("a".to_owned())), 0.7);
        assert_eq!(
            scorer.score(&Candidate::new("unknown".to_owned())),
            0.0,
            "candidates absent from the prior carry no information"
        );
        let _ = BackendId::new("unused");
    }
}
