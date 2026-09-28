//! Cooperative cancellation for stream processing (todo.md Phase 11).
//!
//! The token is a shared atomic flag: the consumer cancels, and every holder — the
//! processor between items, the producer before its next `offer` — observes the same
//! state. Processing stops *between* items, never mid-item: an in-flight decision
//! completes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A shareable cancellation flag.
///
/// Clone to hand out handles to producers; [`CancellationToken::cancel`] is idempotent and
/// lock-free.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Constructs an uncancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancels: holders observe [`CancellationToken::is_cancelled`] from now on.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Returns `true` once [`CancellationToken::cancel`] has been called.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_uncancelled_and_shares_state() {
        let token = CancellationToken::new();
        assert!(!token.is_cancelled());

        let handle = token.clone();
        assert!(!handle.is_cancelled());
        token.cancel();
        assert!(token.is_cancelled());
        assert!(handle.is_cancelled(), "clones observe the cancellation");
    }

    #[test]
    fn cancel_is_idempotent() {
        let token = CancellationToken::new();
        token.cancel();
        token.cancel();
        assert!(token.is_cancelled());
    }
}
