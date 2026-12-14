//! The ensemble: multiple simultaneous backends combined into one (todo.md Phase 8).
//!
//! An [`Ensemble`] is itself an [`IntelligenceBackend`]: it asks every member the same
//! question — concurrently, under the backend contract's `Send + Sync` guarantee — and
//! combines the answers with a [`CombinationStrategy`].
//! Because it implements the backend trait, an ensemble composes with everything upstream:
//! cascades can route to one, caches can cache its answers, and ensembles can nest.
//!
//! Member handling:
//!
//! * a member that answers participates; an *abstaining* member simply does not vote
//!   (spec §19 — "does not know" is a value, and abstainers are excluded from the count);
//! * a member that *fails* is skipped like an abstention, and both count against quorum;
//! * when usable responses fall below the [`QuorumPolicy`], the ensemble reports an
//!   execution failure rather than combining an unrepresentative sample.

use std::sync::{Mutex, OnceLock};

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend, QualityTier,
};
use tpt_intellect_core::{BackendId, DecisionKind, IntelligenceRequest, IntelligenceResponse};

use crate::strategy::{CombinationStrategy, MemberResponse};

/// Every decision kind a backend can be asked about.
fn all_kinds() -> impl Iterator<Item = DecisionKind> {
    [
        DecisionKind::Binary,
        DecisionKind::Choice,
        DecisionKind::Ranking,
        DecisionKind::Score,
        DecisionKind::Estimate,
        DecisionKind::Classification,
        DecisionKind::Prediction,
        DecisionKind::Comparison,
    ]
    .into_iter()
}

/// Why an ensemble could not produce a combined answer.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum EnsembleError {
    /// Fewer members responded (answered, non-abstaining) than the quorum requires.
    QuorumNotMet {
        /// The quorum that was required.
        required: usize,
        /// The number of usable responses actually gathered.
        gathered: usize,
    },
    /// Members produced answers that cannot be combined (different outcome kinds, or a
    /// kind the strategy does not handle).
    Incombinable {
        /// What is wrong.
        reason: String,
    },
}

impl core::fmt::Display for EnsembleError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::QuorumNotMet { required, gathered } => {
                write!(
                    f,
                    "quorum not met: {gathered} usable responses, {required} required"
                )
            }
            Self::Incombinable { reason } => write!(f, "responses cannot be combined: {reason}"),
        }
    }
}

impl core::error::Error for EnsembleError {}

/// How many members must answer before the ensemble will combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuorumPolicy {
    minimum_responses: usize,
}

impl QuorumPolicy {
    /// Requires at least `minimum_responses` usable member responses.
    ///
    /// # Panics
    /// Panics if `minimum_responses` is zero — a quorum of zero is meaningless.
    #[must_use]
    pub fn at_least(minimum_responses: usize) -> Self {
        assert!(
            minimum_responses >= 1,
            "quorum must require at least one response"
        );
        Self { minimum_responses }
    }

    /// Requires every member to answer.
    #[must_use]
    pub fn unanimous() -> Self {
        Self::at_least(usize::MAX)
    }

    /// The required number of usable responses.
    #[must_use]
    pub fn minimum_responses(&self) -> usize {
        self.minimum_responses
    }
}

impl Default for QuorumPolicy {
    fn default() -> Self {
        Self::at_least(1)
    }
}

/// One member of an ensemble: a backend and the weight its answers carry in combination.
#[derive(Clone, Copy)]
pub struct EnsembleMember<'a, T> {
    /// The member backend.
    pub backend: &'a (dyn IntelligenceBackend<T> + 'a),
    /// The member's vote weight (any non-negative finite value; strategies normalise).
    pub weight: f64,
}

impl<T> core::fmt::Debug for EnsembleMember<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EnsembleMember")
            .field("backend", &self.backend.id().0)
            .field("weight", &self.weight)
            .finish()
    }
}

impl<'a, T> EnsembleMember<'a, T> {
    /// Constructs an equally-weighted member.
    #[must_use]
    pub fn new(backend: &'a (dyn IntelligenceBackend<T> + 'a)) -> Self {
        Self {
            backend,
            weight: 1.0,
        }
    }

    /// Sets the member's weight.
    #[must_use]
    pub fn with_weight(mut self, weight: f64) -> Self {
        self.weight = weight;
        self
    }
}

