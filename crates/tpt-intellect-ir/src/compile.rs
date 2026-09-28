//! The IR compiler: compiling pipelines to backend execution (todo.md Phase 13,
//! "investigate compilation from IR to backend execution").
//!
//! The investigation's finding: a compilation exists and is small, because every IR step
//! already has an in-workspace execution story. [`Executor`] is that compilation — a
//! fold over pipeline steps, carrying execution state (the candidate set and the last
//! decision), resolving [`BackendRequirement`]s through a caller-supplied
//! [`BackendResolver`], and producing a full execution trace:
//!
//! * `Decide` — builds an `IntelligenceRequest<Value>` from the IR parts, resolves the
//!   backend, decides; backend errors and unmet requirements fail the step and the
//!   pipeline (the caller sees which step failed);
//! * `Reduce` — prunes the candidate set: by the previous decision's probability mass
//!   when one exists (the information-carrying candidates survive), else by order;
//! * `Gate` — passes when the last decision's confidence meets the floor, else the
//!   pipeline *abstains* (spec §19: an explicit abstention, not an error).
//!
//! Documented limitations of this initial compiler: no caching placement, no parallel
//! step execution, no step-level retry (a cascade belongs in the resolved backend, as
//! `tpt-intellect-policy` builds one), and no streaming. Each is a bounded extension.
//!
//! ## Optimisation (todo.md Phase 13, "investigate IR optimisation")
//!
//! See [`crate::optimize::optimize()`] for the implemented peephole pass and the recorded findings on
//! what deeper optimisation would require.

use tpt_intellect_core::{Candidate, Decision, IntelligenceRequest, StructuredInput, Value};

use crate::ir::{BackendRequirement, IrCandidate, IrDecision, IrPipeline, IrStep};

/// Resolves a backend requirement to a concrete backend.
pub trait BackendResolver<'a> {
    /// The backend satisfying `requirement`, or `None` when nothing qualifies (the
    /// pipeline fails at that step with `StepFailure::Unresolved`).
    fn resolve(
        &self,
        requirement: &BackendRequirement,
    ) -> Option<&'a (dyn tpt_intellect_backend::IntelligenceBackend<Value> + 'a)>;
}

/// Why a step failed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum StepFailure {
    /// No backend satisfied the step's requirement.
    Unresolved {
        /// The step that failed.
        step: String,
    },
    /// The resolved backend refused or failed the request.
    Backend {
        /// The step that failed.
        step: String,
        /// The backend error.
        error: tpt_intellect_backend::BackendError,
    },
}

/// One executed step, for the audit trace.
#[derive(Debug)]
pub struct StepTrace {
    /// The step's id.
    pub step: String,
    /// The number of candidates in play when the step began.
    pub candidates_in: usize,
    /// The number of candidates after the step.
    pub candidates_out: usize,
}

/// How the pipeline ended.
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub enum PipelineEnd {
    /// A decision was produced.
    Decided(IrDecision),
    /// A gate abstained (spec §19): the confidence floor was not met.
    Abstained {
        /// The gate that abstained.
        step: String,
        /// The confidence that fell short.
        observed: f64,
        /// The floor it was measured against.
        required: f64,
    },
}

/// The result of executing a pipeline.
#[derive(Debug)]
pub struct ExecutionOutcome {
    /// How the pipeline ended.
    pub end: PipelineEnd,
    /// One trace entry per executed step, in order.
    pub trace: Vec<StepTrace>,
}

/// Compiles and executes an IR pipeline.
#[derive(Debug, Default)]
pub struct Executor;

