//! Optional persistent cache backends (todo.md Phase 2).
//!
//! [`PersistentCacheStore`] is the minimal byte-oriented contract a durable cache backend
//! must satisfy; [`DirectoryStore`] is a dependency-free file-system implementation of it.
//! The cache crate itself never touches a store implicitly — persistence is strictly opt-in,
//! wired by the caller (or by later orchestration phases) on top of [`crate::cache::DecisionCache`].
//!
//! Records are opaque bytes to the store. [`CacheRecord`] is the canonical wire
//! representation: it carries the scheme version, the backend identity, the canonical request
//! and the full response with its provenance, plus wall-clock insertion and expiry stamps —
//! so a persistent backend, unlike the in-memory cache, can verify keys and enforce TTL
//! across process restarts. Serialise it with any `serde` format (feature `serde`).

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use crate::key::CacheKey;

/// A durable, byte-oriented cache backend.
///
/// The store is a dumb key/value mapping: expiry and collision checks live in the record
/// layer above (see [`CacheRecord`]). Implementations must be safe to share across threads
/// and must tolerate concurrent writers for distinct keys.
pub trait PersistentCacheStore: core::fmt::Debug + Send + Sync {
    /// Loads the record stored under `key`, or `None` when absent.
    ///
    /// # Errors
    /// Implementations return IO errors for failures other than absence.
    fn get(&self, key: &CacheKey) -> io::Result<Option<Vec<u8>>>;

    /// Stores `record` under `key`, replacing any previous record.
    ///
    /// # Errors
    /// Implementations return IO errors when the record could not be durably written.
    fn put(&self, key: &CacheKey, record: &[u8]) -> io::Result<()>;

    /// Removes the record under `key`, returning whether one existed.
    ///
    /// # Errors
    /// Implementations return IO errors for failures other than absence.
    fn remove(&self, key: &CacheKey) -> io::Result<bool>;
}

/// A [`PersistentCacheStore`] keeping one file per key under a root directory.
///
/// Writes go to a unique temporary file and are renamed into place, so readers never see a
/// partially written record. File names are the keys' hexadecimal digests; because 64-bit
/// digests can collide, records written through [`CacheRecord`] include the canonical request
/// and must be verified against their key on load — a collision then costs a discarded
/// record, never a wrong answer.
#[derive(Debug)]
pub struct DirectoryStore {
    root: PathBuf,
    tmp_counter: AtomicU64,
}

impl DirectoryStore {
    /// Opens (creating if necessary) the directory `root` as a cache store.
    ///
    /// # Errors
    /// Returns the IO error if the directory cannot be created.
    pub fn new(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            tmp_counter: AtomicU64::new(0),
        })
    }

    fn path_for(&self, key: &CacheKey) -> PathBuf {
        self.root.join(format!("{}.tptcache", key.to_hex()))
    }

    fn temp_path_for(&self, key: &CacheKey) -> PathBuf {
        let unique = self.tmp_counter.fetch_add(1, Ordering::Relaxed);
        self.root.join(format!("{}.{}.tmp", key.to_hex(), unique))
    }
}

impl PersistentCacheStore for DirectoryStore {
    fn get(&self, key: &CacheKey) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.path_for(key)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn put(&self, key: &CacheKey, record: &[u8]) -> io::Result<()> {
        let temp = self.temp_path_for(key);
        fs::write(&temp, record)?;
        match fs::rename(&temp, self.path_for(key)) {
            Ok(()) => Ok(()),
            Err(error) => {
                // Best effort: do not litter the cache directory with temp files.
                let _ = fs::remove_file(&temp);
                Err(error)
            }
        }
    }

