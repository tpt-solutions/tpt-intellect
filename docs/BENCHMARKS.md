# Benchmarks

How `tpt-intellect`'s performance suites are run and compared (todo.md Phase 5 "regression
benchmarks"; the full performance methodology is a Phase 14 deliverable and will extend
this document).

## Suites (`crates/tpt-intellect-batch/benches`)

| Suite            | Crate                | What it measures                                                        |
|------------------|----------------------|-------------------------------------------------------------------------|
| `latency`        | `tpt-intellect-batch`    | Single-request latency per decision kind (binary, score, choice at 4 and 64 candidates, ranking at 16) — the floor every pipeline builds on. |
| `throughput`     | `tpt-intellect-batch`    | Batch dispatch at 16 / 128 / 1024 requests, sequential versus parallel — elements per second, and the sequential/parallel crossover. |
| `scaling`        | `tpt-intellect-batch`    | Fixed 1024-request batch, worker counts 1 / 2 / 4 / 8 — how dispatch cost moves with threads. |
| `reduction`      | `tpt-intellect-reduce`   | Candidate reduction versus full evaluation at 128 / 1024 candidates, plus the reduction operations in isolation. |
| `gain_routing`   | `tpt-intellect-policy`   | Two-rung cascade over 256 requests with and without the information-gain escalation gate — escalation calls pruned. |
| `ensemble`       | `tpt-intellect-ensemble` | Single-request ensemble decide at 1 / 2 / 4 / 8 members, concurrent versus sequential member dispatch (quality is asserted in tests). |
| `stream`         | `tpt-intellect-stream`   | Per-item streaming round trip (offer → pump → decide → drain) at batch sizes 1 and 100, versus a direct-decide baseline — the cost of bounds. |
| `calibration`    | `tpt-intellect-provenance` | Expected-calibration-error computation over 1 000 and 100 000 observations — the cost acceptance gates pay per deployment check. |
| `bandwidth`      | `tpt-intellect-batch`    | Memory ceiling probes: 64 MiB copy and sequential read, in GiB/s — the reference point every other number is read against. |
| `simd_probe`     | `tpt-intellect-batch`    | Sequential vs multi-lane `f64` summation over 100 000 elements — the measured auto-vectorisation headroom. |
| *(allocation tests)* | `tpt-intellect-stream` | `tests/memory.rs`: deterministic per-reading allocation counts through a counting allocator (not a criterion suite). |

All three run against the deterministic reference backend. Its per-request work is trivial
(hash-derived arithmetic), so these suites measure **dispatch machinery**: canonicalisation-
free dispatch, borrow-only batch handling, the slot-based result collection, and thread
coordination. They are regression baselines — the numbers catch overhead creep in the batch
layer, not model performance.

## Running

```sh
cargo bench -p tpt-intellect-batch                 # batch: latency, throughput, scaling
cargo bench -p tpt-intellect-reduce                # candidate reduction vs full evaluation
cargo bench -p tpt-intellect-policy                # information-gain routing
cargo bench -p tpt-intellect-ensemble              # ensemble latency
cargo bench -p tpt-intellect-stream                # streaming latency vs direct baseline
cargo bench -p tpt-intellect-provenance            # calibration evaluation cost
cargo bench -p tpt-intellect-batch -- bandwidth    # memory ceiling probes
cargo bench -p tpt-intellect-batch -- simd_probe   # vectorisation headroom
cargo bench -p tpt-intellect-batch -- throughput   # one suite
cargo bench -p tpt-intellect-batch -- batch_throughput/parallel/1024
```

Criterion prints per-benchmark statistics and stores baselines under `target/criterion`.
To compare a change against the previous state:

```sh
git stash            # or check out the baseline commit
cargo bench -p tpt-intellect-batch -- --save-baseline before
git stash pop
cargo bench -p tpt-intellect-batch -- --baseline before
```

Regressions of interest (roughly, on the reference workload):

* `single_request/*` should stay sub-microsecond — it is pure computation plus one
  response allocation.
* `parallel/N` at small `N` may legitimately lose to `sequential/N` (thread spawn cost);
  `ParallelConfig::sequential_threshold` exists for that crossover. What must not regress
  is the parallel advantage as N grows.
* `parallel_scaling` should improve monotonically from 1 to a few threads on the machine
  it runs on; flat or worsening curves beyond a couple of workers are expected for a
  trivial backend (workers exhaust the batch in microseconds) and are not, by themselves,
  a regression signal. Real model backends amortise far more work per request.
* `reduced_evaluation` may lose to `full_evaluation` against the reference backend — its
  per-candidate decision cost is a few nanoseconds, so the reduction's set construction
  and ranking dominate. The funnel pays off when per-candidate decision cost is large
  (a real model pass): cutting 1024 candidates to 32 removes ~97% of that cost, against
  tens of nanoseconds of reduction machinery. The suite guards the machinery's cost, not
  the crossover.
* `gain_routing/gated` should beat `gain_routing/ungated` on this workload: the gate skips
  escalations once the current answer's remaining entropy drops below the minimum useful
  gain. The gap widens with confidence targets the cheap rung usually meets.
* `ensemble_latency/concurrent` loses to `sequential` at these member counts for the same
  reason `throughput/parallel` does: one thread spawn per member per request, against
  hash-arithmetic members. Sequential cost scales linearly with members; concurrency
  pays off once member decide cost makes the spawn cost irrelevant. Ensemble *quality*
  (voting beats the average member) is asserted deterministically in
  `crates/tpt-intellect-ensemble/tests/ensemble.rs`.
* `stream_latency/per_item` carries a small premium over `stream_latency/direct_decide`
  — buffer bookkeeping and per-reading request construction are the price of bounded
  memory and backpressure; the gap should stay roughly constant as batch size grows.

## Cross-crate view

`[PERFORMANCE.md](PERFORMANCE.md)` consolidates the captured example baselines, the
zero-copy / SIMD / accelerator investigations, and the full reproducibility methodology.

## Environment caveats

Numbers are machine-specific (core count, frequency scaling, background load). Never
compare absolute numbers across machines or runs days apart — always compare against a
baseline taken on the same machine, close in time. CI runs `cargo test`, not `cargo bench`;
benchmarks are developer-run and advisory until Phase 14 defines the reproducible
methodology (pinned machine profiles, statistical gates).
