//! Internal test support for the tpt-intellect workspace.
//!
//! Not for external use; not part of the umbrella prelude. The crate exists because
//! allocation benchmarking needs a custom [`GlobalAlloc`], which is the one place the
//! workspace's blanket `#![forbid(unsafe_code)]` cannot reach — every other crate stays
//! unsafe-free.
//!
//! # Counting allocator
//!
//! Set [`CountingAllocator`] as a test binary's global allocator, call
//! [`reset_counters`] to discard setup noise, then read
//! [`total_allocations`]/[`current_allocations`]/[`total_bytes_allocated`] around the code
//! under measurement. Counts are deterministic for deterministic code paths, which makes
//! allocation "benchmarks" reproducible assertions:
//!
//! ```
//! #[global_allocator]
//! static COUNTING: tpt_intellect_test_support::CountingAllocator =
//!     tpt_intellect_test_support::CountingAllocator;
//!
//! let before = tpt_intellect_test_support::total_allocations();
//! let scratch: Vec<u8> = Vec::with_capacity(16);
//! let after = tpt_intellect_test_support::total_allocations();
//! assert_eq!(after - before, 1);
//! drop(scratch);
//! ```
//!
//! `realloc` is deliberately **not** counted as an allocation: it amends an existing
//! allocation, and counting it would make growth-pattern assertions noisy.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

static TOTAL_ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static CURRENT_ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static TOTAL_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);

/// A [`GlobalAlloc`] wrapper over [`System`] that counts allocations.
///
/// Wrap it as a test binary's global allocator:
/// `#[global_allocator] static A: CountingAllocator = CountingAllocator;`
pub struct CountingAllocator;

// SAFETY: every method forwards to `System` unchanged; the atomics only observe. `realloc`
// propagates `System::realloc`'s guarantees (valid pointer, layout of the existing block).
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: preconditions forwarded from the caller of `GlobalAlloc::alloc`.
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            TOTAL_ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            let current = CURRENT_ALLOCATIONS.fetch_add(1, Ordering::Relaxed) + 1;
            let bytes = TOTAL_BYTES.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK_BYTES.fetch_max(bytes, Ordering::Relaxed);
            let _ = current;
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        CURRENT_ALLOCATIONS.fetch_sub(1, Ordering::Relaxed);
        // SAFETY: preconditions forwarded from the caller of `GlobalAlloc::dealloc`.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: preconditions forwarded from the caller of `GlobalAlloc::realloc`.
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

/// Discards all counters accumulated so far (call after test setup).
pub fn reset_counters() {
    TOTAL_ALLOCATIONS.store(0, Ordering::Relaxed);
    CURRENT_ALLOCATIONS.store(0, Ordering::Relaxed);
    TOTAL_BYTES.store(0, Ordering::Relaxed);
    PEAK_BYTES.store(0, Ordering::Relaxed);
}

/// Total allocations since process start or the last [`reset_counters`].
#[must_use]
pub fn total_allocations() -> usize {
    TOTAL_ALLOCATIONS.load(Ordering::Relaxed)
}

/// Live (not yet freed) allocations.
#[must_use]
pub fn current_allocations() -> usize {
    CURRENT_ALLOCATIONS.load(Ordering::Relaxed)
}

/// Total bytes allocated since process start or the last [`reset_counters`].
#[must_use]
pub fn total_bytes_allocated() -> usize {
    TOTAL_BYTES.load(Ordering::Relaxed)
}

/// The high-water mark of live bytes.
#[must_use]
pub fn peak_live_bytes() -> usize {
    PEAK_BYTES.load(Ordering::Relaxed)
}

#[cfg(test)]
#[global_allocator]
static TEST_COUNTING: CountingAllocator = CountingAllocator;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_allocations_and_bytes() {
        reset_counters();
        let scratch = vec![7u8; 64];
        assert_eq!(total_allocations(), 1);
        assert_eq!(total_bytes_allocated(), 64);
        drop(scratch);
        assert_eq!(current_allocations(), 0);
    }
}
