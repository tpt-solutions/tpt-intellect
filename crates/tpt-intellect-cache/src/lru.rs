//! A slot-arena doubly-linked list tracking entry recency, backing the
//! [`crate::cache::DecisionCache`] eviction policies.
//!
//! Implemented without `unsafe` (workspace policy) and without dependencies: nodes live in a
//! `Vec` arena and refer to each other by slot index, with a free list reusing slots of
//! removed entries. All operations are O(1). The list stores only keys; the cache keeps the
//! associated values in its `HashMap`.

use crate::key::CacheKey;

#[derive(Debug)]
struct Node {
    key: CacheKey,
    prev: Option<usize>,
    next: Option<usize>,
}

/// A doubly-linked list of cache keys with O(1) push-to-either-end, unlink,
/// move-to-front and pop-from-back.
#[derive(Debug, Default)]
pub(crate) struct RecencyList {
    nodes: Vec<Option<Node>>,
    free: Vec<usize>,
    head: Option<usize>,
    tail: Option<usize>,
    len: usize,
}

impl RecencyList {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The number of keys in the list.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Appends `key` at the front (most recent position) and returns its slot. Both eviction
    /// policies insert here: LRU additionally refreshes on lookup, FIFO never does, so the
    /// back of the list is always the eviction victim (least recently used / oldest).
    pub(crate) fn push_front(&mut self, key: CacheKey) -> usize {
        let slot = self.alloc_slot();
        self.nodes[slot] = Some(Node {
            key,
            prev: None,
            next: None,
        });
        if self.tail.is_none() {
            debug_assert!(
                self.head.is_none() && self.len == 0,
                "links consistent with length"
            );
            self.head = Some(slot);
            self.tail = Some(slot);
        } else {
            let old_head = self.head.expect("head set whenever tail is set");
            self.nodes[old_head]
                .as_mut()
                .expect("linked slot occupied")
                .prev = Some(slot);
            self.nodes[slot].as_mut().expect("just inserted").next = Some(old_head);
            self.head = Some(slot);
        }
        self.len += 1;
        slot
    }

    fn alloc_slot(&mut self) -> usize {
        self.free.pop().unwrap_or_else(|| {
            self.nodes.push(None);
            self.nodes.len() - 1
        })
    }

    /// Detaches the node in `slot` from the list and recycles its slot.
    pub(crate) fn unlink(&mut self, slot: usize) {
        let Some(node) = self.nodes[slot].take() else {
            return;
        };
        match node.prev {
            Some(prev) => {
                self.nodes[prev]
                    .as_mut()
                    .expect("linked slot occupied")
                    .next = node.next
            }
            None => self.head = node.next,
        }
        match node.next {
            Some(next) => {
                self.nodes[next]
                    .as_mut()
                    .expect("linked slot occupied")
                    .prev = node.prev
            }
            None => self.tail = node.prev,
        }
        self.free.push(slot);
        self.len -= 1;
    }

    /// Moves the node in `slot` to the front (most recent position), keeping its slot.
    /// Unknown or freed slots are a no-op.
    pub(crate) fn move_to_front(&mut self, slot: usize) {
        if self.head == Some(slot) {
            return;
        }
        let Some(node) = self.nodes.get_mut(slot).and_then(Option::take) else {
            return;
        };
        match node.prev {
            Some(prev) => {
                self.nodes[prev]
                    .as_mut()
                    .expect("linked slot occupied")
                    .next = node.next
            }
            None => self.head = node.next,
        }
        match node.next {
            Some(next) => {
                self.nodes[next]
                    .as_mut()
                    .expect("linked slot occupied")
                    .prev = node.prev
            }
            None => self.tail = node.prev,
        }
        // Re-attach at the head in the same slot. The list still holds at least one other
        // node (the head differs from `slot`), so the tail needs no repair.
        self.nodes[slot] = Some(Node {
            key: node.key,
            prev: None,
            next: self.head,
        });
        let old_head = self.head.expect("list non-empty after detach");
        self.nodes[old_head]
            .as_mut()
            .expect("linked slot occupied")
            .prev = Some(slot);
        self.head = Some(slot);
    }