impl Executor {
    /// Constructs an executor.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Validates, then executes `pipeline`.
    ///
    /// # Errors
    /// [`StepFailure`] when a requirement cannot be resolved or a backend fails.
    pub fn execute<'a>(
        &self,
        pipeline: &IrPipeline,
        _backends: &'a [Box<dyn tpt_intellect_backend::IntelligenceBackend<Value> + 'a>],
        resolver: &dyn BackendResolver<'a>,
    ) -> Result<ExecutionOutcome, StepFailure> {
        debug_assert!(
            crate::validate::is_valid(pipeline),
            "execute expects a validated pipeline"
        );
        let mut candidates: Vec<IrCandidate> = Vec::new();
        let mut last_decision: Option<IrDecision> = None;
        // Probability mass per candidate value, from the last distributional decision.
        let mut last_masses: Vec<(Value, f64)> = Vec::new();
        let mut trace = Vec::new();

        for step in &pipeline.steps {
            let candidates_in = candidates.len();
            match step {
                IrStep::Decide {
                    question,
                    input,
                    candidates: step_candidates,
                    evidence,
                    constraints,
                    requirement,
                    minimum_confidence,
                    ..
                } => {
                    // The candidate set in play: the step's own set, narrowed by any prior
                    // reduction.
                    let active = if candidates.is_empty() {
                        &step_candidates.candidates
                    } else {
                        &candidates
                    };
                    let request =
                        IntelligenceRequest::new(StructuredInput::new(input.clone()), *question)
                            .with_candidates(
                                active
                                    .iter()
                                    .map(|candidate| Candidate {
                                        id: candidate.id.clone(),
                                        value: clone_value(&candidate.value),
                                    })
                                    .collect(),
                            );
                    let mut request = request;
                    for item in &evidence.items {
                        request.evidence.push(StructuredInput::new(item.clone()));
                    }
                    request.constraints = constraints.0.clone();

                    let Some(backend) = resolver.resolve(requirement) else {
                        return Err(StepFailure::Unresolved {
                            step: step.id().to_owned(),
                        });
                    };
                    let response =
                        backend
                            .decide(&request)
                            .map_err(|error| StepFailure::Backend {
                                step: step.id().to_owned(),
                                error,
                            })?;
                    if let Some(minimum) = minimum_confidence {
                        if response.decision.confidence.value() < *minimum {
                            return Err(StepFailure::Backend {
                                step: step.id().to_owned(),
                                error: tpt_intellect_backend::BackendError::ExecutionFailed {
                                    reason: format!(
                                        "confidence {:.3} below the step minimum {minimum}",
                                        response.decision.confidence.value()
                                    ),
                                },
                            });
                        }
                    }
                    candidates = active.clone();
                    last_masses = distribution_masses(&response.decision);
                    last_decision = Some(IrDecision {
                        question: *question,
                        decision: response.decision,
                        backend: Some(response.metadata.backend.clone()),
                    });
                    trace.push(StepTrace {
                        step: step.id().to_owned(),
                        candidates_in,
                        candidates_out: candidates.len(),
                    });
                }
                IrStep::Reduce { keep, .. } => {
                    // By probability mass from the last decision's distribution when it has
                    // one (correlated by candidate *value*); by order otherwise. Ids
                    // survive reduction.
                    if !last_masses.is_empty() {
                        candidates.sort_by(|a, b| {
                            let mass = |candidate: &IrCandidate| {
                                last_masses
                                    .iter()
                                    .find(|(value, _)| *value == candidate.value)
                                    .map_or(0.0, |(_, mass)| *mass)
                            };
                            mass(b).total_cmp(&mass(a))
                        });
                    }
                    candidates.truncate(*keep);
                    trace.push(StepTrace {
                        step: step.id().to_owned(),
                        candidates_in,
                        candidates_out: candidates.len(),
                    });
                }
                IrStep::Gate {
                    minimum_confidence, ..
                } => {
                    let observed = last_decision
                        .as_ref()
                        .map(|decision| decision.decision.confidence.value())
                        .unwrap_or(0.0);
                    if observed < *minimum_confidence {
                        return Ok(ExecutionOutcome {
                            end: PipelineEnd::Abstained {
                                step: step.id().to_owned(),
                                observed,
                                required: *minimum_confidence,
                            },
                            trace,
                        });
                    }
                    trace.push(StepTrace {
                        step: step.id().to_owned(),
                        candidates_in,
                        candidates_out: candidates.len(),
                    });
                }
            }
        }

        match last_decision {
            Some(decision) => Ok(ExecutionOutcome {
                end: PipelineEnd::Decided(decision),
                trace,
            }),
            None => Err(StepFailure::Unresolved {
                step: "<pipeline>".to_owned(),
            }),
        }
    }
}

fn clone_value(value: &Value) -> Value {
    value.clone()
}

/// Extracts `(candidate value, probability mass)` pairs from a distributional decision.
fn distribution_masses(decision: &Decision<Value>) -> Vec<(Value, f64)> {
    match &decision.outcome {
        tpt_intellect_core::DecisionOutcome::Choice(choice) => choice
            .distribution
            .iter()
            .map(|(value, probability)| (value.clone(), probability.value()))
            .collect(),
        tpt_intellect_core::DecisionOutcome::Classification(classification) => classification
            .labels
            .iter()
            .map(|(value, probability)| (value.clone(), probability.value()))
            .collect(),
        _ => Vec::new(),
    }
}
