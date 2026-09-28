//! Backend configuration (todo.md Phase 3).
//!
//! [`BackendConfig`] is a heterogeneous, schema-less parameter map — the same `Value`
//! vocabulary as request input — so that every backend can be constructed from a single
//! serialisable configuration shape without this crate knowing any backend's schema.
//! Backends validate their own parameters at construction and report problems as
//! `BackendError::InvalidConfiguration`.

use tpt_intellect_core::Value;

use crate::error::BackendError;

/// A key/value configuration map for constructing a backend.
///
/// Values are checked lazily by the backend's own constructor; typed accessors here only
/// enforce that the *shape* matches (e.g. `get_f64` on a text value is an
/// `InvalidConfiguration` error, not a parse).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackendConfig {
    params: Vec<(String, Value)>,
}

impl BackendConfig {
    /// Constructs an empty configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces a parameter.
    #[must_use]
    pub fn with_param(mut self, key: impl Into<String>, value: Value) -> Self {
        self.set_param(key.into(), value);
        self
    }

    /// Adds or replaces a parameter in place.
    pub fn set_param(&mut self, key: String, value: Value) {
        match self
            .params
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(slot) => slot.1 = value,
            None => self.params.push((key, value)),
        }
    }

    /// The raw value stored under `key`, if any.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.params
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    /// A text parameter: `None` when unset, `InvalidConfiguration` when set to a non-text
    /// value.
    pub fn get_string(&self, key: &str) -> Result<Option<String>, BackendError> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Text(text)) => Ok(Some(text.clone())),
            Some(other) => Err(type_error(key, other, "text")),
        }
    }

    /// A boolean parameter: `None` when unset, `InvalidConfiguration` when set to a
    /// non-boolean value.
    pub fn get_bool(&self, key: &str) -> Result<Option<bool>, BackendError> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Bool(flag)) => Ok(Some(*flag)),
            Some(other) => Err(type_error(key, other, "boolean")),
        }
    }

    /// A numeric parameter: `None` when unset, `InvalidConfiguration` when set to a
    /// non-numeric value.
    pub fn get_f64(&self, key: &str) -> Result<Option<f64>, BackendError> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Number(number)) => Ok(Some(*number)),
            Some(other) => Err(type_error(key, other, "number")),
        }
    }

    /// A non-negative integer parameter, stored as a number.
    pub fn get_u64(&self, key: &str) -> Result<Option<u64>, BackendError> {
        match self.get_f64(key)? {
            None => Ok(None),
            Some(value) if value >= 0.0 && value.fract() == 0.0 && value <= u64::MAX as f64 => {
                Ok(Some(value as u64))
            }
            Some(value) => Err(BackendError::InvalidConfiguration {
                reason: format!("parameter '{key}' must be a non-negative integer, got {value}"),
            }),
        }
    }

    /// The number of parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.params.len()
    }

    /// Returns `true` if the configuration is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.params.is_empty()
    }
}

fn type_error(key: &str, value: &Value, expected: &str) -> BackendError {
    BackendError::InvalidConfiguration {
        reason: format!("parameter '{key}' must be {expected}, got {value:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_round_trip_by_type() {
        let config = BackendConfig::new()
            .with_param("model", Value::Text("reference".into()))
            .with_param("temperature", Value::Number(0.7))
            .with_param("strict", Value::Bool(true))
            .with_param("workers", Value::Number(4.0));

        assert_eq!(
            config.get_string("model").unwrap().as_deref(),
            Some("reference")
        );
        assert_eq!(config.get_f64("temperature").unwrap(), Some(0.7));
        assert_eq!(config.get_bool("strict").unwrap(), Some(true));
        assert_eq!(config.get_u64("workers").unwrap(), Some(4));
        assert_eq!(config.len(), 4);
    }

    #[test]
    fn unset_keys_are_none_not_errors() {
        let config = BackendConfig::new();
        assert!(config.get_string("missing").unwrap().is_none());
        assert!(config.get_f64("missing").unwrap().is_none());
        assert!(config.get_bool("missing").unwrap().is_none());
        assert!(config.get_u64("missing").unwrap().is_none());
    }

    #[test]
    fn wrong_types_are_configuration_errors() {
        let config = BackendConfig::new().with_param("strict", Value::Text("yes".into()));
        let error = config.get_bool("strict").unwrap_err();
        assert!(matches!(error, BackendError::InvalidConfiguration { .. }));
        assert!(config.get_u64("strict").is_err());
    }

    #[test]
    fn u64_rejects_fractions_negatives_and_overflow() {
        let config = BackendConfig::new()
            .with_param("fraction", Value::Number(1.5))
            .with_param("negative", Value::Number(-1.0))
            .with_param("huge", Value::Number(f64::MAX));
        assert!(config.get_u64("fraction").is_err());
        assert!(config.get_u64("negative").is_err());
        assert!(config.get_u64("huge").is_err());
    }

    #[test]
    fn set_param_replaces_existing_keys() {
        let mut config = BackendConfig::new().with_param("model", Value::Text("a".into()));
        config.set_param("model".into(), Value::Text("b".into()));
        assert_eq!(config.len(), 1);
        assert_eq!(config.get_string("model").unwrap().as_deref(), Some("b"));
    }
}
