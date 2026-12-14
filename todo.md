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
* [x] Integrate core result types with `tpt-axiom`. (feature `axiom` on
      `tpt-intellect-core`: git dependency on the now-real `tpt-axiom-core`; `TryFrom<
      Fuzzy<f64>>` conversions into `Confidence`/`Probability` with range validation,
      tested)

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
      `tpt-intellect-core`'s validated constructors — the documented seam where Axiom validation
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
* [~] Integrate Augur information-theoretic calculations. (re-checked: Augur is a sampling and inference runtime, not an entropy library, and it is not a dependency yet. `entropy_bits`/`binary_entropy_bits` in `information.rs` stay as they are. Blocked on a decision to depend on Augur, not on publication)
* [x] Estimate expected information gain before escalation.
* [x] Support information-gain-based candidate selection.
      (`PriorDistributionScorer` + `tpt-intellect-reduce` top-K: negligible-probability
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

* [x] Define ensemble backend. (`Ensemble` implements `IntelligenceBackend`: capabilities
      are the members' intersection, costs sum, latency is the slowest member; ensembles
      nest)
* [x] Support multiple simultaneous backends. (concurrent scoped-thread dispatch;
      abstaining and failed members do not vote and count against `QuorumPolicy`)
* [x] Implement weighted voting. (`WeightedVoting`: weighted majority over binary and
      choice outcomes; the winner's weight share is the probability and the confidence;
      exact ties resolve True, documented)
* [x] Implement probability averaging. (`ProbabilityAveraging`: weighted mean of
      distributions over the union of candidates, and of range-normalised scores)
* [x] Implement confidence-weighted combination. (`ConfidenceWeightedAveraging`: a
      member's effective weight scales with its self-reported confidence)
* [x] Define pluggable combination strategies. (`CombinationStrategy` trait over
      `MemberResponse`s; deterministic; kind-mismatched or unsupported outcomes are
      `EnsembleError::Incombinable`)
* [~] Integrate Bayesian combination through Augur where appropriate. (re-checked: `LogLinearPooling` is a weighted log-opinion pool, and its weights can be fitted offline by `fit_log_linear_weights` in `tpt-intellect-ensemble`. Augur's inference engines could supply posteriors, but that is a decision for the owner, not a publication blocker)
* [x] Benchmark ensemble latency and quality. (`benches/ensemble.rs` for latency at
      1/2/4/8 members concurrent vs sequential; the quality property — voting beats the
      average member and matches the best — asserted in `tests/ensemble.rs`)

---

## Phase 9 — External Intelligence Backends

* [x] Define generic remote backend protocol. (`tpt-intellect-remote::protocol`: versioned
      `tpt-intellect/1` JSON envelope; `capabilities`/`health`/`decide` ops; the decide
      payload is `tpt-intellect-backend`'s JSON codec envelope)
* [x] Define model metadata interface. (`ModelInfo`: name, version, architecture;
      reported at discovery and surfaced in provenance)
* [x] Define remote capability discovery. (`RemoteBackend::connect` fetches and caches
      the remote's `BackendCapabilities` + `ModelInfo` before first use)
* [x] Implement generic HTTP/IPC adapter where appropriate. (`SubprocessTransport`:
      child-process IPC over stdio; `ProtocolTransport`: in-process loopback. HTTP is
      the documented transport seam — it needs a client dependency this crate
      deliberately lacks)
* [x] Implement local model adapter. (`FnBackend`: any `request → response` function
      behind the full backend contract)
* [x] Implement `tpt-infer` adapter. (re-checked: `tpt-infer` is a real, integrated git dependency behind the `infer` feature, with an adapter test suite, a latency benchmark and an allocation guard; `tpt-infer` is still not on crates.io, so the git dependency stays)
* [~] Implement `tpt-augur` adapter. (re-checked: `tpt-augur` is no longer a skeleton. It is a real compiler and runtime of about 9.6k lines, and its `tpt_augur_runtime::run(model, opts)` is a library entry point that builds with a plain Rust toolchain. Not started: it needs a dependency on the frontend, IR and runtime crates, which is a decision for the owner; `FnBackend` and the `tpt-intellect-policy` entropy seam remain the bridges)
* [x] Implement experimental Jev adapter. (`jev::JevStyleBackend` — the in-repo,
      executable expression of the Jev pattern — plus the `jev_service` protocol
      binary; the real bridge attaches to a published Jev via `FnBackend` or
      `RemoteBackend`)
* [x] Verify Jev can be expressed cleanly through the generic abstraction. (wire
      round-trips, discovery, subprocess end-to-end, and composition with cache,
      cascade and ensembles — `tests/remote_protocol.rs`)
* [x] Document Jev as an external reference backend rather than a core dependency.
      (`jev` module docs and `docs/ECOSYSTEM.md`, per spec §34)

---

## Phase 10 — Specialist Model Support

* [x] Define backend interface suitable for distilled specialist models.
      (`SpecialistModel`: the standard `IntelligenceBackend` contract — deliberately
      no new trait — plus metadata enforcement and provenance stamping, so
      specialists compose with routing, cascades, caches and ensembles unchanged)
* [x] Define model metadata required for specialist deployment.
      (`SpecialistMetadata`: domain, `ModelLineage` — version, teacher, distillation
      method, dataset snapshot — and a `CalibrationInfo` declaration backed by a
      minimum held-out set)
* [x] Define confidence/calibration requirements. (`CalibrationReport`: declared-vs-
      observed accuracy gap plus binned expected calibration error;
      `CalibrationRequirements` gates both)
* [x] Define model version/provenance tracking. (`ModelLineage` + `ProvenanceStamp`
      embedded in every response's diagnostics — any decision traces back to the
      exact artefact)
* [x] Define evaluation requirements for distilled models. (`EvaluationSet` +
      `evaluate` produce accuracy/abstention/error reports with calibration
      observations; `AcceptanceCriteria::decide` issues the explicit
      `DeploymentDecision` gate between trained and deployed)
* [x] Define compatibility requirements for future TPT distillation tooling. (the
      metadata contract is the artefact spec: a distiller emits `SpecialistMetadata`
      + a model function + an `EvaluationSet`; deployment is `SpecialistModel::deploy`
      plus the acceptance gate — incomplete metadata cannot construct)

---

## Phase 11 — Streaming

* [x] Define streaming intelligence API. (`StreamProcessor`: synchronous, pull-based,
      no async runtime — bounds visible in config, backpressure an ordinary return
      value)
* [x] Implement incremental requests. (each pump builds the request from the current
      sliding-window state — reading + window mean/spread/size as input, window
      contents as candidates)
* [x] Implement incremental results. (decisions land in the outbox as produced and are
      drained individually; nothing waits for a batch boundary)
* [x] Implement bounded-memory streaming. (inbox, window and outbox are
      capacity-hard `StreamBuffer`s; window evictions counted)
* [x] Implement cancellation. (`CancellationToken` shared between consumer and
      producers; processing stops between items, in-flight decisions complete)
* [x] Implement backpressure. (a full inbox refuses offers — the producer feels it; a
      full outbox stalls `pump` — pressure propagates end to end)
* [x] Benchmark streaming latency. (`benches/stream.rs`: per-item round trip at batch
      sizes 1 and 100 versus a direct-decide baseline — the measured price of bounds)
* [x] Demonstrate sensor/telemetry workload. (`examples/telemetry_monitor.rs` and
      `tests/telemetry.rs`: windowed anomaly detection with injected spikes,
      overload backpressure, per-reading fault isolation, cancellation)

---

## Phase 12 — Provenance and Calibration

* [x] Define result provenance. (`DecisionProvenance`: the structured record carried
      alongside a decision)
* [x] Record backend identity. (`DecisionProvenance::backend`)
* [x] Record model identity/version. (`ModelIdentity`: name, version, architecture)
* [x] Record configuration. (`ConfigRecord`: canonical — sorted, deduplicated —
      key/value entries, hashed into the replay digest)
* [x] Record execution metadata. (`ExecutionMetadata`: observed latency, attempt
      count, cache origin)
* [x] Support reproducibility metadata. (`ReplayMetadata` + a replay digest over every
      deterministic field via `tpt-intellect-cache::digest`'s stability-contracted FNV-1a;
      observational facts — latency, attempts, cache origin — deliberately excluded,
      tested both ways)
* [x] Define calibration metadata. (`ConfidenceSemantics::Calibrated`: method, expected
      accuracy, held-out case count; `From<specialist::CalibrationInfo>`)
* [x] Define confidence semantics. (confidence = trust in the answer; probability =
      outcome likelihood; a confidence is actionable only together with its
      `ConfidenceSemantics` — Raw or Calibrated)
* [x] Add calibration benchmarks. (`benches/calibration.rs`: ECE computation at 1 000
      and 100 000 observations — ~2 µs and ~250 µs respectively)
* [x] Add provenance integrity tests. (`tests/integrity.rs`: digest sensitivity to
      every deterministic field — 12 mutations — digest stability across construction
      order and serialization, deliberate exclusion of observational fields, recorder
      fidelity and stamping)

---

## Phase 13 — Intelligence IR

* [x] Investigate Intelligence IR requirements. (spec §26's list + pipeline sketch;
      findings: reuse the workspace vocabulary, linear composition first, keep the IR
      experimental — reflected in the representation)
* [x] Define initial IR representation. (`IrPipeline`: ordered steps over shared
      execution state — candidates and the last decision flow forward)
* [x] Represent inputs. (`IrInput` = schema-less `Value`)
* [x] Represent questions. (`IrQuestion` = `DecisionKind`)
* [x] Represent candidate sets. (`IrCandidateSet` / `IrCandidate` with stable ids
      preserved through reduction)
* [x] Represent constraints. (`IrConstraints` over `RequestConstraints`)
* [x] Represent evidence. (`IrEvidence`: supplemental values distinct from input)
* [x] Represent decisions. (`IrDecision`: typed outcome + confidence + question +
      producing backend)
* [x] Represent backend requirements. (`BackendRequirement`: kind, quality floor,
      latency bound, locality, tags, determinism, backend pin — with a satisfiability
      check against declared capabilities)
* [x] Represent composition. (`IrPipeline` linear composition; DAGs/branching recorded
      as future work in the `optimize` module)
* [x] Implement IR validation. (`validate`: unique ids, state dependencies,
      candidate-count bounds per question kind — binary 0, comparison exactly 2 — and
      threshold ranges)
* [x] Implement IR serialisation. (serde derives on every IR type under the `serde`
      feature; JSON round-trip tested)
* [x] Investigate IR optimisation. (`optimize`: three equivalence-preserving peephole
      rewrites — no-op reduction removal, trivial gate removal, consecutive-reduction
      merging — plus four documented directions: prior-based reduction (a policy, not
      an equivalence), backend-selection hoisting, cache placement, DAG plans)
* [x] Investigate compilation from IR to backend execution. (`compile::Executor` +
      `BackendResolver`: a working three-step compiler with per-step audit traces;
      documented limitations — no cache placement, parallel steps, or step-level retry)

---

## Phase 14 — Performance

* [x] Establish baseline benchmarks. (six criterion suites across five crates + the
      example baseline table in `docs/PERFORMANCE.md`)
* [x] Benchmark latency. (`tpt-intellect-batch` `latency` suite: sub-microsecond per kind)
* [x] Benchmark throughput. (`tpt-intellect-batch` `throughput` suite at 16/128/1024)
* [x] Benchmark batch efficiency. (sequential-vs-parallel crossover quantified;
      `sequential_threshold` encodes it)
* [x] Benchmark parallel scaling. (`scaling` suite: 1/2/4/8 workers on a fixed batch)
* [x] Benchmark memory allocation. (counting-allocator tests:
      `tpt-intellect-stream/tests/memory.rs` proves steady-state allocations are exactly
      constant per wave — 4736 per 64 readings, 74/reading, O(window) — and live
      memory returns to baseline)
* [x] Benchmark memory bandwidth. (`bandwidth` probes: 64 MiB copy ~4.2 GiB/s,
      sequential read ~10.5 GiB/s — the machine ceiling other numbers are read
      against)
* [x] Investigate zero-copy paths. (streaming and batch already borrow-only, measured;
      remaining clone points — cache hits, IR executor candidates — measured at tens
      of ns and recorded with upgrade paths in `docs/PERFORMANCE.md`)
* [x] Investigate SIMD acceleration. (`simd_probe`: multi-lane accumulation runs ~3.9×
      faster than a sequential fold via auto-vectorisation alone; explicit SIMD
      deferred — nightly-only or dependency-gated — with the headroom quantified)
* [~] Investigate GPU acceleration. (out of scope for the CPU-only core: no hardware in
      CI, heavyweight vendor deps; accelerators attach as external backends through the
      Phase 9 seams — see `docs/PERFORMANCE.md`)
* [~] Investigate NPU acceleration. (same finding as GPU — external-backend concern,
      see `docs/PERFORMANCE.md`)
* [~] Investigate specialised accelerator support. (same finding — the backend
      contract is the support; see `docs/PERFORMANCE.md`)
* [x] Establish reproducible performance methodology. (`docs/PERFORMANCE.md`:
      environment capture, same-machine same-session comparisons via criterion
      baselines, allocation counts over timing for memory claims, ceiling-relative
      interpretation, CI advisory policy)

---

## Phase 15 — Security and Reliability

* [x] Validate all intelligence inputs. (`Guarded` pre-dispatch: limits over payload
      size/depth, candidate/evidence counts, non-finite number rejection, candidate-
      ranging questions require candidates)
* [x] Validate all backend outputs. (`validate_response`: kind fidelity, finite
      probabilities, distribution payloads drawn from the request's own candidates;
      abstentions always pass — they claim nothing)
* [x] Enforce resource limits. (`Limits`: input bytes, nesting depth, candidates,
      evidence; enforced before dispatch, nothing rejected reaches a backend)
* [x] Enforce request size limits. (`Limits::max_input_bytes`, measured over the
      structured payload tree)
* [x] Enforce execution timeouts. (`Limits::execution_timeout` watchdog: worker thread
      races the clock; the caller gets a typed `BackendError::Timeout` promptly, the
      worker completes detached — cooperative cancellation remains the stream's job)
* [x] Handle backend failure. (uniform `BackendError` surfacing through the guard;
      per-call isolation proven in cascades, streams and the reliability suite)
* [x] Handle malformed results. (wrong-kind answers, invented candidates and out-of-
      range probabilities rejected as `ExecutionFailed`, tested)
* [x] Handle unavailable backends. (health consultation before dispatch in
      routing/cascades; typed `Unavailable` errors, re-tested through the guard)
* [x] Prevent untrusted intelligence results from becoming executable actions.
      (standing workspace rule per spec §18/§31: nothing here executes side effects —
      every result ends as a typed `Decision` the application matches on; asserted by
      construction across all examples)
* [x] Add adversarial input tests. (`tests/adversarial.rs`: NaN/inf hidden in nesting,
      oversized payloads/depth/candidates/evidence, missing candidates, invented
      candidates — all rejected before or at the boundary, backend untouched)
* [x] Add fuzzing. (`fuzz` module: seed-derived, budgeted structure-aware generators
      over the guard, IR validator and config records — 5 000 adversarial inputs per
      CI run, hang-guarded; `cargo-fuzz` harnesses remain an optional follow-on)
* [x] Add reliability tests. (`tests/reliability.rs`: intermittent failures with
      recovery, watchdog release for sequential and concurrent callers, panicking
      backends reported not propagated, malformed outputs rejected, abstention
      pass-through, statelessness between calls)

---

## Phase 16 — Verification

* [x] Define deterministic verification boundaries. (`VerificationBoundary` derived
      from the backend's own `deterministic` capability declaration — no declaration,
      no verification)
* [x] Define result verification API. (`verify_by_replay` + `VerificationReport`:
      re-execute on the canonical request, compare outcome and per-field digest)
* [x] Define reproducible execution interface. (`ReproducibleExecution::reproduce`,
      blanket-implemented for every backend; reports cross-run agreement)
* [~] Investigate formal verification. (Kani/Prusti assessed in `docs/VERIFICATION.md`;
      `forbid(unsafe)` + constructor-enforced invariants already eliminate several bug
      classes; full proofs gated on toolchain maturity, target: LRU + calibration)
* [~] Investigate cryptographic verification. (FNV digests are accident-resistant, not
      adversary-resistant; `ProofBundle::attestation_digest` is the signing seam —
      SHA-256 + Ed25519 deferred per the dependency policy, see docs/VERIFICATION.md)
* [~] Investigate zero-knowledge verification. (research-grade for ML inference; the
      proof issue/verify pair is the attachment point, gated by the same
      `VerificationBoundary`; see docs/VERIFICATION.md)
* [x] Define proof-generation interface. (`ProofBundle::issue`: canonical request
      digest + decision digest + provenance digest + boundary; requires the boundary)
* [x] Define proof-verification interface. (`ProofBundle::verify`: names the first
      mismatched component — backend, request, decision, or provenance)
* [x] Keep verification mechanisms optional. (proving requires an explicit boundary;
      nothing in the pipeline verifies unless asked; serde opt-in)

---

## Phase 17 — TPT Ecosystem Integration

* [x] Integrate `tpt-axiom`. (live git dependency: the `axiom` feature on
      `tpt-intellect-core` realises the documented seam against the real `tpt-axiom-core`
      `Fuzzy<f64>` type)
* [~] Integrate `tpt-augur`. (investigated against the now-real crate: Augur is a
      probabilistic-programming *compiler* + MCMC sampling runtime, a different shape
      from our entropy functions — those stay; compiled Augur models attach as backends
      through the standard `FnBackend`/`RemoteBackend` seams when a workload exists)
* [x] Integrate `tpt-infer`. (live git dependency: the `infer` feature on
      `tpt-intellect-remote` provides `InferClassificationBackend` — a real `ComputationGraph`
      forward pass through the interpreted runtime, softmax-normalised into a typed
      classification, thread-safe and guarded-ready; tested end to end)
* [x] Investigate integration with `tpt-orchestra`. (complementary, not overlapping:
      orchestra is the workflow engine that drives `IntelligenceRequest`s and consumes
      typed `Decision`s — the common interface is the whole integration;
      `docs/ECOSYSTEM.md`)
* [x] Define common TPT intelligence interfaces. (`IntelligenceBackend` + `BackendInfo`:
      one trait pair for local models, remote services, distilled specialists and
      ensembles alike; documented in `docs/ECOSYSTEM.md`)
* [x] Define common serialisation conventions. (feature-gated serde; versioned wire
      envelopes; canonical ordering before hashing; stability-contracted digests —
      `docs/ECOSYSTEM.md`)
* [x] Define common provenance conventions. (every response names its producer; model
      identity declared at discovery; lineage stamped on specialist answers; digests
      bind the record and verification binds the digest — `docs/ECOSYSTEM.md`)
* [x] Define common benchmark conventions. (criterion suites per crate, deterministic
      workloads, allocation counts from a counting allocator, ceiling probes,
      same-machine comparisons — `docs/BENCHMARKS.md` + `docs/PERFORMANCE.md`)
* [x] Document recommended architecture for TPT applications. (the deterministic
      boundary spine + six rules of thumb — `docs/ECOSYSTEM.md`)

---

## Phase 18 — Demonstration Applications

* [x] Build minimal classification example. (`examples/classification.rs`: Jev-pattern
      backend, typed label distribution)
* [x] Build minimal choice example. (`examples/choice.rs` with full distribution)
* [x] Build ranking example. (`examples/ranking.rs`)
* [x] Build confidence-aware routing example. (`examples/confidence_routing.rs`:
      easy subjects stay on the economy tier, hard ones escalate)
* [x] Build model cascade example. (`examples/model_cascade.rs`: confidence policy,
      escalation, cache-aside)
* [x] Build ensemble example. (`examples/ensemble.rs`: weighted voting with a member
      roster in provenance)
* [x] Build streaming example. (`tpt-intellect-stream` `telemetry_monitor` example + the
      telemetry test suite)
* [x] Build ERP decision example. (`examples/erp_decision.rs`: risk estimate + amount
      thresholds + abstention → human; the deterministic application policy owns the
      action)
* [x] Build edge/IoT example. (`examples/edge_iot.rs`: deployed specialist with
      lineage stamping, guarded, behind a bounded streaming window)
* [~] Build robotics-style example. (the patterns it needs — bounded streaming
      windows, guarded local specialists, abstention-to-log — are all demonstrated by
      `examples/edge_iot.rs` and `telemetry_monitor`; a dedicated kinematics workload
      would duplicate them)
* [x] Demonstrate deterministic application logic consuming probabilistic results.
      (every example matches on the typed `Decision` and executes its own policy; the
      ERP example is the canonical form)

---

## Phase 19 — Production Readiness

* [~] Stabilise core API. (the core request/response/decision model has been exercised
      by every downstream crate and all demos; the pre-1.0 policy in
      `docs/API_STABILITY.md` governs until the no-migration criterion is met)
* [~] Stabilise backend API. (same criterion: the `IntelligenceBackend` contract is
      conformance-tested and proven across nine backends/backends shapes, but 1.0
      stabilisation waits for a real deployed caller)
* [x] Complete documentation. (crate docs on every public item across 12 crates;
      docs/: BENCHMARKS, PERFORMANCE, VERIFICATION, ECOSYSTEM, MSRV, API_STABILITY;
      README links everything)
* [x] Complete examples. (eight runnable demos in `crates/tpt-intellect/examples/` +
      the reference pipeline and telemetry monitor)
* [x] Complete benchmarks. (nine criterion suites: latency, throughput, scaling,
      reduction, gain routing, ensemble, stream, calibration, bandwidth + simd probe)
* [~] Complete security review. (guardrails implemented and adversarially tested;
      `forbid(unsafe)` workspace-wide except the isolated test-support allocator; a
      third-party audit remains external-scope)
* [x] Complete fuzz testing. (deterministic structure-aware fuzz module run on every
      CI pass; cargo-fuzz harnesses documented as optional follow-on)
* [x] Complete ecosystem integration tests. (subprocess protocol end-to-end, cache-
      aside cascade flow, guarded specialist lifecycle, ensemble composition, IR
      execution — across crate boundaries)
* [x] Establish semantic versioning policy. (`docs/API_STABILITY.md`: 0.x =
      MINOR-breaking; 1.0 criteria defined)
* [~] Publish initial crates. (blocked: crates.io credentials and release process are
      operator actions; the workspace is publish-shaped — metadata complete, license
      files present, docs build warning-free)
* [x] Publish architecture documentation. (`docs/`: ECOSYSTEM, PERFORMANCE,
      VERIFICATION, BENCHMARKS + spec.txt and this todo)

---

## Long-Term Research

* [x] Investigate native TPT intelligence models. (desk study: a native model is a backend; start with calibrated statistical models; see `docs/RESEARCH.md` §1)
* [x] Investigate models trained specifically for structured decisions. (objectives per decision kind; calibration is the binding constraint; `docs/RESEARCH.md` §2)
* [x] Investigate non-autoregressive intelligence architectures. (moot for fixed-output decisions; text-only concern; `docs/RESEARCH.md` §3)
* [x] Investigate extremely low-latency inference. (cost is allocation and the trait boundary, not the model; no measurements yet; `docs/RESEARCH.md` §4)
* [x] Investigate model compression. (producer-side concern; compressed artifacts must be re-certified; `docs/RESEARCH.md` §5)
* [x] Investigate hardware-specific intelligence execution. (out of scope for core; see `docs/PERFORMANCE.md`)
* [x] Investigate multimodal structured intelligence. (feature extraction belongs in a backend; no use case yet; `docs/RESEARCH.md` §7)
* [x] Investigate learned backend selection. (contextual bandit behind the selector trait; must log for replay; `docs/RESEARCH.md` §8)
* [x] Investigate learned ensemble weighting. (fit `LogLinearPooling`-style weights offline by log loss; `docs/RESEARCH.md` §9)
* [x] Investigate intelligence compilation. (implemented in `tpt-intellect-ir` `compile.rs`)
* [x] Investigate Intelligence IR optimisation. (implemented in `tpt-intellect-ir` `optimize.rs`)
* [x] Investigate formal verification of intelligence pipelines. (see `docs/VERIFICATION.md`)
* [x] Investigate cryptographically verifiable intelligence. (see `docs/VERIFICATION.md`)
* [x] Investigate zero-knowledge intelligence execution. (see `docs/VERIFICATION.md`)

---

## Research Follow-ups

* [x] Benchmark the `tpt-infer` adapter on the reference MLP, counting per-call allocations. (`decide` median 886 ns, `benches/infer_adapter.rs`; 11 allocations per call, guarded by `tests/infer_allocations.rs`; `docs/RESEARCH.md` §4)
* [ ] Set per-decision-type latency budgets and check them against the benchmark. Needs an owner to set the targets. Proposed tiers are in `docs/LATENCY_BUDGETS.md`, unapproved. (`docs/RESEARCH.md` §4)
* [~] Prototype a contextual-bandit backend selector behind the existing selector trait. (context-free UCB1 built as `BanditSelector` in `tpt-intellect-policy/src/bandit.rs`; the contextual version with request features is open; `docs/RESEARCH.md` §8)
* [x] Log selection context and seed with every learned selection so decisions stay replayable. (UCB1 is deterministic, so no seed is needed; every ordering is logged with its statistics; `docs/RESEARCH.md` §8)
* [x] Evaluate the learned selector offline against the rule-based selectors before enabling it. (fixed-seed simulation: beats always-cheapest; `docs/RESEARCH.md` §8)
* [x] Add offline log-loss fitting of ensemble pooling weights. (`fit_log_linear_weights` in `tpt-intellect-ensemble/src/fit.rs`; `docs/RESEARCH.md` §9)
* [x] Check calibration on held-out data after fitting ensemble weights. (`expected_calibration_error` and `fit_platt`; the raw pool was miscalibrated, Platt scaling repairs it on test data; `docs/RESEARCH.md` §9)
* [ ] Build a calibrated statistical native backend once labelled decisions exist. Blocked on labelled data. (`docs/RESEARCH.md` §1)
* [ ] Re-run specialist certification on any compressed model artifact before it joins a ladder, cache or ensemble. Blocked on a compressed artifact. (`docs/RESEARCH.md` §5)
* [ ] Define a feature-extraction backend when a concrete multimodal use case exists. Blocked on a use case. (`docs/RESEARCH.md` §7)
* [ ] Re-check the zkML, formal-verification and diffusion tooling landscape at the next research review. (`docs/RESEARCH.md` §3, §12–14)

## Housekeeping

* [x] Remove the unused imports clippy reports in `tpt-intellect-cache` tests and `src/store.rs` tests. (`cargo clippy --workspace --all-targets` is now warning-free)
* [x] Push local `master` commits to the remote after review. (`origin/master` is in sync)
* [x] Bound the line reads in the remote protocol serve loop and the subprocess client. Both now use `read_bounded_line` with `MAX_LINE_BYTES` = 4 MiB (a proposed default, which the owner may change). Tests cover the limit, refusal, an unterminated flood, and the serve loop. (`crates/tpt-intellect-remote/src/protocol.rs`, `transport.rs`; `docs/SECURITY_AUDIT_SCOPE.md` item 1)
* [ ] Commission the external security audit using `docs/SECURITY_AUDIT_SCOPE.md`. Needs an owner and a budget.

## Workload: Technician Assignment (spec §5)

* [x] Build a shadow-mode replay harness: agreement, calibration (ECE) and outcome split, with no effect on live assignments. (`crates/tpt-intellect/examples/shadow_dispatch.rs`; `docs/SHADOW_MODE.md`)
* [ ] Owner confirms or replaces the CSV schema and the reward definition. (`docs/SHADOW_MODE.md`)
* [ ] Owner exports a sample of historical jobs in the agreed schema.
* [ ] Run the harness on the real sample and record agreement, ECE and the outcome split.
* [ ] If ECE is high, fit and apply Platt scaling on a split and re-measure.
* [ ] Owner decides whether to move from shadow mode to a controlled trial.
