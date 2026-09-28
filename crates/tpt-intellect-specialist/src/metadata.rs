//! Specialist model metadata and lineage (todo.md Phase 10, "model metadata required for
//! specialist deployment" and "model version/provenance tracking").
//!
//! A distilled specialist is only as trustworthy as its documentation: the metadata here is
//! not decoration, it is the **contract with future TPT distillation tooling** (todo.md
//! Phase 10, "compatibility requirements"). Tooling that distils a teacher into a
//! specialist must emit a complete [`SpecialistMetadata`]; [`SpecialistModel`](crate::SpecialistModel)
//! refuses to wrap an incomplete one, so an undocumented specialist cannot enter the
//! workspace's routing, cascades or caches.

use tpt_intellect_core::{BackendId, Probability};

/// How a specialist's declared confidence was calibrated.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CalibrationMethod {
    /// No calibration performed; confidence is the raw model output. Specialists in this
    /// state are expected to fail strict acceptance gates.
    Uncalibrated,
    /// Confidence adjusted against a held-out set after training.
    PostHoc,
    /// Confidence calibrated as part of training (e.g. temperature fitting on a
    /// validation split).
    DuringTraining,
}

impl core::fmt::Display for CalibrationMethod {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Uncalibrated => f.write_str("uncalibrated"),
            Self::PostHoc => f.write_str("post-hoc"),
            Self::DuringTraining => f.write_str("during-training"),
        }
    }
}

/// The calibration declaration a specialist ships with (todo.md Phase 10, "confidence/
/// calibration requirements" — the declared half; the measured half is
/// `crate::calibration`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CalibrationInfo {
    /// How confidence was calibrated.
    pub method: CalibrationMethod,
    /// The accuracy the model is expected to show on in-domain inputs. Evaluation
    /// (`crate::evaluation`) holds the model to this number.
    pub expected_accuracy: Probability,
    /// How many held-out cases the expectation is based on. A claim backed by fewer
    /// cases than [`MIN_CALIBRATION_CASES`] is treated as `Uncalibrated` by the
    /// completeness check.
    pub evaluated_on: usize,
}

/// The smallest held-out set a calibration claim may be based on.
pub const MIN_CALIBRATION_CASES: usize = 32;

/// The lineage of a distilled model (todo.md Phase 10, "model version/provenance
/// tracking").
///
/// Lineage is the audit trail: which teacher, which distillation, which data snapshot.
/// Every response a [`SpecialistModel`](crate::SpecialistModel) produces names this
/// lineage in its diagnostics, so any decision can be traced back to the exact artefact
/// that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModelLineage {
    /// The specialist's own version.
    pub version: String,
    /// The teacher model it was distilled from, if any (from-scratch specialists declare
    /// their training programme here instead).
    pub teacher: Option<String>,
    /// The distillation method (e.g. `logit-distillation`, `response-distillation`).
    pub distillation_method: String,
    /// The training data snapshot identifier.
    pub dataset_snapshot: String,
}

/// The complete metadata a distilled specialist must ship (todo.md Phase 10).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpecialistMetadata {
    /// The narrow domain the specialist answers (e.g. `invoice-approval`, `eta-prediction`).
    /// Specialists are specialists because they are scoped; the scope is part of the
    /// contract, and routing policy may consult it.
    pub domain: String,
    /// The model lineage.
    pub lineage: ModelLineage,
    /// The calibration declaration.
    pub calibration: CalibrationInfo,
}

impl SpecialistMetadata {
    /// Validates the metadata against the specialist requirements, returning a list of
    /// deficiencies (empty means complete).
    #[must_use]
    pub fn deficiencies(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.domain.trim().is_empty() {
            issues.push("domain must be declared".to_owned());
        }
        if self.lineage.version.trim().is_empty() {
            issues.push("lineage.version must be declared".to_owned());
        }
        if self
            .lineage
            .teacher
            .as_deref()
            .is_none_or(|teacher| teacher.trim().is_empty())
        {
            issues.push(
                "lineage.teacher must be declared (or the training programme for from-scratch models)"
                    .to_owned(),
            );
        }
        if self.lineage.distillation_method.trim().is_empty() {
            issues.push("lineage.distillation_method must be declared".to_owned());
        }
        if self.lineage.dataset_snapshot.trim().is_empty() {
            issues.push("lineage.dataset_snapshot must be declared".to_owned());
        }
        if self.calibration.evaluated_on < MIN_CALIBRATION_CASES {
            issues.push(format!(
                "calibration claim must be backed by at least {MIN_CALIBRATION_CASES} held-out cases"
            ));
        }
        issues
    }
}

/// Provenance stamp for a response: the identity plus lineage of the specialist that
/// produced it, embedded in every answer's diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProvenanceStamp {
    /// The specialist's backend identity.
    pub backend: BackendId,
    /// The full lineage.
    pub lineage: ModelLineage,
    /// The declared domain.
    pub domain: String,
}

impl core::fmt::Display for ProvenanceStamp {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "specialist {}@{} domain={} teacher={} method={} data={}",
            self.backend.0,
            self.lineage.version,
            self.domain,
            self.lineage.teacher.as_deref().unwrap_or("(none)"),
            self.lineage.distillation_method,
            self.lineage.dataset_snapshot,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn complete() -> SpecialistMetadata {
        SpecialistMetadata {
            domain: "invoice-approval".to_owned(),
            lineage: ModelLineage {
                version: "1.2.0".to_owned(),
                teacher: Some("frontier-approver-v3".to_owned()),
                distillation_method: "logit-distillation".to_owned(),
                dataset_snapshot: "invoices-2026-09".to_owned(),
            },
            calibration: CalibrationInfo {
                method: CalibrationMethod::DuringTraining,
                expected_accuracy: Probability::new(0.94).unwrap(),
                evaluated_on: 4_096,
            },
        }
    }

    #[test]
    fn complete_metadata_has_no_deficiencies() {
        assert!(complete().deficiencies().is_empty());
    }

    #[test]
    fn every_required_field_is_enforced() {
        let mut sparse = complete();
        sparse.domain = "  ".to_owned();
        sparse.lineage.version = String::new();
        sparse.lineage.teacher = None;
        sparse.lineage.distillation_method = String::new();
        sparse.lineage.dataset_snapshot = String::new();
        sparse.calibration.evaluated_on = 4;
        let issues = sparse.deficiencies();
        assert_eq!(issues.len(), 6, "all six deficiencies reported: {issues:?}");
        assert!(issues.iter().any(|issue| issue.contains("domain")));
        assert!(issues.iter().any(|issue| issue.contains("teacher")));
        assert!(issues.iter().any(|issue| issue.contains("32 held-out")));
    }

    #[test]
    fn provenance_stamp_is_human_readable_and_complete() {
        let metadata = complete();
        let stamp = ProvenanceStamp {
            backend: BackendId::new("invoice-specialist"),
            lineage: metadata.lineage.clone(),
            domain: metadata.domain.clone(),
        };
        let rendered = stamp.to_string();
        assert!(rendered.contains("invoice-specialist@1.2.0"));
        assert!(rendered.contains("domain=invoice-approval"));
        assert!(rendered.contains("teacher=frontier-approver-v3"));
        assert!(rendered.contains("data=invoices-2026-09"));
    }
}
