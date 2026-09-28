//! Identity and configuration records for provenance (todo.md Phase 12).

use tpt_intellect_core::BackendId;

use tpt_intellect_cache::digest::Fnv1a;

/// The model that produced a decision, as provenance records it (todo.md Phase 12, "record
/// model identity/version").
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModelIdentity {
    /// The model's name.
    pub name: String,
    /// The model's version.
    pub version: String,
    /// The model family or architecture, where meaningful.
    pub architecture: Option<String>,
}

impl ModelIdentity {
    /// Constructs model identity.
    #[must_use]
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            architecture: None,
        }
    }

    /// Declares the architecture.
    #[must_use]
    pub fn with_architecture(mut self, architecture: impl Into<String>) -> Self {
        self.architecture = Some(architecture.into());
        self
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        digest.write_str(&self.name);
        digest.write_str(&self.version);
        match &self.architecture {
            Some(architecture) => {
                digest.write_bool(true);
                digest.write_str(architecture);
            }
            None => digest.write_bool(false),
        }
    }
}

/// The configuration that influenced a decision (todo.md Phase 12, "record configuration").
///
/// Entries are kept sorted and de-duplicated by key, so the record — and its digest — is
/// independent of the order settings were declared in. Values are strings: configuration
/// provenance records *what was in force*, in a form that renders into logs unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConfigRecord {
    entries: Vec<(String, String)>,
}

impl ConfigRecord {
    /// An empty record.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces an entry.
    #[must_use]
    pub fn with_entry(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.set_entry(key.into(), value.into());
        self
    }

    /// Adds or replaces an entry in place.
    pub fn set_entry(&mut self, key: String, value: String) {
        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(slot) => slot.1 = value,
            None => self.entries.push((key, value)),
        }
        self.entries.sort_by(|a, b| a.0.cmp(&b.0));
    }

    /// The recorded entries, sorted by key.
    #[must_use]
    pub fn entries(&self) -> &[(String, String)] {
        &self.entries
    }

    /// The value recorded under `key`, if any.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no configuration was recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        digest.write_len(self.entries.len());
        for (key, value) in &self.entries {
            digest.write_str(key);
            digest.write_str(value);
        }
    }
}

/// The backend identity as provenance records it — a thin wrapper keeping the digest
/// encoding in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordedBackend(pub BackendId);

impl RecordedBackend {
    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        digest.write_str(&self.0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_entries_are_sorted_and_deduplicated() {
        let record = ConfigRecord::new()
            .with_entry("confidence.target", "0.9")
            .with_entry("cascade.gate", "information_gain")
            .with_entry("confidence.target", "0.95");

        assert_eq!(record.len(), 2);
        assert_eq!(
            record.get("confidence.target"),
            Some("0.95"),
            "last write wins"
        );
        let keys: Vec<&str> = record
            .entries()
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(keys, ["cascade.gate", "confidence.target"], "sorted by key");
    }

    #[test]
    fn model_identity_carries_architecture() {
        let identity = ModelIdentity::new("jev-reference", "0.1.0").with_architecture("edge-style");
        assert_eq!(identity.name, "jev-reference");
        assert_eq!(identity.architecture.as_deref(), Some("edge-style"));
        let _ = RecordedBackend(BackendId::new("x"));
    }
}