    /// Removes and returns the least recent key.
    pub(crate) fn pop_back(&mut self) -> Option<CacheKey> {
        let tail = self.tail?;
        let key = self.nodes[tail].as_ref().expect("linked slot occupied").key;
        self.unlink(tail);
        Some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u64) -> CacheKey {
        CacheKey::new(
            &crate::key::BackendIdentity::new(tpt_intellect_core::BackendId::new("test")),
            // The canonical request content is irrelevant here; the key only has to be
            // distinct per `n`.
            &distinct_request(n),
        )
    }

    fn distinct_request(n: u64) -> crate::canonical::CanonicalRequest {
        use tpt_intellect_core::{DecisionKind, IntelligenceRequest, StructuredInput, Value};
        let request: IntelligenceRequest<()> = IntelligenceRequest::new(
            StructuredInput::new(Value::Number(f64::from_bits(n))),
            DecisionKind::Score,
        );
        crate::canonical::CanonicalRequest::from_request(&request)
    }

    #[test]
    fn push_front_keeps_insertion_order_reversed() {
        let mut list = RecencyList::new();
        let a = list.push_front(key(1));
        let b = list.push_front(key(2));
        let c = list.push_front(key(3));
        assert_eq!(list.len(), 3);
        assert_eq!(list.pop_back(), Some(key(1)));
        assert_eq!(list.pop_back(), Some(key(2)));
        list.unlink(c);
        list.unlink(b);
        list.unlink(a);
        assert_eq!(list.len(), 0);
        assert_eq!(list.pop_back(), None);
    }

    #[test]
    fn push_front_evicts_first_inserted_last() {
        let mut list = RecencyList::new();
        for n in 0..5u64 {
            list.push_front(key(n));
        }
        // The back of the list is the oldest insertion, i.e. the eviction victim.
        for n in 0..5u64 {
            assert_eq!(list.pop_back(), Some(key(n)));
        }
        assert_eq!(list.pop_back(), None);
    }

    #[test]
    fn move_to_front_reorders_without_changing_slots() {
        let mut list = RecencyList::new();
        let a = list.push_front(key(0));
        let b = list.push_front(key(1));
        let c = list.push_front(key(2));

        // Order is now c, b, a. Touching `a` makes it `a, c, b`, so `b` is the victim.
        list.move_to_front(a);
        assert_eq!(list.len(), 3);
        assert_eq!(list.pop_back(), Some(key(1)));

        // Touch `c` (now the victim): `c, a`, victim is `a`... after unlinking `b`, the
        // list is `a, c`; move_to_front(c) makes it `c, a`, so `a` is the victim.
        list.move_to_front(c);
        assert_eq!(list.pop_back(), Some(key(0)));

        assert_eq!(list.len(), 1);
        assert_eq!(list.pop_back(), Some(key(2)));

        // Moving an already-freed or never-inserted slot is a no-op.
        list.move_to_front(a);
        list.move_to_front(b);
        list.move_to_front(c);
        list.move_to_front(usize::MAX);
        assert_eq!(list.len(), 0);
    }

    #[test]
    fn unlink_repairs_middle_links_and_recycles_slots() {
        let mut list = RecencyList::new();
        list.push_front(key(0));
        let b = list.push_front(key(1));
        list.push_front(key(2));

        list.unlink(b);
        assert_eq!(list.len(), 2);
        assert_eq!(list.pop_back(), Some(key(0)));
        assert_eq!(list.pop_back(), Some(key(2)));

        // Freed slots are reused: the arena does not grow past the peak occupancy.
        assert!(list.nodes.len() <= 3);
    }

    #[test]
    fn unlink_head_and_tail() {
        let mut list = RecencyList::new();
        let a = list.push_front(key(0));
        list.push_front(key(1));

        // Unlinking the head leaves the other node reachable.
        list.unlink(a);
        assert_eq!(list.len(), 1);
        assert_eq!(list.pop_back(), Some(key(1)));

        // Unlinking the tail leaves the other node reachable.
        let c = list.push_front(key(2));
        let d = list.push_front(key(3));
        list.unlink(d);
        assert_eq!(list.len(), 1);
        assert_eq!(list.pop_back(), Some(key(2)));

        // Unlinking an already-removed slot is a no-op.
        list.unlink(c);
        assert_eq!(list.len(), 0);
    }
}
