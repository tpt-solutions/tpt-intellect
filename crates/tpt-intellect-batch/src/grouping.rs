//! Compatible-request grouping: partitioning a batch by the backend that will serve it
//! (todo.md Phase 5, "compatible-request grouping").
//!
//! Requests in a batch are independent, but they are not interchangeable: each one's
//! question kind and constraints restrict which backends may answer it. Grouping maps every
//! request to the highest-priority backend that can serve it and collects the requests for
//! each backend together, so dispatch makes one pass per backend instead of one pass per
//! request. Requests nothing can serve are reported as `Grouping::unassigned` rather than
//! silently dropped or failed per-item.
//!
//! Grouping is allocation-light by design: it moves indices, never requests.

use tpt_intellect_core::IntelligenceRequest;

use tpt_intellect_backend::IntelligenceBackend;

/// A set of batch indices assigned to one backend, in batch order.
pub struct BackendGroup<'a, T> {
    /// The backend that will serve the requests.
    pub backend: &'a (dyn IntelligenceBackend<T> + 'a),
    /// Indices into the source batch, ascending.
    pub request_indices: Vec<usize>,
}

impl<T> core::fmt::Debug for BackendGroup<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BackendGroup")
            .field("backend", &self.backend.id().0)
            .field("request_indices", &self.request_indices)
            .finish()
    }
}

impl<'a, T> BackendGroup<'a, T> {
    /// The number of requests assigned to this backend.
    #[must_use]
    pub fn len(&self) -> usize {
        self.request_indices.len()
    }

    /// Returns `true` if no requests are assigned to this backend.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.request_indices.is_empty()
    }
}

/// The outcome of grouping a batch: one group per used backend, plus the requests no
/// backend can serve.
#[derive(Debug)]
pub struct Grouping<'a, T> {
    /// Groups in backend priority order; empty groups are omitted.
    pub groups: Vec<BackendGroup<'a, T>>,
    /// Indices of requests with no compatible backend, ascending.
    pub unassigned: Vec<usize>,
}

impl<'a, T> Grouping<'a, T> {
    /// Returns `true` if every request found a backend.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.unassigned.is_empty()
    }

    /// The total number of assigned requests.
    #[must_use]
    pub fn assigned(&self) -> usize {
        self.groups.iter().map(BackendGroup::len).sum()
    }
}

/// The canonical compatibility rule: a backend serves a request when it is healthy, its
/// capabilities satisfy the request's constraints, and it supports the question's decision
/// kind. This is exactly the rule `tpt-intellect-backend`'s `ConstraintSelector` uses for
/// single-request selection.
pub fn canonical_rule<T>(
    backend: &(dyn IntelligenceBackend<T> + '_),
    request: &IntelligenceRequest<T>,
) -> bool {
    backend.health().is_serving()
        && backend
            .capabilities()
            .capability_check(&request.constraints)
            .is_eligible()
        && backend.capabilities().supports(request.question)
}

/// Groups a batch by the first compatible backend for each request (backends in the given
/// priority order). See [`group_compatible_with`] for a custom rule.
pub fn group_compatible<'a, T>(
    requests: &[IntelligenceRequest<T>],
    backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
) -> Grouping<'a, T> {
    group_compatible_with(requests, backends, canonical_rule)
}

