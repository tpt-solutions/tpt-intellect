//! The `tpt-infer` adapter: an edge-inference computation graph as an intelligence
//! backend (todo.md Phases 9/17, spec §25).
//!
//! [`InferClassificationBackend`] wraps a `tpt-infer` [`ComputationGraph`] (built with
//! `GraphBuilder` or loaded from ONNX) plus a class-label table. `decide` runs the
//! graph's forward pass through `tpt-infer`'s interpreted runtime, softmax-normalises the
//! output tensor, and returns a typed classification — candidate payloads drawn from the
//! label table, confidence from the winning class.
//!
//! The backend declares itself `deterministic` (the interpreted runtime is a pure
//! function of the graph and input), `local`, and free — so it slots into the cheapest
//! cascade rung like any edge specialist.
//!
//! # Example
//!
//! ```no_run
//! use tpt_intellect_backend::{BackendCapabilities, BackendInfo, IntelligenceBackend};
//! use tpt_intellect_remote::infer_backend::InferClassificationBackend;
//! use tpt_infer::prelude::*;
//!
//! // x [1,4] -> MatMul(w1 [4,3]) -> Relu -> MatMul(w2 [3,2]) — 2 classes.
//! let mut b = GraphBuilder::<Sh<1, 4>>::input("x");
//! let w1 = b.add_initializer::<Sh<4, 3>>("w1",
//!     vec![0.1, -0.2, 0.3, 0.05, 0.2, -0.1, -0.3, 0.15, 0.25, 0.4, -0.05, 0.1]).unwrap();
//! let mut b = b.matmul(w1).relu();
//! let w2 = b.add_initializer::<Sh<3, 2>>("w2",
//!     vec![0.2, -0.4, 0.1, 0.3, -0.25, 0.5]).unwrap();
//! let graph = b.matmul(w2).into_graph();
//!
//! let backend = InferClassificationBackend::new(
//!     "edge-classifier",
//!     graph,
//!     4, // input feature count
//!     vec!["negative".to_owned(), "positive".to_owned()],
//! );
//! assert!(backend.capabilities().supports(tpt_intellect_core::DecisionKind::Classification));
//! ```
//!
//! The `tpt-infer` dependency is feature-gated (`infer`); the default build of this crate
//! never pulls it.

use std::sync::Mutex;

use tpt_infer::prelude::{self, BumpArena, ComputationGraph};
use tpt_infer_ops::AnyBackend;
use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, Classification, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata,
};

/// An `tpt-infer` computation graph exposed as a classification backend.
pub struct InferClassificationBackend {
    id: BackendId,
    graph: ComputationGraph,
    labels: Vec<String>,
    input_dim: usize,
    arena: Mutex<Vec<u8>>,
    inference_backend: AnyBackend,
    capabilities: BackendCapabilities,
}

impl core::fmt::Debug for InferClassificationBackend {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("InferClassificationBackend")
            .field("backend", &self.id.0)
            .field("labels", &self.labels)
            .field("input_dim", &self.input_dim)
            .finish_non_exhaustive()
    }
}

impl InferClassificationBackend {
    /// Wraps `graph` as a classification backend over `labels`.
    ///
    /// `input_dim` must match the graph's input feature count; `labels.len()` must equal
    /// the graph's output count. The interpreted CPU backend is used for execution.
    ///
    /// # Panics
    /// Panics if `labels` is empty.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        graph: ComputationGraph,
        input_dim: usize,
        labels: Vec<String>,
    ) -> Self {
        assert!(
            !labels.is_empty(),
            "classification needs at least one label"
        );
        let mut capabilities = BackendCapabilities::new(BackendId::new(id.into()))
            .supporting(DecisionKind::Classification)
            .running_locally()
            .with_tags(["deterministic", "offline", "edge", "tpt-infer"])
            .with_costs(0.0, 0.0);
        capabilities.model = Some("tpt-infer-graph".to_owned());
        Self {
            id: BackendId::new("tpt-infer"),
            graph,
            labels,
            input_dim,
            arena: Mutex::new(vec![0u8; 64 * 1024]),
            inference_backend: prelude::select_backend(),
            capabilities,
        }
    }

    /// The class labels, in output-index order.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// The declared input feature count.
    #[must_use]
    pub fn input_dim(&self) -> usize {
        self.input_dim
    }

    fn forward(&self, input: &[f32]) -> Result<Vec<f32>, BackendError> {
        if input.len() != self.input_dim {
            return Err(BackendError::MalformedRequest {
                reason: format!(
                    "input has {} features, the model expects {}",
                    input.len(),
                    self.input_dim
                ),
            });
        }
        let mut memory = self
            .arena
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut arena = BumpArena::new(&mut memory);
        let output = prelude::execute(&self.graph, input, &mut arena, &self.inference_backend)
            .map_err(|error| BackendError::ExecutionFailed {
                reason: format!("tpt-infer forward pass failed: {error}"),
            })?;
        Ok(output.as_slice().to_vec())
    }

    /// Numerically stable softmax over the raw output tensor.
    fn softmax(raw: &[f32]) -> Vec<f64> {
        let max = raw.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exponentials: Vec<f64> = raw
            .iter()
            .map(|value| ((*value - max) as f64).exp())
            .collect();
        let total: f64 = exponentials.iter().sum();
        if total <= 0.0 {
            return vec![1.0 / raw.len() as f64; raw.len()];
        }
        exponentials
            .into_iter()
            .map(|value| value / total)
            .collect()
    }
}

impl BackendInfo for InferClassificationBackend {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<String> for InferClassificationBackend {
    fn decide(
        &self,
        request: &IntelligenceRequest<String>,
    ) -> Result<IntelligenceResponse<String>, BackendError> {
        // The feature vector arrives as the structured input: a flat list of numbers.
        let features: Vec<f32> = match &request.input.value {
            tpt_intellect_core::Value::List(items) => items
                .iter()
                .map(|item| match item {
                    tpt_intellect_core::Value::Number(number) => Some(*number as f32),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default(),
            _ => Vec::new(),
        };

        let raw = self.forward(&features)?;
        if raw.len() != self.labels.len() {
            return Err(BackendError::ExecutionFailed {
                reason: format!(
                    "model produced {} outputs but {} labels are declared",
                    raw.len(),
                    self.labels.len()
                ),
            });
        }

        let probabilities = Self::softmax(&raw);
        let best = probabilities
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index)
            .unwrap_or(0);

        let labels: Vec<(String, Probability)> = self
            .labels
            .iter()
            .cloned()
            .zip(&probabilities)
            .map(|(label, probability)| (label, Probability::clamped(*probability)))
            .collect();
        let confidence = Confidence::new(probabilities[best]).expect("normalised in range");

        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Classification(Classification { labels }),
                confidence,
            ),
            ResultMetadata {
                backend: self.id.clone(),
                model: Some("tpt-infer-graph".to_owned()),
                model_version: None,
                latency: None,
                request_id: None,
                diagnostics: Some(format!(
                    "tpt-infer forward pass over {} features, {} classes",
                    features.len(),
                    self.labels.len()
                )),
            },
        ))
    }
}
