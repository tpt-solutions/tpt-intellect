//! Intelligence budgets (todo.md Phase 7, "budgeting").
//!
//! A [`Budget`] caps what an orchestration flow may spend — end-to-end latency, compute,
//! money, and tokens. A [`BudgetLedger`] tracks consumption against a budget and is the
//! enforcement point the cascade consults before dispatching each rung.
//!
//! Accounting uses *declared* estimates (`BackendCapabilities` cost/compute/latency), which
//! keeps the ledger deterministic and testable; real wall-clock instrumentation is layered
//! later. All arithmetic saturates: budgets cap spend, they never panic on overflow.

use core::time::Duration;
use std::sync::Mutex;

/// The resource caps for an orchestration flow (todo.md Phase 7).
///
/// Every dimension is optional; a `None` cap is unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Budget {
    /// Maximum end-to-end latency (todo.md Phase 7, "latency budgets").
    pub max_latency: Option<Duration>,
    /// Maximum compute spend in relative compute units ("compute budgets").
    pub max_compute_units: Option<f64>,
    /// Maximum monetary spend in relative cost units ("monetary budgets").
    pub max_cost_units: Option<f64>,
    /// Maximum token spend ("token budgets") for token-metered backends.
    pub max_tokens: Option<u64>,
}

impl Budget {
    /// A budget with no caps at all.
    #[must_use]
    pub fn unbounded() -> Self {
        Self::default()
    }

    /// Caps end-to-end latency.
    #[must_use]
    pub fn with_max_latency(mut self, max_latency: Duration) -> Self {
        self.max_latency = Some(max_latency);
        self
    }

    /// Caps compute spend.
    #[must_use]
    pub fn with_max_compute(mut self, units: f64) -> Self {
        self.max_compute_units = Some(units);
        self
    }

    /// Caps monetary spend.
    #[must_use]
    pub fn with_max_cost(mut self, units: f64) -> Self {
        self.max_cost_units = Some(units);
        self
    }

    /// Caps token spend.
    #[must_use]
    pub fn with_max_tokens(mut self, tokens: u64) -> Self {
        self.max_tokens = Some(tokens);
        self
    }
}

/// What has been consumed so far. Every counter saturates at the budget's cap.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spent {
    /// Accumulated latency charges.
    pub latency: Duration,
    /// Accumulated compute units.
    pub compute_units: f64,
    /// Accumulated cost units.
    pub cost_units: f64,
    /// Accumulated tokens.
    pub tokens: u64,
}

/// A chargeable budget: thread-safe interior state, so one ledger can gate a cascade
/// shared across threads.
#[derive(Debug)]
pub struct BudgetLedger {
    budget: Budget,
    spent: Mutex<Spent>,
}

impl BudgetLedger {
    /// Constructs a ledger against `budget`, with nothing spent yet.
    #[must_use]
    pub fn new(budget: Budget) -> Self {
        Self {
            budget,
            spent: Mutex::new(Spent::default()),
        }
    }

    /// The budget this ledger enforces.
    #[must_use]
    pub fn budget(&self) -> &Budget {
        &self.budget
    }

    /// A snapshot of consumption so far.
    #[must_use]
    pub fn spent(&self) -> Spent {
        *self
            .spent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Returns `true` if a charge of the given declared estimates would keep every capped
    /// dimension within budget.
    #[must_use]
    pub fn can_afford(&self, cost_units: f64, compute_units: f64, latency: Duration) -> bool {
        let spent = self.spent();
        if let Some(max) = self.budget.max_cost_units {
            if spent.cost_units + cost_units > max {
                return false;
            }
        }
        if let Some(max) = self.budget.max_compute_units {
            if spent.compute_units + compute_units > max {
                return false;
            }
        }
        if let Some(max) = self.budget.max_latency {
            if spent.latency.saturating_add(latency) > max {
                return false;
            }
        }
        true
    }

    /// Records a charge. Dimensions without a cap accumulate unboundedly (visible in
    /// [`BudgetLedger::spent`]); capped ones saturate at their cap.
    pub fn charge(&self, cost_units: f64, compute_units: f64, latency: Duration) {
        let mut spent = self
            .spent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        spent.cost_units += cost_units;
        spent.compute_units += compute_units;
        spent.latency = spent.latency.saturating_add(latency);
        if let Some(max) = self.budget.max_cost_units {
            spent.cost_units = spent.cost_units.min(max);
        }
        if let Some(max) = self.budget.max_compute_units {
            spent.compute_units = spent.compute_units.min(max);
        }
    }

    /// Records a token charge, saturating at the token cap.
    pub fn charge_tokens(&self, tokens: u64) {
        let mut spent = self
            .spent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        spent.tokens = spent.tokens.saturating_add(tokens);
        if let Some(max) = self.budget.max_tokens {
            spent.tokens = spent.tokens.min(max);
        }
    }
}

/// What a cascade does when the budget runs out mid-escalation.
///
/// The safe default abstains: an answer the policy deemed insufficient is never silently
/// promoted to final just because the money ran out. Best-effort mode returns the strongest
/// answer seen so far, for callers who explicitly prefer an imperfect answer to none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum BudgetExhaustion {
    /// Abstain when the budget cannot fund the next escalation (default).
    #[default]
    Abstain,
    /// Return the best answer seen so far, flagged as best-effort.
    AcceptBestEffort,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbounded_budget_affords_everything() {
        let ledger = BudgetLedger::new(Budget::unbounded());
        assert!(ledger.can_afford(f64::MAX, f64::MAX, Duration::from_secs(u64::MAX)));
        ledger.charge(1.0, 1.0, Duration::from_secs(1));
        assert_eq!(ledger.spent().cost_units, 1.0);
        assert_eq!(ledger.spent().latency, Duration::from_secs(1));
    }

    #[test]
    fn capped_dimensions_enforce() {
        let ledger = BudgetLedger::new(
            Budget::unbounded()
                .with_max_cost(2.0)
                .with_max_compute(3.0)
                .with_max_latency(Duration::from_millis(100)),
        );
        assert!(ledger.can_afford(1.0, 1.0, Duration::from_millis(50)));
        ledger.charge(1.0, 1.0, Duration::from_millis(50));

        // Each dimension independently hits its cap.
        assert!(!ledger.can_afford(1.5, 1.0, Duration::from_millis(10)));
        assert!(!ledger.can_afford(0.5, 2.5, Duration::from_millis(10)));
        assert!(!ledger.can_afford(0.5, 1.0, Duration::from_millis(60)));
        assert!(ledger.can_afford(0.5, 1.0, Duration::from_millis(50)));

        ledger.charge(1.0, 1.0, Duration::from_millis(50));
        let spent = ledger.spent();
        assert_eq!(spent.cost_units, 2.0, "saturates at the cap");
        assert_eq!(spent.latency, Duration::from_millis(100));
    }

    #[test]
    fn tokens_saturate_at_cap() {
        let ledger = BudgetLedger::new(Budget::unbounded().with_max_tokens(100));
        ledger.charge_tokens(80);
        ledger.charge_tokens(80);
        assert_eq!(ledger.spent().tokens, 100);
    }
}
