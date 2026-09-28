//! Confidence semantics and lineage references (todo.md Phase 12, "define confidence
//! semantics" and "define calibration metadata").
//!
//! A confidence number is only meaningful together with a statement of what it *is*. The
//! workspace's ground rules (spec §20, and `tpt-intellect-core`'s type separation of
//! [`Confidence`](tpt_intellect_core::Confidence) from
//! [`Probability`]) are:
//!
//! * **Confidence** is the producer's trust in its own answer, in `[0.0, 1.0]`;
//! * **Probability** is a likelihood assigned to an outcome;
//! * they are never conflated, and a confidence value is only actionable together with its
//!   [`ConfidenceSemantics`] — raw model output, or calibrated against a stated accuracy
//!   over a stated number of cases.

use tpt_intellect_core::Probability;

use tpt_intellect_cache::digest::Fnv1a;

/// What a reported confidence value means.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ConfidenceSemantics {
    /// Raw model output: no calibration claim is made, and policies should treat the value
    /// as an uncalibrated score rather than a probability of correctness.
    Raw,
    /// Calibrated: the producer declares that a confidence of *c* has historically meant
    /// "correct with relative frequency ≈ *c*", measured by `method` over `evaluated_on`
    /// held-out cases. This is the declaration confidence thresholds in
    /// `tpt-intellect-policy` are designed to act on.
    Calibrated {
        /// How calibration was achieved.
        method: String,
        /// The measured accuracy backing the calibration claim.
        expected_accuracy: Probability,
        /// The number of held-out cases the claim is based on.
        evaluated_on: usize,
    },
}

impl ConfidenceSemantics {
    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        match self {
            Self::Raw => digest.write_u8(0),
            Self::Calibrated {
                method,
                expected_accuracy,
                evaluated_on,
            } => {
                digest.write_u8(1);
                digest.write_str(method);
                digest.write_u64(expected_accuracy.value().to_bits());
                digest.write_u64(*evaluated_on as u64);
            }
        }
    }
}

/// A slim lineage reference for provenance records (todo.md Phase 12 calibration/lineage
/// metadata): the identity of the artefact behind a model. The full contract lives in
/// `tpt-intellect-specialist::metadata`; this is the result-facing projection of it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LineageRef {
    /// The artefact version.
    pub version: String,
    /// The teacher model, if distilled.
    pub teacher: Option<String>,
    /// The distillation (or training) method.
    pub method: String,
    /// The training data snapshot.
    pub dataset_snapshot: String,
}

impl LineageRef {
    /// A compact rendering for diagnostics.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "v{} via {} from {} on {}",
            self.version,
            self.method,
            self.teacher.as_deref().unwrap_or("(scratch)"),
            self.dataset_snapshot
        )
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        digest.write_str(&self.version);
        match &self.teacher {
            Some(teacher) => {
                digest.write_bool(true);
                digest.write_str(teacher);
            }
            None => digest.write_bool(false),
        }
        digest.write_str(&self.method);
        digest.write_str(&self.dataset_snapshot);
    }
}

#[cfg(feature = "serde")]
impl From<tpt_intellect_specialist::CalibrationInfo> for ConfidenceSemantics {
    fn from(info: tpt_intellect_specialist::CalibrationInfo) -> Self {
        Self::Calibrated {
            method: info.method.to_string(),
            expected_accuracy: info.expected_accuracy,
            evaluated_on: info.evaluated_on,
        }
    }
}

#[cfg(feature = "serde")]
impl From<tpt_intellect_specialist::ModelLineage> for LineageRef {
    fn from(lineage: tpt_intellect_specialist::ModelLineage) -> Self {
        Self {
            version: lineage.version,
            teacher: lineage.teacher,
            method: lineage.distillation_method,
            dataset_snapshot: lineage.dataset_snapshot,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantics_distinct_variants_digest_differently() {
        let raw = ConfidenceSemantics::Raw;
        let calibrated = ConfidenceSemantics::Calibrated {
            method: "post-hoc".to_owned(),
            expected_accuracy: Probability::new(0.9).unwrap(),
            evaluated_on: 1_000,
        };
        let mut d1 = Fnv1a::new();
        raw.feed(&mut d1);
        let mut d2 = Fnv1a::new();
        calibrated.feed(&mut d2);
        assert_ne!(d1.finish(), d2.finish());
    }

    #[test]
    fn lineage_summary_is_informative() {
        let lineage = LineageRef {
            version: "1.2.0".to_owned(),
            teacher: Some("teacher-v3".to_owned()),
            method: "logit-distillation".to_owned(),
            dataset_snapshot: "snap-09".to_owned(),
        };
        assert_eq!(
            lineage.summary(),
            "v1.2.0 via logit-distillation from teacher-v3 on snap-09"
        );
        let scratch = LineageRef {
            teacher: None,
            ..lineage
        };
        assert!(scratch.summary().contains("from (scratch)"));
    }
}
