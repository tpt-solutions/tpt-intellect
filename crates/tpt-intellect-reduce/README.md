# tpt-intellect-reduce

**Candidate reduction for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

Choice and ranking over a large candidate set is expensive precisely because the
set is large. This crate reduces it: filter, score, rank, and cut down to the
top K — with every surviving candidate still traceable to where it came from.

## Installation

```toml
[dependencies]
tpt-intellect-reduce = "0.1"
```

## The reduction funnel

```text
full candidate set
    → filter      (deterministic, backend-free)
    → score       (a function, or a real backend)
    → rank        (ordering and top-K)
    → reduced set
```

## Candidate sets track their own provenance

`CandidateSet<T>` records where every surviving member came from. After a
reduction passes, it is not just "the top 5" but "these 5, each having survived
this filter for this reason and been scored by that scorer". A reduction whose
inputs cannot be explained is a reduction nobody will trust in production.

## Filtering and scoring

`CandidateFilter` has two implementations: `PredicateFilter` for a plain closure
and `IdFilter` for set membership. Both are deterministic and involve no
backend, which means the filtering stage is cheap and testable in isolation.

`CandidateScorer` has `ScoreRanker` for values that are already scored,
`FunctionScorer` for a plain closure, and `BackendScorer` — which asks a real
backend to score each candidate. The last one is the expensive one, and
`StagedReduction` exists so that the cheap reductions run first and the
backend-backed scoring only ever sees the survivors.

## Staged pipelines

`StagedReduction` composes filter, score, rank, and reduce stages into an
ordered funnel via `ReductionStage`. This is the recommended way to structure a
reduction: cost increases along the pipeline, so the ordering is the
optimisation.

## Benchmarks

```sh
cargo bench -p tpt-intellect-reduce --bench reduction
```

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
