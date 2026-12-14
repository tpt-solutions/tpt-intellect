//! The generic remote backend protocol (todo.md Phase 9, "generic remote backend protocol").
//!
//! A line-delimited JSON envelope, versioned and transport-agnostic: the same bytes flow
//! over an in-process loopback, a subprocess pipe, or (given a client dependency, out of
//! scope for this dependency-free crate) an HTTP request body. The *payload* of a `decide`
//! exchange is exactly `tpt-intellect-backend`'s JSON codec envelope (see
//! [`tpt_intellect_backend::convert::json`]), so a remote service and an in-process backend
//! speak one language.
//!
//! Operations:
//!
//! | op            | request                        | response                                    |
//! |---------------|--------------------------------|---------------------------------------------|
//! | `capabilities`| `{}`                           | `capabilities` + `model` (discovery)        |
//! | `health`      | `{}`                           | `health` (human-readable status string)     |
//! | `decide`      | `wire` (codec envelope)        | `wire` (codec envelope, kind-checked)       |
//!
//! Every response carries `ok`; failures carry `error`. Malformed protocol traffic gets a
//! well-formed `ok: false` response — a service never hangs up on bad input (spec §15).

use std::io;
use tpt_intellect_backend::convert::json::{JsonDecoder, JsonEncoder};
use tpt_intellect_backend::{BackendError, IntelligenceBackend, RequestEncoder, ResponseDecoder};
#[cfg(test)]
use tpt_intellect_core::StructuredInput;
use tpt_intellect_core::{IntelligenceRequest, IntelligenceResponse};

use crate::ModelInfo;

/// The protocol identifier carried by every request.
pub const PROTOCOL: &str = "tpt-intellect/1";

/// A request envelope.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ProtocolRequest {
    /// Capability discovery.
    Capabilities,
    /// Health probe.
    Health,
    /// A typed decision exchange; `wire` is `tpt-intellect-backend`'s codec envelope.
    Decide {
        /// The codec envelope for the typed request.
        wire: WirePayload,
    },
}

/// The codec envelope inside a `decide` exchange.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WirePayload {
    /// The decision-kind name (`tpt_intellect_backend::convert::json::kind_name`).
    pub kind: String,
    /// The serialised request or response document.
    pub payload: String,
}

/// A response envelope.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ProtocolResponse {
    /// Whether the operation succeeded.
    pub ok: bool,
    /// The failure reason when `ok` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The discovered capabilities (`capabilities` op).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<tpt_intellect_backend::BackendCapabilities>,
    /// The served model's metadata (`capabilities` op).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelInfo>,
    /// The health string (`health` op).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<String>,
    /// The codec envelope (`decide` op).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire: Option<WirePayload>,
}

impl ProtocolResponse {
    fn failure(error: impl core::fmt::Display) -> Self {
        Self {
            ok: false,
            error: Some(error.to_string()),
            capabilities: None,
            model: None,
            health: None,
            wire: None,
        }
    }

    fn success(build: impl FnOnce(&mut Self)) -> Self {
        let mut response = Self {
            ok: true,
            error: None,
            capabilities: None,
            model: None,
            health: None,
            wire: None,
        };
        build(&mut response);
        response
    }
}

/// Answers one protocol request against `backend`, in bytes (todo.md Phase 9, "remote
/// capability discovery" — the `capabilities` op is discovery).
///
/// This is the whole service semantics; transports (pipes, loopback, HTTP bodies) are
/// byte movers around it.
pub fn serve_bytes<T>(
    backend: &dyn IntelligenceBackend<T>,
    model: &ModelInfo,
    request_bytes: &[u8],
) -> io::Result<Vec<u8>>
where
    T: serde::de::DeserializeOwned + serde::Serialize,
{
    let response = match serde_json::from_slice::<ProtocolRequest>(request_bytes) {
        Ok(ProtocolRequest::Capabilities) => ProtocolResponse::success(|response| {
            response.capabilities = Some(backend.capabilities().clone());
            response.model = Some(model.clone());
        }),
        Ok(ProtocolRequest::Health) => ProtocolResponse::success(|response| {
            response.health = Some(backend.health().to_string());
        }),
        Ok(ProtocolRequest::Decide { wire }) => {
            let decoded =
                serde_json::from_str::<IntelligenceRequest<T>>(&wire.payload).map_err(|error| {
                    BackendError::MalformedRequest {
                        reason: format!("undecodable request payload: {error}"),
                    }
                });
            match decoded {
                Err(error) => ProtocolResponse::failure(error),
                Ok(request) => {
                    // The wire kind must agree with the request's question, exactly as the
                    // in-process codec demands.
                    if wire.kind
                        != tpt_intellect_backend::convert::json::kind_name(request.question)
                    {
                        ProtocolResponse::failure(BackendError::MalformedRequest {
                            reason: format!(
                                "wire kind '{}' does not match the question kind",
                                wire.kind
                            ),
                        })
                    } else {
                        match backend.decide(&request) {
                            Ok(response) => match serde_json::to_string(&response) {
                                Ok(payload) => ProtocolResponse::success(|reply| {
                                    reply.wire = Some(WirePayload {
                                        kind: wire.kind,
                                        payload,
                                    });
                                }),
                                Err(error) => {
                                    ProtocolResponse::failure(BackendError::ExecutionFailed {
                                        reason: format!("response failed to serialise: {error}"),
                                    })
                                }
                            },
                            Err(error) => ProtocolResponse::failure(error),
                        }
                    }
                }
            }
        }
        Err(error) => ProtocolResponse::failure(BackendError::MalformedRequest {
            reason: format!("undecodable protocol request: {error}"),
        }),
    };
    serde_json::to_vec(&response).map_err(io::Error::other)
}

