//! # tpt-intellect-cache
//!
//! The intelligence cache for [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect):
//! memoisation of typed decisions against deterministic request identity (the Phase 2
//! deliverable scoped in `todo.md`, and the "Cache / Memoisation" stage of the repository
//! architecture diagram).
//!
//! The cache is the first rung of the cost ladder an intelligence request walks down: a
//! repeated question — same structured input, same question kind, same constraints, same
//! backend and model version — is answered from cache instead of being inferred again. The
//! public surface has four parts:
//!
//! 1. **Canonical identity** — [`CanonicalRequest`] and [`CanonicalValue`] normalise an
//!    [`tpt_intellect_core::IntelligenceRequest`] into a form whose equality is exactly semantic equality
//!    (field order in structured values does not matter; candidate order does).
//! 2. **Deterministic keys** — [`CacheKey`] digests a canonical request together with the
//!    [`BackendIdentity`] answering it, using an explicitly encoded, endianness-stable,
//!    versioned scheme (see [`key`]).
//! 3. **The in-memory cache** — [`DecisionCache`], bounded and TTL-aware, with invalidation
//!    ([`DecisionCache::remove`], [`DecisionCache::retain_where`], [`DecisionCache::clear`]),
//!    statistics ([`CacheStatistics`]) and verbatim provenance retention.
//! 4. **Optional persistence** — the [`PersistentCacheStore`] contract, a file-system
//!    [`DirectoryStore`], and the serialisable [`CacheRecord`] wire format.
//!
//! ## Todos (Phase 2)
//!
//! - [x] Define canonical request representation
//! - [x] Define deterministic cache keys
//! - [x] Implement in-memory decision cache
//! - [x] Implement bounded cache policies
//! - [x] Implement TTL/expiry policies
//! - [x] Include backend/model version in cache identity
//! - [x] Support cache invalidation
//! - [x] Support cache statistics
//! - [x] Support optional persistent cache backend
//! - [x] Investigate semantic decision caching (see `docs/SEMANTIC_CACHING.md`; deliberately
//!   not implemented — approximate hits are unsound for a deterministic decision cache)
//! - [x] Ensure cached results retain Axiom provenance (responses are stored and returned
//!   verbatim; the cache never rewrites [`tpt_intellect_core::ResultMetadata`])
//!
//! > Backends do not exist yet (Phase 3). [`DecisionCache`] is deliberately generic over the
//! > caller's request/response types via [`CanonicalCandidate`] so that backends, cascades
//! > and the orchestration runtime can adopt it unchanged.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod cache;
pub mod canonical;
pub mod key;
pub mod policy;
pub mod stats;
pub mod store;

pub mod digest;
mod lru;

pub use cache::{CacheHit, CacheOrigin, DecisionCache};
pub use canonical::{CanonicalCandidate, CanonicalNumber, CanonicalRequest, CanonicalValue};
pub use key::{BackendIdentity, CacheKey};
pub use policy::{CachePolicy, Clock, EvictionPolicy, SystemClock};
pub use stats::CacheStatistics;
pub use store::{CacheRecord, DirectoryStore, PersistentCacheStore};
