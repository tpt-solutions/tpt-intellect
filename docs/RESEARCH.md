# Long-Term Research: Investigations and Findings

This document records the findings for the "Long-Term Research" section of `todo.md`. Each
item is answered the same way: what the workspace does today, what the investigated approach
would require, and what is deliberately deferred.

These are **desk investigations**. They draw on the spec, the existing crates, and recent
literature. No prototype was built for items 1–9. The one measurement (item 4, the infer
adapter's `decide` latency) is a Criterion benchmark, and it is the only performance number
in the document. Where a claim depends on current tooling, it is marked as a point to
re-check.

Items 10–14 are answered by existing findings in the code and in
[`VERIFICATION.md`](VERIFICATION.md) and are summarised below with links.

---

## 1. Native TPT intelligence models

**Finding:** the runtime needs a backend contract, not a particular model. Spec §10 says the
core "must not depend on any specific implementation", so a "native" model is just another
`IntelligenceBackend`.

**What the workspace already has:** a reference backend, a threshold-rule backend, and the
`tpt-infer` adapter (`infer` feature in `tpt-intellect-remote`), which runs a small MLP as a
Binary/Choice backend end to end.

**Recommendation:** the first native models should be small, calibrated statistical models
(logistic regression, naive Bayes, or shallow gradient-boosted trees) shipped as backends.
They are cheap, deterministic (so they can be replay-verified), and easy to calibrate. Build
one only once a real application supplies labelled decisions to train and evaluate it.

**Deferred:** no training code, no model format.

## 2. Models trained specifically for structured decisions

**Finding:** the typed result model already fixes the output shape. Each decision kind implies
a training objective:

| Decision | Output | Training objective |
|---|---|---|
| Binary | probability of True | log loss or Brier score (proper scoring rules) |
| Choice | distribution over N candidates | softmax cross-entropy over candidates |
| Ranking | ordering over N candidates | listwise loss (e.g. ListMLE) |
| Score / Estimate | value (+ interval) | quantile or interval loss |

Calibration (spec §20) is the constraint that matters most. A model that is accurate but
miscalibrated gives confidence values that cannot be trusted.

**Recommendation:** train against proper scoring rules and check calibration on held-out data
before a model is admitted. The `tpt-intellect-specialist` certification contracts are where
that check belongs.

**Deferred:** no trainer in the workspace. Training is a model-producer concern; the runtime
only consumes the result.

## 3. Non-autoregressive intelligence architectures

**Finding:** for structured decisions this is largely moot. A classification, choice or
ranking head emits a fixed-size output in one forward pass, so it is non-autoregressive by
construction. Autoregressive decoding is only needed for text generation, which spec §4 places
out of scope.

**Literature check:** recent non-autoregressive / diffusion work targets text generation, and
it reports a quality–speed trade-off when several tokens are revealed per step
([arXiv 2605.16941](https://arxiv.org/html/2605.16941)). Discrete-diffusion work on
classification exists ([arXiv 2510.01047](https://arxiv.org/html/2510.01047v1)), but it has
not been shown for the structured-decision setting here.

**Recommendation:** no action. Revisit only if a sequential decision (multi-step plan
generation) becomes a requirement.

## 4. Extremely low-latency inference

**Finding:** the latency cost of a decision is usually not the model. The cost sits in
allocation, serialisation and the trait boundary. [`PERFORMANCE.md`](PERFORMANCE.md) already
records allocation discipline and the `simd_probe` result (about a 3.9× speedup from loop
restructuring, with no `unsafe`).

The `tpt-infer` adapter already reuses a pre-allocated 64 KiB arena for the forward pass. It
still allocates per call: the feature vector, a copy of the output tensor, the softmax
vectors, and the response.

**Measured** (`cargo bench -p tpt-intellect-remote --features infer --bench infer_adapter`,
Criterion, optimised build, Windows): one `decide` on the reference 4→3→2 MLP takes a median
of **886 ns** (interval 874–900 ns). This is end-to-end through the backend trait, including
request handling and response construction. Allocation counts have not been measured.

**Recommendation:**
1. Set a latency budget per decision type (spec §8 already has a latency field on requests).
   The measured 886 ns is a baseline for the reference model only.
2. Count per-call allocations on the infer adapter, to find out whether the per-call
   allocations matter at this latency.
3. If the budget is missed, the levers in order are: pre-allocated buffers, the existing
   cache and cascade (avoid calling the model at all), then backend-side optimisation.

**Deferred:** per-call allocation counting, and budgets per decision type.

## 5. Model compression

**Finding:** compression is a model-producer concern (quantisation, pruning, distillation).
The runtime's responsibility is to re-verify whatever it receives.

Distillation is already the premise of `tpt-intellect-specialist`. Quantisation is the one
that changes behaviour silently: a quantised model can pass the original tests and still
drift on the boundary cases that matter.

**Recommendation:** any compressed artifact must re-run the specialist certification against
its own calibration data before it joins a ladder, cache or ensemble. Compression does not
get a special exemption from certification.

**Deferred:** no compression tooling in the workspace.

## 6. Hardware-specific intelligence execution

**Finding:** already investigated and out of scope for the core. See the "GPU, NPU and
specialised accelerators" section of [`PERFORMANCE.md`](PERFORMANCE.md). Accelerators attach as
external backends (spec §27), not as runtime code.

**Recommendation:** no change. Any accelerator is a backend crate.

## 7. Multimodal structured intelligence

**Finding:** the request already carries `StructuredInput`, and the IR already has an
evidence type. Multimodal input (images, audio, sensor streams) would be converted to
structured features before it reaches the runtime. That conversion is backend-side
preprocessing, so the core does not change.

**Recommendation:** define a feature-extraction backend when a concrete multimodal use case
exists. Keep the output a typed structured value, so the rest of the pipeline is unchanged.

**Deferred:** no use case in the spec requires it yet.

## 8. Learned backend selection

**Finding:** selection is currently rule-based. `tpt-intellect-policy` routing provides
`CheapestSufficientSelector`, `QualityFloorSelector`, `LatencySelector` and `PrivacySelector`.
Spec §12 says selection "may eventually be performed by another intelligence primitive", so
this is the expected next step.

A learned selector needs feedback on each choice: correctness, cost and latency per backend
for each context. The fit is a **contextual bandit** (for example LinUCB or Thompson sampling),
because the selector only observes the outcome of the backend it chose.

**Constraints that come from the existing design:**
- Replay verification (`tpt-intellect-verify`) requires that a decision can be reproduced.
  A learned selector must log its choice and the inputs it used, and its randomness must be
  seeded or recorded.
- Selection feedback must come from provenance, not from the selector's own guesses.

**Recommendation:** add a bandit selector behind the existing selector trait. Log every
selection with its context and seed. Evaluate it against the rule-based selectors offline
before enabling it.

**Deferred:** no learning code, no feedback store.

## 9. Learned ensemble weighting

**Finding:** `tpt-intellect-ensemble` already has fixed strategies: `WeightedVoting`,
`ProbabilityAveraging`, `ConfidenceWeightedAveraging` and `LogLinearPooling`. Learned weighting
means fitting the weights, not inventing a new combiner.

For `LogLinearPooling`, fitting weights by minimising log loss on labelled held-out decisions is
a convex problem (it is logistic regression over member log-probabilities). It is therefore cheap
and stable to fit.

**Risks:**
- Overfitting: ensembles with few labelled decisions will fit noise. Use held-out data and
  check calibration after fitting.
- Drift: weights fitted on one population can be wrong on another. Refit on a schedule, and
  gate the refit through the specialist certification.

**Recommendation:** fit weights offline with log loss on held-out data. Ship them as constant
configuration, not as an online learner. This keeps the ensemble deterministic and replayable.

**Deferred:** no fitting code exists. The fit would produce weights for the existing strategies.

---

## 10–14: Covered by existing findings

- **10. Intelligence compilation.** Investigated and implemented as a small compiler from the
  IR to backend execution. See the module docs in
  [`crates/tpt-intellect-ir/src/compile.rs`](../crates/tpt-intellect-ir/src/compile.rs).
  The finding was that each IR step maps to one backend call, so compilation is small.
- **11. Intelligence IR optimisation.** Investigated and implemented as a peephole pass with
  three rewrites. Deeper optimisation is recorded as deferred in
  [`crates/tpt-intellect-ir/src/optimize.rs`](../crates/tpt-intellect-ir/src/optimize.rs).
- **12. Formal verification of intelligence pipelines.** See
  [`VERIFICATION.md`](VERIFICATION.md#formal-verification--investigated-deferred).
- **13. Cryptographically verifiable intelligence.** See
  [`VERIFICATION.md`](VERIFICATION.md#cryptographic-verification--partially-implemented-seam-documented).
- **14. Zero-knowledge intelligence execution.** See
  [`VERIFICATION.md`](VERIFICATION.md#zero-knowledge-verification--investigated-out-of-scope).
  Recent surveys still describe zkML as research-stage, so the decision to defer it still
  holds ([arXiv 2502.18535](https://arxiv.org/abs/2502.18535)).
