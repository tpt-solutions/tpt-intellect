# tpt-intellect-cache

**Semantic decision caching for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

Caching a decision is not the same as caching a response. Two requests that ask
the same question in different surface forms are the same question, and a cache
that cannot recognise that will miss constantly. This crate derives a
deterministic cache key from the *canonical* form of a request, so logically
identical requests hit and anything genuinely different misses.

## Installation

```toml
[dependencies]
tpt-intellect-cache = "0.1"
```

## Quick start

```rust
use tpt_intellect_cache::{BackendIdentity, CachePolicy, DecisionCache};

let cache = DecisionCache::new(CachePolicy::new().with_max_entries(1024));
let identity = BackendIdentity::new(backend_id)
    .with_model("my-model")
    .with_model_version("3");

let (response, origin) = cache.get_or_insert_with(&identity, &request, || {
    backend.decide(&request).expect("answers")
});

match origin {
    tpt_intellect_cache::CacheOrigin::Hit => { /* served from cache */ }
    _ => { /* dispatched to the backend */ }
}
```

## How the key is derived

1. **Canonicalisation.** The request is put into a canonical form with
   deterministic ordering and normalisation, so that two requests differing only
   in field order or numeric spelling produce the same canonical value.
2. **Backend identity is folded in.** The key includes the backend id, model,
   and model version. A model swap therefore cannot serve answers produced by
   the previous model, which is the failure mode that makes naive semantic
   caches dangerous in production.
3. **Content addressing.** A digest of the canonical request plus the identity
   gives a deterministic `CacheKey`.

## Bounding and expiry

`CachePolicy` combines an `EvictionPolicy` (LRU and friends) with a TTL. The
`Clock` is injectable, so TTL behaviour is tested deterministically with a test
clock rather than with sleeps. `CacheStatistics` reports hit rate, hit and miss
counts, and evictions.

## Persistence

`PersistentCacheStore` is a trait; `DirectoryStore` and `CacheRecord` are a
filesystem implementation. Persistence is opt-in, so the default in-memory
cache pulls in no I/O.

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | Derives `Serialize`/`Deserialize` for keys, records, and store payloads. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
