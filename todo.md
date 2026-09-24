# tpt-intellect TODO

## Phase 0 — Repository Foundation

* [x] Create Rust workspace.
* [x] Define workspace metadata and licensing.
* [x] Establish Rust 2024 edition.
* [x] Establish MIT OR Apache-2.0 licensing.
* [x] Create initial documentation.
* [x] Define public API stability policy.
* [x] Define MSRV policy.
* [x] Establish CI.
* [x] Establish formatting and linting.
* [x] Establish unit/integration/property-test infrastructure.
* [x] Establish benchmark infrastructure.

---

## Phase 1 — Core Intelligence Model

* [x] Define `IntelligenceRequest`.
* [x] Define `IntelligenceResponse`.
* [x] Define `Decision<T>`.
* [x] Define binary decisions.
* [x] Define categorical choices.
* [x] Define rankings.
* [x] Define scores.
* [x] Define estimates.
* [x] Define classifications.
* [x] Define predictions.
* [x] Define comparisons.
* [x] Define abstention.
* [x] Define confidence requirements.
* [x] Define request constraints.
* [x] Define structured input representation.
* [x] Define candidate representation.
* [x] Define result metadata.
* [ ] Integrate core result types with `tpt-axiom`. (blocked: `axiom-core` in the sibling
      `tpt-axiom` repo is an unimplemented skeleton — see `intellect-core`'s crate docs for
      the seam left ready for this.)

---

## Phase 2 — Intelligence Cache

* [x] Define canonical request representation. (`CanonicalRequest` / `CanonicalValue`)
* [x] Define deterministic cache keys. (`CacheKey`: versioned, endianness-stable FNV-1a over
      the canonical request, collision-guarded by stored-request verification)
* [x] Implement in-memory decision cache. (`DecisionCache<T>`, thread-safe)
* [x] Implement bounded cache policies. (`CachePolicy`: entry bound, LRU/FIFO eviction)
* [x] Implement TTL/expiry policies. (policy-level and per-insert TTL, injectable `Clock`)
* [x] Include backend/model version in cache identity. (`BackendIdentity`)
* [x] Support cache invalidation. (`remove`, `retain_where`, `clear`, `purge_expired`)
* [x] Support cache statistics. (`CacheStatistics`: hits, misses, evictions, expirations,
      invalidations, hash collisions, hit rate)
* [x] Support optional persistent cache backend. (`PersistentCacheStore` + `DirectoryStore`,
      serialisable `CacheRecord` under the `serde` feature)
* [x] Investigate semantic decision caching. (see `docs/SEMANTIC_CACHING.md`; deliberately
      not implemented — approximate hits are unsound for the deterministic boundary)
* [x] Ensure cached results retain Axiom provenance. (responses stored and returned verbatim;
      the cache never rewrites `ResultMetadata`)

---

## Phase 3 — Backend Architecture

* [x] Define `IntelligenceBackend` trait. (`decide` over `&self`; T-free observability in the
      `BackendInfo` supertrait)
* [x] Define backend lifecycle. (constructed → started → serving → shut down; `start` /
      `shutdown` with no-op defaults for stateless backends)
* [x] Define backend capabilities. (`BackendCapabilities`)
* [x] Define capability discovery. (`capabilities()` + `capability_check` against request
      constraints — the canonical vocabulary behind `required_capabilities` strings)
* [x] Define backend configuration. (`BackendConfig`, schema-less parameter map with typed
      accessors; backends validate at construction)
* [x] Define backend errors. (`BackendError`; abstention remains a value, not an error)
* [x] Define backend health/status. (`Health`: Ready / Degraded / Unavailable)
* [x] Define backend selection interface. (`BackendSelector` + default `ConstraintSelector`)
* [x] Define backend-independent request/response conversion. (`RequestEncoder` /
      `ResponseDecoder` seams with a JSON reference codec under the `serde` feature)
* [x] Define backend conformance specification. (six named invariants + opt-in determinism
      profile, in `conformance`)
* [x] Implement mock/reference backend. (`ReferenceBackend`)
* [x] Implement backend conformance test suite. (`verify_conformance` + `BrokenBackend`
      regression tests proving each violation is caught)

---

## Phase 4 — First Working Backend

* [x] Implement deterministic reference intelligence backend. (hash-derived over request
      content; no timing, no randomness — fully replayable)
