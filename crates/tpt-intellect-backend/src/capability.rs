//! The canonical backend capability vocabulary (todo.md Phase 3).
//!
//! `tpt-intellect-core`'s `RequestConstraints::required_capabilities` is deliberately a plain
//! string set; this module defines what those strings mean (the canonical capability
//! vocabulary) and how a backend's advertised [`BackendCapabilities`] are checked against a
//! request's constraints — the "capability discovery" story: a caller asks a backend for its
//! capabilities once, and every subsequent routing decision is a local, allocation-free check.

use core::time::Duration;
use std::collections::BTreeSet;

use tpt_intellect_core::{BackendId, DecisionKind, RequestConstraints};

/// The declared answer quality of a backend, used by quality-constrained routing.
///
/// Tiers are ordered: `Economy < Standard < Premium`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum QualityTier {
    /// Cheap, lower-quality answers (distilled or quantised specialist models).
    Economy,
    /// The ordinary quality tier.
    #[default]
    Standard,
    /// The best available quality (frontier models, full-precision ensembles).
    Premium,
}

/// What a backend can do, discovered at dispatch time via
/// `IntelligenceBackend::capabilities` (`crate::IntelligenceBackend`).
///
/// Capabilities are fixed for the life of a backend instance; operational state lives in
/// `Health` (`crate::Health`) instead.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackendCapabilities {
    /// The backend identifier these capabilities describe.
    pub backend: BackendId,
    /// The model identifier, where the backend is model-based.
    pub model: Option<String>,
    /// The model or backend version, where applicable.
    pub model_version: Option<String>,
    /// The decision kinds the backend answers. Every kind advertised here must actually be
    /// answerable (the conformance suite, `crate::conformance`, verifies this).
    pub decision_kinds: BTreeSet<DecisionKind>,
    /// The largest candidate set the backend accepts, if bounded.
    pub max_candidates: Option<usize>,
    /// Whether the backend runs locally (no network egress), satisfying
    /// `RequestConstraints::local_only`.
    pub runs_locally: bool,
    /// Free-form capability tags, matched against
    /// `RequestConstraints::required_capabilities`. Canonical tags are lowercase and
    /// hyphenated (e.g. `"gpu"`, `"offline"`, `"deterministic"`); unknown tags are matched
    /// verbatim, so vendor-specific vocabularies work without changes here.
    pub tags: BTreeSet<String>,
    /// Declared answer-quality tier, used by quality-constrained selection.
    pub quality: QualityTier,
    /// Declared monetary cost per request, in relative cost units (dimensionless; `0.0` for
    /// free local computation). Used by cost-ranked selection and budget accounting.
    pub cost_units: f64,
    /// Declared compute cost per request, in relative compute units.
    pub compute_units: f64,
    /// The backend's declared expected latency, used by latency-constrained selection and
    /// budget accounting. `None` means undeclared: such backends are excluded when a
    /// request carries a hard latency bound.
    pub expected_latency: Option<Duration>,
}

impl BackendCapabilities {
    /// Constructs capabilities for `backend` that support no decision kinds and carry no
    /// tags; use the builder methods to declare what the backend can do.
    #[must_use]
    pub fn new(backend: BackendId) -> Self {
        Self {
            backend,
            model: None,
            model_version: None,
            decision_kinds: BTreeSet::new(),
            max_candidates: None,
            runs_locally: false,
            tags: BTreeSet::new(),
            quality: QualityTier::Standard,
            cost_units: 1.0,
            compute_units: 1.0,
            expected_latency: None,
        }
    }

    /// Advertises support for `kind`.
    #[must_use]
    pub fn supporting(mut self, kind: DecisionKind) -> Self {
        self.decision_kinds.insert(kind);
        self
    }

    /// Advertises support for every kind in `kinds`.
    #[must_use]
    pub fn supporting_kinds(mut self, kinds: impl IntoIterator<Item = DecisionKind>) -> Self {
        self.decision_kinds.extend(kinds);
        self
    }

    /// Sets the model identifier and version.
    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>, version: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self.model_version = Some(version.into());
        self
    }

    /// Advertises a candidate bound.
    #[must_use]
    pub fn with_max_candidates(mut self, max_candidates: usize) -> Self {
        self.max_candidates = Some(max_candidates);
        self
    }

    /// Advertises that the backend runs locally.
    #[must_use]
    pub fn running_locally(mut self) -> Self {
        self.runs_locally = true;
        self
    }

    /// Advertises capability tags.
    #[must_use]
    pub fn with_tags(mut self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.tags.extend(tags.into_iter().map(Into::into));
        self
    }

    /// Declares the answer-quality tier.
    #[must_use]
    pub fn with_quality(mut self, quality: QualityTier) -> Self {
        self.quality = quality;
        self
    }

    /// Declares monetary and compute cost per request.
    #[must_use]
    pub fn with_costs(mut self, cost_units: f64, compute_units: f64) -> Self {
        self.cost_units = cost_units;
        self.compute_units = compute_units;
        self
    }

    /// Declares the expected latency.
    #[must_use]
    pub fn with_expected_latency(mut self, expected_latency: Duration) -> Self {
        self.expected_latency = Some(expected_latency);
        self
    }

    /// Returns `true` if the backend answers `kind`.
    #[must_use]
    pub fn supports(&self, kind: DecisionKind) -> bool {
        self.decision_kinds.contains(&kind)
    }

    /// Returns `true` if the backend runs locally (no network egress).
    #[must_use]
    pub fn runs_locally(&self) -> bool {
        self.runs_locally
    }

    /// Checks whether this backend is *capable* of serving a request with `constraints`.
    ///
    /// Latency bounds (`RequestConstraints::max_latency`) are deliberately **not** checked
    /// here: they require runtime measurement rather than declared capability, and are the
    /// concern of routing policy (todo.md Phase 7).
    #[must_use]
    pub fn capability_check(&self, constraints: &RequestConstraints) -> CapabilityMatch {
        let mut reasons = Vec::new();

        if constraints.local_only && !self.runs_locally {
            reasons.push("request requires a local backend".to_owned());
        }
        if let Some(bound) = constraints.max_candidates {
            match self.max_candidates {
                Some(max) if max >= bound => {}
                Some(max) => reasons.push(format!(
                    "request needs {bound} candidates but backend accepts at most {max}"
                )),
                None => {}
            }
        }
        for required in &constraints.required_capabilities {
            if !self.tags.contains(required) {
                reasons.push(format!(
                    "backend does not advertise capability '{required}'"
                ));
            }
        }

        if reasons.is_empty() {
            CapabilityMatch::Eligible
        } else {
            CapabilityMatch::Ineligible { reasons }
        }
    }
}

