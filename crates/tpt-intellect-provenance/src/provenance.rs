//! The decision provenance record (todo.md Phase 12, "define result provenance").
//!
//! A [`DecisionProvenance`] answers, for one decision: *who* produced it (backend and model
//! identity), *under what configuration*, *how the execution went* (attempts, latency,
//! cache origin), *what the confidence means* (calibration), *which artefact* stands behind
//! the model ([`crate::semantics::LineageRef`]), and *whether it replays* — all bound
//! together by a [`DecisionProvenance::digest`] over every deterministic field.
//!
//! ## Integrity contract
//!
//! The digest is computed over the canonical encoding of every recorded field. Any change to
//! any field changes the digest; identical provenance always produces identical digests
//! (`tests/integrity.rs` enforces both directions). Latency is deliberately **excluded** —
//! it is observational, not deterministic — so a replayed decision carries the same digest
//! as the original.

use core::time::Duration;

use tpt_intellect_backend::{BackendError, IntelligenceBackend};
use tpt_intellect_cache::digest::Fnv1a;
use tpt_intellect_core::{BackendId, IntelligenceRequest, IntelligenceResponse};

use crate::identity::{ConfigRecord, ModelIdentity, RecordedBackend};
use crate::semantics::ConfidenceSemantics;

/// How a decision was executed (todo.md Phase 12, "record execution metadata").
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ExecutionMetadata {
    /// The measured wall-clock time of the producing call (observational only — excluded
    /// from the replay digest).
    pub latency: Option<Duration>,
    /// How many backend calls were made for this decision (a cascade attempt count, an
    /// ensemble of one, …).
    pub attempts: usize,
    /// Whether the decision came from a cache rather than a live backend.
    pub cached: bool,
}

/// The reproducibility facts of a decision (todo.md Phase 12, "support reproducibility
/// metadata").
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ReplayMetadata {
    /// Whether the producing backend declared itself deterministic; only such decisions
    /// are replay-eligible.
    pub deterministic: bool,
    /// The digest over every deterministic provenance field: two decisions with equal
    /// digests were produced by the same backend, model, configuration and lineage.
    pub digest: u64,
}

/// The complete provenance of one decision.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DecisionProvenance {
    /// The backend that produced the decision (todo.md Phase 12, "record backend identity").
    pub backend: BackendId,
    /// The model identity and version.
    pub model: ModelIdentity,
    /// The configuration in force.
    pub configuration: ConfigRecord,
    /// The execution facts.
    pub execution: ExecutionMetadata,
    /// What the reported confidence means (todo.md Phase 12, "define confidence semantics").
    pub confidence_semantics: ConfidenceSemantics,
    /// The artefact lineage behind the model, when declared (todo.md Phase 12, calibration
    /// and lineage metadata).
    pub lineage: Option<crate::semantics::LineageRef>,
    /// The reproducibility facts.
    pub replay: ReplayMetadata,
}

impl DecisionProvenance {
    /// Computes the replay digest over every deterministic field (configuration entries in
    /// their canonical sorted order; latency excluded).
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut digest = Fnv1a::new();
        digest.write_str("tpt-intellect/provenance/1");
        RecordedBackend(self.backend.clone()).feed(&mut digest);
        self.model.feed(&mut digest);
        self.configuration.feed(&mut digest);
        self.confidence_semantics.feed(&mut digest);
        match &self.lineage {
            Some(lineage) => {
                digest.write_bool(true);
                lineage.feed(&mut digest);
            }
            None => digest.write_bool(false),
        }
        digest.write_bool(self.replay.deterministic);
        digest.finish()
    }

    /// Renders the provenance into a diagnostics string suitable for
    /// [`tpt_intellect_core::ResultMetadata::diagnostics`].
    #[must_use]
    pub fn to_diagnostics(&self) -> String {
        let mut parts = vec![
            format!("backend={}", self.backend.0),
            format!("model={}:{}", self.model.name, self.model.version),
        ];
        if let Some(architecture) = &self.model.architecture {
            parts.push(format!("architecture={architecture}"));
        }
        for (key, value) in self.configuration.entries() {
            parts.push(format!("{key}={value}"));
        }
        parts.push(format!("attempts={}", self.execution.attempts));
        if self.execution.cached {
            parts.push("cached=true".to_owned());
        }
        match &self.confidence_semantics {
            ConfidenceSemantics::Raw => parts.push("confidence=raw".to_owned()),
            ConfidenceSemantics::Calibrated {
                method,
                expected_accuracy,
                evaluated_on,
            } => parts.push(format!(
                "confidence=calibrated({method}, expected {:.3}, n={evaluated_on})",
                expected_accuracy.value()
            )),
        }
        if let Some(lineage) = &self.lineage {
            parts.push(format!("lineage={}", lineage.summary()));
        }
        parts.push(format!(
            "replay={}",
            if self.replay.deterministic {
                "deterministic"
            } else {
                "non-deterministic"
            }
        ));
        parts.join(" | ")
    }
}

/// A provenance-collecting frontend for any backend (todo.md Phase 12 integration).
///
/// [`ProvenanceRecorder::record`] times the backend call, pairs the response with the
/// fully-populated [`DecisionProvenance`], and can stamp the rendered provenance into the
/// response's diagnostics. The recorded configuration, model identity, calibration and
/// lineage are declared once at construction; execution facts are captured per call.
pub struct ProvenanceRecorder<'a, T> {
    backend: &'a dyn IntelligenceBackend<T>,
    model: ModelIdentity,
    configuration: ConfigRecord,
    calibration: Option<ConfidenceSemantics>,
    lineage: Option<crate::semantics::LineageRef>,
    deterministic: bool,
    _request: PhantomData<fn(&T)>,
}

