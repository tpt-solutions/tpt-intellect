# Long-Term Research: Investigations and Findings

This document records the findings for the "Long-Term Research" section of `todo.md`. Each
item is answered the same way: what the workspace does today, what the investigated approach
would require, and what is deliberately deferred.

These are **desk investigations**. They draw on the spec, the existing crates, and recent
literature. Items 4, 8 and 9 have working code and tests: a latency benchmark and allocation
guard for the infer adapter, a UCB1 backend selector, and ensemble weight fitting with a
calibration check. Items 1–3 and 5–7 are desk studies only. The performance numbers in the
document are the ones measured by those benchmarks and tests. Where a claim depends on current
tooling, it is marked as a point to re-check.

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

**Allocations (measured):** `decide` makes **11 heap allocations per call** on the reference
MLP (`crates/tpt-intellect-remote/tests/infer_allocations.rs`, which asserts the count stays at
or below 11 as a regression guard). The count is exact and stable across runs.

**Recommendation:**
1. Set a latency budget per decision type (spec §8 already has a latency field on requests).
   The measured 886 ns is a baseline for the reference model only.
2. If the budget is missed, the levers in order are: pre-allocated buffers (the 11 per-call
   allocations are the candidates), the existing cache and cascade (avoid calling the model at
   all), then backend-side optimisation.

**Deferred:** latency budgets per decision type. These are a policy choice and need an owner
to set the targets.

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

**Built:** `BanditSelector` in `crates/tpt-intellect-policy/src/bandit.rs`. It is a UCB1 bandit
behind the existing `BackendSelector` trait, with one arm set per decision kind. Backends
never tried are explored first. Callers report each outcome with `observe`, with a reward in
`[0, 1]`. The selector keeps a bounded log of every ordering it offered, with the statistics
behind it. UCB1 uses no randomness, so the same observations always reproduce the same log, and
no seed is needed.

**Offline evaluation:** on a fixed-seed simulation with three backends (cheap, mid, expensive),
where the reward is accuracy minus a cost penalty, the bandit beats always taking the cheapest
backend. The test asserts this and that the late-game mean reward exceeds 0.55, against an
optimum of 0.64 for the mid backend.

**Limits, and what is still open:**
- It is context-free. A contextual bandit that conditions on request features (LinUCB and
  similar) needs the feature set fixed first.
- Nothing feeds it production outcomes yet. Wiring the reward signal from provenance is open.

## 9. Learned ensemble weighting

**Finding:** `tpt-intellect-ensemble` already has fixed strategies: `WeightedVoting`,
`ProbabilityAveraging`, `ConfidenceWeightedAveraging` and `LogLinearPooling`. Learned weighting
means fitting the weights, not inventing a new combiner.

For the binary branch of `LogLinearPooling`, the pooled probability is
`p = exp(Σ u_m · ln p_m)` with normalised weights `u` on the simplex. This is not logistic
regression over the members' log-odds. The strategy pools P(True) only, with no normalisation
against P(False). The log loss is still convex in `u`, because for `s = Σ u_m ln p_m ≤ 0` the
per-example loss `−y·s − (1−y)·ln(1 − eˢ)` is convex in `s`, and `s` is linear in `u`. Projected
gradient descent on the simplex therefore reaches the global optimum.

**Risks:**
- Overfitting: ensembles with few labelled decisions will fit noise. Use held-out data and
  check calibration after fitting.
- Drift: weights fitted on one population can be wrong on another. Refit on a schedule, and
  gate the refit through the specialist certification.

**Built:** in `crates/tpt-intellect-ensemble/src/fit.rs`:
- `fit_log_linear_weights` fits the simplex weights by projected gradient descent with
  backtracking. It is deterministic, and its output plugs straight into `LogLinearPooling`.
  A test confirms the formula matches the strategy's own output.
- `expected_calibration_error` measures calibration on held-out data.
- `fit_platt` fits a two-parameter logistic recalibration (Platt scaling).

**Finding:** a normalised pool cannot sharpen its output beyond its most confident member. On
the synthetic test data, where the informative member's probability is nearly separable, the
raw pool's held-out ECE is about 0.25 even though its log loss beats uniform weights. Log loss
and calibration are different checks, and the calibration check caught this. Platt scaling,
fitted on a split the weights did not see, brings held-out ECE under 0.05 on the same data.

**Recommendation:** fit the weights on one split, fit `Platt` on a second, and gate the result
on held-out ECE on a third. Ship the weights and the `Platt` parameters as constant
configuration, not as an online learner. This keeps the ensemble deterministic and replayable.

**Open:** refit scheduling and drift detection (see the risks above). Neither has an owner yet.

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