/// The largest protocol line accepted, in bytes, including its newline. Longer lines are
/// refused rather than buffered, so a peer cannot force unbounded allocation by never sending
/// a newline. Chosen as a default; raise it if legitimate requests need more.
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

/// Reads one newline-terminated line of at most `max` bytes, including the newline.
///
/// Returns `Ok(None)` at end of input. A longer line is an error of kind
/// [`io::ErrorKind::InvalidData`]; the rest of that line is not consumed, so the stream must
/// be closed after such an error.
///
/// # Errors
/// IO failures propagate. An over-long line is refused with `InvalidData`.
pub fn read_bounded_line(
    input: &mut impl std::io::BufRead,
    max: usize,
) -> io::Result<Option<Vec<u8>>> {
    use std::io::{BufRead, Read};
    let mut line = Vec::new();
    // One byte past the limit is enough to tell "exactly at the limit" from "over it".
    let read = (&mut *input)
        .take(max as u64 + 1)
        .read_until(b'\n', &mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if line.len() > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("protocol line exceeds {max} bytes"),
        ));
    }
    Ok(Some(line))
}

/// Serves line-delimited protocol requests from `input` until EOF, writing one response
/// line per request. This is the loop a stdio service runs.
///
/// # Errors
/// IO failures on the underlying streams propagate. A line longer than [`MAX_LINE_BYTES`] is
/// refused with `InvalidData` and ends the loop.
pub fn serve_stream<T>(
    backend: &dyn IntelligenceBackend<T>,
    model: &ModelInfo,
    mut input: impl std::io::BufRead,
    mut output: impl std::io::Write,
) -> io::Result<()>
where
    T: serde::de::DeserializeOwned + serde::Serialize,
{
    loop {
        let Some(line) = read_bounded_line(&mut input, MAX_LINE_BYTES)? else {
            return Ok(()); // EOF: clean shutdown
        };
        let response = serve_bytes(backend, model, &line)?;
        output.write_all(&response)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

/// A client-side helper: encodes a `decide` request envelope for `request`.
pub fn encode_decide<T: serde::Serialize>(
    request: &IntelligenceRequest<T>,
) -> Result<Vec<u8>, BackendError> {
    let wire = JsonEncoder.encode(request)?;
    let envelope = ProtocolRequest::Decide {
        wire: WirePayload {
            kind: wire.kind,
            payload: wire.payload,
        },
    };
    serde_json::to_vec(&envelope).map_err(|error| BackendError::ExecutionFailed {
        reason: format!("request envelope failed to serialise: {error}"),
    })
}

/// A client-side helper: decodes a `decide` response envelope, validating the wire kind
/// against the originating request.
pub fn decode_decide<T: serde::de::DeserializeOwned>(
    request: &IntelligenceRequest<T>,
    response_bytes: &[u8],
) -> Result<IntelligenceResponse<T>, BackendError> {
    let envelope: ProtocolResponse =
        serde_json::from_slice(response_bytes).map_err(|error| BackendError::ExecutionFailed {
            reason: format!("undecodable protocol response: {error}"),
        })?;
    if !envelope.ok {
        return Err(BackendError::ExecutionFailed {
            reason: envelope
                .error
                .unwrap_or_else(|| "remote failure".to_owned()),
        });
    }
    let wire = envelope.wire.ok_or_else(|| BackendError::ExecutionFailed {
        reason: "decide response carried no wire payload".to_owned(),
    })?;
    JsonDecoder.decode(
        request,
        tpt_intellect_backend::convert::json::JsonWire {
            kind: wire.kind,
            payload: wire.payload,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jev::JevStyleBackend;
    use tpt_intellect_core::{Candidate, Value};

    fn model() -> ModelInfo {
        JevStyleBackend::model_info()
    }

    fn sample_request() -> IntelligenceRequest<serde_json::Value> {
        IntelligenceRequest::new(
            StructuredInput::new(tpt_intellect_core::Value::Fields(vec![(
                "scene".to_owned(),
                tpt_intellect_core::Value::Text("street".to_owned()),
            )])),
            tpt_intellect_core::DecisionKind::Classification,
        )
        .with_candidates(vec![
            Candidate::with_id("l0", serde_json::json!("car")),
            Candidate::with_id("l1", serde_json::json!("person")),
        ])
    }

    #[test]
    fn capabilities_discovery_round_trips() {
        let jev = JevStyleBackend::new();
        let request = serde_json::to_vec(&ProtocolRequest::Capabilities).unwrap();
        let response: ProtocolResponse = serde_json::from_slice(
            &serve_bytes::<serde_json::Value>(&jev, &model(), &request).unwrap(),
        )
        .unwrap();
        assert!(response.ok);
        let capabilities = response.capabilities.expect("capabilities");
        assert!(capabilities.supports(tpt_intellect_core::DecisionKind::Classification));
        assert_eq!(response.model.as_ref().unwrap().name, "jev-reference");
    }

    #[test]
    fn health_probe_round_trips() {
        let jev = JevStyleBackend::new();
        let request = serde_json::to_vec(&ProtocolRequest::Health).unwrap();
        let response: ProtocolResponse = serde_json::from_slice(
            &serve_bytes::<serde_json::Value>(&jev, &model(), &request).unwrap(),
        )
        .unwrap();
        assert!(response.ok);
        assert_eq!(response.health.as_deref(), Some("ready"));
    }

    #[test]
    fn decide_round_trips_over_the_wire() {
        let jev = JevStyleBackend::new();
        let request = sample_request();
        let envelope = encode_decide(&request).unwrap();
        let response_bytes = serve_bytes::<serde_json::Value>(&jev, &model(), &envelope).unwrap();
        let response = decode_decide::<serde_json::Value>(&request, &response_bytes).unwrap();
        assert!(!response.decision.is_abstention());
        assert_eq!(response.metadata.backend.0, "jev-reference");
    }

    #[test]
    fn malformed_traffic_gets_a_well_formed_failure() {
        let jev = JevStyleBackend::new();
        let response: ProtocolResponse = serde_json::from_slice(
            &serve_bytes::<serde_json::Value>(&jev, &model(), b"not json").unwrap(),
        )
        .unwrap();
        assert!(!response.ok);
        assert!(
            response
                .error
                .as_deref()
                .is_some_and(|error| error.contains("undecodable"))
        );
    }

    #[test]
    fn stream_serves_until_eof() {
        let jev = JevStyleBackend::new();
        let mut input = Vec::new();
        input.extend(serde_json::to_vec(&ProtocolRequest::Health).unwrap());
        input.push(b'\n');
        input.extend(serde_json::to_vec(&ProtocolRequest::Capabilities).unwrap());
        input.push(b'\n');
        let mut output = Vec::new();
        serve_stream::<serde_json::Value>(&jev, &model(), input.as_slice(), &mut output).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.lines().count(), 2);
        let _ = Value::Null;
    }

    #[test]
    fn bounded_reader_accepts_lines_up_to_the_limit() {
        // "abc\n" is 4 bytes, so a limit of 4 admits it exactly.
        let mut input: &[u8] = b"abc\n";
        assert_eq!(
            read_bounded_line(&mut input, 4).unwrap(),
            Some(b"abc\n".to_vec())
        );
        assert_eq!(read_bounded_line(&mut input, 4).unwrap(), None, "EOF");
    }

    #[test]
    fn bounded_reader_refuses_lines_over_the_limit() {
        let mut input: &[u8] = b"abcdef\n";
        let error = read_bounded_line(&mut input, 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn bounded_reader_refuses_an_unterminated_flood() {
        // A peer that never sends a newline must not get unbounded buffering.
        let flood = vec![b'x'; 10_000];
        let mut input: &[u8] = &flood;
        let error = read_bounded_line(&mut input, 1_024).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn serve_stream_refuses_an_oversized_request_and_stops() {
        let jev = JevStyleBackend::new();
        let flood = vec![b'x'; MAX_LINE_BYTES + 16];
        let mut output = Vec::new();
        let error =
            serve_stream::<serde_json::Value>(&jev, &model(), flood.as_slice(), &mut output)
                .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(output.is_empty(), "nothing is answered for a refused line");
    }
}
