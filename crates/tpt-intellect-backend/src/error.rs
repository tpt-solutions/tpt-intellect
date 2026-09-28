//! Backend errors (todo.md Phase 3).
//!
//! Errors a backend reports through [`BackendError`] are about *execution* — the request was
//! understood but could not be (or was not) answered. "The backend does not know" is not an
//! error at all: it is an abstention, carried as a [`tpt_intellect_core::DecisionOutcome::Abstain`] value
//! (spec §19).

use core::fmt;

/// Why a backend could not produce a response.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BackendError {
    /// The request asks for a decision kind (or exceeds a bound) the backend does not
    /// support. Distinguishable from [`BackendError::MalformedRequest`] by being a property
    /// of the backend, not of the request.
    UnsupportedRequest,
    /// The request itself is invalid (e.g. empty candidate set for a ranking).
    MalformedRequest {
        /// What is wrong with the request.
        reason: String,
    },
    /// The backend failed while producing the result.
    ExecutionFailed {
        /// What went wrong during execution.
        reason: String,
    },
    /// The backend cannot currently serve requests (see `Health::Unavailable`).
    Unavailable {
        /// Why the backend is unavailable.
        reason: String,
    },
    /// The backend did not produce a result within the request's latency bound.
    Timeout,
    /// The backend was constructed with an invalid configuration.
    InvalidConfiguration {
        /// What is wrong with the configuration.
        reason: String,
    },
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedRequest => write!(f, "request not supported by this backend"),
            Self::MalformedRequest { reason } => write!(f, "malformed request: {reason}"),
            Self::ExecutionFailed { reason } => write!(f, "execution failed: {reason}"),
            Self::Unavailable { reason } => write!(f, "backend unavailable: {reason}"),
            Self::Timeout => write!(f, "backend timed out"),
            Self::InvalidConfiguration { reason } => {
                write!(f, "invalid backend configuration: {reason}")
            }
        }
    }
}

impl core::error::Error for BackendError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_informative() {
        let error = BackendError::MalformedRequest {
            reason: "ranking with no candidates".into(),
        };
        assert_eq!(
            error.to_string(),
            "malformed request: ranking with no candidates"
        );
        assert_eq!(
            BackendError::UnsupportedRequest.to_string(),
            "request not supported by this backend"
        );
    }

    #[test]
    fn errors_are_plain_data() {
        // Errors must be comparable and cloneable so orchestration layers can route on them
        // without losing information.
        let a = BackendError::Timeout;
        let b = a.clone();
        assert_eq!(a, b);
    }
}
