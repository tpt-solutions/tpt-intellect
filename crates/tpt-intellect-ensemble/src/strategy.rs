//! Pluggable combination strategies (todo.md Phase 8).
//!
//! A [`CombinationStrategy`] fuses the members' answers into one decision. The built-ins
//! cover the classical ensemble rules:
//!
//! * [`WeightedVoting`] — discrete votes, weighted; the winner's weight share becomes the
//!   probability and the confidence (the natural agreement measure for voting);
//! * [`ProbabilityAveraging`] — the weighted mean of the members' distributions;
//! * [`ConfidenceWeightedAveraging`] — averaging where a member's effective weight scales
//!   with the confidence it reports in its own answer;
//! * [`LogLinearPooling`] — the weighted geometric mean of the members' distributions
//!   (a log-opinion pool): sharper than averaging, and the right rule when members are
//!   well-calibrated and diverse. This is the local stand-in for **Bayesian combination
//!   through Augur** — like the entropy functions in `tpt-intellect-policy`, it is the
//!   documented seam where `tpt-augur`'s Bayesian machinery lands once it publishes.
//!
//! Every strategy handles binary and choice outcomes; the averaging strategies additionally
//! combine classification labels and scores (weighted mean of range-normalised values,
//! mapped back into the first member's range). Anything else — or members disagreeing on
//! the outcome *kind* — is [`EnsembleError::Incombinable`].
//!
//! All strategies are deterministic: identical member answers combine identically.

use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, CategoricalChoice, Classification, Confidence,
    Decision, DecisionKind, DecisionOutcome, IntelligenceResponse, Probability, Score,
};

use crate::ensemble::EnsembleError;

/// One member's answer, as handed to a strategy.
#[derive(Debug, Clone)]
pub struct MemberResponse<T> {
    /// The member's identifier (for audit trails).
    pub backend: BackendId,
    /// The member's configured vote weight.
    pub weight: f64,
    /// The member's response (never an abstention: abstainers do not reach strategies).
    pub response: IntelligenceResponse<T>,
}

/// Combines member answers into one decision (todo.md Phase 8, "pluggable combination
/// strategies").
pub trait CombinationStrategy<T>: Send + Sync {
    /// The strategy's name, for audit trails.
    fn name(&self) -> &str;

    /// Combines `responses` into one decision.
    ///
    /// # Errors
    /// [`EnsembleError::Incombinable`] when the answers cannot be fused (kind mismatch,
    /// unsupported outcome kind, or degenerate input).
    fn combine(&self, responses: &[MemberResponse<T>]) -> Result<Decision<T>, EnsembleError>;
}

/// The outcome kind of a response, for consistency checks; `None` for kinds with no
/// combination rule.
fn outcome_kind<T>(outcome: &DecisionOutcome<T>) -> Option<DecisionKind> {
    match outcome {
        DecisionOutcome::Binary(_) => Some(DecisionKind::Binary),
        DecisionOutcome::Choice(_) => Some(DecisionKind::Choice),
        DecisionOutcome::Classification(_) => Some(DecisionKind::Classification),
        DecisionOutcome::Score(_) => Some(DecisionKind::Score),
        _ => None,
    }
}

/// Guards shared by the built-ins: non-empty input and one consistent, supported outcome
/// kind across all members.
fn consistent_kind<T>(responses: &[MemberResponse<T>]) -> Result<DecisionKind, EnsembleError> {
    let first = responses
        .first()
        .and_then(|member| outcome_kind(&member.response.decision.outcome))
        .ok_or_else(|| EnsembleError::Incombinable {
            reason: "no combinable responses".to_owned(),
        })?;
    for member in responses {
        let kind = outcome_kind(&member.response.decision.outcome).ok_or_else(|| {
            EnsembleError::Incombinable {
                reason: "outcome kind has no combination rule".to_owned(),
            }
        })?;
        if kind != first {
            return Err(EnsembleError::Incombinable {
                reason: "members answered different outcome kinds".to_owned(),
            });
        }
    }
    Ok(first)
}

