# TPT Ecosystem Integration

How `tpt-intellect` relates to the other TPT crates, the conventions shared across the
ecosystem, and the recommended architecture for applications (todo.md Phase 17; spec
§23–§25, §32, §34). The standing policy: `tpt-intellect` *consumes* ecosystem capabilities
without *depending on* ecosystem internals — every integration is a seam first, a
dependency second.

## Integration status

| Crate       | Role in `tpt-intellect`                              | Status | Seam |
|-------------|------------------------------------------------------|--------|------|
| `tpt-axiom` | Uncertainty types under `Probability`/`Confidence`    | **integrated** | the `axiom` feature on `tpt-intellect-core`: git dependency on `tpt-axiom-core`, `TryFrom<Fuzzy<f64>>` conversions into `Confidence`/`Probability` |
| `tpt-augur` | Probabilistic-programming compiler + MCMC runtime     | investigated | shape mismatch with our entropy functions (Augur compiles `.augur` programs to sampling code); compiled models attach as backends via the standard seams — `tpt-intellect-policy::information` stays dependency-free |
| `tpt-infer` | Edge inference runtime as an intelligence backend     | **integrated** | the `infer` feature on `tpt-intellect-remote`: `InferClassificationBackend` wraps a real `ComputationGraph` forward pass (softmax → typed classification); `FnBackend` remains the bridge for ONNX/session-based use |
| Jev         | External *reference* backend (spec §34)               | expressed & verified | `tpt-intellect-remote::jev` (the pattern, executable today) + `FnBackend`/`RemoteBackend` (the real bridge, when Jev publishes) |
| `tpt-orchestra` | Application-level orchestration                   | investigated | see below |

### `tpt-orchestra` — investigated

Orchestra is the application-composition layer of the TPT stack. The finding: the two
crates are complementary, not overlapping — `tpt-intellect-*` is the *decision engine*
(represent a question, execute it, verify the answer) while orchestra is the *workflow
engine* (which decisions to ask, in what business order, acting on the answers). The
integration contract is therefore one call: orchestra drives `IntelligenceRequest`s
through `IntelligenceBackend`s (or through an `IrPipeline`) and receives typed
`Decision`s — exactly what any application would do. No coupling is required or wanted;
the common interface below is the whole integration.

## Common TPT intelligence interfaces

One trait is the ecosystem contract: `IntelligenceBackend`.

```text
anything that answers questions
  = IntelligenceBackend::decide(&request) -> IntelligenceResponse
  + BackendInfo::id / capabilities / health       (discovery, routing, provenance)
```

Everything downstream — limits and validation (`tpt-intellect-guards`), caching
(`tpt-intellect-cache`), routing/cascades/policies (`tpt-intellect-policy`), batching and
parallelism (`tpt-intellect-batch`), candidate reduction (`tpt-intellect-reduce`), ensembles
(`tpt-intellect-ensemble`), verification (`tpt-intellect-verify`) — is backend-agnostic and works
unchanged for local models, remote services, distilled specialists, and future ecosystem
run alike. Backends compose: ensembles of cascades behind guards behind caches all
implement the same trait.

## Common serialisation conventions

1. **Feature-gated serde** — every serialisable crate exposes a `serde` feature; nothing
   serialises unless the consumer opts in.
2. **Versioned envelopes on the wire** — the remote protocol is `tpt-intellect/1`; codec
   envelopes carry a decision-`kind` discriminator validated on decode; the replay
   scheme is `replay-v1`. Formats change by adding a version, never by mutating in place.
3. **Canonical ordering before hashing** — anything that enters a digest
   (`ConfigRecord` entries, `CanonicalValue` fields, `RequestConstraints` capabilities)
   is sorted and deduplicated first, so equal content yields equal digests regardless of
   construction order.
4. **Stability-contracted digests** — FNV-1a digests (`tpt-intellect-cache::digest`) persist
   across releases under an explicit stability contract; non-cryptographic by design.
5. **Debug-encoding for payloads in decision digests** — payload types enter
   `digest_decision` via their `Debug` rendering; deterministic for workspace value types.

## Common provenance conventions

1. **Every response names its producer** — `ResultMetadata::backend` is required and
   equals `BackendInfo::id` (conformance-checked).
2. **Model identity is declared, not implied** — `ModelIdentity` (name, version,
   architecture) reported at discovery; `ModelLineage` (teacher, distillation method,
   dataset snapshot) declared by specialists and stamped into every response they answer.
3. **Provenance digests bind the whole record** — `DecisionProvenance::digest` covers
   backend, model, configuration, calibration semantics and lineage; observational facts
   (latency, attempts, cache origin) are recorded but excluded.
4. **Verification binds provenance to answers** — `ProofBundle` carries the provenance
   digest alongside the request and decision digests, so tampering with any breaks the
   bundle.

## Common benchmark conventions

Documented in [`BENCHMARKS.md`](BENCHMARKS.md) and [`PERFORMANCE.md`](PERFORMANCE.md):
criterion suites per crate with deterministic workloads; allocation claims from a counting
allocator rather than timing; same-machine, same-session comparisons via criterion
baselines; machine ceiling probes (bandwidth) so throughput numbers are read against a
reference; CI runs tests, never benches.

## Recommended architecture for TPT applications

The deterministic boundary (spec §18) is the spine. Applications place their business
logic *after* the typed result, never inside the intelligence path:

```text
application state (structured)
        │  IntelligenceRequest / IrPipeline
        ▼
┌──────────────────────────────────────────────────────┐
│ intellect orchestration (one call, many crates)      │
│                                                      │
│  guards → cache → reduction → routing/cascade        │
│           (policy: confidence, information gain,     │
│            budgets) → backend(s) / ensembles         │
└──────────────────────────────────────────────────────┘
        │  typed IntelligenceResponse + provenance
        ▼
application logic matches on Decision / abstains
        │
        ▼
side effects (yours, deterministic, auditable)
```

Rules of thumb distilled from the phases:

1. **Ask narrowly, decide locally** — specialists answer the bulk; escalations are policy
    outcomes, not surprises (`ConfidencePolicy` + `Cascade`).
2. **Cache by canonical identity** — the same question, same backend version: same answer,
   served from `DecisionCache` (`CachedCascade` makes it one call).
3. **Guard every boundary you don't own** — `Guarded` in front of any backend fed by
   untrusted input.
4. **Stream with bounds** — window in, decisions out, backpressure observed, never an
    unbounded queue (`tpt-intellect-stream`).
5. **Record provenance, verify by replay** — `ProvenanceRecorder` + `verify_by_replay`
    turn "trust me" into "check me".
6. **Abstention is an answer** — policies treat "does not know" as a value; applications
    should match on it explicitly instead of treating `Err` as hesitation.