/// Groups a batch using a caller-supplied eligibility rule (e.g. one that also weighs
/// latency or privacy, once Phase 7 policies exist).
pub fn group_compatible_with<'a, T>(
    requests: &[IntelligenceRequest<T>],
    backends: &'a [Box<dyn IntelligenceBackend<T> + 'a>],
    eligible: impl Fn(&(dyn IntelligenceBackend<T> + '_), &IntelligenceRequest<T>) -> bool,
) -> Grouping<'a, T> {
    // (priority position, group) — sorted back into backend priority order at the end, so
    // group order is deterministic in the backend list rather than in request order.
    let mut groups: Vec<(usize, BackendGroup<'a, T>)> = Vec::with_capacity(backends.len());
    let mut unassigned = Vec::new();

    for (index, request) in requests.iter().enumerate() {
        let target = backends
            .iter()
            .enumerate()
            .find(|(_, backend)| eligible(backend.as_ref(), request))
            .map(|(position, backend)| (position, backend.as_ref()));
        match target {
            Some((position, backend)) => {
                match groups.iter_mut().find(|(_, group)| {
                    core::ptr::eq(
                        group.backend as *const dyn IntelligenceBackend<T>,
                        backend as *const dyn IntelligenceBackend<T>,
                    )
                }) {
                    Some((_, group)) => group.request_indices.push(index),
                    None => groups.push((
                        position,
                        BackendGroup {
                            backend,
                            request_indices: vec![index],
                        },
                    )),
                }
            }
            None => unassigned.push(index),
        }
    }
    groups.sort_by_key(|(position, _)| *position);

    Grouping {
        groups: groups.into_iter().map(|(_, group)| group).collect(),
        unassigned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_backend::{
        BackendCapabilities, BackendError, BackendInfo, Health, ReferenceBackend, ReferenceConfig,
    };
    use tpt_intellect_core::{
        BackendId, DecisionKind, IntelligenceResponse, StructuredInput, Value,
    };

    /// A named stub whose kind, locality and health are configurable.
    #[derive(Debug)]
    struct StubBackend {
        caps: BackendCapabilities,
        health: Health,
    }

    impl StubBackend {
        fn new(name: &str, kinds: &[DecisionKind], health: Health, runs_locally: bool) -> Self {
            let mut caps = BackendCapabilities::new(BackendId::new(name))
                .supporting_kinds(kinds.iter().copied());
            if runs_locally {
                caps = caps.running_locally();
            }
            Self { caps, health }
        }
    }

    impl BackendInfo for StubBackend {
        fn id(&self) -> &BackendId {
            &self.caps.backend
        }

        fn capabilities(&self) -> &BackendCapabilities {
            &self.caps
        }

        fn health(&self) -> Health {
            self.health.clone()
        }
    }

    impl IntelligenceBackend<String> for StubBackend {
        fn decide(
            &self,
            _request: &IntelligenceRequest<String>,
        ) -> Result<IntelligenceResponse<String>, BackendError> {
            unreachable!("grouping tests never dispatch through stubs")
        }
    }

    fn request(kind: DecisionKind, local_only: bool) -> IntelligenceRequest<String> {
        let mut request = IntelligenceRequest::new(StructuredInput::new(Value::Null), kind);
        request.constraints.local_only = local_only;
        request
    }

    #[test]
    fn requests_route_to_their_first_compatible_backend() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> = vec![
            Box::new(StubBackend::new(
                "unavailable",
                &[DecisionKind::Binary],
                Health::Unavailable {
                    reason: "down".into(),
                },
                true,
            )),
            Box::new(StubBackend::new(
                "local",
                &[DecisionKind::Binary],
                Health::Ready,
                true,
            )),
            Box::new(StubBackend::new(
                "remote",
                &[DecisionKind::Binary],
                Health::Ready,
                false,
            )),
        ];
        let requests = [
            request(DecisionKind::Binary, true),
            request(DecisionKind::Binary, true),
        ];
        let grouping = group_compatible(&requests, &backends);

        assert!(grouping.is_complete());
        assert_eq!(
            grouping.groups.len(),
            1,
            "unavailable backend gets no group"
        );
        assert_eq!(grouping.groups[0].backend.id().0, "local");
        assert_eq!(grouping.groups[0].request_indices, [0, 1]);
        assert!(grouping.unassigned.is_empty());
    }

    #[test]
    fn incompatible_requests_split_across_backends_or_stay_unassigned() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> = vec![
            Box::new(StubBackend::new(
                "scorer",
                &[DecisionKind::Score],
                Health::Ready,
                true,
            )),
            Box::new(StubBackend::new(
                "remote-choice",
                &[DecisionKind::Choice],
                Health::Ready,
                false,
            )),
        ];
        let requests = [
            request(DecisionKind::Score, false),
            request(DecisionKind::Choice, false),
            request(DecisionKind::Choice, true), // only remote-choice serves Choice, but local-only
            request(DecisionKind::Ranking, false),
        ];
        let grouping = group_compatible(&requests, &backends);

        assert_eq!(grouping.groups.len(), 2);
        assert_eq!(grouping.groups[0].backend.id().0, "scorer");
        assert_eq!(grouping.groups[0].request_indices, [0]);
        assert_eq!(grouping.groups[1].backend.id().0, "remote-choice");
        assert_eq!(grouping.groups[1].request_indices, [1]);
        assert_eq!(grouping.unassigned, [2, 3]);
        assert!(!grouping.is_complete());
        assert_eq!(grouping.assigned(), 2);
    }

    #[test]
    fn reference_backends_group_by_constraints() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> =
            vec![Box::new(ReferenceBackend::new(ReferenceConfig::default()))];
        let requests = [
            request(DecisionKind::Binary, true),
            request(DecisionKind::Estimate, true), // unsupported kind
        ];
        let grouping = group_compatible(&requests, &backends);
        assert_eq!(grouping.groups.len(), 1);
        assert_eq!(grouping.groups[0].request_indices, [0]);
        assert_eq!(grouping.unassigned, [1]);
    }

    #[test]
    fn custom_rules_are_supported() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> = vec![Box::new(StubBackend::new(
            "anything",
            &[DecisionKind::Binary],
            Health::Ready,
            true,
        ))];
        let requests = [request(DecisionKind::Binary, false)];
        let grouping = group_compatible_with(&requests, &backends, |_, _| false);
        assert!(grouping.groups.is_empty());
        assert_eq!(grouping.unassigned, [0]);
    }

    #[test]
    fn empty_batch_groups_to_nothing() {
        let backends: Vec<Box<dyn IntelligenceBackend<String>>> =
            vec![Box::new(ReferenceBackend::new(ReferenceConfig::default()))];
        let grouping = group_compatible::<String>(&[], &backends);
        assert!(grouping.groups.is_empty());
        assert!(grouping.unassigned.is_empty());
    }
}
