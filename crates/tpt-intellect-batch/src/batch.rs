//! Request batches for parallel intelligence dispatch (todo.md Phase 5).

use tpt_intellect_core::IntelligenceRequest;

/// An ordered collection of independent requests, submitted for batch dispatch.
///
/// A batch carries no execution semantics of its own — it is the unit the batching layer
/// groups, dispatches and reports on. Order is significant: results come back aligned with
/// insertion order (each [`crate::dispatch::BatchEntry`] records its request's index), and
/// grouping preserves it.
///
/// Requests are stored by value; dispatch borrows them (`&[IntelligenceRequest<T>]`), so a
/// batch is never cloned on the hot path.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestBatch<T> {
    requests: Vec<IntelligenceRequest<T>>,
}

impl<T> Default for RequestBatch<T> {
    fn default() -> Self {
        Self {
            requests: Vec::new(),
        }
    }
}

impl<T> RequestBatch<T> {
    /// Constructs an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Constructs an empty batch with room for `capacity` requests.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            requests: Vec::with_capacity(capacity),
        }
    }

    /// Constructs a batch from an iterator of requests.
    #[must_use]
    pub fn from_requests(requests: impl IntoIterator<Item = IntelligenceRequest<T>>) -> Self {
        Self {
            requests: requests.into_iter().collect(),
        }
    }

    /// Appends a request and returns its index in the batch.
    pub fn push(&mut self, request: IntelligenceRequest<T>) -> usize {
        let index = self.requests.len();
        self.requests.push(request);
        index
    }

    /// Appends every request from `iter`, returning the range of indices it now occupies.
    pub fn extend(
        &mut self,
        iter: impl IntoIterator<Item = IntelligenceRequest<T>>,
    ) -> core::ops::Range<usize> {
        let start = self.requests.len();
        self.requests.extend(iter);
        start..self.requests.len()
    }

    /// The number of requests in the batch.
    #[must_use]
    pub fn len(&self) -> usize {
        self.requests.len()
    }

    /// Returns `true` if the batch holds no requests.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// The request at `index`, if in bounds.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&IntelligenceRequest<T>> {
        self.requests.get(index)
    }

    /// The batch's requests, in insertion order.
    #[must_use]
    pub fn requests(&self) -> &[IntelligenceRequest<T>] {
        &self.requests
    }

    /// Consumes the batch, returning its requests in insertion order.
    #[must_use]
    pub fn into_requests(self) -> Vec<IntelligenceRequest<T>> {
        self.requests
    }
}

impl<T> FromIterator<IntelligenceRequest<T>> for RequestBatch<T> {
    fn from_iter<I: IntoIterator<Item = IntelligenceRequest<T>>>(iter: I) -> Self {
        Self::from_requests(iter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_intellect_core::{DecisionKind, StructuredInput, Value};

    fn binary_request(tag: &str) -> IntelligenceRequest<String> {
        IntelligenceRequest::new(
            StructuredInput::new(Value::Text(tag.into())),
            DecisionKind::Binary,
        )
    }

    #[test]
    fn push_returns_insertion_indices() {
        let mut batch = RequestBatch::new();
        assert_eq!(batch.push(binary_request("a")), 0);
        assert_eq!(batch.push(binary_request("b")), 1);
        assert_eq!(batch.push(binary_request("c")), 2);
        assert_eq!(batch.len(), 3);
        assert_eq!(batch.get(1).unwrap().input.value, Value::Text("b".into()));
        assert!(batch.get(3).is_none());
    }

    #[test]
    fn extend_returns_occupied_range() {
        let mut batch = RequestBatch::with_capacity(4);
        batch.push(binary_request("a"));
        let range = batch.extend([
            binary_request("b"),
            binary_request("c"),
            binary_request("d"),
        ]);
        assert_eq!(range, 1..4);
        assert_eq!(batch.len(), 4);
    }

    #[test]
    fn from_requests_and_into_requests_round_trip() {
        let requests = [binary_request("a"), binary_request("b")];
        let batch: RequestBatch<String> = requests.iter().cloned().collect();
        assert_eq!(batch.len(), 2);
        let restored = batch.into_requests();
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[1].input.value, Value::Text("b".into()));
    }

    #[test]
    fn empty_batch_is_empty() {
        let batch: RequestBatch<String> = RequestBatch::new();
        assert!(batch.is_empty());
        assert_eq!(batch.requests().len(), 0);
    }
}
