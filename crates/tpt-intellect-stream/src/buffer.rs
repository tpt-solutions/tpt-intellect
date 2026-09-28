//! The bounded buffer: one primitive for both backpressure and windows (todo.md Phase 11,
//! "bounded-memory streaming" and "backpressure").
//!
//! A [`StreamBuffer`] holds at most `capacity` items. What happens when it is full is the
//! caller's policy choice:
//!
//! * [`Overflow::RejectNewest`] — the *producer* feels the pressure: the offer is refused
//!   and the item is handed back. This is backpressure in a synchronous pipeline.
//! * [`Overflow::EvictOldest`] — the *oldest* item makes room. This is a sliding window:
//!   the newest state is always kept, the memory bound never breaks.

use std::collections::VecDeque;

/// What to do when a full [`StreamBuffer`] receives one more item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Overflow {
    /// Refuse the incoming item and return it to the caller (default).
    #[default]
    RejectNewest,
    /// Drop the oldest item to make room for the incoming one.
    EvictOldest,
}

/// The result of offering an item to a [`StreamBuffer`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Admission<T> {
    /// The item was queued.
    Admitted,
    /// The item was queued; the oldest item was evicted to make room
    /// ([`Overflow::EvictOldest`] only).
    EvictedOldest {
        /// The item that was dropped.
        evicted: T,
    },
    /// The item was refused and returned to the caller ([`Overflow::RejectNewest`] only).
    Rejected {
        /// The item that was refused.
        returned: T,
    },
}

/// A FIFO buffer with a hard capacity bound and a stated overflow policy.
#[derive(Debug)]
pub struct StreamBuffer<T> {
    queue: VecDeque<T>,
    capacity: usize,
    overflow: Overflow,
    dropped: u64,
}

impl<T> StreamBuffer<T> {
    /// Constructs a buffer holding at most `capacity` items.
    ///
    /// # Panics
    /// Panics if `capacity` is zero — a zero-capacity buffer cannot hold anything and the
    /// distinction between the overflow policies collapses.
    #[must_use]
    pub fn new(capacity: usize, overflow: Overflow) -> Self {
        assert!(capacity >= 1, "stream buffer capacity must be at least 1");
        Self {
            queue: VecDeque::with_capacity(capacity.min(1024)),
            capacity,
            overflow,
            dropped: 0,
        }
    }

    /// Offers an item, applying the overflow policy when full.
    pub fn offer(&mut self, item: T) -> Admission<T> {
        if self.queue.len() < self.capacity {
            self.queue.push_back(item);
            return Admission::Admitted;
        }
        match self.overflow {
            Overflow::RejectNewest => {
                self.dropped += 1;
                Admission::Rejected { returned: item }
            }
            Overflow::EvictOldest => {
                let evicted = self.queue.pop_front().expect("full buffer has items");
                self.queue.push_back(item);
                self.dropped += 1;
                Admission::EvictedOldest { evicted }
            }
        }
    }

    /// Takes the oldest item, if any.
    pub fn take(&mut self) -> Option<T> {
        self.queue.pop_front()
    }

    /// The number of items currently held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Returns `true` if the buffer holds no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Returns `true` if the buffer is at capacity.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.queue.len() >= self.capacity
    }

    /// The hard capacity bound.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// How many items have been dropped so far (rejected or evicted — whichever policy
    /// applies).
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The items currently held, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.queue.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_newest_returns_the_item_and_counts_the_drop() {
        let mut buffer = StreamBuffer::new(2, Overflow::RejectNewest);
        assert_eq!(buffer.offer(1), Admission::Admitted);
        assert_eq!(buffer.offer(2), Admission::Admitted);
        assert!(buffer.is_full());

        let third = buffer.offer(3);
        assert_eq!(third, Admission::Rejected { returned: 3 });
        assert_eq!(buffer.dropped(), 1);
        assert_eq!(buffer.len(), 2);

        assert_eq!(buffer.take(), Some(1));
        assert_eq!(buffer.offer(3), Admission::Admitted);
        assert_eq!(buffer.dropped(), 1);
    }

    #[test]
    fn evict_oldest_keeps_the_newest_and_reports_the_eviction() {
        let mut window = StreamBuffer::new(3, Overflow::EvictOldest);
        for value in 1..=3 {
            assert_eq!(window.offer(value), Admission::Admitted);
        }
        let admission = window.offer(4);
        assert_eq!(admission, Admission::EvictedOldest { evicted: 1 });

        let held: Vec<i32> = window.iter().copied().collect();
        assert_eq!(held, [2, 3, 4], "the window slid forward");
        assert_eq!(window.dropped(), 1);
        assert_eq!(window.len(), 3, "the bound holds");
    }

    #[test]
    fn zero_capacity_panics() {
        let result =
            std::panic::catch_unwind(|| StreamBuffer::<i32>::new(0, Overflow::RejectNewest));
        assert!(result.is_err());
    }

    #[test]
    fn take_from_empty_is_none() {
        let mut buffer = StreamBuffer::<i32>::new(4, Overflow::RejectNewest);
        assert_eq!(buffer.take(), None);
        assert!(buffer.is_empty());
    }
}