/// The probability a binary member assigns to `True` (whether it voted True or False).
fn binary_p_true(binary: &BinaryDecision) -> f64 {
    match binary.outcome {
        BinaryOutcome::True => binary.probability.value(),
        BinaryOutcome::False => 1.0 - binary.probability.value(),
    }
}

/// A member's effective weight: configured weight, optionally scaled by the confidence it
/// reports in its own answer.
fn effective_weight<T>(member: &MemberResponse<T>, confidence_weighted: bool) -> f64 {
    if confidence_weighted {
        member.weight * member.response.decision.confidence.value()
    } else {
        member.weight
    }
}

/// The total effective weight across members.
fn total_weight<T>(
    responses: &[MemberResponse<T>],
    weight_of: &dyn Fn(&MemberResponse<T>) -> f64,
) -> f64 {
    responses.iter().map(weight_of).sum()
}

/// A weighted mean over members; zero total weight yields zero.
fn weighted_mean<T>(
    responses: &[MemberResponse<T>],
    weight_of: &dyn Fn(&MemberResponse<T>) -> f64,
    value: impl Fn(&MemberResponse<T>) -> f64,
) -> f64 {
    let mut total = 0.0;
    let mut weight = 0.0;
    for member in responses {
        let w = weight_of(member);
        total += w * value(member);
        weight += w;
    }
    if weight <= 0.0 { 0.0 } else { total / weight }
}

/// Highest-scoring index, first on ties.
fn argmax(scores: &[f64]) -> usize {
    scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(index, _)| index)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Weighted voting
// ---------------------------------------------------------------------------

fn vote_binary<T>(responses: &[MemberResponse<T>]) -> Result<Decision<T>, EnsembleError> {
    let mut true_weight = 0.0;
    let mut false_weight = 0.0;
    for member in responses {
        if let DecisionOutcome::Binary(binary) = &member.response.decision.outcome {
            match binary.outcome {
                BinaryOutcome::True => true_weight += member.weight,
                BinaryOutcome::False => false_weight += member.weight,
            }
        }
    }
    let total = true_weight + false_weight;
    if total <= 0.0 {
        return Err(EnsembleError::Incombinable {
            reason: "all member weights are zero".to_owned(),
        });
    }
    // An exact tie resolves to True: documented, deterministic.
    let (outcome, share) = if true_weight >= false_weight {
        (BinaryOutcome::True, true_weight / total)
    } else {
        (BinaryOutcome::False, false_weight / total)
    };
    let probability = Probability::clamped(share);
    Ok(Decision::new(
        DecisionOutcome::Binary(BinaryDecision {
            outcome,
            probability,
        }),
        Confidence::new(probability.value()).expect("share is in range"),
    ))
}

fn vote_choice<T: Clone + PartialEq>(
    responses: &[MemberResponse<T>],
) -> Result<Decision<T>, EnsembleError> {
    // Weighted votes per chosen candidate, in first-seen order for deterministic output.
    let mut candidates: Vec<(T, f64)> = Vec::new();
    let mut total = 0.0;
    for member in responses {
        if let DecisionOutcome::Choice(choice) = &member.response.decision.outcome {
            match candidates
                .iter_mut()
                .find(|(value, _)| *value == choice.chosen)
            {
                Some((_, weight)) => *weight += member.weight,
                None => candidates.push((choice.chosen.clone(), member.weight)),
            }
            total += member.weight;
        }
    }
    if total <= 0.0 {
        return Err(EnsembleError::Incombinable {
            reason: "all member weights are zero".to_owned(),
        });
    }
    let distribution: Vec<(T, Probability)> = candidates
        .iter()
        .map(|(value, weight)| (value.clone(), Probability::clamped(weight / total)))
        .collect();
    let best = argmax(
        &distribution
            .iter()
            .map(|(_, p)| p.value())
            .collect::<Vec<_>>(),
    );
    let confidence = Confidence::new(distribution[best].1.value()).expect("share is in range");
    let chosen = candidates[best].0.clone();
    Ok(Decision::new(
        DecisionOutcome::Choice(CategoricalChoice {
            chosen,
            distribution,
        }),
        confidence,
    ))
}

/// Discrete weighted-majority voting over binary and choice outcomes.
#[derive(Debug, Clone, Copy, Default)]
pub struct WeightedVoting;

