//! The Intelligence IR representation (todo.md Phase 13, spec §26).
//!
//! The IR is a serialisable, composable description of an intelligence task — the artefact
//! a future compiler, optimiser or planner consumes before anything executes. It reuses the
//! workspace's existing vocabulary rather than inventing parallel types:
//!
//! | spec §26 concept      | IR type                                             |
//! |-----------------------|-----------------------------------------------------|
//! | inputs                | [`IrInput`] (schema-less [`Value`] payload)         |
//! | questions             | [`IrQuestion`] (over `DecisionKind`)                |
//! | candidate sets        | [`IrCandidateSet`] / [`IrCandidate`]                |
//! | constraints           | [`IrConstraints`] (over `RequestConstraints`)       |
//! | evidence              | [`IrEvidence`]                                      |
//! | decision operations   | [`IrStep::Decide`]                                  |
//! | decisions (results)   | [`IrDecision`]                                      |
//! | backend requirements  | [`BackendRequirement`]                              |
//! | composition           | [`IrPipeline`] (ordered steps)                      |
//! | uncertainty           | the confidence carried by [`IrDecision`]            |
//!
//! Composition is deliberately a *linear pipeline* for this initial representation: steps
//! execute in order, each seeing the state left by the previous one (candidate set and last
//! decision). DAGs, branching and loops are future work — recorded in the module docs of
//! the `optimize` module as open optimisation/planning problems.

use core::time::Duration;

use tpt_intellect_backend::QualityTier;
use tpt_intellect_core::{BackendId, Decision, DecisionKind, RequestConstraints, Value};

/// The question an intelligence task asks (todo.md Phase 13, "represent questions").
pub type IrQuestion = DecisionKind;

/// A schema-less input payload (todo.md Phase 13, "represent inputs").
pub type IrInput = Value;

/// Supplemental evidence, distinct from the input (todo.md Phase 13, "represent evidence").
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IrEvidence {
    /// The evidence items, in order.
    pub items: Vec<Value>,
}

impl IrEvidence {
    /// Constructs evidence from a list of values.
    #[must_use]
    pub fn new(items: Vec<Value>) -> Self {
        Self { items }
    }

    /// The number of evidence items.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if there is no evidence.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// One candidate in an IR candidate set (todo.md Phase 13, "represent candidate sets").
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IrCandidate {
    /// A stable identifier, preserved through reduction so results map back.
    pub id: Option<String>,
    /// The candidate payload.
    pub value: Value,
}

impl IrCandidate {
    /// Constructs a candidate with an id.
    #[must_use]
    pub fn with_id(id: impl Into<String>, value: Value) -> Self {
        Self {
            id: Some(id.into()),
            value,
        }
    }

    /// Constructs a candidate without an id.
    #[must_use]
    pub fn new(value: Value) -> Self {
        Self { id: None, value }
    }
}

/// An ordered candidate set.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IrCandidateSet {
    /// The candidates, in the caller's preferred order.
    pub candidates: Vec<IrCandidate>,
}

impl IrCandidateSet {
    /// Constructs a set from candidates.
    #[must_use]
    pub fn new(candidates: Vec<IrCandidate>) -> Self {
        Self { candidates }
    }

    /// The number of candidates.
    #[must_use]
    pub fn len(&self) -> usize {
        self.candidates.len()
    }

    /// Returns `true` if the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }
}

/// Request constraints in the IR (todo.md Phase 13, "represent constraints").
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IrConstraints(pub RequestConstraints);

/// What a backend must satisfy to execute a decide step (todo.md Phase 13, "represent
/// backend requirements").
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackendRequirement {
    /// The decision kind the backend must support.
    pub question: IrQuestion,
    /// The minimum declared quality tier.
    pub minimum_quality: Option<QualityTier>,
    /// A hard latency bound; backends without a declared latency are excluded.
    pub max_latency: Option<Duration>,
    /// Whether the backend must run locally (no egress).
    pub local_only: bool,
    /// Capability tags the backend must advertise.
    pub required_tags: Vec<String>,
    /// Whether the backend must declare itself deterministic (replay-eligible).
    pub deterministic_only: bool,
    /// A concrete backend pin: when set, only this backend satisfies the requirement.
    pub pinned_backend: Option<BackendId>,
}

impl BackendRequirement {
    /// A requirement asking only for `question` support.
    #[must_use]
    pub fn supports(question: IrQuestion) -> Self {
        Self {
            question,
            minimum_quality: None,
            max_latency: None,
            local_only: false,
            required_tags: Vec::new(),
            deterministic_only: false,
            pinned_backend: None,
        }
    }

    /// Sets the minimum quality tier.
    #[must_use]
    pub fn with_minimum_quality(mut self, minimum_quality: QualityTier) -> Self {
        self.minimum_quality = Some(minimum_quality);
        self
    }

    /// Sets a latency bound.
    #[must_use]
    pub fn with_max_latency(mut self, max_latency: Duration) -> Self {
        self.max_latency = Some(max_latency);
        self
    }

    /// Requires a local backend.
    #[must_use]
    pub fn local_only(mut self) -> Self {
        self.local_only = true;
        self
    }

    /// Requires capability tags.
    #[must_use]
    pub fn with_required_tags(mut self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.required_tags = tags.into_iter().map(Into::into).collect();
        self
    }

    /// Requires a deterministic backend.
    #[must_use]
    pub fn deterministic_only(mut self) -> Self {
        self.deterministic_only = true;
        self
    }

