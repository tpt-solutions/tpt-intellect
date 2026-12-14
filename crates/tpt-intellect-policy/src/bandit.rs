//! Learned backend selection: a UCB1 bandit over eligible backends (docs/RESEARCH.md §8).
//!
//! [`BanditSelector`] orders the eligible backends by an upper confidence bound on their
//! observed reward. Backends never tried are explored first. Callers report the outcome of
//! each answer with [`BanditSelector::observe`], with a reward in `[0, 1]` (for example, 1 for
//! a correct answer, less for a costly one).
//!
//! Replayability: UCB1 is deterministic. There is no random draw, so the ordering is a pure
//! function of the observations seen so far. Every ordering offered is also written to a
//! bounded log ([`BanditSelector::log`]) with the statistics it was based on, so a learned
//! choice can be recomputed and audited.
//!
//! Limits: this is a context-free bandit with one arm set per [`DecisionKind`]. A contextual
//! bandit that conditions on request features (LinUCB and similar) is the next step, once the
//! features are fixed.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use tpt_intellect_backend::{BackendSelector, IntelligenceBackend};
use tpt_intellect_core::{BackendId, DecisionKind, IntelligenceRequest};

use crate::routing::canonically_eligible;

/// Running statistics for one backend under one decision kind.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Arm {
    pulls: u64,
    mean_reward: f64,
}

/// One ordering the selector offered, with the statistics it was based on.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionRecord {
    /// Position of this ordering in the selector's history, starting at zero.
    pub sequence: u64,
    /// The decision kind the ordering was made for.
    pub kind: DecisionKind,
    /// Backend identifiers in the order offered, best first.
    pub order: Vec<String>,
    /// For each backend in `order`, its `(pulls, mean reward)` at the time of the ordering.
    pub statistics: Vec<(u64, f64)>,
}

/// Why an observation was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum BanditError {
    /// The reward was not a finite number in `[0, 1]`.
    InvalidReward {
        /// The rejected reward.
        reward: f64,
    },
}

impl core::fmt::Display for BanditError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidReward { reward } => {
                write!(f, "reward {reward} is not a finite number in [0, 1]")
            }
        }
    }
}

impl std::error::Error for BanditError {}

#[derive(Debug, Default)]
struct State {
    arms: BTreeMap<(DecisionKind, String), Arm>,
    log: VecDeque<SelectionRecord>,
    sequence: u64,
}

/// A UCB1 bandit backend selector.
///
/// The score of a backend with `n` pulls and mean reward `r`, when `N` pulls have been made in
/// total for the decision kind, is `r + c · √(ln N / n)`, where `c` is the exploration weight.
#[derive(Debug)]
pub struct BanditSelector {
    exploration: f64,
    log_capacity: usize,
    state: Mutex<State>,
}

impl BanditSelector {
    /// Creates a selector with exploration weight `exploration` (`c` above) that keeps the most
    /// recent `log_capacity` orderings.
    #[must_use]
    pub fn new(exploration: f64, log_capacity: usize) -> Self {
        Self {
            exploration,
            log_capacity,
            state: Mutex::new(State::default()),
        }
    }

    /// Records the reward of one answer from `backend` for a decision of `kind`.
    ///
    /// # Errors
    /// [`BanditError::InvalidReward`] when `reward` is not a finite number in `[0, 1]`. The
    /// statistics are left unchanged.
    pub fn observe(
        &self,
        kind: DecisionKind,
        backend: &BackendId,
        reward: f64,
    ) -> Result<(), BanditError> {
        if !reward.is_finite() || !(0.0..=1.0).contains(&reward) {
            return Err(BanditError::InvalidReward { reward });
        }
        let mut state = self.lock();
        let arm = state.arms.entry((kind, backend.0.clone())).or_default();
        arm.pulls += 1;
        arm.mean_reward += (reward - arm.mean_reward) / arm.pulls as f64;
        Ok(())
    }

    /// The `(pulls, mean reward)` recorded so far for `backend` under `kind`.
    #[must_use]
    pub fn statistics(&self, kind: DecisionKind, backend: &BackendId) -> (u64, f64) {
        let state = self.lock();
        let arm = state
            .arms
            .get(&(kind, backend.0.clone()))
            .copied()
            .unwrap_or_default();
        (arm.pulls, arm.mean_reward)
    }

