# Semantic Decision Caching — Investigation

*Phase 2 investigation item from `todo.md` ("Investigate semantic decision caching").
This document records the findings; the conclusion is deliberately **not implemented** in
`tpt-intellect-cache`, for the reasons below.*

## What semantic caching is

Exact (this crate) and semantic caching compared:

|                | Exact cache (`tpt-intellect-cache`)            | Semantic cache                              |
|----------------|--------------------------------------------|---------------------------------------------|
| Key            | canonical request, bit-exact digest        | embedding / feature vector of the request   |
| Hit condition  | byte equality (verified)                   | similarity above a threshold                |
| Soundness      | sound for deterministic backends           | **approximate by construction**             |
| Determinism    | replayable, provenance-preserving          | not replayable; hits depend on index state  |

Semantic caching generalises the hit condition from "identical question" to "similar
enough question": requests are embedded, the embedding indexes past entries, and a nearest
neighbour above a similarity threshold is served as a hit.

## Why it is not implemented here

1. **It breaks the exactness contract.** `tpt-intellect`'s core promise is a typed,
   deterministic boundary: the same canonical request answered by the same backend/model
   version yields the same decision, replayable and auditable (spec §18). A similarity
   threshold cannot honour that — two requests that are "92% similar" are different
   questions, and serving one's answer for the other is a wrong answer, not an
   approximation of a wrong answer. Abstention semantics (spec §19) are similarly undermined:
   a near-miss neighbour may have abstained for reasons that do not transfer.

2. **The decision domain is small relative to the text domain.** Semantic caching is
   compelling for natural-language prompts, where surface variation is unbounded. The
   requests `tpt-intellect` targets are *structured* — schema-less `Value` payloads, typed
   candidates, explicit constraints — so the overwhelming majority of near-duplicate
   questions are already caught exactly by the canonical representation (field-order
   insensitivity, normalised sets), and semantic similarity over structured payloads is much
   harder to define meaningfully than over prose.

3. **Provenance integrity.** Cached responses must retain the producing backend's metadata
   verbatim. An approximate hit would need metadata that says "response actually produced
   for a *different* request" — which is exactly the information a caller must have to
   distrust the result.

## When it could be added, and how

If a genuine use case appears (e.g. free-form `context` strings dominating identity, or a
high-entropy natural-language workload), the sound shape is an explicit opt-in layer:

* A separate type (e.g. `ApproximateDecisionCache`) — never mixed into `DecisionCache`'s
  exact path.
* Hits returned as a distinct result kind (`ApproximateHit`), carrying the similarity score
  and the *original* request that produced the entry, so the caller can consent or reject.
* The embedding model and threshold participating in cache identity, so retuning the
  embedder invalidates rather than silently changes results.
* Strictly disabled (or routed to abstention) for decisions feeding safety-relevant or
  irreversible application actions.

None of these pieces exist upstream yet (no embedding backend before Phase 9's external
adapters), so there is nothing sound to build on today. Revisit after Phases 7 and 9, when
confidence, escalation and remote backends can express "similarity" as calibrated evidence
rather than a guess.

## Summary

Semantic decision caching is recorded as investigated and intentionally deferred: exact
canonical caching covers the structured-decision workloads this project targets, and
approximate hits are incompatible with the deterministic boundary, abstention semantics and
provenance integrity that define `tpt-intellect`.