impl<T: Clone + PartialEq> CombinationStrategy<T> for WeightedVoting {
    fn name(&self) -> &str {
        "weighted_voting"
    }

    fn combine(&self, responses: &[MemberResponse<T>]) -> Result<Decision<T>, EnsembleError> {
        match consistent_kind(responses)? {
            DecisionKind::Binary => vote_binary(responses),
            DecisionKind::Choice => vote_choice(responses),
            _ => Err(EnsembleError::Incombinable {
                reason: "weighted voting supports binary and choice outcomes only".to_owned(),
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// Averaging
// ---------------------------------------------------------------------------

/// Averages binary/choice/classification distributions with `weight_of` effective weights.
fn average_distributional<T: Clone + PartialEq>(
    responses: &[MemberResponse<T>],
    kind: DecisionKind,
    weight_of: &dyn Fn(&MemberResponse<T>) -> f64,
) -> Result<Decision<T>, EnsembleError> {
    match kind {
        DecisionKind::Binary => {
            let p_true = weighted_mean(responses, weight_of, |member| {
                match &member.response.decision.outcome {
                    DecisionOutcome::Binary(binary) => binary_p_true(binary),
                    _ => 0.0,
                }
            });
            let probability = Probability::clamped(p_true);
            let confidence = Confidence::new(weighted_mean(responses, weight_of, |member| {
                member.response.decision.confidence.value()
            }))
            .unwrap_or(Confidence::NONE);
            Ok(Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: if p_true >= 0.5 {
                        BinaryOutcome::True
                    } else {
                        BinaryOutcome::False
                    },
                    probability,
                }),
                confidence,
            ))
        }
        DecisionKind::Choice | DecisionKind::Classification => {
            // Average per-candidate (per-label) probabilities over the union of names,
            // first-seen order.
            let mut names: Vec<T> = Vec::new();
            for member in responses {
                let entries: &[(T, Probability)] = match &member.response.decision.outcome {
                    DecisionOutcome::Choice(choice) => &choice.distribution,
                    DecisionOutcome::Classification(classification) => &classification.labels,
                    _ => &[],
                };
                for (value, _) in entries {
                    if !names.contains(value) {
                        names.push(value.clone());
                    }
                }
            }
            if names.is_empty() {
                return Err(EnsembleError::Incombinable {
                    reason: "no candidates in any member answer".to_owned(),
                });
            }
            let averaged: Vec<(T, f64)> = names
                .iter()
                .map(|name| {
                    let mass = weighted_mean(responses, weight_of, |member| {
                        let entries: &[(T, Probability)] = match &member.response.decision.outcome {
                            DecisionOutcome::Choice(choice) => &choice.distribution,
                            DecisionOutcome::Classification(classification) => {
                                &classification.labels
                            }
                            _ => &[],
                        };
                        entries
                            .iter()
                            .find(|(value, _)| value == name)
                            .map_or(0.0, |(_, p)| p.value())
                    });
                    (name.clone(), mass)
                })
                .collect();
            let best = argmax(&averaged.iter().map(|(_, p)| *p).collect::<Vec<_>>());
            let confidence = Confidence::new(weighted_mean(responses, weight_of, |member| {
                member.response.decision.confidence.value()
            }))
            .unwrap_or(Confidence::NONE);
            let chosen = averaged[best].0.clone();
            let distribution: Vec<(T, Probability)> = averaged
                .into_iter()
                .map(|(value, p)| (value, Probability::clamped(p)))
                .collect();
            if kind == DecisionKind::Choice {
                Ok(Decision::new(
                    DecisionOutcome::Choice(CategoricalChoice {
                        chosen,
                        distribution,
                    }),
                    confidence,
                ))
            } else {
                Ok(Decision::new(
                    DecisionOutcome::Classification(Classification {
                        labels: distribution,
                    }),
                    confidence,
                ))
            }
        }
        _ => Err(EnsembleError::Incombinable {
            reason: "outcome kind has no averaging rule".to_owned(),
        }),
    }
}

fn average_score<T>(
    responses: &[MemberResponse<T>],
    weight_of: &dyn Fn(&MemberResponse<T>) -> f64,
) -> Result<Decision<T>, EnsembleError> {
    // Average the range-normalised scores, then map back into the first member's declared
    // range (documented convention).
    let (min, max) = match &responses[0].response.decision.outcome {
        DecisionOutcome::Score(score) => (score.min, score.max),
        _ => {
            return Err(EnsembleError::Incombinable {
                reason: "expected score outcomes".to_owned(),
            });
        }
    };
    let average = weighted_mean(responses, weight_of, |member| {
        match &member.response.decision.outcome {
            DecisionOutcome::Score(score) => score.normalized(),
            _ => 0.0,
        }
    });
    let confidence = Confidence::new(weighted_mean(responses, weight_of, |member| {
        member.response.decision.confidence.value()
    }))
    .unwrap_or(Confidence::NONE);
    Ok(Decision::new(
        DecisionOutcome::Score(Score::new(min + (max - min) * average, min, max)),
        confidence,
    ))
}

/// The weighted mean of the members' probabilities (todo.md Phase 8, "probability
/// averaging").
#[derive(Debug, Clone, Copy, Default)]
pub struct ProbabilityAveraging;

impl<T: Clone + PartialEq> CombinationStrategy<T> for ProbabilityAveraging {
    fn name(&self) -> &str {
        "probability_averaging"
    }

    fn combine(&self, responses: &[MemberResponse<T>]) -> Result<Decision<T>, EnsembleError> {
        let kind = consistent_kind(responses)?;
        let plain = |member: &MemberResponse<T>| effective_weight(member, false);
        if total_weight(responses, &plain) <= 0.0 {
            return Err(EnsembleError::Incombinable {
                reason: "all member weights are zero".to_owned(),
            });
        }
        match kind {
            DecisionKind::Binary | DecisionKind::Choice | DecisionKind::Classification => {
                average_distributional(responses, kind, &plain)
            }
            DecisionKind::Score => average_score(responses, &plain),
            _ => Err(EnsembleError::Incombinable {
                reason: "outcome kind has no averaging rule".to_owned(),
            }),
        }
    }
}

/// Probability averaging with members weighted by their own confidence (todo.md Phase 8,
/// "confidence-weighted combination").
#[derive(Debug, Clone, Copy, Default)]
pub struct ConfidenceWeightedAveraging;

impl<T: Clone + PartialEq> CombinationStrategy<T> for ConfidenceWeightedAveraging {
    fn name(&self) -> &str {
        "confidence_weighted_averaging"
    }

    fn combine(&self, responses: &[MemberResponse<T>]) -> Result<Decision<T>, EnsembleError> {
        let kind = consistent_kind(responses)?;
        let by_confidence = |member: &MemberResponse<T>| effective_weight(member, true);
        if total_weight(responses, &by_confidence) <= 0.0 {
            return Err(EnsembleError::Incombinable {
                reason: "all member weights are zero".to_owned(),
            });
        }
        match kind {
            DecisionKind::Binary | DecisionKind::Choice | DecisionKind::Classification => {
                average_distributional(responses, kind, &by_confidence)
            }
            DecisionKind::Score => average_score(responses, &by_confidence),
            _ => Err(EnsembleError::Incombinable {
                reason: "outcome kind has no averaging rule".to_owned(),
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// Log-linear pooling (the Bayesian/Augur seam)
// ---------------------------------------------------------------------------

/// Weighted geometric-mean pooling of the members' probabilities — the log-opinion pool,
/// the local seam for Bayesian combination through Augur (todo.md Phase 8).
///
/// Pooling in log space is sharper than linear averaging: a single confident dissent pulls
/// the pooled probability down multiplicatively, which respects well-calibrated members.
/// Supports binary and choice outcomes; zero probabilities are floored at `1e-12` before
/// the logarithm, and the pooled distribution is renormalised.
#[derive(Debug, Clone, Copy, Default)]
pub struct LogLinearPooling;

impl LogLinearPooling {
    const EPSILON: f64 = 1e-12;
}

/// Pools one candidate's per-member probabilities into a single (normalised later) value.
fn pooled_log_mean(per_member: &[f64], weights: &[f64]) -> f64 {
    let mut weight_total = 0.0;
    let mut log_total = 0.0;
    for (p, w) in per_member.iter().zip(weights) {
        weight_total += w;
        log_total += w * p.max(LogLinearPooling::EPSILON).log2();
    }
    if weight_total <= 0.0 {
        0.0
    } else {
        (log_total / weight_total).exp2()
    }
}

impl<T: Clone + PartialEq> CombinationStrategy<T> for LogLinearPooling {
    fn name(&self) -> &str {
        "log_linear_pooling"
    }

    fn combine(&self, responses: &[MemberResponse<T>]) -> Result<Decision<T>, EnsembleError> {
        let kind = consistent_kind(responses)?;
        let weights: Vec<f64> = responses.iter().map(|member| member.weight).collect();
        if weights.iter().sum::<f64>() <= 0.0 {
            return Err(EnsembleError::Incombinable {
                reason: "all member weights are zero".to_owned(),
            });
        }

        match kind {
            DecisionKind::Binary => {
                let per_member: Vec<f64> = responses
                    .iter()
                    .map(|member| match &member.response.decision.outcome {
                        DecisionOutcome::Binary(binary) => binary_p_true(binary),
                        _ => Self::EPSILON,
                    })
                    .collect();
                let p_true = pooled_log_mean(&per_member, &weights);
                let probability = Probability::clamped(p_true);
                Ok(Decision::new(
                    DecisionOutcome::Binary(BinaryDecision {
                        outcome: if p_true >= 0.5 {
                            BinaryOutcome::True
                        } else {
                            BinaryOutcome::False
                        },
                        probability,
                    }),
                    Confidence::new(probability.value()).expect("pooled p is in range"),
                ))
            }
            DecisionKind::Choice => {
                // Union of candidates, first-seen order; each candidate pools its
                // per-member probabilities, then the pool is renormalised over candidates.
                let mut names: Vec<T> = Vec::new();
                for member in responses {
                    if let DecisionOutcome::Choice(choice) = &member.response.decision.outcome {
                        for (value, _) in &choice.distribution {
                            if !names.contains(value) {
                                names.push(value.clone());
                            }
                        }
                    }
                }
                if names.is_empty() {
                    return Err(EnsembleError::Incombinable {
                        reason: "no candidates in any member answer".to_owned(),
                    });
                }
                let pooled: Vec<(T, f64)> = names
                    .iter()
                    .map(|name| {
                        let per_member: Vec<f64> = responses
                            .iter()
                            .map(|member| match &member.response.decision.outcome {
                                DecisionOutcome::Choice(choice) => choice
                                    .distribution
                                    .iter()
                                    .find(|(value, _)| value == name)
                                    .map_or(0.0, |(_, p)| p.value()),
                                _ => 0.0,
                            })
                            .collect();
                        (name.clone(), pooled_log_mean(&per_member, &weights))
                    })
                    .collect();
                let total: f64 = pooled.iter().map(|(_, p)| *p).sum();
                let normalised: Vec<(T, f64)> = pooled
                    .into_iter()
                    .map(|(value, p)| (value, p / total))
                    .collect();
                let best = argmax(&normalised.iter().map(|(_, p)| *p).collect::<Vec<_>>());
                let confidence =
                    Confidence::new(normalised[best].1).expect("normalised p is in range");
                let chosen = normalised[best].0.clone();
                Ok(Decision::new(
                    DecisionOutcome::Choice(CategoricalChoice {
                        chosen,
                        distribution: normalised
                            .into_iter()
                            .map(|(value, p)| (value, Probability::clamped(p)))
                            .collect(),
                    }),
                    confidence,
                ))
            }
            _ => Err(EnsembleError::Incombinable {
                reason: "log-linear pooling supports binary and choice outcomes only".to_owned(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::ResultMetadata;

    fn binary_response(
        backend: &str,
        outcome: BinaryOutcome,
        p: f64,
        weight: f64,
        confidence: f64,
    ) -> MemberResponse<String> {
        MemberResponse {
            backend: BackendId::new(backend),
            weight,
            response: IntelligenceResponse::new(
                Decision::new(
                    DecisionOutcome::Binary(BinaryDecision {
                        outcome,
                        probability: Probability::new(p).unwrap(),
                    }),
                    Confidence::new(confidence).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new(backend)),
            ),
        }
    }

    fn choice_response(
        backend: &str,
        chosen: &str,
        distribution: &[(&str, f64)],
        weight: f64,
    ) -> MemberResponse<String> {
        MemberResponse {
            backend: BackendId::new(backend),
            weight,
            response: IntelligenceResponse::new(
                Decision::new(
                    DecisionOutcome::Choice(CategoricalChoice {
                        chosen: chosen.to_owned(),
                        distribution: distribution
                            .iter()
                            .map(|(name, p)| ((*name).to_owned(), Probability::new(*p).unwrap()))
                            .collect(),
                    }),
                    Confidence::new(0.9).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new(backend)),
            ),
        }
    }

    #[test]
    fn weighted_voting_binary_majority_and_share() {
        let responses = vec![
            binary_response("a", BinaryOutcome::True, 0.9, 1.0, 0.9),
            binary_response("b", BinaryOutcome::False, 0.7, 3.0, 0.7),
            binary_response("c", BinaryOutcome::True, 0.8, 1.0, 0.8),
        ];
        let decision = WeightedVoting.combine(&responses).unwrap();
        let DecisionOutcome::Binary(binary) = &decision.outcome else {
            panic!("expected binary");
        };
        assert_eq!(binary.outcome, BinaryOutcome::False, "weight 3.0 beats 2.0");
        assert!((binary.probability.value() - 0.6).abs() < 1e-12);
        assert!((decision.confidence.value() - 0.6).abs() < 1e-12);
    }

    #[test]
    fn weighted_voting_exact_tie_resolves_true() {
        let responses = vec![
            binary_response("a", BinaryOutcome::True, 0.9, 1.0, 0.9),
            binary_response("b", BinaryOutcome::False, 0.9, 1.0, 0.9),
        ];
        let decision = WeightedVoting.combine(&responses).unwrap();
        let DecisionOutcome::Binary(binary) = &decision.outcome else {
            panic!();
        };
        assert_eq!(binary.outcome, BinaryOutcome::True);
        assert!((binary.probability.value() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn weighted_voting_choice_by_member_votes() {
        let responses = vec![
            choice_response("a", "alice", &[("alice", 0.9), ("bob", 0.1)], 1.0),
            choice_response("b", "alice", &[("alice", 0.8), ("carol", 0.2)], 1.0),
            choice_response("c", "bob", &[("bob", 0.95)], 2.0),
        ];
        let decision = WeightedVoting.combine(&responses).unwrap();
        let DecisionOutcome::Choice(choice) = &decision.outcome else {
            panic!();
        };
        assert_eq!(choice.chosen, "bob", "bob carries weight 2.0 of 4.0");
        assert!((choice.distribution[0].1.value() - 0.5).abs() < 1e-12);
        // Voting unions the *voted* candidates (alice, bob) — full distributions are
        // the averaging strategies' territory.
        assert_eq!(choice.distribution.len(), 2);
    }

    #[test]
    fn averaging_blends_probabilities_and_confidences() {
        let responses = vec![
            binary_response("a", BinaryOutcome::True, 0.9, 1.0, 0.9),
            binary_response("b", BinaryOutcome::False, 0.6, 1.0, 0.5),
        ];
        let decision = ProbabilityAveraging.combine(&responses).unwrap();
        let DecisionOutcome::Binary(binary) = &decision.outcome else {
            panic!();
        };
        // p(True) = (0.9 + (1 - 0.6)) / 2 = 0.65.
        assert!((binary.probability.value() - 0.65).abs() < 1e-12);
        assert_eq!(binary.outcome, BinaryOutcome::True);
        assert!((decision.confidence.value() - 0.7).abs() < 1e-12);
    }

    #[test]
    fn confidence_weighting_lets_sure_members_dominate() {
        let responses = vec![
            binary_response("sure", BinaryOutcome::True, 0.99, 1.0, 0.99),
            binary_response("unsure", BinaryOutcome::False, 0.99, 1.0, 0.05),
        ];
        let plain = ProbabilityAveraging.combine(&responses).unwrap();
        let weighted = ConfidenceWeightedAveraging.combine(&responses).unwrap();
        let DecisionOutcome::Binary(plain_binary) = &plain.outcome else {
            panic!();
        };
        let DecisionOutcome::Binary(weighted_binary) = &weighted.outcome else {
            panic!();
        };
        assert!(weighted_binary.probability.value() > plain_binary.probability.value());
        assert!(weighted_binary.probability.value() > 0.9);
    }

    #[test]
    fn log_linear_pooling_is_sharper_than_averaging() {
        let responses = vec![
            binary_response("a", BinaryOutcome::True, 0.9, 1.0, 0.9),
            binary_response("b", BinaryOutcome::True, 0.9, 1.0, 0.9),
            binary_response("c", BinaryOutcome::False, 0.8, 1.0, 0.8),
        ];
        let averaged = ProbabilityAveraging.combine(&responses).unwrap();
        let pooled = LogLinearPooling.combine(&responses).unwrap();
        let DecisionOutcome::Binary(average_binary) = &averaged.outcome else {
            panic!();
        };
        let DecisionOutcome::Binary(pooled_binary) = &pooled.outcome else {
            panic!();
        };
        assert_eq!(pooled_binary.outcome, BinaryOutcome::True);
        assert!(
            pooled_binary.probability.value() < average_binary.probability.value(),
            "pooling respects the dissent more than the mean does"
        );
    }

    #[test]
    fn log_linear_pooling_unanimous_agreement_stays_sharp() {
        let responses = vec![
            binary_response("a", BinaryOutcome::True, 0.9, 1.0, 0.9),
            binary_response("b", BinaryOutcome::True, 0.9, 1.0, 0.9),
        ];
        let pooled = LogLinearPooling.combine(&responses).unwrap();
        let DecisionOutcome::Binary(binary) = &pooled.outcome else {
            panic!();
        };
        assert!(
            (binary.probability.value() - 0.9).abs() < 1e-9,
            "geometric mean of equal values is the value"
        );
    }

    #[test]
    fn kind_mismatch_is_incombinable() {
        let mixed = vec![
            binary_response("a", BinaryOutcome::True, 0.9, 1.0, 0.9),
            MemberResponse {
                backend: BackendId::new("b"),
                weight: 1.0,
                response: IntelligenceResponse::new(
                    Decision::new(
                        DecisionOutcome::Score(Score::new(1.0, 0.0, 10.0)),
                        Confidence::new(0.5).unwrap(),
                    ),
                    ResultMetadata::from_backend(BackendId::new("b")),
                ),
            },
        ];
        assert!(matches!(
            WeightedVoting.combine(&mixed),
            Err(EnsembleError::Incombinable { .. })
        ));
        assert!(matches!(
            ProbabilityAveraging.combine(&mixed),
            Err(EnsembleError::Incombinable { .. })
        ));
    }

    #[test]
    fn zero_weights_are_incombinable() {
        let responses = vec![binary_response("a", BinaryOutcome::True, 0.9, 0.0, 0.9)];
        assert!(matches!(
            WeightedVoting.combine(&responses),
            Err(EnsembleError::Incombinable { .. })
        ));
        assert!(matches!(
            ProbabilityAveraging.combine(&responses),
            Err(EnsembleError::Incombinable { .. })
        ));
        assert!(matches!(
            LogLinearPooling.combine(&responses),
            Err(EnsembleError::Incombinable { .. })
        ));
    }

    #[test]
    fn averaging_scores_maps_back_into_range() {
        let score = |value: f64| MemberResponse {
            backend: BackendId::new("m"),
            weight: 1.0,
            response: IntelligenceResponse::new(
                Decision::new(
                    DecisionOutcome::<()>::Score(Score::new(value, 0.0, 100.0)),
                    Confidence::new(0.8).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new("m")),
            ),
        };
        let decision = ProbabilityAveraging
            .combine(&[score(20.0), score(80.0)])
            .unwrap();
        let DecisionOutcome::Score(combined) = &decision.outcome else {
            panic!();
        };
        assert!((combined.value - 50.0).abs() < 1e-9);
        assert_eq!((combined.min, combined.max), (0.0, 100.0));
    }
}
