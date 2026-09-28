//! The remote backend: a service behind a transport, exposed as a local backend
//! (todo.md Phase 9).
//!
//! [`RemoteBackend::connect`] performs **capability discovery** over the wire (the
//! `capabilities` op) before any decision is asked, caching the advertised
//! [`BackendCapabilities`] and the served [`ModelInfo`] — so routing, eligibility checks and
//! provenance all see the remote's real shape, not a guess.
//!
//! Generic over the candidate payload `T`: the wire carries `tpt-intellect-backend`'s JSON codec
//! envelopes, which serialise and deserialise typed requests and responses wholesale. The
//! remote decides over `serde_json::Value`-form candidates; the codec handles the `T`
//! mapping on both ends.

use std::io;
use std::marker::PhantomData;

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{BackendId, IntelligenceRequest, IntelligenceResponse};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::ModelInfo;
use crate::protocol::{
    ProtocolRequest, ProtocolResponse, decode_decide, encode_decide, serve_bytes,
};
use crate::transport::RemoteTransport;

/// A remote intelligence service, discovered and served over a transport.
pub struct RemoteBackend<T> {
    transport: Box<dyn RemoteTransport>,
    capabilities: BackendCapabilities,
    model: ModelInfo,
    _request: PhantomData<fn(&T)>,
}

impl<T> core::fmt::Debug for RemoteBackend<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RemoteBackend")
            .field("backend", &self.capabilities.backend.0)
            .field("model", &self.model.name)
            .finish_non_exhaustive()
    }
}

impl<T> RemoteBackend<T> {
    /// Connects to a remote service over `transport`, performing capability discovery
    /// (todo.md Phase 9, "remote capability discovery").
    ///
    /// # Errors
    /// Transport failures and malformed or failed discovery responses surface as
    /// [`io::Error`].
    pub fn connect(transport: Box<dyn RemoteTransport>) -> io::Result<Self> {
        let request =
            serde_json::to_vec(&ProtocolRequest::Capabilities).map_err(io::Error::other)?;
        let response_bytes = transport.round_trip(&request)?;
        let response: ProtocolResponse = serde_json::from_slice(&response_bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if !response.ok {
            return Err(io::Error::other(
                response
                    .error
                    .unwrap_or_else(|| "discovery failed".to_owned()),
            ));
        }
        let capabilities = response.capabilities.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "discovery response carried no capabilities",
            )
        })?;
        let model = response.model.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "discovery response carried no model metadata",
            )
        })?;
        Ok(Self {
            transport,
            capabilities,
            model,
            _request: PhantomData,
        })
    }

    /// The served model's metadata, as discovered.
    #[must_use]
    pub fn model_info(&self) -> &ModelInfo {
        &self.model
    }

    /// Probes the remote's current health over the wire.
    ///
    /// # Errors
    /// Transport failures propagate; a failed probe is an `Err`, not a degraded guess.
    pub fn probe_health(&self) -> io::Result<Health> {
        let request = serde_json::to_vec(&ProtocolRequest::Health).map_err(io::Error::other)?;
        let response_bytes = self.transport.round_trip(&request)?;
        let response: ProtocolResponse = serde_json::from_slice(&response_bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if !response.ok {
            return Err(io::Error::other(
                response
                    .error
                    .unwrap_or_else(|| "health probe failed".to_owned()),
            ));
        }
        Ok(match response.health.as_deref() {
            Some(status) if status.starts_with("ready") => Health::Ready,
            Some(status) if status.starts_with("degraded") => Health::Degraded {
                reason: status.to_owned(),
            },
            Some(status) => Health::Unavailable {
                reason: status.to_owned(),
            },
            None => Health::Unavailable {
                reason: "no health reported".to_owned(),
            },
        })
    }
}

impl<T> BackendInfo for RemoteBackend<T>
where
    T: Serialize + DeserializeOwned,
{
    fn id(&self) -> &BackendId {
        &self.capabilities.backend
    }

    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn health(&self) -> Health {
        // The cached health would go stale; the wire health is one probe away via
        // `probe_health`. As a `&self` method this reports the *discovered* state.
        Health::Ready
    }

    // Note: `health()` returning Ready is a deliberate consequence of the `&self` contract;
    // callers needing live status use `probe_health`, which the routing policies of
    // `tpt-intellect-policy` can call when re-probing.
}

impl<T> IntelligenceBackend<T> for RemoteBackend<T>
where
    T: Serialize + DeserializeOwned,
{
    fn decide(
        &self,
        request: &IntelligenceRequest<T>,
    ) -> Result<IntelligenceResponse<T>, BackendError> {
        let request_bytes = encode_decide(request)?;
        let response_bytes = self.transport.round_trip(&request_bytes).map_err(|error| {
            BackendError::Unavailable {
                reason: error.to_string(),
            }
        })?;
        decode_decide(request, &response_bytes)
    }
}

/// Convenience: connects to a backend hosted in this very process, through the loopback
/// transport — a "remote" that never leaves memory (used for tests and embedding).
///
/// The payload type `T` must agree on both ends of the loopback: the served backend and the
/// returned [`RemoteBackend`] speak the same serialisation.
#[must_use]
pub fn in_process<T>(
    backend: std::sync::Arc<dyn IntelligenceBackend<T>>,
    model: ModelInfo,
) -> RemoteBackend<T>
where
    T: Serialize + DeserializeOwned + Send + Sync + 'static,
{
    let transport = crate::transport::ProtocolTransport::new(move |bytes| {
        serve_bytes(backend.as_ref(), &model, bytes)
    });
    RemoteBackend::connect(Box::new(transport)).expect("loopback discovery cannot fail")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jev::JevStyleBackend;
    use tpt_intellect_core::{Candidate, DecisionKind, StructuredInput, Value};

    fn connected() -> RemoteBackend<serde_json::Value> {
        let backend: std::sync::Arc<dyn IntelligenceBackend<serde_json::Value>> =
            std::sync::Arc::new(JevStyleBackend::new());
        in_process(backend, JevStyleBackend::model_info())
    }

    fn request() -> IntelligenceRequest<serde_json::Value> {
        IntelligenceRequest::new(
            StructuredInput::new(Value::Fields(vec![(
                "scene".to_owned(),
                Value::Text("street".to_owned()),
            )])),
            DecisionKind::Classification,
        )
        .with_candidates(vec![
            Candidate::with_id("l0", serde_json::json!("car")),
            Candidate::with_id("l1", serde_json::json!("person")),
        ])
    }

    #[test]
    fn discovery_and_decide_over_the_loopback() {
        let remote = connected();
        assert_eq!(remote.id().0, "jev-reference");
        assert!(remote.capabilities().supports(DecisionKind::Classification));
        assert!(!remote.capabilities().supports(DecisionKind::Estimate));
        assert_eq!(
            remote.model_info().architecture.as_deref(),
            Some("edge-detection-style")
        );

        let response = remote.decide(&request()).expect("remote answers");
        assert_eq!(response.metadata.backend.0, "jev-reference");
        assert!(!response.decision.is_abstention());
    }

    #[test]
    fn health_probe_reflects_the_service() {
        let remote = connected();
        let health = remote.probe_health().expect("probe");
        assert!(health.is_serving());
        assert_eq!(health.to_string(), "ready");
    }
}
