//! Backend-independent request/response conversion (todo.md Phase 3).
//!
//! Backends come in many shapes — local runtimes, remote services, statistical models — but
//! `tpt-intellect`'s orchestration speaks exactly one language: `tpt-intellect-core`'s
//! [`tpt_intellect_core::IntelligenceRequest`] and [`tpt_intellect_core::IntelligenceResponse`]. This module is the narrow seam where
//! those types meet a backend's native representation:
//!
//! * [`RequestEncoder`] turns a typed request into a backend-native payload;
//! * [`ResponseDecoder`] turns a backend-native payload back into a typed response, whose
//!   `decision` is an [`tpt_intellect_core::Decision`].
//!
//! Both are ordinary traits with no reference to any concrete backend, so adapters for
//! `tpt-infer`, `tpt-augur` or external services (todo.md Phase 9) implement the same pair.
//! The blanket the [`json::JsonEncoder`] / [`json::JsonDecoder`] pair pair under the `serde` feature is a worked
//! example: it maps any serialisable `T` through a JSON document, and doubles as the
//! reference implementation for remote protocols.

use tpt_intellect_core::{IntelligenceRequest, IntelligenceResponse};

use crate::error::BackendError;

/// Encodes a typed request into a backend-native payload.
pub trait RequestEncoder<T> {
    /// The backend-native request payload this encoder produces.
    type Wire;

    /// Encodes `request`. Implementations must not fail on requests that satisfy the
    /// backend's advertised capabilities; structural problems are `Err(BackendError::MalformedRequest)`.
    ///
    /// # Errors
    /// See [`BackendError`].
    fn encode(&self, request: &IntelligenceRequest<T>) -> Result<Self::Wire, BackendError>;
}

/// Decodes a backend-native payload into a typed response.
pub trait ResponseDecoder<T> {
    /// The backend-native response payload this decoder consumes.
    type Wire;

    /// Decodes `payload` into a typed response. A payload that cannot honestly be mapped to
    /// an [`tpt_intellect_core::Decision`] of the requested kind is
    /// `Err(BackendError::ExecutionFailed)` — never
    /// silently coerced.
    ///
    /// # Errors
    /// See [`BackendError`].
    fn decode(
        &self,
        request: &IntelligenceRequest<T>,
        payload: Self::Wire,
    ) -> Result<IntelligenceResponse<T>, BackendError>;
}

/// A pair of encoder and decoder for one backend's wire protocol.
pub trait BackendCodec<T>: RequestEncoder<T> + ResponseDecoder<T> {}

impl<T, C> BackendCodec<T> for C where C: RequestEncoder<T> + ResponseDecoder<T> {}

/// The canonical JSON encoding: the request/response types serialise via their `serde`
/// derives, giving remote backends a dependency-free reference wire format.
#[cfg(feature = "serde")]
pub mod json {
    use super::*;
    use tpt_intellect_core::{DecisionOutcome, Probability};

    /// Encodes the typed request as a JSON document (a two-field object: the question's
    /// discriminant plus the serialised request), so remote receivers can validate the
    /// decision kind without deserialising the payload.
    #[derive(Debug, Clone, Default)]
    pub struct JsonEncoder;

    /// Decodes JSON documents produced by a compliant remote backend.
    #[derive(Debug, Clone, Default)]
    pub struct JsonDecoder;

    /// The wire envelope: kind tag + payload, as defined for the reference JSON protocol.
    #[derive(Debug, Clone, PartialEq)]
    pub struct JsonWire {
        /// The `DecisionKind` discriminant, as text.
        pub kind: String,
        /// The serialised request document.
        pub payload: String,
    }

    impl<T: serde::Serialize> RequestEncoder<T> for JsonEncoder {
        type Wire = JsonWire;

        fn encode(&self, request: &IntelligenceRequest<T>) -> Result<Self::Wire, BackendError> {
            let payload =
                serde_json::to_string(request).map_err(|error| BackendError::ExecutionFailed {
                    reason: format!("request failed to serialise: {error}"),
                })?;
            Ok(JsonWire {
                kind: kind_name(request.question).to_owned(),
                payload,
            })
        }
    }