/// A panel of backends combined into a single backend (todo.md Phase 8, "define ensemble
/// backend").
///
/// The ensemble's own capabilities are derived from its members: decision kinds are the
/// *intersection* (combination needs every voice), quality is the weakest member's tier,
/// costs sum, and expected latency is the slowest member (parallel dispatch waits for all).
pub struct Ensemble<'a, T> {
    id: BackendId,
    members: Vec<EnsembleMember<'a, T>>,
    strategy: &'a dyn CombinationStrategy<T>,
    quorum: QuorumPolicy,
    sequential: bool,
    capabilities: OnceLock<BackendCapabilities>,
}

impl<'a, T> Ensemble<'a, T>
where
    T: Clone + Send + Sync,
{
    /// Constructs an ensemble over `members`, combining with `strategy`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        members: Vec<EnsembleMember<'a, T>>,
        strategy: &'a dyn CombinationStrategy<T>,
    ) -> Self {
        let ensemble = Self {
            id: BackendId::new(id),
            members,
            strategy,
            quorum: QuorumPolicy::default(),
            sequential: false,
            capabilities: OnceLock::new(),
        };
        // Warm the derived capabilities eagerly: capabilities are declared "fixed for the
        // life of the instance", so the intersection is computed once, up front.
        let _ = ensemble.capabilities();
        ensemble
    }

    /// Sets the quorum policy (default: at least one usable response).
    #[must_use]
    pub fn with_quorum(mut self, quorum: QuorumPolicy) -> Self {
        self.quorum = quorum;
        self
    }

    /// Dispatches to members sequentially on the calling thread instead of concurrently.
    /// Useful for tiny ensembles and for benchmarking the concurrency overhead.
    #[must_use]
    pub fn sequential(mut self) -> Self {
        self.sequential = true;
        self
    }

    /// The member count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Returns `true` if the ensemble has no members (it cannot answer anything).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    fn derive_capabilities(&self) -> BackendCapabilities {
        let mut kinds: Vec<DecisionKind> = all_kinds()
            .filter(|kind| {
                self.members
                    .iter()
                    .all(|member| member.backend.capabilities().supports(*kind))
            })
            .collect();
        kinds.sort();
        let capabilities = BackendCapabilities::new(self.id.clone())
            .with_costs(
                self.members
                    .iter()
                    .map(|member| member.backend.capabilities().cost_units)
                    .sum(),
                self.members
                    .iter()
                    .map(|member| member.backend.capabilities().compute_units)
                    .sum(),
            )
            .with_quality(
                self.members
                    .iter()
                    .map(|member| member.backend.capabilities().quality)
                    .min()
                    .unwrap_or(QualityTier::Standard),
            );
        let mut capabilities = capabilities;
        capabilities.decision_kinds = kinds.into_iter().collect();
        // Parallel dispatch waits for the slowest declared member.
        capabilities.expected_latency = self
            .members
            .iter()
            .filter_map(|member| member.backend.capabilities().expected_latency)
            .max();
        capabilities
    }

    /// Asks one member; `None` for failures and abstentions (they do not vote).
    fn ask(
        &self,
        member: &EnsembleMember<'a, T>,
        request: &IntelligenceRequest<T>,
    ) -> Option<MemberResponse<T>> {
        let response = member.backend.decide(request).ok()?;
        if response.decision.is_abstention() {
            return None;
        }
        Some(MemberResponse {
            backend: member.backend.id().clone(),
            weight: member.weight,
            response,
        })
    }

    fn gather(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<Vec<MemberResponse<T>>, EnsembleError> {
        let mut usable: Vec<MemberResponse<T>> = Vec::with_capacity(self.members.len());

        if self.sequential || self.members.len() == 1 {
            for member in &self.members {
                if let Some(response) = self.ask(member, request) {
                    usable.push(response);
                }
            }
        } else {
            // Concurrent dispatch: members answer simultaneously (spec §15; the backend
            // contract requires Send + Sync precisely for this).
            let slots: Mutex<Vec<Option<MemberResponse<T>>>> =
                Mutex::new((0..self.members.len()).map(|_| None).collect());
            std::thread::scope(|scope| {
                for (position, member) in self.members.iter().enumerate() {
                    // `position` is copied in; `slots` is borrowed by reference (locks
                    // take references), and references are `Copy`, so the `move` is safe.
                    let slots = &slots;
                    scope.spawn(move || {
                        let response = self.ask(member, request);
                        let mut guard = slots
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        guard[position] = response;
                    });
                }
            });
            let slots = slots
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            usable.extend(slots.into_iter().flatten());
        }

        let required = self.quorum.minimum_responses.min(self.members.len());
        if usable.len() < required {
            return Err(EnsembleError::QuorumNotMet {
                required,
                gathered: usable.len(),
            });
        }
        Ok(usable)
    }

    fn combined_metadata(
        &self,
        usable: &[MemberResponse<T>],
    ) -> tpt_intellect_core::ResultMetadata {
        let roster: Vec<String> = usable
            .iter()
            .map(|member| {
                format!(
                    "{}={:.3}",
                    member.backend.0,
                    member.response.decision.confidence.value()
                )
            })
            .collect();
        tpt_intellect_core::ResultMetadata {
            backend: self.id.clone(),
            model: None,
            model_version: None,
            latency: None,
            request_id: None,
            diagnostics: Some(format!("ensemble [{}]", roster.join(", "))),
        }
    }
}

