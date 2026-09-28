# Performance

Findings, baselines and methodology for `tpt-intellect` (todo.md Phase 14). The
per-suite how-to lives in [`BENCHMARKS.md`](BENCHMARKS.md); this document is the
cross-crate view: what the numbers are, what they mean, and where optimisation effort is
worth spending.

> All numbers below were captured on the development machine (Windows x86-64, 2026-09-28)
> with `--sample-size 10 --warm-up-time 0.1..0.2 --measurement-time 0.3..0.5`. They are
> *example baselines*: machine-specific, never compared across machines — see
> [Methodology](#methodology).

## Baselines (example run, dev machine)

| Measurement                                      | Result                  | Source suite        |
|--------------------------------------------------|-------------------------|---------------------|
| Reference backend, single binary decision        | ~670 ns                 | `latency`           |
| Reference backend, score                         | ~293 ns                 | `latency`           |
| Reference backend, choice (4 / 64 candidates)    | ~590 ns / ~990 ns       | `latency`           |
| Reference backend, ranking (16 candidates)       | ~760 ns                 | `latency`           |
| Batch dispatch, sequential (128 / 1024 req)      | ~64 µs / ~524 µs        | `throughput`        |
| Batch dispatch, parallel (1024 req)              | ~872 µs (spawn-bound)   | `throughput`        |
| Parallel scaling, 1024×choice8, 1→8 threads      | ~1.33 ms → ~0.63 ms     | `scaling`           |
| Reduction funnel vs full evaluation (1024 cand.) | ~79 µs vs ~49 µs¹       | `reduction`         |
| ECE computation, 1 000 / 100 000 observations    | ~2.2 µs / ~246 µs       | `calibration`       |
| Streaming per-item round trip                    | ~750 ns (~1.33 Melem/s) | `stream`            |
| Direct decide baseline (no stream machinery)     | ~80 ns/item             | `stream`            |
| Ensemble decide, sequential (1 / 2 / 4 / 8)      | 0.46 / 0.70 / 1.25 / 2.1 µs | `ensemble`      |
| Gain-gated cascade vs ungated (256 requests)     | ~219 µs vs ~288 µs      | `gain_routing`      |
| Memory copy, 64 MiB buffer                       | ~4.2 GiB/s²             | `bandwidth`         |
| Sequential read, 64 MiB buffer                   | ~10.5 GiB/s             | `bandwidth`         |
| f64 sum, sequential / unrolled4 / unrolled8      | 2.2 / 8.6 / 11.8 Gelem/s | `simd_probe`       |
| Stream steady-state allocations                  | 74 per reading (constant) | allocation test   |

¹ Against a trivial reference backend the funnel costs more than it saves — the payoff
arrives when per-candidate decision cost is a real model pass (see `BENCHMARKS.md`).
² The copy moves 2× the buffer (read + write); effective traffic ≈ 8.4 GiB/s.

## Findings

### Zero-copy paths

* **Streaming** (`tpt-intellect-stream`) is already borrow-only: requests are never cloned,
  results are preallocated slots, and the measured steady-state allocation count is
  *constant* per reading (74 for a 64-reading window — asserted in
  `crates/tpt-intellect-stream/tests/memory.rs`).
* **Batch dispatch** (`tpt-intellect-batch`) borrows requests across scoped threads; grouped
  dispatch builds one pointer-view per backend group.
* **Remaining clone points**, measured and deliberate: cache hits clone the stored
  response (`DecisionCache`), and the IR executor clones candidate payloads per decide.
  Both have clear upgrade paths (`Arc`-backed responses, `Arc` candidate payloads) that
  should be taken only if a workload shows the clones matter — correctness first, the
  numbers above say the absolute cost is tens of nanoseconds today.
* **O(window) allocation finding**: a streaming request carries one id string per window
  candidate, so per-reading allocations scale with the window (74 = 64 ids + ~10). If this
  ever matters, the fix is id-less candidates or pooled strings — recorded, not done.

### SIMD acceleration

* Investigated with `simd_probe`: over 100 000 `f64`, a strictly sequential fold runs at
  ~2.2 Gelem/s; manually unrolled 4-lane accumulation reaches ~8.6 Gelem/s and 8-lane
  ~11.8 Gelem/s — a **~3.9× speedup from loop restructuring alone**, with zero `unsafe`
  and zero dependencies: LLVM auto-vectorises the multi-lane form.
* **Conclusion**: the workspace gets SIMD-class throughput by writing multi-lane,
  auto-vectorisable loops (as the streaming window aggregates could). Explicit SIMD
  (`std::simd` is nightly; `wide`/`pulp` are dependencies) is deferred until a workload
  demands it — the probe quantifies what is left on the table.

### GPU, NPU and specialised accelerators

* Investigated and **out of scope for the workspace core**, on three grounds: no such
  hardware exists in CI (numbers would be irreproducible), vendor SDKs are heavyweight
  dependencies contrary to the dependency policy, and the architecture already isolates
  the concern — an accelerator is an *external backend* (spec §27), attached exactly the
  way `tpt-infer` or a remote service attaches (Phase 9's `FnBackend`/`RemoteBackend`
  seams). The core stays CPU-only; accelerator integration is backend work, not runtime
  work.

### Hot-path allocation discipline

* The counting-allocator tests (`tpt-intellect-test-support` +
  `crates/tpt-intellect-stream/tests/memory.rs`) turn "no allocation growth" into a
  deterministic assertion: steady-state waves allocate *identically* (4736 allocations
  per 64 readings, exactly), and live allocations return to baseline after every wave.
  Any regression that starts retaining memory fails the test instead of shipping.

## Methodology

1. **Environment capture** — record `rustc -vV`, OS, and CPU model alongside every
   captured table; numbers without an environment are noise.
2. **Short local runs, full runs for records** — local iteration uses
   `--sample-size 10 --warm-up-time 0.1 --measurement-time 0.3`; recorded baselines use
   criterion defaults on an idle machine.
3. **Same-machine, same-session comparisons only** — criterion `--save-baseline before` /
   `--baseline before`; never compare absolute numbers across machines or days.
4. **Allocation claims come from the counting allocator, not timing** — allocation counts
   are deterministic; timing-based memory inference is not.
5. **Interpret against the ceiling** — read every throughput number against the
   `bandwidth` probes: work moving bytes near the ceiling is memory-bound and needs data
   movement changes, not faster kernels.
6. **CI policy** — CI runs `cargo test`, never `cargo bench`; benchmarks are
   developer-run and advisory. A reproducible-benchmark machine profile with statistical
   gates remains future work (see todo.md).