    /// Pins the requirement to one concrete backend.
    #[must_use]
    pub fn pinned_to(mut self, backend: BackendId) -> Self {
        self.pinned_backend = Some(backend);
        self
    }

    /// Checks the requirement against declared capabilities, returning the reasons it is
    /// unsatisfied (empty means satisfied).
    #[must_use]
    pub fn unsatisfied_reasons(
        &self,
        backend: &dyn tpt_intellect_backend::BackendInfo,
    ) -> Vec<String> {
        let capabilities = backend.capabilities();
        let mut reasons = Vec::new();
        if let Some(pinned) = &self.pinned_backend {
            if backend.id() != pinned {
                reasons.push(format!("pinned to {pinned:?}"));
            }
        }
        if !capabilities.supports(self.question) {
            reasons.push(format!("does not support {:?}", self.question));
        }
        if let Some(minimum) = self.minimum_quality {
            if capabilities.quality < minimum {
                reasons.push(format!(
                    "quality {:?} below {:?}",
                    capabilities.quality, minimum
                ));
            }
        }
        if let (Some(bound), Some(expected)) = (self.max_latency, capabilities.expected_latency) {
            if expected > bound {
                reasons.push(format!("declared latency exceeds {bound:?}"));
            }
        }
        if self.local_only && !capabilities.runs_locally {
            reasons.push("not local".to_owned());
        }
        for tag in &self.required_tags {
            if !capabilities.tags.contains(tag) {
                reasons.push(format!("missing tag '{tag}'"));
            }
        }
        if self.deterministic_only && !capabilities.tags.contains("deterministic") {
            reasons.push("not declared deterministic".to_owned());
        }
        reasons
    }
}

/// A decision, as the IR records it (todo.md Phase 13, "represent decisions"): the typed
/// outcome, its confidence (the uncertainty), and the question it answers.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IrDecision {
    /// The question this decision answers.
    pub question: IrQuestion,
    /// The typed decision with its confidence.
    pub decision: Decision<Value>,
    /// The backend that produced it, when known.
    pub backend: Option<BackendId>,
}

/// One step of a pipeline (todo.md Phase 13, "represent composition").
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[allow(clippy::large_enum_variant)]
// Decide is the dominant variant in practice; boxing
// it would penalise every pipeline to quieten a size-difference lint.
#[non_exhaustive]
pub enum IrStep {
    /// Ask a question over input, candidates and evidence, subject to constraints, on a
    /// backend satisfying the requirement.
    Decide {
        /// Step identifier (unique within a pipeline).
        id: String,
        /// The question.
        question: IrQuestion,
        /// The structured input.
        input: IrInput,
        /// The candidate set.
        candidates: IrCandidateSet,
        /// Supplemental evidence.
        evidence: IrEvidence,
        /// Request constraints.
        constraints: IrConstraints,
        /// What the executing backend must satisfy.
        requirement: BackendRequirement,
        /// The confidence the answer must meet (the backend abstains otherwise).
        minimum_confidence: Option<f64>,
    },
    /// Prune the current candidate set to the `keep` most relevant candidates. When a
    /// previous decision carries a distribution, relevance is its probability mass;
    /// otherwise the set is truncated in order.
    Reduce {
        /// Step identifier.
        id: String,
        /// How many candidates survive.
        keep: usize,
    },
    /// Require the last decision's confidence to meet a floor; the pipeline abstains
    /// otherwise.
    Gate {
        /// Step identifier.
        id: String,
        /// The confidence floor, in `[0.0, 1.0]`.
        minimum_confidence: f64,
    },
}

impl IrStep {
    /// The step's identifier.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Decide { id, .. } | Self::Reduce { id, .. } | Self::Gate { id, .. } => id,
        }
    }
}

/// A composed intelligence program: ordered steps over shared execution state
/// (todo.md Phase 13, "represent composition").
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IrPipeline {
    /// The pipeline's name.
    pub name: String,
    /// The steps, in execution order.
    pub steps: Vec<IrStep>,
}

impl IrPipeline {
    /// Constructs a named pipeline from steps.
    #[must_use]
    pub fn new(name: impl Into<String>, steps: Vec<IrStep>) -> Self {
        Self {
            name: name.into(),
            steps,
        }
    }

    /// The number of steps.
    #[must_use]
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Returns `true` if the pipeline has no steps.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirement_checks_against_declarations() {
        use tpt_intellect_backend::{BackendCapabilities, BackendInfo, Health};
        struct Fake {
            caps: BackendCapabilities,
        }
        impl BackendInfo for Fake {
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

        let capable = Fake {
            caps: BackendCapabilities::new(BackendId::new("edge"))
                .supporting(DecisionKind::Binary)
                .running_locally()
                .with_tags(["deterministic", "fraud"])
                .with_quality(QualityTier::Economy),
        };
        let requirement = BackendRequirement::supports(DecisionKind::Binary)
            .local_only()
            .deterministic_only()
            .with_required_tags(["fraud"]);

        assert!(requirement.unsatisfied_reasons(&capable).is_empty());

        let demanding = requirement
            .clone()
            .with_minimum_quality(QualityTier::Premium)
            .pinned_to(BackendId::new("cloud"));
        let reasons = demanding.unsatisfied_reasons(&capable);
        assert_eq!(reasons.len(), 2, "quality and pin both fail: {reasons:?}");
    }
}