    fn remove(&self, key: &CacheKey) -> io::Result<bool> {
        match fs::remove_file(self.path_for(key)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// A persistent cache entry: everything needed to verify a key, enforce expiry and preserve
/// provenance after a restart.
///
/// Records written under one [`CacheKey::SCHEME_VERSION`] must never be served by a cache
/// running a different version: check `scheme_version` on load and discard (or migrate)
/// mismatched records.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CacheRecord<T> {
    /// The [`CacheKey::SCHEME_VERSION`] the record was written under.
    pub scheme_version: u8,
    /// The backend/model identity the response was produced by.
    pub identity: crate::key::BackendIdentity,
    /// The canonical request the response answers; verify against the key on load.
    pub request: crate::canonical::CanonicalRequest,
    /// The stored response, with its provenance intact.
    pub response: tpt_intellect_core::IntelligenceResponse<T>,
    /// When the response entered the cache (wall clock, for cross-process comparability).
    pub stored_at: SystemTime,
    /// When the entry expires, if it carries a TTL.
    pub expires_at: Option<SystemTime>,
}

impl<T> CacheRecord<T> {
    /// Returns `true` if this record has expired at `now`.
    #[must_use]
    pub fn is_expired_at(&self, now: SystemTime) -> bool {
        self.expires_at.is_some_and(|expires_at| now >= expires_at)
    }

    /// Returns the remaining time to live, if the record carries one.
    #[must_use]
    pub fn time_to_live(&self, now: SystemTime) -> Option<core::time::Duration> {
        self.expires_at
            .and_then(|expires_at| expires_at.duration_since(now).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::CanonicalRequest;
    use crate::key::BackendIdentity;
    use std::time::Duration;
    use tpt_intellect_core::{
        BackendId, Confidence, Decision, DecisionKind, DecisionOutcome, IntelligenceRequest,
        IntelligenceResponse, ResultMetadata, Score, StructuredInput, Value,
    };
    #[cfg(feature = "serde")]
    use tpt_intellect_core::{BinaryDecision, BinaryOutcome, Probability};

    fn scratch_dir(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "tpt-intellect-cache-{name}-{}-{unique}",
            std::process::id()
        ))
    }

    fn key(n: u64) -> CacheKey {
        let request: IntelligenceRequest<()> = IntelligenceRequest::new(
            StructuredInput::new(Value::Number(f64::from_bits(n))),
            DecisionKind::Score,
        );
        CacheKey::new(
            &BackendIdentity::new(BackendId::new("test")),
            &CanonicalRequest::from_request(&request),
        )
    }

    fn identity() -> BackendIdentity {
        BackendIdentity::new(BackendId::new("test")).with_model_version("1")
    }

    #[test]
    fn directory_store_round_trips_records() {
        let root = scratch_dir("round-trip");
        let store = DirectoryStore::new(&root).expect("store created");
        let k = key(1);

        assert_eq!(store.get(&k).expect("get absent"), None);
        assert!(!store.remove(&k).expect("remove absent"));

        store.put(&k, b"record-v1").expect("put");
        assert_eq!(
            store.get(&k).expect("get present").as_deref(),
            Some(b"record-v1".as_slice())
        );
        store.put(&k, b"record-v2").expect("overwrite");
        assert_eq!(
            store.get(&k).expect("get replaced").as_deref(),
            Some(b"record-v2".as_slice())
        );

        assert!(store.remove(&k).expect("remove present"));
        assert_eq!(store.get(&k).expect("get removed"), None);

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn directory_store_leaves_no_temp_files_behind() {
        let root = scratch_dir("no-temp");
        let store = DirectoryStore::new(&root).expect("store created");
        store.put(&key(2), b"x").expect("put");
        let entries = fs::read_dir(&root).expect("read dir").count();
        assert_eq!(entries, 1, "only the record file should remain");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn record_expiry_helpers() {
        let request: IntelligenceRequest<()> =
            IntelligenceRequest::new(StructuredInput::new(Value::Null), DecisionKind::Score);
        let record = CacheRecord {
            scheme_version: CacheKey::SCHEME_VERSION,
            identity: identity(),
            request: CanonicalRequest::from_request(&request),
            response: IntelligenceResponse::new(
                Decision::<()>::new(
                    DecisionOutcome::Score(Score::new(0.5, 0.0, 1.0)),
                    Confidence::new(0.5).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new("test")),
            ),
            stored_at: SystemTime::UNIX_EPOCH,
            expires_at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(60)),
        };

        assert!(!record.is_expired_at(SystemTime::UNIX_EPOCH + Duration::from_secs(30)));
        assert!(record.is_expired_at(SystemTime::UNIX_EPOCH + Duration::from_secs(60)));
        assert_eq!(
            record.time_to_live(SystemTime::UNIX_EPOCH + Duration::from_secs(30)),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            record.time_to_live(SystemTime::UNIX_EPOCH + Duration::from_secs(90)),
            None
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn cache_record_round_trips_with_full_fidelity() {
        let request: IntelligenceRequest<String> = IntelligenceRequest::new(
            StructuredInput::new(Value::Text("invoice".into())),
            DecisionKind::Binary,
        )
        .with_candidates(vec![tpt_intellect_core::Candidate::new(
            "approve".to_owned(),
        )]);
        let mut response = IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::True,
                    probability: Probability::new(0.99).unwrap(),
                }),
                Confidence::new(0.99).unwrap(),
            ),
            ResultMetadata::from_backend(BackendId::new("reference")),
        );
        response.metadata.model = Some("reference-model".into());
        response.metadata.model_version = Some("1.0.0".into());

        let record = CacheRecord {
            scheme_version: CacheKey::SCHEME_VERSION,
            identity: BackendIdentity::new(BackendId::new("reference")).with_model_version("1.0.0"),
            request: CanonicalRequest::from_request(&request),
            response,
            stored_at: SystemTime::UNIX_EPOCH,
            expires_at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(60)),
        };

        let json = serde_json::to_vec(&record).expect("encode");
        let decoded: CacheRecord<String> = serde_json::from_slice(&json).expect("decode");
        assert_eq!(decoded, record);

        // Provenance survives the round trip: backend, model and version are exactly as the
        // producing backend recorded them.
        assert_eq!(decoded.response.metadata.backend.0, "reference");
        assert_eq!(
            decoded.response.metadata.model.as_deref(),
            Some("reference-model")
        );
        assert_eq!(
            decoded.response.metadata.model_version.as_deref(),
            Some("1.0.0")
        );
        assert_eq!(decoded.request.candidate_count(), 1);
        assert_eq!(decoded.identity, record.identity);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn cache_record_preserves_nan_bit_patterns_through_json() {
        // Cache identity must survive JSON even for NaN inputs: canonical numbers are
        // serialised as bit patterns, so the request side round-trips exactly. (Response
        // payloads embed plain `f64`s via tpt-intellect-core's derived serde, which JSON renders
        // as `null` for NaN — a JSON limitation, not a record-schema one; binary formats
        // preserve those too. A finite score is used here for that reason.)
        let nan = f64::from_bits(0x7ff8_0000_0000_0001);
        let request: IntelligenceRequest<()> = IntelligenceRequest::new(
            StructuredInput::new(Value::Number(nan)),
            DecisionKind::Score,
        );
        let record = CacheRecord {
            scheme_version: CacheKey::SCHEME_VERSION,
            identity: identity(),
            request: CanonicalRequest::from_request(&request),
            response: IntelligenceResponse::new(
                Decision::<()>::new(
                    DecisionOutcome::Score(Score::new(0.5, 0.0, 1.0)),
                    Confidence::new(0.5).unwrap(),
                ),
                ResultMetadata::from_backend(BackendId::new("test")),
            ),
            stored_at: SystemTime::UNIX_EPOCH,
            expires_at: None,
        };

        let json = serde_json::to_vec(&record).expect("encode NaN-bearing record");
        let decoded: CacheRecord<()> = serde_json::from_slice(&json).expect("decode");

        let decoded_bits = match decoded.request.input() {
            crate::canonical::CanonicalValue::Number(number) => number.bits(),
            other => panic!("expected canonical number, got {other:?}"),
        };
        assert_eq!(decoded_bits, nan.to_bits());
        assert_eq!(
            decoded.request,
            CanonicalRequest::from_request(&request),
            "the canonical request — the cache identity — is preserved exactly"
        );
    }
}
