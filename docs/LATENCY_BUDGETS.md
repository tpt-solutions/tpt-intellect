# Latency Budgets: Proposal

**Status: proposed, not approved.** The targets below are a starting point for the workload
owner to accept, change or reject. Only the first row has a measurement behind it. The other
rows are placeholders to be measured before they are relied on.

Written for: the owner of the first production workload, who will set the targets.

## Measured baseline

| Path | Measurement | Source |
|---|---|---|
| In-process `tpt-infer` adapter, reference 4→3→2 MLP, one `decide` | median 886 ns (interval 874–900 ns) | `crates/tpt-intellect-remote/benches/infer_adapter.rs` |
| Heap allocations per `decide` on the same path | 11 per call, asserted at most 11 | `crates/tpt-intellect-remote/tests/infer_allocations.rs` |

The measurement covers one machine (Windows, optimised build). It is a baseline for the
reference model, not a guarantee for any other model.

## Proposed budgets (p99, per decision)

| Tier | Path | Proposed budget | Status |
|---|---|---|---|
| T1 | In-process deterministic specialist, reference-sized model | 10 µs | Baseline 886 ns, about 11× headroom. Measured for the reference model only. |
| T2 | Cache hit (`DecisionCache`) | 1 µs | Not measured. |
| T3 | Subprocess IPC backend (`SubprocessTransport`) | 5 ms | Not measured. Process pipes add cost, so this needs a benchmark. |
| T4 | Remote network backend | 200 ms | Not measured. Depends on the network and cannot be verified here. |

## Decisions the owner needs to make

1. Which tier each decision type runs in. A decision with a hard deadline should not be
   routed to a tier whose budget exceeds it. `RequestConstraints` already carries
   `max_latency` and `LatencySelector` enforces it against declared latencies.
2. Whether the budgets are p99 or p99.9. The proposal uses p99.
3. Whether budget misses fail the request or fall back to a cheaper tier.

## How to check

- Add benchmarks for T2 and T3 before relying on them.
- Re-run the T1 benchmark on the deployment hardware, not only on the development machine.
- Record budget misses as a count per decision type, so a regression is visible.