    /// The most recent orderings offered, oldest first, up to the log capacity.
    #[must_use]
    pub fn log(&self) -> Vec<SelectionRecord> {
        self.lock().log.iter().cloned().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Orders `eligible` best-first. Ties, including all never-tried backends, keep the
    /// caller's priority order.
    fn rank<'a, T>(
        &self,
        kind: DecisionKind,
        eligible: Vec<&'a dyn IntelligenceBackend<T>>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        let mut state = self.lock();
        let total: u64 = eligible
            .iter()
            .map(|backend| {
                state
                    .arms
                    .get(&(kind, backend.id().0.clone()))
                    .map_or(0, |arm| arm.pulls)
            })
            .sum();
        let log_total = (total.max(1) as f64).ln();

        let mut scored: Vec<(f64, &'a dyn IntelligenceBackend<T>, Arm)> = eligible
            .into_iter()
            .map(|backend| {
                let arm = state
                    .arms
                    .get(&(kind, backend.id().0.clone()))
                    .copied()
                    .unwrap_or_default();
                let score = if arm.pulls == 0 {
                    f64::INFINITY
                } else {
                    arm.mean_reward + self.exploration * (log_total / arm.pulls as f64).sqrt()
                };
                (score, backend, arm)
            })
            .collect();
        // Stable sort: equal scores keep the caller's priority order.
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));

        let record = SelectionRecord {
            sequence: state.sequence,
            kind,
            order: scored
                .iter()
                .map(|(_, backend, _)| backend.id().0.clone())
                .collect(),
            statistics: scored
                .iter()
                .map(|(_, _, arm)| (arm.pulls, arm.mean_reward))
                .collect(),
        };
        state.sequence += 1;
        state.log.push_back(record);
        while state.log.len() > self.log_capacity {
            state.log.pop_front();
        }

        scored.into_iter().map(|(_, backend, _)| backend).collect()
    }
}

