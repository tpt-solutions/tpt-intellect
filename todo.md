# tpt-intellect TODO

## Phase 0 — Repository Foundation

* [ ] Create Rust workspace.
* [ ] Define workspace metadata and licensing.
* [ ] Establish Rust 2024 edition.
* [ ] Establish MIT OR Apache-2.0 licensing.
* [ ] Create initial documentation.
* [ ] Define public API stability policy.
* [ ] Define MSRV policy.
* [ ] Establish CI.
* [ ] Establish formatting and linting.
* [ ] Establish unit/integration/property-test infrastructure.
* [ ] Establish benchmark infrastructure.

---

## Phase 1 — Core Intelligence Model

* [ ] Define `IntelligenceRequest`.
* [ ] Define `IntelligenceResponse`.
* [ ] Define `Decision<T>`.
* [ ] Define binary decisions.
* [ ] Define categorical choices.
* [ ] Define rankings.
* [ ] Define scores.
* [ ] Define estimates.
* [ ] Define classifications.
* [ ] Define predictions.
* [ ] Define comparisons.
* [ ] Define abstention.
* [ ] Define confidence requirements.
* [ ] Define request constraints.
* [ ] Define structured input representation.
* [ ] Define candidate representation.
* [ ] Define result metadata.
* [ ] Integrate core result types with `tpt-axiom`.

---

## Phase 2 — Backend Architecture

* [ ] Define `IntelligenceBackend` trait.
* [ ] Define backend lifecycle.
* [ ] Define backend capabilities.
* [ ] Define capability discovery.
* [ ] Define backend configuration.
* [ ] Define backend errors.
* [ ] Define backend health/status.
* [ ] Define backend selection interface.
* [ ] Define backend-independent request/response conversion.
* [ ] Define backend conformance specification.
* [ ] Implement mock/reference backend.
* [ ] Implement backend conformance test suite.

---

## Phase 3 — First Working Backend

* [ ] Implement deterministic reference intelligence backend.
* [ ] Support binary decisions.
* [ ] Support categorical choices.
* [ ] Support scores.
* [ ] Support rankings.
* [ ] Support confidence.
* [ ] Support abstention.
* [ ] Validate all outputs through Axiom.
* [ ] Demonstrate complete request → inference → typed result pipeline.

---

## Phase 4 — Parallel Intelligence

* [ ] Implement parallel independent requests.
* [ ] Implement request batching.
* [ ] Implement compatible-request grouping.
* [ ] Implement batch result handling.
* [ ] Minimise allocation in hot paths.
* [ ] Benchmark single-request latency.
* [ ] Benchmark batch throughput.
* [ ] Benchmark parallel scaling.
* [ ] Add regression benchmarks.

---

## Phase 5 — Policies and Cascades

* [ ] Implement deterministic decision policies.
* [ ] Implement confidence thresholds.
* [ ] Implement abstention policies.
* [ ] Implement escalation policies.
* [ ] Implement cheap-model → expensive-model cascades.
* [ ] Implement local → remote fallback.
* [ ] Implement latency-constrained backend selection.
* [ ] Implement cost-constrained backend selection.
* [ ] Implement privacy-constrained backend selection.
* [ ] Implement quality-constrained backend selection.

---

## Phase 6 — Ensembles

* [ ] Define ensemble backend.
* [ ] Support multiple simultaneous backends.
* [ ] Implement weighted voting.
* [ ] Implement probability averaging.
* [ ] Implement confidence-weighted combination.
* [ ] Define pluggable combination strategies.
* [ ] Integrate Bayesian combination through Augur where appropriate.
* [ ] Benchmark ensemble latency and quality.

---

## Phase 7 — External Intelligence Backends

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

## Phase 8 — Streaming

* [ ] Define streaming intelligence API.
* [ ] Implement incremental requests.
* [ ] Implement incremental results.
* [ ] Implement bounded-memory streaming.
* [ ] Implement cancellation.
* [ ] Implement backpressure.
* [ ] Benchmark streaming latency.
* [ ] Demonstrate sensor/telemetry workload.

---

## Phase 9 — Provenance and Calibration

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

## Phase 10 — Intelligence IR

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

## Phase 11 — Performance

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

## Phase 12 — Security and Reliability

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

## Phase 13 — Verification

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

## Phase 14 — TPT Ecosystem Integration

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

## Phase 15 — Demonstration Applications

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

## Phase 16 — Production Readiness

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
