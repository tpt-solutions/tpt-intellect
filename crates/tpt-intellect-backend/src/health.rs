//! Backend health and status (todo.md Phase 3).

use core::fmt;

/// The operational status of a backend at a point in time.
///
/// Health is a *runtime* observation, distinct from [`crate::BackendCapabilities`], which is fixed construction-time: a backend may be
/// capable of choice decisions yet currently unavailable. Callers should consult health
/// before dispatch and treat [`Health::Degraded`] as usable-but-suspect.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Health {
    /// The backend is serving normally.
    Ready,
    /// The backend is serving, with a stated caveat (e.g. running on a fallback device).
    Degraded {
        /// Why the backend is degraded.
        reason: String,
    },
    /// The backend is not serving; dispatch will fail with
    /// `BackendError::Unavailable` until its health changes.
    Unavailable {
        /// Why the backend is unavailable.
        reason: String,
    },
}

impl Health {
    /// Returns `true` if the backend is currently willing to serve requests.
    #[must_use]
    pub fn is_serving(&self) -> bool {
        matches!(self, Self::Ready | Self::Degraded { .. })
    }
}

impl fmt::Display for Health {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ready => f.write_str("ready"),
            Self::Degraded { reason } => write!(f, "degraded: {reason}"),
            Self::Unavailable { reason } => write!(f, "unavailable: {reason}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serving_states() {
        assert!(Health::Ready.is_serving());
        assert!(
            Health::Degraded {
                reason: "fallback device".into()
            }
            .is_serving()
        );
        assert!(
            !Health::Unavailable {
                reason: "model not loaded".into()
            }
            .is_serving()
        );
    }

    #[test]
    fn display_names_the_state() {
        assert_eq!(Health::Ready.to_string(), "ready");
        assert!(
            Health::Unavailable {
                reason: "offline".into()
            }
            .to_string()
            .contains("offline")
        );
    }
}
