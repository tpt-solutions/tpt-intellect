//! # tpt-intellect-policy
//!
//! Policies, cascades and information-aware budgeting for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 7 deliverable
//! in `todo.md` — the orchestration box of the repository architecture diagram).
//!
//! The unit of composition is the **cascade** ([`cascade::Cascade`]): a ladder of backends
//! ordered cheapest-first, walked rung by rung, with a [`policies::DecisionPolicy`] ruling on
//! every answer. Four mechanisms decide when to stop:
//!
//! 1. **Policies** — [`policies::ConfidencePolicy`] finalizes when sufficient confidence is
//!    reached; [`policies::AbstentionPolicy`] escalates or accepts abstentions; chains compose
//!    them severity-ordered. All are deterministic pure functions.
//! 2. **Escalation gates** — [`information::InformationGainGate`] estimates the expected
//!    information (bits of remaining entropy) an escalation could add and weighs it against
//!    the next rung's declared cost, terminating early when more information is not worth
//!    its price.
//! 3. **Budgets** — [`budget::BudgetLedger`] caps latency, compute, money and tokens;
//!    exhaustion either abstains (the safe default) or returns the best answer seen, per
//!    [`budget::BudgetExhaustion`].
//! 4. **Routing** — [`routing`] selectors build the ladder itself: cheapest-first
//!    ([`routing::CheapestSufficientSelector`]), quality floors, latency bounds and privacy
//!    constraints.
//!
//! The invariant throughout (spec §19): a response becomes final only when something
//! *declared it sufficient*. Ladder exhaustion and budget exhaustion abstain rather than
//! silently promote under-confident answers.
//!
//! ## Todos (Phase 7)
//!
//! Decision policies:
//!
//! - [x] Implement deterministic decision policies
//! - [x] Implement confidence thresholds/targets
//! - [x] Implement abstention policies
//! - [x] Implement escalation policies (severity-ordered rulings + ladder escalation)
//! - [x] Implement cheap-model → expensive-model cascades
//! - [x] Implement local → remote fallback (ladder order; failing rungs are skipped)
//! - [x] Implement latency-constrained backend selection
//! - [x] Implement privacy-constrained backend selection
//! - [x] Implement quality-constrained backend selection
//! - [x] Prefer the cheapest backend satisfying the required confidence (cheapest-first
//!   ladder + confidence policy escalation)
//!
//! Information-aware escalation:
//!
//! - [x] Define `InformationGain` abstraction
//! - [x] Define expected information gain request ([`information::GainEstimator`])
//! - [x] Define minimum useful information threshold
//! - [x] Define compute-cost versus information-gain policy
//! - [~] Integrate Augur information-theoretic calculations — blocked, as with Axiom:
//!   `entropy_bits`/`binary_entropy_bits` are the documented seam where Augur's primitives
//!   land once `tpt-augur` publishes
//! - [x] Estimate expected information gain before escalation
//! - [x] Support information-gain-based candidate selection
//!   ([`information::PriorDistributionScorer`] + `tpt-intellect-reduce` top-K)
//! - [x] Support information-gain-based backend escalation
//! - [x] Support early termination when additional information has insufficient expected value
//! - [x] Stop inference when sufficient confidence is reached
//! - [x] Benchmark information-gain routing (`benches/gain_routing.rs`)
//!
//! Budgeting:
//!
//! - [x] Define intelligence budgets
//! - [x] Define latency budgets
//! - [x] Define compute budgets
//! - [x] Define monetary/token budgets
//! - [x] Prefer cached results where valid ([`cascade::CachedCascade`])
//! - [x] Prefer deterministic computation where sufficient (free/cheap deterministic rungs
//!   sort first; the confidence policy finalizes their answers when they suffice)

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod bandit;
pub mod budget;
pub mod cascade;
pub mod information;
pub mod policies;
pub mod routing;

pub use bandit::{BanditError, BanditSelector, SelectionRecord};
pub use budget::{Budget, BudgetExhaustion, BudgetLedger, Spent};
pub use cascade::{Attempt, CachedCascade, Cascade, CascadeOutcome, EscalationGate, describe};
pub use information::{
    InformationGain, InformationGainGate, InformationPolicy, InvalidInformationGain,
    PriorDistributionScorer, UncertaintyEstimator, binary_entropy_bits, entropy_bits,
};
pub use policies::{
    AbstentionHandling, AbstentionPolicy, ConfidencePolicy, DecisionPolicy, EscalationReason,
    PolicyChain, Ruling,
};
pub use routing::{
    CheapestSufficientSelector, LatencySelector, PrivacySelector, QualityFloorSelector, latency_fit,
};