/// The result of checking request constraints against [`BackendCapabilities`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CapabilityMatch {
    /// The backend is capable of serving the request.
    Eligible,
    /// The backend is not capable; the reasons are human-readable, one per failed check.
    Ineligible {
        /// Why the backend cannot serve the request.
        reasons: Vec<String>,
    },
}

impl CapabilityMatch {
    /// Returns `true` if the match is [`CapabilityMatch::Eligible`].
    #[must_use]
    pub fn is_eligible(&self) -> bool {
        matches!(self, Self::Eligible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capabilities() -> BackendCapabilities {
        BackendCapabilities::new(BackendId::new("reference"))
            .supporting_kinds([DecisionKind::Binary, DecisionKind::Choice])
            .with_model("reference-model", "1.0.0")
            .with_max_candidates(8)
            .running_locally()
            .with_tags(["gpu", "deterministic"])
    }

    #[test]
    fn supports_reports_advertised_kinds() {
        let caps = capabilities();
        assert!(caps.supports(DecisionKind::Binary));
        assert!(caps.supports(DecisionKind::Choice));
        assert!(!caps.supports(DecisionKind::Ranking));
        assert_eq!(caps.model.as_deref(), Some("reference-model"));
    }

    #[test]
    fn unconstrained_requests_are_always_eligible() {
        let caps = capabilities();
        assert!(
            caps.capability_check(&RequestConstraints::default())
                .is_eligible()
        );
    }

    #[test]
    fn constraint_checks_report_every_reason() {
        let caps =
            BackendCapabilities::new(BackendId::new("remote")).supporting(DecisionKind::Score);
        let constraints = RequestConstraints {
            local_only: true,
            max_candidates: Some(4),
            required_capabilities: vec!["gpu".into(), "offline".into()],
            ..RequestConstraints::default()
        };
        let CapabilityMatch::Ineligible { reasons } = caps.capability_check(&constraints) else {
            panic!("expected ineligibility");
        };
        assert_eq!(
            reasons.len(),
            3,
            "local-only, capability tags x2; candidate bound unbounded"
        );
    }

    #[test]
    fn candidate_bound_is_checked_against_advertised_maximum() {
        let caps = capabilities();
        let at_bound = RequestConstraints {
            max_candidates: Some(8),
            ..RequestConstraints::default()
        };
        assert!(caps.capability_check(&at_bound).is_eligible());
        let over_bound = RequestConstraints {
            max_candidates: Some(9),
            ..RequestConstraints::default()
        };
        assert!(!caps.capability_check(&over_bound).is_eligible());
    }

    #[test]
    fn declarations_default_and_build() {
        let default = BackendCapabilities::new(BackendId::new("x"));
        assert_eq!(default.quality, QualityTier::Standard);
        assert_eq!(default.cost_units, 1.0);
        assert_eq!(default.compute_units, 1.0);
        assert!(default.expected_latency.is_none());
        assert!(QualityTier::Economy < QualityTier::Standard);
        assert!(QualityTier::Standard < QualityTier::Premium);

        let declared = BackendCapabilities::new(BackendId::new("y"))
            .with_quality(QualityTier::Premium)
            .with_costs(2.5, 4.0)
            .with_expected_latency(Duration::from_millis(20));
        assert_eq!(declared.quality, QualityTier::Premium);
        assert_eq!(declared.cost_units, 2.5);
        assert_eq!(declared.compute_units, 4.0);
        assert_eq!(declared.expected_latency, Some(Duration::from_millis(20)));
    }

    #[test]
    fn tags_match_verbatim() {
        let caps = capabilities();
        let gpu = RequestConstraints {
            required_capabilities: vec!["gpu".into()],
            ..RequestConstraints::default()
        };
        assert!(caps.capability_check(&gpu).is_eligible());
        let gpu_uppercase = RequestConstraints {
            required_capabilities: vec!["GPU".into()],
            ..RequestConstraints::default()
        };
        assert!(
            !caps.capability_check(&gpu_uppercase).is_eligible(),
            "tags are case-sensitive"
        );
    }
}