* [x] Support binary decisions.
* [x] Support categorical choices. (normalised distribution over all candidates)
* [x] Support scores. (configurable range)
* [x] Support rankings. (stable order over candidate identity)
* [x] Support confidence. (derived from the chosen outcome's probability)
* [x] Support abstention. (unmet `ConfidenceRequirement` → `InsufficientConfidence` abstention)
* [x] Validate all outputs through Axiom. (every probability/confidence passes through
      `intellect-core`'s validated constructors — the documented seam where Axiom validation
      lands once `axiom-core` stabilises)
* [x] Demonstrate complete request → inference → typed result pipeline. (`tests/pipeline.rs`
      and the `reference_pipeline` example: selection → cache-aside dispatch → typed
      `Decision` consumed by deterministic logic)

---

## Phase 5 — Parallel Intelligence

* [x] Implement parallel independent requests. (`dispatch_parallel`: scoped worker threads,
      work-sharing via one atomic counter, inline fallback for tiny batches; backends are
      `Send + Sync` by contract)
* [x] Implement request batching. (`RequestBatch`: ordered, borrow-only on dispatch)
* [x] Implement compatible-request grouping. (`group_compatible`: health + capability
      constraints + decision kind, groups in backend priority order, custom rules supported)
* [x] Implement batch result handling. (`BatchResult` aligned with batch order; failures
      isolated per request; grouped results re-indexed to original batch positions)
* [x] Minimise allocation in hot paths. (requests borrowed, never cloned; slot results
      preallocated once; grouping moves indices — measured by the benchmark suites)
* [x] Benchmark single-request latency. (`benches/latency.rs`: sub-microsecond per kind)
* [x] Benchmark batch throughput. (`benches/throughput.rs`: 16/128/1024, sequential vs
      parallel — quantifies the thread-spawn crossover that `sequential_threshold` encodes)
* [x] Benchmark parallel scaling. (`benches/scaling.rs`: fixed batch, 1/2/4/8 workers)
* [x] Add regression benchmarks. (all three suites are criterion regression baselines;
      methodology and caveats in `docs/BENCHMARKS.md`)

---

## Phase 6 — Candidate Reduction

* [x] Define `CandidateSet<T>`. (ordered set recording every reduction in its provenance)
* [x] Define candidate filtering interface. (`CandidateFilter` with a documented
      determinism contract)
* [x] Define deterministic candidate filters. (`PredicateFilter` closures, `IdFilter`
      allow-lists)
* [x] Define candidate ranking interface. (`CandidateRanker` over `CandidateScorer`;
      `ScoreRanker` = stable descending with one score computation per candidate)
* [x] Support top-K reduction. (`CandidateSet::top_k`, provenance-recorded)
* [x] Support constraint-based reduction. (`capped_by_constraints` enforces
      `RequestConstraints::max_candidates`; no-op stages recorded when within bound)
* [x] Support backend-driven candidate reduction. (`BackendScorer`: a backend scores each
      candidate through `Score`-kind probe requests built via the canonical `T → Value`
      conversion; errors/abstentions score as −∞ and lose top-K deterministically)
* [x] Support staged candidate reduction. (`StagedReduction` builder: filter → rank →
      top-K → constraint cap, every stage in the provenance)
* [x] Support candidate provenance. (`ReductionStage` operation/before/after lineage,
      `original_count`, survivors keep their ids and stay addressable by id)
* [x] Benchmark candidate reduction versus full evaluation. (`benches/reduction.rs` at
      128/1024 candidates; crossover analysis in `docs/BENCHMARKS.md`)

---

## Phase 7 — Policies, Cascades, and Information-Aware Budgeting

Decision policies:

* [x] Implement deterministic decision policies. (`policies`: pure, order-independent
      severity-composed chains; `Reject > Escalate > Finalize`)
* [x] Implement confidence thresholds/targets. (`ConfidencePolicy`: effective bar is
      the max of policy target and the request's own requirement)
* [x] Implement abstention policies. (`AbstentionPolicy`: accept or escalate on
      abstention)
* [x] Implement escalation policies. (rulings + `Cascade` ladder walking with audit
      trail)
* [x] Implement cheap-model → expensive-model cascades. (cost-ordered ladders; the
      cheap rung answers first, the confidence policy escalates off it)
* [x] Implement local → remote fallback. (locality-ordered ladders; failing or offline
      rungs are skipped, never fatal)
* [x] Implement latency-constrained backend selection. (`LatencySelector`: undeclared
      latencies cannot certify a hard bound and are excluded)
* [x] Implement privacy-constrained backend selection. (`PrivacySelector`:
      deployment-level no-egress, stricter than per-request `local_only`)
* [x] Implement quality-constrained backend selection. (`QualityFloorSelector` over
      the new ordered `QualityTier` capability)
* [x] Prefer the cheapest backend satisfying the required confidence.
      (`CheapestSufficientSelector` orders cheapest-first; the confidence policy
      guarantees the bar)

Information-aware escalation:

* [x] Define `InformationGain` abstraction. (bits, validated non-negative)
* [x] Define expected information gain request. (`GainEstimator` +
      `UncertaintyEstimator`: remaining entropy of the current answer)
* [x] Define minimum useful information threshold.
      (`InformationPolicy.minimum_useful_gain`)
* [x] Define compute-cost versus information-gain policy. (gain-per-cost-unit floor;
      free escalations skip the ratio test)
* [~] Integrate Augur information-theoretic calculations. (blocked, as with Axiom:
      `entropy_bits`/`binary_entropy_bits` in `information.rs` are the documented seam
      where `tpt-augur`'s primitives land once it publishes)
* [x] Estimate expected information gain before escalation.
* [x] Support information-gain-based candidate selection.
      (`PriorDistributionScorer` + `intellect-reduce` top-K: negligible-probability
      candidates carry no information)
* [x] Support information-gain-based backend escalation. (`InformationGainGate` as the
      cascade's `EscalationGate`)
* [x] Support early termination when additional information has insufficient expected
      value. (gate denial finalizes the current answer; denial on an abstention
      abstains)
* [x] Stop inference when sufficient confidence is reached.
* [x] Benchmark information-gain routing. (`benches/gain_routing.rs`: gated vs ungated
      escalations over 256 requests)

Budgeting:

* [x] Define intelligence budgets. (`Budget` + thread-safe `BudgetLedger`,
      declared-estimate accounting, saturating charges)
* [x] Define latency budgets. (`Budget::max_latency`)
* [x] Define compute budgets. (`Budget::max_compute_units`)
* [x] Define monetary/token budgets. (`max_cost_units`, `max_tokens` +
      `charge_tokens`)
* [x] Prefer cached results where valid. (`CachedCascade`: cache-first, final answers
      only)
* [x] Prefer deterministic computation where sufficient. (free deterministic rungs
      sort first; the confidence policy finalizes their answers when they suffice)

---

## Phase 8 — Ensembles

* [ ] Define ensemble backend.
* [ ] Support multiple simultaneous backends.
* [ ] Implement weighted voting.
* [ ] Implement probability averaging.
* [ ] Implement confidence-weighted combination.
* [ ] Define pluggable combination strategies.
* [ ] Integrate Bayesian combination through Augur where appropriate.
* [ ] Benchmark ensemble latency and quality.

---

## Phase 9 — External Intelligence Backends

* [ ] Define generic remote backend protocol.
* [ ] Define model metadata interface.
* [ ] Define remote capability discovery.
* [ ] Implement generic HTTP/IPC adapter where appropriate.
* [ ] Implement local model adapter.
* [ ] Implement `tpt-infer` adapter.
* [ ] Implement `tpt-augur` adapter.
* [ ] Implement experimental Jev adapter.
* [ ] Verify Jev can be expressed cleanly through the generic abstraction.
* [ ] Document Jev as an external reference backend rather than a core dependency.

---

## Phase 10 — Specialist Model Support

* [ ] Define backend interface suitable for distilled specialist models.
* [ ] Define model metadata required for specialist deployment.
* [ ] Define confidence/calibration requirements.
* [ ] Define model version/provenance tracking.
* [ ] Define evaluation requirements for distilled models.
* [ ] Define compatibility requirements for future TPT distillation tooling.

---

## Phase 11 — Streaming

* [ ] Define streaming intelligence API.
* [ ] Implement incremental requests.
* [ ] Implement incremental results.
* [ ] Implement bounded-memory streaming.
* [ ] Implement cancellation.
* [ ] Implement backpressure.
* [ ] Benchmark streaming latency.
* [ ] Demonstrate sensor/telemetry workload.

---

## Phase 12 — Provenance and Calibration

* [ ] Define result provenance.
* [ ] Record backend identity.
* [ ] Record model identity/version.
* [ ] Record configuration.
* [ ] Record execution metadata.
* [ ] Support reproducibility metadata.
* [ ] Define calibration metadata.
* [ ] Define confidence semantics.
* [ ] Add calibration benchmarks.
* [ ] Add provenance integrity tests.

---

## Phase 13 — Intelligence IR

* [ ] Investigate Intelligence IR requirements.
* [ ] Define initial IR representation.
* [ ] Represent inputs.
* [ ] Represent questions.
* [ ] Represent candidate sets.
* [ ] Represent constraints.
* [ ] Represent evidence.
* [ ] Represent decisions.
* [ ] Represent backend requirements.
* [ ] Represent composition.
* [ ] Implement IR validation.
* [ ] Implement IR serialisation.
* [ ] Investigate IR optimisation.
* [ ] Investigate compilation from IR to backend execution.

---

## Phase 14 — Performance

* [ ] Establish baseline benchmarks.
* [ ] Benchmark latency.
* [ ] Benchmark throughput.
* [ ] Benchmark batch efficiency.
* [ ] Benchmark parallel scaling.
* [ ] Benchmark memory allocation.
* [ ] Benchmark memory bandwidth.
* [ ] Investigate zero-copy paths.
* [ ] Investigate SIMD acceleration.
* [ ] Investigate GPU acceleration.
* [ ] Investigate NPU acceleration.
* [ ] Investigate specialised accelerator support.
* [ ] Establish reproducible performance methodology.

---

## Phase 15 — Security and Reliability

* [ ] Validate all intelligence inputs.
* [ ] Validate all backend outputs.
* [ ] Enforce resource limits.
* [ ] Enforce request size limits.
* [ ] Enforce execution timeouts.
* [ ] Handle backend failure.
* [ ] Handle malformed results.
* [ ] Handle unavailable backends.
* [ ] Prevent untrusted intelligence results from becoming executable actions.
* [ ] Add adversarial input tests.
* [ ] Add fuzzing.
* [ ] Add reliability tests.

---

## Phase 16 — Verification

* [ ] Define deterministic verification boundaries.
* [ ] Define result verification API.
* [ ] Define reproducible execution interface.
* [ ] Investigate formal verification.
* [ ] Investigate cryptographic verification.
* [ ] Investigate zero-knowledge verification.
* [ ] Define proof-generation interface.
* [ ] Define proof-verification interface.
* [ ] Keep verification mechanisms optional.

---

## Phase 17 — TPT Ecosystem Integration

* [ ] Integrate `tpt-axiom`.
* [ ] Integrate `tpt-augur`.
* [ ] Integrate `tpt-infer`.
* [ ] Investigate integration with `tpt-orchestra`.
* [ ] Define common TPT intelligence interfaces.
* [ ] Define common serialisation conventions.
* [ ] Define common provenance conventions.
* [ ] Define common benchmark conventions.
* [ ] Document recommended architecture for TPT applications.

---

## Phase 18 — Demonstration Applications

* [ ] Build minimal classification example.
* [ ] Build minimal choice example.
* [ ] Build ranking example.
* [ ] Build confidence-aware routing example.
* [ ] Build model cascade example.
* [ ] Build ensemble example.
* [ ] Build streaming example.
* [ ] Build ERP decision example.
* [ ] Build edge/IoT example.
* [ ] Build robotics-style example.
* [ ] Demonstrate deterministic application logic consuming probabilistic results.

---

## Phase 19 — Production Readiness

* [ ] Stabilise core API.
* [ ] Stabilise backend API.
* [ ] Complete documentation.
* [ ] Complete examples.
* [ ] Complete benchmarks.
* [ ] Complete security review.
* [ ] Complete fuzz testing.
* [ ] Complete ecosystem integration tests.
* [ ] Establish semantic versioning policy.
* [ ] Publish initial crates.
* [ ] Publish architecture documentation.

---

## Long-Term Research

* [ ] Investigate native TPT intelligence models.
* [ ] Investigate models trained specifically for structured decisions.
* [ ] Investigate non-autoregressive intelligence architectures.
* [ ] Investigate extremely low-latency inference.
* [ ] Investigate model compression.
* [ ] Investigate hardware-specific intelligence execution.
* [ ] Investigate multimodal structured intelligence.
* [ ] Investigate learned backend selection.
* [ ] Investigate learned ensemble weighting.
* [ ] Investigate intelligence compilation.
* [ ] Investigate Intelligence IR optimisation.
* [ ] Investigate formal verification of intelligence pipelines.
* [ ] Investigate cryptographically verifiable intelligence.
* [ ] Investigate zero-knowledge intelligence execution.
