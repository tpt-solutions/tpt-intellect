//! # tpt-intellect-batch
//!
//! Parallel and batched intelligence dispatch for
//! [`tpt-intellect`](https://github.com/tpt-solutions/tpt-intellect) (the Phase 5 deliverable
//! in `todo.md`, and the "Batching" stage of the repository architecture diagram).
//!
//! Intelligence requests are independent by construction — each one carries its own input,
//! question and constraints — so they execute concurrently without coordination. This crate
//! provides the four pieces that turn that property into throughput:
//!
//! 1. **Batches** — [`RequestBatch`], an ordered container of independent requests.
//! 2. **Grouping** — [`grouping::group_compatible`] partitions a batch by the
//!    highest-priority backend that can serve each request (health + capabilities + decision
//!    kind; the same rule as `tpt-intellect-backend`'s `ConstraintSelector`). Requests nothing
//!    can serve come back as [`grouping::Grouping::unassigned`], never silently dropped.
//!    Custom rules plug in via [`grouping::group_compatible_with`] (Phase 7 policies).
//! 3. **Dispatch** — [`dispatch::dispatch_sequential`] and
//!    [`dispatch::dispatch_parallel`] run a batch against one backend (scoped worker
//!    threads, work-sharing through a single atomic counter, inline fallback for tiny
//!    batches); [`dispatch::dispatch_grouped`] composes grouping and parallel dispatch.
//! 4. **Results** — [`dispatch::BatchResult`] is aligned with batch order and isolates
//!    failures per request: one malformed request fails one entry, never the dispatch.
//!
//! Backends only need `&self` to serve requests — the contract in `tpt-intellect-backend`
//! requires `Send + Sync` — so a started backend is shared freely across workers.
//!
//! ## Todos (Phase 5)
//!
//! - [x] Implement parallel independent requests
//! - [x] Implement request batching
//! - [x] Implement compatible-request grouping
//! - [x] Implement batch result handling
//! - [x] Minimise allocation in hot paths (requests borrowed, never cloned; slot results
//!   preallocated once; grouping moves indices — quantified by the benchmarks below)
//! - [x] Benchmark single-request latency (`benches/latency.rs`)
//! - [x] Benchmark batch throughput (`benches/throughput.rs`)
//! - [x] Benchmark parallel scaling (`benches/scaling.rs`)
//! - [x] Add regression benchmarks (all three suites are criterion regression baselines;
//!   methodology in `docs/BENCHMARKS.md`)
//!
//! > Orchestration — deciding *whether* to dispatch at all, cache-aside flows, budgets and
//! > escalation — is later-phase work (todo.md Phases 6–7). This crate moves batches; it
//! > does not route them by information gain or spend.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod batch;
pub mod dispatch;
pub mod grouping;

pub use batch::RequestBatch;
pub use dispatch::{
    BatchEntry, BatchResult, GroupedResults, ParallelConfig, dispatch_grouped, dispatch_parallel,
    dispatch_sequential,
};
pub use grouping::{
    BackendGroup, Grouping, canonical_rule, group_compatible, group_compatible_with,
};
