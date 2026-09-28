//! The intelligence request model (spec §8).
//!
//! A request bundles structured input, the kind of question being asked, the candidates it
//! ranges over (where applicable), and the constraints the caller places on the answer. Nothing
//! here names a model, a vendor, or a prompt: those are backend concerns introduced in later
//! phases.

use crate::confidence::ConfidenceRequirement;
use core::time::Duration;

/// A schema-less structured value, used both for request input and for supplied evidence.
///
/// This exists so `tpt-intellect` has a vendor-neutral structured representation to hand to a
/// backend instead of a rendered prompt string (spec §2).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Value {
    /// The absence of a value.
    Null,
    /// A boolean.
    Bool(bool),
    /// A numeric value.
    Number(f64),
    /// A text value.
    Text(String),
    /// An ordered list of values.
    List(Vec<Value>),
    /// A set of named fields.
    Fields(Vec<(String, Value)>),
}

/// Structured input to an intelligence primitive: the facts the decision is made over.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StructuredInput {
    /// The input payload.
    pub value: Value,
}

impl StructuredInput {
    /// Wraps `value` as structured input.
    #[must_use]
    pub fn new(value: Value) -> Self {
        Self { value }
    }
}

/// The class of question being asked of an intelligence primitive (spec §6).
///
/// This mirrors [`crate::decision::DecisionOutcome`] without an abstention arm: a request
/// states what kind of decision is wanted, and abstention is always a valid *response* to any
/// of them, never something a caller asks for directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum DecisionKind {
    /// A binary decision.
    Binary,
    /// A choice among candidates.
    Choice,
    /// A ranking of candidates.
    Ranking,
    /// A numerical score.
    Score,
    /// An estimate of a value.
    Estimate,
    /// A single- or multi-label classification.
    Classification,
    /// A prediction of a future or unknown state.
    Prediction,
    /// A comparison between two alternatives.
    Comparison,
}

/// A single candidate under consideration by a choice, ranking, or comparison request.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Candidate<T> {
    /// An optional caller-assigned identifier, stable across requests, useful for correlating
    /// a candidate with application-side records independent of `value`'s equality semantics.
    pub id: Option<String>,
    /// The candidate value itself.
    pub value: T,
}

impl<T> Candidate<T> {
    /// Constructs a candidate with no identifier.
    #[must_use]
    pub fn new(value: T) -> Self {
        Self { id: None, value }
    }

    /// Constructs a candidate with an identifier.
    #[must_use]
    pub fn with_id(id: impl Into<String>, value: T) -> Self {
        Self {
            id: Some(id.into()),
            value,
        }
    }
}

/// Resource, latency and backend constraints placed on a request (spec §8, §12).
///
/// Backend selection policy (Phase 7) interprets these; `tpt-intellect-core` only defines their
/// shape.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RequestConstraints {
    /// The maximum acceptable end-to-end latency, if any.
    pub max_latency: Option<Duration>,
    /// Whether the request must be served by a local (non-networked) backend.
    pub local_only: bool,
    /// The maximum number of candidates a backend may consider, if bounded.
    pub max_candidates: Option<usize>,
    /// Free-form capability tags a backend must advertise to be eligible. The canonical
    /// capability vocabulary lives in `tpt-intellect-backend`'s `BackendCapabilities`; this
    /// remains a plain string set so `tpt-intellect-core` stays backend-agnostic.
    pub required_capabilities: Vec<String>,
}

/// A request to an intelligence primitive (spec §8).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IntelligenceRequest<T> {
    /// The structured input the decision is made over.
    pub input: StructuredInput,
    /// The kind of question being asked.
    pub question: DecisionKind,
    /// Candidates under consideration, where `question` requires them (choice, ranking,
    /// comparison). Empty for questions that do not range over candidates (binary, score,
    /// estimate).
    pub candidates: Vec<Candidate<T>>,
    /// Supplementary evidence supplied by the caller, distinct from `input`.
    pub evidence: Vec<StructuredInput>,
    /// Optional free-form context (e.g. task description) supplementing `input`.
    pub context: Option<String>,
    /// The minimum confidence the response must meet, if any.
    pub confidence: Option<ConfidenceRequirement>,
    /// Latency, locality and capability constraints on how the request may be served.
    pub constraints: RequestConstraints,
}

impl<T> IntelligenceRequest<T> {
    /// Constructs a request for `question` over `input`, with default constraints and no
    /// candidates, evidence, context or confidence requirement.
    #[must_use]
    pub fn new(input: StructuredInput, question: DecisionKind) -> Self {
        Self {
            input,
            question,
            candidates: Vec::new(),
            evidence: Vec::new(),
            context: None,
            confidence: None,
            constraints: RequestConstraints::default(),
        }
    }

    /// Sets the candidate set.
    #[must_use]
    pub fn with_candidates(mut self, candidates: Vec<Candidate<T>>) -> Self {
        self.candidates = candidates;
        self
    }

    /// Sets the minimum required confidence.
    #[must_use]
    pub fn with_confidence(mut self, confidence: ConfidenceRequirement) -> Self {
        self.confidence = Some(confidence);
        self
    }

    /// Sets the request constraints.
    #[must_use]
    pub fn with_constraints(mut self, constraints: RequestConstraints) -> Self {
        self.constraints = constraints;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_constraints_are_unconstrained() {
        let c = RequestConstraints::default();
        assert!(c.max_latency.is_none());
        assert!(!c.local_only);
        assert!(c.max_candidates.is_none());
        assert!(c.required_capabilities.is_empty());
    }

    #[test]
    fn builder_methods_set_fields() {
        let req = IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Choice)
            .with_candidates(vec![Candidate::new(1), Candidate::with_id("b", 2)]);
        assert_eq!(req.candidates.len(), 2);
        assert_eq!(req.candidates[1].id.as_deref(), Some("b"));
    }
}