impl<T> BackendSelector<T> for BanditSelector {
    fn eligible<'a>(
        &self,
        backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
        request: &IntelligenceRequest<T>,
    ) -> Vec<&'a dyn IntelligenceBackend<T>> {
        let eligible: Vec<&'a dyn IntelligenceBackend<T>> = backends
            .iter()
            .map(|backend| backend.as_ref())
            .filter(|backend| canonically_eligible(*backend, request))
            .collect();
        self.rank(request.question, eligible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_backend::{BackendCapabilities, BackendError, BackendInfo, Health};
    use tpt_intellect_core::{IntelligenceResponse, StructuredInput, Value};

    #[derive(Debug)]
    struct Stub {
        caps: BackendCapabilities,
    }

    impl Stub {
        fn new(name: &str, cost: f64) -> Self {
            let caps = BackendCapabilities::new(BackendId::new(name))
                .supporting(DecisionKind::Binary)
                .with_costs(cost, cost)
                .running_locally();
            Self { caps }
        }
    }

    impl BackendInfo for Stub {
        fn id(&self) -> &BackendId {
            &self.caps.backend
        }
        fn capabilities(&self) -> &BackendCapabilities {
            &self.caps
        }
        fn health(&self) -> Health {
            Health::Ready
        }
    }

    impl<T> IntelligenceBackend<T> for Stub {
        fn decide(
            &self,
            _request: &IntelligenceRequest<T>,
        ) -> Result<IntelligenceResponse<T>, BackendError> {
            unreachable!("bandit tests never dispatch")
        }
    }

    fn binary_request() -> IntelligenceRequest<String> {
        IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
    }

    fn boxes(names_and_costs: &[(&str, f64)]) -> Vec<Box<dyn IntelligenceBackend<String>>> {
        names_and_costs
            .iter()
            .map(|(name, cost)| {
                Box::new(Stub::new(name, *cost)) as Box<dyn IntelligenceBackend<String>>
            })
            .collect()
    }

    /// Deterministic xorshift in `[0, 1)`.
    struct Rng(u64);

    impl Rng {
        fn next_unit(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Per-backend chance of a correct answer, and the reward for it. A correct answer scores
    /// 1 minus a cost penalty; a wrong answer scores 0.
    fn accuracy(name: &str) -> f64 {
        match name {
            "cheap" => 0.60,
            "mid" => 0.80,
            _ => 0.95, // "expensive"
        }
    }

    fn cost(name: &str) -> f64 {
        match name {
            "cheap" => 1.0,
            "mid" => 2.0,
            _ => 5.0,
        }
    }

    fn reward(name: &str, correct: bool) -> f64 {
        if correct {
            (1.0 - 0.1 * cost(name)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    const ARMS: [(&str, f64); 3] = [("cheap", 1.0), ("mid", 2.0), ("expensive", 5.0)];

    #[test]
    fn untried_backends_are_explored_first_in_priority_order() {
        let selector = BanditSelector::new(0.5, 100);
        let backends = boxes(&ARMS);
        let request = binary_request();

        let mut tried = Vec::new();
        for _ in 0..3 {
            let first = selector.eligible(&backends, &request)[0].id().0.clone();
            selector
                .observe(DecisionKind::Binary, &BackendId::new(first.clone()), 0.5)
                .unwrap();
            tried.push(first);
        }
        tried.sort();
        assert_eq!(tried, vec!["cheap", "expensive", "mid"]);
    }

    #[test]
    fn observe_rejects_rewards_outside_the_unit_interval() {
        let selector = BanditSelector::new(0.5, 10);
        let id = BackendId::new("cheap");
        for bad in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                selector.observe(DecisionKind::Binary, &id, bad),
                Err(BanditError::InvalidReward { .. })
            ));
        }
        assert_eq!(selector.statistics(DecisionKind::Binary, &id), (0, 0.0));
    }

    #[test]
    fn running_mean_is_updated_incrementally() {
        let selector = BanditSelector::new(0.5, 10);
        let id = BackendId::new("mid");
        for reward in [0.0, 1.0, 1.0, 0.5] {
            selector.observe(DecisionKind::Binary, &id, reward).unwrap();
        }
        let (pulls, mean) = selector.statistics(DecisionKind::Binary, &id);
        assert_eq!(pulls, 4);
        assert!((mean - 0.625).abs() < 1e-12);
    }

    /// Plays `rounds` decisions: the selector picks the first backend offered, the outcome is
    /// drawn from that backend's accuracy, and the reward is observed. Returns the total
    /// reward and the reward of the final half.
    fn play_bandit(rounds: usize, seed: u64) -> (f64, f64) {
        let selector = BanditSelector::new(0.5, 10_000);
        let backends = boxes(&ARMS);
        let request = binary_request();
        let mut rng = Rng(seed);
        let (mut total, mut late) = (0.0, 0.0);
        for round in 0..rounds {
            let chosen = selector.eligible(&backends, &request)[0].id().0.clone();
            let correct = rng.next_unit() < accuracy(&chosen);
            let r = reward(&chosen, correct);
            selector
                .observe(DecisionKind::Binary, &BackendId::new(chosen), r)
                .unwrap();
            total += r;
            if round >= rounds / 2 {
                late += r;
            }
        }
        (total, late / (rounds / 2) as f64)
    }

    /// Always takes the cheapest backend, as `CheapestSufficientSelector` would.
    fn play_cheapest(rounds: usize, seed: u64) -> f64 {
        let mut rng = Rng(seed);
        let mut total = 0.0;
        for _ in 0..rounds {
            let correct = rng.next_unit() < accuracy("cheap");
            total += reward("cheap", correct);
        }
        total
    }

    #[test]
    fn offline_evaluation_beats_always_cheapest() {
        // Offline evaluation on a fixed seed: the bandit should settle on the backend with the
        // best accuracy-after-cost ("mid"), which beats always taking the cheapest.
        let rounds = 4000;
        let (bandit_total, bandit_late) = play_bandit(rounds, 0x9E37_79B9_7F4A_7C15);
        let cheapest_total = play_cheapest(rounds, 0x9E37_79B9_7F4A_7C15);
        assert!(
            bandit_total > cheapest_total,
            "bandit {bandit_total:.1} should beat cheapest {cheapest_total:.1}"
        );
        // The best arm's expected reward is 0.8 * 0.8 = 0.64; the late-game average should be
        // close to it.
        assert!(bandit_late > 0.55, "late-game mean reward {bandit_late:.3}");
    }

    #[test]
    fn identical_observations_give_identical_orderings() {
        // Replayability: UCB1 has no randomness, so the same history gives the same log.
        let run = || {
            let selector = BanditSelector::new(0.5, 1000);
            let backends = boxes(&ARMS);
            let request = binary_request();
            let mut rng = Rng(42);
            for _ in 0..200 {
                let chosen = selector.eligible(&backends, &request)[0].id().0.clone();
                let correct = rng.next_unit() < accuracy(&chosen);
                selector
                    .observe(
                        DecisionKind::Binary,
                        &BackendId::new(chosen.clone()),
                        reward(&chosen, correct),
                    )
                    .unwrap();
            }
            selector.log()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn log_records_each_ordering_and_is_bounded() {
        let selector = BanditSelector::new(0.5, 3);
        let backends = boxes(&ARMS);
        let request = binary_request();
        for _ in 0..5 {
            let _ = selector.eligible(&backends, &request);
        }
        let log = selector.log();
        assert_eq!(log.len(), 3, "bounded to capacity");
        assert_eq!(
            log.iter().map(|r| r.sequence).collect::<Vec<_>>(),
            vec![2, 3, 4],
            "oldest entries dropped"
        );
        assert_eq!(log[0].order.len(), 3);
        assert_eq!(log[0].kind, DecisionKind::Binary);
    }

    #[test]
    fn selector_respects_eligibility() {
        let selector = BanditSelector::new(0.5, 10);
        let backends = boxes(&[("only", 1.0)]);
        let request = IntelligenceRequest::new(
            StructuredInput::new(Value::Null),
            DecisionKind::Classification,
        );
        assert!(selector.eligible(&backends, &request).is_empty());
    }
}
