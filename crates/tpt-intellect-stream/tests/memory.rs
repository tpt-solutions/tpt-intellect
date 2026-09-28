//! Memory-allocation benchmarks for the streaming pipeline (todo.md Phase 14, "benchmark
//! memory allocation").
//!
//! Allocation counts through a counting global allocator are deterministic for
//! deterministic code paths — more reproducible than timing-based measurement. The
//! assertions here are the memory claims of `tpt-intellect-stream`: steady-state processing
//! allocates a constant amount per reading (no growth as the feed runs) and live memory
//! returns to baseline after each wave (no leak).
//!
//! Run with: `cargo test -p tpt-intellect-stream --test memory -- --nocapture`

use tpt_intellect_backend::{
    BackendCapabilities, BackendError, BackendInfo, Health, IntelligenceBackend,
};
use tpt_intellect_core::{
    BackendId, BinaryDecision, BinaryOutcome, Confidence, Decision, DecisionKind, DecisionOutcome,
    IntelligenceRequest, IntelligenceResponse, Probability, ResultMetadata,
};
use tpt_intellect_stream::{Reading, StreamConfig, StreamProcessor};
use tpt_intellect_test_support::{
    CountingAllocator, current_allocations, reset_counters, total_allocations,
};

#[global_allocator]
static COUNTING: CountingAllocator = CountingAllocator;

#[derive(Debug)]
struct NullDetector {
    id: BackendId,
}

impl BackendInfo for NullDetector {
    fn id(&self) -> &BackendId {
        &self.id
    }
    fn capabilities(&self) -> &BackendCapabilities {
        static CAPS: std::sync::OnceLock<BackendCapabilities> = std::sync::OnceLock::new();
        CAPS.get_or_init(|| {
            BackendCapabilities::new(BackendId::new("null-detector"))
                .supporting(DecisionKind::Binary)
                .with_costs(0.0, 0.0)
        })
    }
    fn health(&self) -> Health {
        Health::Ready
    }
}

impl IntelligenceBackend<Reading> for NullDetector {
    fn decide(
        &self,
        _request: &IntelligenceRequest<Reading>,
    ) -> Result<IntelligenceResponse<Reading>, BackendError> {
        Ok(IntelligenceResponse::new(
            Decision::new(
                DecisionOutcome::Binary(BinaryDecision {
                    outcome: BinaryOutcome::False,
                    probability: Probability::new(0.5).unwrap(),
                }),
                Confidence::new(0.5).unwrap(),
            ),
            ResultMetadata::from_backend(self.id.clone()),
        ))
    }
}

fn run_wave(stream: &mut StreamProcessor, first_sequence: u64, count: u64) -> usize {
    let mut handled = 0;
    for sequence in first_sequence..first_sequence + count {
        stream.offer(Reading::new(sequence, 60.0));
    }
    loop {
        stream.pump();
        handled += stream.drain().count();
        if handled >= count as usize {
            break;
        }
    }
    handled
}

#[test]
fn steady_state_allocations_are_constant_per_wave() {
    let detector: &'static NullDetector = Box::leak(Box::new(NullDetector {
        id: BackendId::new("null-detector"),
    }));
    let config = StreamConfig::new()
        .with_window_capacity(64)
        .with_inbox_capacity(128)
        .with_outbox_capacity(64)
        .with_items_per_pump(64);
    let mut stream = StreamProcessor::new(detector, config);

    // Warm-up: preallocate buffers, rot the window to steady state, discard counters.
    let mut sequence = 0u64;
    for _ in 0..2 {
        sequence += run_wave(&mut stream, sequence, 64) as u64;
    }
    reset_counters();
    let baseline_live = current_allocations();

    // Four steady-state waves: allocation totals must be identical, proving nothing grows
    // as the feed runs (bounded memory, no leak). Live counts are snapshotted *before* the
    // bookkeeping Vec pushes, which allocate for themselves.
    let mut wave_totals = Vec::with_capacity(4);
    for _ in 0..4 {
        reset_counters();
        sequence += run_wave(&mut stream, sequence, 64) as u64;
        let live = current_allocations();
        wave_totals.push(total_allocations());
        assert_eq!(live, baseline_live, "no live-allocation growth");
    }
    assert_eq!(
        wave_totals[0], wave_totals[1],
        "wave 1 and 2 allocate identically: {:?}",
        wave_totals
    );
    assert_eq!(
        wave_totals[2], wave_totals[3],
        "wave 3 and 4 allocate identically: {:?}",
        wave_totals
    );

    let per_reading = wave_totals[0] as f64 / 64.0;
    println!(
        "steady-state allocations: {:?} total for 4×64 readings ({per_reading:.1} per reading)",
        wave_totals
    );
    // Per-reading allocations are O(window): each request carries one id string per
    // window candidate (64 here) plus ~10 for the request fields, response and queue
    // slots. The bound below is window-capacity-relative on purpose; if it ever trips,
    // either the window grew or a per-reading allocation stopped being bounded.
    let bound = config.window_capacity + 12;
    assert!(
        per_reading <= bound as f64,
        "per-reading allocations {per_reading:.1} exceeded the O(window) bound of {bound}"
    );
}
