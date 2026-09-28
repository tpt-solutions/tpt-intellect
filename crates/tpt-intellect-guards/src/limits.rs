//! Resource limits for intelligence requests (todo.md Phase 15, spec §31).
//!
//! [`Limits`] bounds the three ways a request can eat a process: payload size (measured
//! over the structured `Value` tree — bytes of text plus node counts), shape (nesting
//! depth), and candidate/evidence counts. The zero-value [`Limits::permissive`] opt-out
//! exists for trusted internal paths; the default denies unbounded inputs.
//!
//! Enforced by [`Guarded`](crate::Guarded) before dispatch; [`reject`] is also usable
//! stand-alone against any [`Value`] payload.

use tpt_intellect_backend::BackendError;
use tpt_intellect_core::Value;

/// The default depth at which a nested `Value` payload is rejected.
pub const DEFAULT_MAX_DEPTH: usize = 32;

/// Resource limits for incoming requests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The maximum serialized size of the structured input payload, in bytes of text
    /// content (strings accumulate their UTF-8 length; numbers and bools count as 8).
    pub max_input_bytes: usize,
    /// The maximum nesting depth of the input payload.
    pub max_depth: usize,
    /// The maximum number of candidates.
    pub max_candidates: usize,
    /// The maximum number of evidence items.
    pub max_evidence: usize,
    /// The maximum wall-clock time for a single backend call. `None` disables the
    /// watchdog (not recommended for remote backends).
    pub execution_timeout: Option<core::time::Duration>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 256 * 1024,
            max_depth: DEFAULT_MAX_DEPTH,
            max_candidates: 100_000,
            max_evidence: 256,
            execution_timeout: Some(core::time::Duration::from_secs(30)),
        }
    }
}

impl Limits {
    /// The default limits.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Every bound disabled: for trusted internal paths only.
    #[must_use]
    pub fn permissive() -> Self {
        Self {
            max_input_bytes: usize::MAX,
            max_depth: usize::MAX,
            max_candidates: usize::MAX,
            max_evidence: usize::MAX,
            execution_timeout: None,
        }
    }

    /// Caps the input payload size.
    #[must_use]
    pub fn with_max_input_bytes(mut self, max_input_bytes: usize) -> Self {
        self.max_input_bytes = max_input_bytes;
        self
    }

    /// Caps the payload nesting depth.
    #[must_use]
    pub fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    /// Caps the candidate count.
    #[must_use]
    pub fn with_max_candidates(mut self, max_candidates: usize) -> Self {
        self.max_candidates = max_candidates;
        self
    }

    /// Caps the evidence count.
    #[must_use]
    pub fn with_max_evidence(mut self, max_evidence: usize) -> Self {
        self.max_evidence = max_evidence;
        self
    }

    /// Sets the execution watchdog.
    #[must_use]
    pub fn with_execution_timeout(mut self, timeout: core::time::Duration) -> Self {
        self.execution_timeout = Some(timeout);
        self
    }

    /// Disables the execution watchdog.
    #[must_use]
    pub fn without_execution_timeout(mut self) -> Self {
        self.execution_timeout = None;
        self
    }

    pub(crate) fn candidate_rejection(&self, count: usize) -> Option<String> {
        (count > self.max_candidates).then(|| {
            format!(
                "candidate count {count} exceeds the limit {}",
                self.max_candidates
            )
        })
    }

    pub(crate) fn evidence_rejection(&self, count: usize) -> Option<String> {
        (count > self.max_evidence).then(|| {
            format!(
                "evidence count {count} exceeds the limit {}",
                self.max_evidence
            )
        })
    }

    pub(crate) fn depth_rejection(&self, depth: usize) -> Option<String> {
        (depth > self.max_depth).then(|| {
            format!(
                "payload nesting depth {depth} exceeds the limit {}",
                self.max_depth
            )
        })
    }

    pub(crate) fn size_rejection(&self, bytes: usize) -> Option<String> {
        (bytes > self.max_input_bytes).then(|| {
            format!(
                "input payload {bytes} bytes exceeds the limit {}",
                self.max_input_bytes
            )
        })
    }
}

/// Rejects a [`Value`] payload that violates the size/depth limits, with a reason.
///
/// Non-finite numbers are rejected separately by [`crate::guarded`], where they are a
/// request-content rule rather than a resource rule.
pub fn reject(value: &Value, limits: &Limits) -> Result<(), BackendError> {
    let bytes = measure_bytes(value);
    if let Some(reason) = limits.size_rejection(bytes) {
        return Err(BackendError::MalformedRequest { reason });
    }
    let depth = measure_depth(value);
    if let Some(reason) = limits.depth_rejection(depth) {
        return Err(BackendError::MalformedRequest { reason });
    }
    Ok(())
}

/// The measured byte size of a payload: strings count their UTF-8 bytes, numeric and
/// boolean leaves count as 8, containers count nothing themselves.
#[must_use]
pub fn measure_bytes(value: &Value) -> usize {
    match value {
        Value::Null => 0,
        Value::Bool(_) | Value::Number(_) => 8,
        Value::Text(text) => text.len(),
        Value::List(items) => items.iter().map(measure_bytes).sum(),
        Value::Fields(fields) => fields
            .iter()
            .map(|(key, value)| key.len() + measure_bytes(value))
            .sum(),
        _ => 0,
    }
}

/// The maximum nesting depth of a payload (a bare leaf is depth 0).
#[must_use]
pub fn measure_depth(value: &Value) -> usize {
    match value {
        Value::List(items) => items
            .iter()
            .map(|item| measure_depth(item) + 1)
            .max()
            .unwrap_or(0),
        Value::Fields(fields) => fields
            .iter()
            .map(|(_, value)| measure_depth(value) + 1)
            .max()
            .unwrap_or(0),
        _ => 0,
    }
}

/// The kind name of a value, for diagnostics.
#[must_use]
pub fn kind_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::Text(_) => "text",
        Value::List(_) => "list",
        _ => "fields",
    }
}