impl<T> core::fmt::Debug for ProvenanceRecorder<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ProvenanceRecorder")
            .field("model", &self.model)
            .field("deterministic", &self.deterministic)
            .finish_non_exhaustive()
    }
}

impl<'a, T> ProvenanceRecorder<'a, T> {
    /// Constructs a recorder for `backend`.
    #[must_use]
    pub fn new(backend: &'a dyn IntelligenceBackend<T>, model: ModelIdentity) -> Self {
        Self {
            backend,
            model,
            configuration: ConfigRecord::new(),
            calibration: None,
            lineage: None,
            deterministic: false,
            _request: PhantomData,
        }
    }

    /// Records configuration entries.
    #[must_use]
    pub fn with_configuration(mut self, configuration: ConfigRecord) -> Self {
        self.configuration = configuration;
        self
    }

    /// Records the confidence semantics.
    #[must_use]
    pub fn with_calibration(mut self, calibration: ConfidenceSemantics) -> Self {
        self.calibration = Some(calibration);
        self
    }

    /// Records the model lineage.
    #[must_use]
    pub fn with_lineage(mut self, lineage: crate::semantics::LineageRef) -> Self {
        self.lineage = Some(lineage);
        self
    }

    /// Declares the backend deterministic (making its decisions replay-eligible).
    #[must_use]
    pub fn deterministic(mut self) -> Self {
        self.deterministic = true;
        self
    }

    /// Runs the backend once and returns the response with its provenance.
    pub fn record(&self, request: &IntelligenceRequest<T>) -> Result<Record<T>, BackendError>
    where
        T: Clone,
    {
        self.record_with_attempts(request, 1, false)
    }

    /// Runs the backend and records execution facts supplied by an orchestration layer
    /// (attempt counts and cache origin from a cascade or cache frontend).
    pub fn record_with_attempts(
        &self,
        request: &IntelligenceRequest<T>,
        attempts: usize,
        cached: bool,
    ) -> Result<Record<T>, BackendError>
    where
        T: Clone,
    {
        let started = std::time::Instant::now();
        let response = self.backend.decide(request)?;
        let latency = started.elapsed();

        let provenance = DecisionProvenance {
            backend: response.metadata.backend.clone(),
            model: self.model.clone(),
            configuration: self.configuration.clone(),
            execution: ExecutionMetadata {
                latency: Some(latency),
                attempts,
                cached,
            },
            confidence_semantics: self.calibration.clone().unwrap_or(ConfidenceSemantics::Raw),
            lineage: self.lineage.clone(),
            replay: ReplayMetadata {
                deterministic: self.deterministic,
                digest: 0,
            },
        };
        let mut provenance = provenance;
        provenance.replay.digest = provenance.digest();
        Ok(Record {
            response,
            provenance,
        })
    }
}

/// A response paired with its provenance.
#[derive(Debug)]
pub struct Record<T> {
    /// The backend's response.
    pub response: IntelligenceResponse<T>,
    /// The complete provenance of producing it.
    pub provenance: DecisionProvenance,
}

impl<T: Clone> Record<T> {
    /// The response with [`DecisionProvenance::to_diagnostics`] rendered into its
    /// diagnostics, preserving any existing text.
    #[must_use]
    pub fn into_stamped_response(mut self) -> IntelligenceResponse<T> {
        let rendered = self.provenance.to_diagnostics();
        let annotated = match self.response.metadata.diagnostics.take() {
            Some(existing) => format!("{existing} | provenance: {rendered}"),
            None => format!("provenance: {rendered}"),
        };
        self.response.metadata.diagnostics = Some(annotated);
        self.response
    }
}

use std::marker::PhantomData;

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> DecisionProvenance {
        DecisionProvenance {
            backend: BackendId::new("reference"),
            model: ModelIdentity::new("reference-model", "1.0.0"),
            configuration: ConfigRecord::new().with_entry("confidence.target", "0.9"),
            execution: ExecutionMetadata {
                latency: Some(Duration::from_millis(3)),
                attempts: 2,
                cached: false,
            },
            confidence_semantics: ConfidenceSemantics::Calibrated {
                method: "post-hoc".to_owned(),
                expected_accuracy: tpt_intellect_core::Probability::new(0.94).unwrap(),
                evaluated_on: 4_096,
            },
            lineage: Some(crate::semantics::LineageRef {
                version: "1.2.0".to_owned(),
                teacher: Some("teacher-v3".to_owned()),
                method: "logit-distillation".to_owned(),
                dataset_snapshot: "snap-09".to_owned(),
            }),
            replay: ReplayMetadata {
                deterministic: true,
                digest: 0,
            },
        }
    }

    #[test]
    fn digest_stability_and_independence() {
        let first = fixture().digest();
        let second = fixture().digest();
        assert_eq!(first, second, "identical provenance, identical digest");

        // Latency is observational: changing it must NOT change the digest.
        let mut slower = fixture();
        slower.execution.latency = Some(Duration::from_millis(300));
        assert_eq!(fixture().digest(), slower.digest());
    }

    #[test]
    fn diagnostics_render_everything_declared() {
        let rendered = fixture().to_diagnostics();
        assert!(rendered.contains("backend=reference"));
        assert!(rendered.contains("model=reference-model:1.0.0"));
        assert!(rendered.contains("confidence.target=0.9"));
        assert!(rendered.contains("attempts=2"));
        assert!(rendered.contains("confidence=calibrated(post-hoc, expected 0.940, n=4096)"));
        assert!(rendered.contains("lineage="));
        assert!(rendered.contains("replay=deterministic"));
    }
}
