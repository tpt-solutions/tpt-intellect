//! Deterministic cache keys and backend/model cache identity (todo.md Phase 2).
//!
//! A [`CacheKey`] is derived from two inputs: the [`CanonicalRequest`] (what is being asked)
//! and the [`BackendIdentity`] (who is being asked, at which model version). Mixing the
//! backend identity into the key keeps results from different backends — or different
//! versions of the same model — from being served to each other, while still letting callers
//! share one cache across many backends.

use tpt_intellect_core::BackendId;

use crate::canonical::CanonicalRequest;
use crate::digest::Fnv1a;

/// The backend/model pair a cached result belongs to.
///
/// Every field participates in cache identity: caching must not serve a result produced by
/// one backend (or model version) in response to a request routed to another.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackendIdentity {
    /// The backend identifier.
    pub backend: BackendId,
    /// The model identifier, where the backend is model-based.
    pub model: Option<String>,
    /// The model or backend version. A cache entry produced by one version is never served
    /// to a request routed to another.
    pub model_version: Option<String>,
}

impl BackendIdentity {
    /// Constructs an identity for `backend`, with no model or version.
    #[must_use]
    pub fn new(backend: BackendId) -> Self {
        Self {
            backend,
            model: None,
            model_version: None,
        }
    }

    /// Sets the model identifier.
    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sets the model or backend version.
    #[must_use]
    pub fn with_model_version(mut self, model_version: impl Into<String>) -> Self {
        self.model_version = Some(model_version.into());
        self
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        digest.write_str(&self.backend.0);
        match &self.model {
            Some(model) => {
                digest.write_bool(true);
                digest.write_str(model);
            }
            None => digest.write_bool(false),
        }
        match &self.model_version {
            Some(version) => {
                digest.write_bool(true);
                digest.write_str(version);
            }
            None => digest.write_bool(false),
        }
    }
}

/// A deterministic cache key: the FNV-1a digest of a canonical request together with the
/// backend/model identity it was (or would be) answered by.
///
/// The key is stable across processes, architectures and compiler versions: the digest mixes
/// only explicitly-encoded little-endian bytes (see the crate-internal `digest` module) and
/// is versioned by [`CacheKey::SCHEME_VERSION`], so a change to the canonicalisation rules
/// changes keys wholesale instead of silently colliding with entries written by an older
/// scheme.
///
/// Because a 64-bit digest can in principle collide, the in-memory cache additionally stores
/// the [`CanonicalRequest`] alongside every entry and verifies it on lookup; a collision is
/// then an avoidable false miss, never a wrong hit. Persistent stores should follow the same
/// rule — see [`crate::store::CacheRecord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CacheKey(u64);

impl CacheKey {
    /// The version of the key derivation scheme. Bumped whenever canonicalisation or the
    /// digest input changes, so keys derived by different scheme versions never mix.
    pub const SCHEME_VERSION: u8 = 1;

    /// Derives the cache key for `request` as answered by `identity`.
    #[must_use]
    pub fn new(identity: &BackendIdentity, request: &CanonicalRequest) -> Self {
        let mut digest = Fnv1a::new();
        digest.write_u8(Self::SCHEME_VERSION);
        identity.feed(&mut digest);
        request.feed(&mut digest);
        Self(digest.finish())
    }

    /// Returns the underlying 64-bit digest.
    #[must_use]
    pub fn as_u64(self) -> u64 {
        self.0
    }

    /// Returns the key as 16 lowercase hexadecimal characters, suitable for use as a file
    /// name in a persistent store.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

impl core::fmt::Display for CacheKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{DecisionKind, IntelligenceRequest, StructuredInput, Value};

    fn request(question_value: f64) -> CanonicalRequest {
        let request: IntelligenceRequest<()> = IntelligenceRequest::new(
            StructuredInput::new(Value::Number(question_value)),
            DecisionKind::Score,
        );
        CanonicalRequest::from_request(&request)
    }

    #[test]
    fn keys_are_deterministic_and_identity_sensitive() {
        let identity = BackendIdentity::new(BackendId::new("reference"))
            .with_model("reference-model")
            .with_model_version("1.0.0");
        let r = request(1.5);

        assert_eq!(CacheKey::new(&identity, &r), CacheKey::new(&identity, &r));

        let other_version = BackendIdentity::new(BackendId::new("reference"))
            .with_model("reference-model")
            .with_model_version("2.0.0");
        assert_ne!(
            CacheKey::new(&identity, &r),
            CacheKey::new(&other_version, &r)
        );

        let other_model = BackendIdentity::new(BackendId::new("reference")).with_model("other");
        assert_ne!(
            CacheKey::new(&identity, &r),
            CacheKey::new(&other_model, &r)
        );

        let other_backend = BackendIdentity::new(BackendId::new("other"));
        assert_ne!(
            CacheKey::new(&identity, &r),
            CacheKey::new(&other_backend, &r)
        );

        assert_ne!(
            CacheKey::new(&identity, &r),
            CacheKey::new(&identity, &request(2.5))
        );
    }

    #[test]
    fn scheme_version_is_part_of_the_digest() {
        let identity = BackendIdentity::new(BackendId::new("reference"));
        let r = request(0.0);
        let baseline = CacheKey::new(&identity, &r).as_u64();

        let shifted = {
            let mut digest = Fnv1a::new();
            digest.write_u8(CacheKey::SCHEME_VERSION + 1);
            identity.feed(&mut digest);
            r.feed(&mut digest);
            digest.finish()
        };
        assert_ne!(baseline, shifted);
    }

    #[test]
    fn hex_display_is_sixteen_lowercase_characters() {
        let key = CacheKey::new(
            &BackendIdentity::new(BackendId::new("reference")),
            &request(3.0),
        );
        let hex = key.to_hex();
        assert_eq!(hex.len(), 16);
        assert!(
            hex.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(format!("{key}"), hex);
    }
}
