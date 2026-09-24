# API Stability Policy

`tpt-intellect` is currently **0.x, foundational/experimental** (spec `Status`). Until `1.0`:

* Every crate follows [SemVer](https://semver.org/) at the `0.MINOR.PATCH` granularity: a
  breaking change bumps `MINOR`, a non-breaking addition or fix bumps `PATCH`.
* No API surface — public types, trait signatures, or the `IntelligenceRequest` /
  `IntelligenceResponse` / `Decision<T>` shapes in particular — is guaranteed stable across
  `0.x` releases. Downstream crates pinning to `tpt-intellect` should pin an exact `0.MINOR`.
* Items are public only where a caller outside the workspace is expected to need them.
  `pub(crate)` is preferred by default; visibility is widened deliberately, not by omission.
* Additions are additive where possible (new enum variants are the exception: they are
  breaking under Rust's exhaustive-match semantics, so `#[non_exhaustive]` is applied to any
  enum a downstream crate is expected to match on before it stabilises).

## Path to 1.0

`1.0` is not cut until:

1. The core request/response/decision model (Phase 1) and at least one working backend
   (Phase 4) exist and have been exercised by a real caller.
2. The backend conformance suite (Phase 3) passes for that backend.
3. Breaking changes have settled — no `0.x` release in the preceding development cycle
   required a downstream migration.

After `1.0`, standard SemVer applies: breaking changes require a major version bump, and are
expected to be rare and well-justified.