    impl<T: serde::de::DeserializeOwned> ResponseDecoder<T> for JsonDecoder {
        type Wire = JsonWire;

        fn decode(
            &self,
            request: &IntelligenceRequest<T>,
            payload: Self::Wire,
        ) -> Result<IntelligenceResponse<T>, BackendError> {
            if payload.kind != kind_name(request.question) {
                return Err(BackendError::ExecutionFailed {
                    reason: format!(
                        "response is for a {} question, request was a {} question",
                        payload.kind,
                        kind_name(request.question)
                    ),
                });
            }
            let response: IntelligenceResponse<T> = serde_json::from_str(&payload.payload)
                .map_err(|error| BackendError::ExecutionFailed {
                    reason: format!("response failed to deserialise: {error}"),
                })?;
            validate(&response)?;
            Ok(response)
        }
    }

    fn validate<T>(response: &IntelligenceResponse<T>) -> Result<(), BackendError> {
        // Probabilities are type-guaranteed in-range, but a wire payload could have carried
        // them as anything; `Probability`'s own deserialiser rejects out-of-range values.
        if let DecisionOutcome::Binary(binary) = &response.decision.outcome {
            Probability::new(binary.probability.value()).map_err(|_| {
                BackendError::ExecutionFailed {
                    reason: "binary probability out of range".to_owned(),
                }
            })?;
        }
        Ok(())
    }

    /// The protocol name for a decision kind (the `"kind"` field of the wire envelope).
    #[must_use]
    pub fn kind_name(kind: tpt_intellect_core::DecisionKind) -> &'static str {
        use tpt_intellect_core::DecisionKind::*;
        match kind {
            Binary => "binary",
            Choice => "choice",
            Ranking => "ranking",
            Score => "score",
            Estimate => "estimate",
            Classification => "classification",
            Prediction => "prediction",
            Comparison => "comparison",
            _ => "unknown",
        }
    }
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::json::{JsonDecoder, JsonEncoder, JsonWire};
    use super::*;
    use tpt_intellect_core::{
        BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind,
        DecisionOutcome, Probability, ResultMetadata, StructuredInput, Value,
    };

    fn request() -> IntelligenceRequest<String> {
        IntelligenceRequest::new(
            StructuredInput::new(Value::Text("x".into())),
            DecisionKind::Binary,
        )
        .with_candidates(vec![tpt_intellect_core::Candidate::new("a".to_owned())])
    }

    fn response() -> IntelligenceResponse<String> {
        IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::True,
                    probability: Probability::new(0.9).unwrap(),
                }),
                Confidence::new(0.9).unwrap(),
            ),
            ResultMetadata::from_backend(BackendId::new("reference")),
        )
    }

    #[test]
    fn json_codec_round_trips() {
        let request = request();
        let wire = JsonEncoder.encode(&request).expect("encode");
        assert_eq!(wire.kind, "binary");

        // A compliant remote backend answers with a response envelope of the same kind.
        let reply = JsonWire {
            kind: "binary".into(),
            payload: serde_json::to_string(&response()).unwrap(),
        };
        let decoded = JsonDecoder.decode(&request, reply).expect("decode");
        assert_eq!(decoded, response());
    }

    #[test]
    fn json_decoder_rejects_kind_mismatch() {
        let request = request();
        let wire = JsonWire {
            kind: "ranking".into(),
            payload: serde_json::to_string(&response()).unwrap(),
        };
        let error = JsonDecoder.decode(&request, wire).unwrap_err();
        assert!(matches!(error, BackendError::ExecutionFailed { .. }));
    }

    #[test]
    fn json_decoder_rejects_garbage_payloads() {
        let wire = JsonWire {
            kind: "binary".into(),
            payload: "not json".into(),
        };
        let error = JsonDecoder.decode(&request(), wire).unwrap_err();
        assert!(matches!(error, BackendError::ExecutionFailed { .. }));
    }
}