impl<T: Clone + Send + Sync> BackendInfo for Ensemble<'_, T> {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn capabilities(&self) -> &BackendCapabilities {
        self.capabilities.get_or_init(|| self.derive_capabilities())
    }

    fn health(&self) -> Health {
        let serving = self
            .members
            .iter()
            .filter(|member| member.backend.health().is_serving())
            .count();
        match serving {
            0 => Health::Unavailable {
                reason: "no members serving".to_owned(),
            },
            serving if serving == self.members.len() => Health::Ready,
            serving => Health::Degraded {
                reason: format!("{serving}/{} members serving", self.members.len()),
            },
        }
    }
}

impl<T: Clone + Send + Sync> IntelligenceBackend<T> for Ensemble<'_, T> {
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        if self.members.is_empty() {
            return Err(BackendError::ExecutionFailed {
                reason: "ensemble has no members".to_owned(),
            });
        }
        let usable = self
            .gather(request)
            .map_err(|error| BackendError::ExecutionFailed {
                reason: error.to_string(),
            })?;
        let combined =
            self.strategy
                .combine(&usable)
                .map_err(|error| BackendError::ExecutionFailed {
                    reason: error.to_string(),
                })?;
        Ok(IntelligenceResponse::new(
            combined,
            self.combined_metadata(&usable),
        ))
    }

    fn start(&mut self) -> Result<(), BackendError> {
        // Members own their own lifecycles; the ensemble has nothing of its own to start.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::StructuredInput;
    use tpt_intellect_core::Value;

    #[test]
    fn quorum_policy_basics() {
        assert_eq!(QuorumPolicy::at_least(2).minimum_responses(), 2);
        assert_eq!(QuorumPolicy::unanimous().minimum_responses(), usize::MAX);
        assert_eq!(QuorumPolicy::default().minimum_responses(), 1);
    }

    #[test]
    #[should_panic(expected = "quorum must require at least one response")]
    fn zero_quorum_panics() {
        let _ = QuorumPolicy::at_least(0);
    }

    #[test]
    fn ensemble_error_display_is_informative() {
        let error = EnsembleError::QuorumNotMet {
            required: 2,
            gathered: 1,
        };
        assert_eq!(
            error.to_string(),
            "quorum not met: 1 usable responses, 2 required"
        );
        assert!(
            EnsembleError::Incombinable {
                reason: "kinds differ".to_owned(),
            }
            .to_string()
            .contains("kinds differ")
        );
        let _ =
            IntelligenceRequest::<()>::new(StructuredInput::new(Value::Null), DecisionKind::Binary);
    }

    #[test]
    fn all_kinds_covers_the_vocabulary() {
        assert_eq!(all_kinds().count(), 8);
    }
}
