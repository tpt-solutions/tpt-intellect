//! Deterministic structure-aware fuzz targets (todo.md Phase 15, "add fuzzing").
//!
//! `cargo-fuzz` harnesses are an optional follow-on (they need a nightly toolchain and a
//! corpus); until then these targets run the same generators and the same parsers on every
//! CI run as property-style fuzzing: pseudo-random, seed-derived *adversarial* inputs —
//! deep nesting, pathological field duplication, mixed types, broken numbers — pushed
//! through the guard and the IR validator. No panics, no hangs, only typed rejections.
//!
//! Generation is seed-derived (FNV over a counter) so failures reproduce exactly.

use tpt_intellect_core::{DecisionKind, Value};
use tpt_intellect_ir::{BackendRequirement, IrCandidate, IrEvidence, IrPipeline, IrStep};
use tpt_intellect_provenance::ConfigRecord;

/// The node budget for [`adversarial_value`]: the generator forces leaves once the budget
/// is spent, so worst-case output stays linear.
pub const ADVERSARIAL_NODE_BUDGET: usize = 256;

/// Generates an adversarial `Value` tree from a seed: bounded size, unbounded nastiness.
///
/// `depth` bounds nesting; a global node budget (trees that exhaust it collapse to leaves)
/// keeps generation linear in the worst case.
#[must_use]
pub fn adversarial_value(seed: u64, depth: usize) -> Value {
    adversarial_value_budgeted(seed, depth, ADVERSARIAL_NODE_BUDGET).0
}

fn adversarial_value_budgeted(seed: u64, depth: usize, budget: usize) -> (Value, usize) {
    if depth == 0 || budget < 5 {
        let value = match seed % 4 {
            0 => Value::Number(f64::from_bits(seed)),
            1 => Value::Bool(seed % 2 == 0),
            2 => Value::Text("x".repeat((seed % 64) as usize)),
            _ => Value::Null,
        };
        return (value, 1);
    }
    let pick = seed % 7;
    match pick {
        0 | 1 => {
            let mut items = Vec::new();
            let mut spent = 1;
            for index in 0..4u64 {
                if spent >= budget {
                    break;
                }
                let (value, used) =
                    adversarial_value_budgeted(seed ^ (index * 7919), depth - 1, budget - spent);
                items.push(value);
                spent += used;
            }
            (Value::List(items), spent)
        }
        _ => {
            let mut fields = Vec::new();
            let mut spent = 1;
            for index in 0..4u64 {
                if spent >= budget {
                    break;
                }
                let (value, used) = adversarial_value_budgeted(
                    seed.rotate_left(index as u32 * 3 + 1),
                    depth - 1,
                    budget - spent,
                );
                fields.push((
                    if index == 0 {
                        "k".to_owned()
                    } else {
                        format!("k{index}")
                    },
                    value,
                ));
                spent += used;
            }
            (Value::Fields(fields), spent)
        }
    }
}

/// Pushes an adversarial payload through guard pre-validation.
#[allow(clippy::must_use_candidate)] // the Result is intentionally discardable in fuzz loops
pub fn fuzz_guard_input(seed: u64) -> Result<(), tpt_intellect_backend::BackendError> {
    let limits = crate::limits::Limits::new()
        .with_max_input_bytes(4_096)
        .with_max_depth(8);
    let value = adversarial_value(seed, 12);
    crate::limits::reject(&value, &limits)
}

/// Pushes an adversarial payload through the provenance config record.
#[must_use]
pub fn fuzz_config_record(seed: u64) -> ConfigRecord {
    let mut record = ConfigRecord::new();
    for index in 0..(seed % 8) {
        record.set_entry(format!("k{}", seed % 3), format!("v{}-{}", seed, index));
    }
    record
}

/// Generates an adversarial pipeline: duplicate ids, orphan steps, wrong candidate counts.
#[must_use]
pub fn adversarial_pipeline(seed: u64) -> IrPipeline {
    let question = match seed % 3 {
        0 => DecisionKind::Binary,
        1 => DecisionKind::Choice,
        _ => DecisionKind::Comparison,
    };
    IrPipeline::new(
        "fuzz",
        vec![
            IrStep::Decide {
                id: if seed % 2 == 0 {
                    "same".to_owned()
                } else {
                    "d1".to_owned()
                },
                question,
                input: adversarial_value(seed, 3),
                candidates: tpt_intellect_ir::IrCandidateSet {
                    candidates: (0..(seed % 4))
                        .map(|index| IrCandidate::with_id(format!("c{index}"), Value::Null))
                        .collect(),
                },
                evidence: IrEvidence::default(),
                constraints: tpt_intellect_ir::IrConstraints::default(),
                requirement: BackendRequirement::supports(question),
                minimum_confidence: Some(f64::from_bits(seed.rotate_left(7)) / 2.0),
            },
            IrStep::Reduce {
                id: if seed % 2 == 0 {
                    "same".to_owned()
                } else {
                    "r1".to_owned()
                },
                keep: (seed % 5) as usize,
            },
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_ir::validate;

    #[test]
    fn guard_input_rejects_or_accepts_never_panics() {
        for seed in 0..2_000u64 {
            let _ = fuzz_guard_input(seed.rotate_left(seed as u32 % 61));
        }
    }

    #[test]
    fn adversarial_generation_stays_linear() {
        // A pathological all-container seed must still terminate instantly (the budget
        // forces leaves). This test doubles as the hang guard for the generator.
        let start = std::time::Instant::now();
        for seed in [0, 7, 14, 21, 0xFFFF_FFFF] {
            let value = adversarial_value(seed, 12);
            assert!(crate::limits::measure_bytes(&value) < 64 * 1024);
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn ir_validator_never_panics_on_adversarial_pipelines() {
        for seed in 0..2_000u64 {
            let pipeline = adversarial_pipeline(seed.rotate_left(seed as u32 % 61));
            let _ = validate(&pipeline);
        }
    }

    #[test]
    fn config_records_absorb_adversarial_keys() {
        for seed in 0..1_000u64 {
            let record = fuzz_config_record(seed);
            assert!(record.len() <= 3, "keys collapse by design");
        }
    }
}
