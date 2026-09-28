//! The canonical request representation underlying deterministic cache keys (todo.md Phase 2).
//!
//! Two [`IntelligenceRequest`]s describe the same question to a deterministic backend when
//! their semantically meaningful content is equal. `CanonicalRequest` is a normalised view of
//! a request whose equality is exactly that semantic equality:
//!
//! * structured values are canonicalised field-order-insensitively ([`CanonicalValue`]);
//! * numbers are compared by bit pattern, so no two distinct `f64` bit patterns are ever
//!   conflated (and none are silently rejected — see [`CanonicalNumber`]);
//! * free-form capability tags, declared as a *set*, are sorted and de-duplicated;
//! * candidate order is *preserved*, because it is semantically significant (the first two
//!   candidates of a comparison request are its left- and right-hand sides).
//!
//! Canonical requests are [`Eq`] by construction, and every field contributes to a
//! collision-resistant digest ([`crate::key::CacheKey`]) through an explicit, endianness-stable
//! encoding.

use tpt_intellect_core::{DecisionKind, IntelligenceRequest, Value};

use crate::digest::Fnv1a;

/// A `f64` compared by bit pattern.
///
/// Ordinary `f64` equality is unsuitable for cache identity in both directions: `NaN != NaN`
/// would make identical inputs compare unequal, and bit-distinct values are not guaranteed to
/// produce distinct results from a backend. Keying on the bit pattern is therefore both sound
/// (bit-identical input ⇒ deterministic backend ⇒ identical result) and precise (no two
/// distinct patterns are conflated). As a consequence `0.0` and `-0.0` are *distinct* cache
/// identities — a deliberately conservative choice, because a backend is free to treat them
/// differently.
#[derive(Debug, Clone, Copy)]
pub struct CanonicalNumber(f64);

impl CanonicalNumber {
    /// Wraps `value` by bit pattern.
    #[must_use]
    pub fn new(value: f64) -> Self {
        Self(value)
    }

    /// Reconstructs a number from the bit pattern produced by [`CanonicalNumber::bits`].
    #[must_use]
    pub fn from_bits(bits: u64) -> Self {
        Self(f64::from_bits(bits))
    }

    /// Returns the underlying `f64`.
    #[must_use]
    pub fn value(self) -> f64 {
        self.0
    }

    /// Returns the bit pattern this number is identified by.
    #[must_use]
    pub fn bits(self) -> u64 {
        self.0.to_bits()
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        digest.write_u64(self.bits());
    }
}

impl PartialEq for CanonicalNumber {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for CanonicalNumber {}

#[cfg(feature = "serde")]
impl serde::Serialize for CanonicalNumber {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Serialised as the raw bit pattern: unlike a bare `f64` this survives NaN payloads
        // through formats (such as JSON) that have no NaN representation.
        serializer.serialize_u64(self.bits())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for CanonicalNumber {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bits = u64::deserialize(deserializer)?;
        Ok(Self::from_bits(bits))
    }
}

/// A schema-less structured value in canonical form: the cache-key counterpart of
/// [`tpt_intellect_core::Value`].
///
/// Canonicalisation is order-insensitive for [`CanonicalValue::Fields`] — the fields are
/// sorted by key at construction, so two values differing only in field order are equal.
/// Values that differ in any other way remain distinct.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum CanonicalValue {
    /// The absence of a value.
    Null,
    /// A boolean.
    Bool(bool),
    /// A numeric value, identified by bit pattern.
    Number(CanonicalNumber),
    /// An exact integer. Distinct from [`CanonicalValue::Number`] so that integers beyond
    /// `f64`'s exact range never collide through float rounding.
    Integer(i128),
    /// A text value.
    Text(String),
    /// An ordered list of values. Order is significant.
    List(Vec<CanonicalValue>),
    /// A set of named fields, sorted by field name. Duplicate field names are permitted and
    /// keep their input order after the stable sort.
    Fields(Vec<(String, CanonicalValue)>),
}

impl CanonicalValue {
    /// Canonicalises a schema-less [`Value`].
    #[must_use]
    pub fn from_value(value: &Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Bool(*b),
            Value::Number(n) => Self::Number(CanonicalNumber::new(*n)),
            Value::Text(text) => Self::Text(text.clone()),
            Value::List(items) => Self::List(items.iter().map(Self::from_value).collect()),
            Value::Fields(fields) => {
                let mut fields: Vec<(String, Self)> = fields
                    .iter()
                    .map(|(key, value)| (key.clone(), Self::from_value(value)))
                    .collect();
                // Stable sort: duplicate keys keep their input order, so the canonical form
                // remains a faithful, deterministic image of the input.
                fields.sort_by(|a, b| a.0.cmp(&b.0));
                Self::Fields(fields)
            }
            // `Value` is `#[non_exhaustive]`: a future `tpt-intellect-core` may add variants.
            // They are keyed under one reserved marker until this crate learns them — a
            // version-locked workspace keeps the two crates in step, so this arm exists to
            // keep forward compilation possible, never to conflate real content.
            _ => Self::Text("\u{0}unknown-value-variant".into()),
        }
    }

    /// Converts back into a schema-less [`Value`].
    ///
    /// Lossless for values canonicalised from a [`Value`]. An [`CanonicalValue::Integer`]
    /// that did not originate from a `Value` is rendered as its decimal text form, because
    /// `Value` has no exact integer variant; such a conversion is therefore not round-trip
    /// stable (`from_value(to_value(x)) != x` for those integers).
    #[must_use]
    pub fn to_value(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(b) => Value::Bool(*b),
            Self::Number(n) => Value::Number(n.value()),
            Self::Integer(i) => Value::Text(i.to_string()),
            Self::Text(text) => Value::Text(text.clone()),
            Self::List(items) => Value::List(items.iter().map(Self::to_value).collect()),
            Self::Fields(fields) => Value::Fields(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_value()))
                    .collect(),
            ),
        }
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        match self {
            Self::Null => digest.write_u8(0),
            Self::Bool(b) => {
                digest.write_u8(1);
                digest.write_bool(*b);
            }
            Self::Number(n) => {
                digest.write_u8(2);
                n.feed(digest);
            }
            Self::Integer(i) => {
                digest.write_u8(3);
                digest.write_u128(*i as u128);
            }
            Self::Text(text) => {
                digest.write_u8(4);
                digest.write_str(text);
            }
            Self::List(items) => {
                digest.write_u8(5);
                digest.write_len(items.len());
                for item in items {
                    item.feed(digest);
                }
            }
            Self::Fields(fields) => {
                digest.write_u8(6);
                digest.write_len(fields.len());
                for (key, value) in fields {
                    digest.write_str(key);
                    value.feed(digest);
                }
            }
        }
    }
}

/// A candidate value that can take part in a canonical request.
///
/// Implemented for the schema-less [`Value`] itself and for common primitives. Integer
/// implementations are exact; there is deliberately no `f32`-style lossy widening for integer
/// types, and no `u128` implementation (it cannot be represented exactly).
pub trait CanonicalCandidate {
    /// The canonical value representing this candidate in a cache key.
    #[must_use]
    fn canonical_form(&self) -> CanonicalValue;
}

impl CanonicalCandidate for Value {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::from_value(self)
    }
}

impl CanonicalCandidate for CanonicalValue {
    fn canonical_form(&self) -> CanonicalValue {
        self.clone()
    }
}

impl CanonicalCandidate for bool {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::Bool(*self)
    }
}

impl CanonicalCandidate for () {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::Null
    }
}

impl CanonicalCandidate for str {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::Text(self.to_owned())
    }
}

impl CanonicalCandidate for String {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::Text(self.clone())
    }
}

macro_rules! canonical_candidate_for_int {
    ($($t:ty),* $(,)?) => {
        $(
            impl CanonicalCandidate for $t {
                fn canonical_form(&self) -> CanonicalValue {
                    // Always exact: every integer type here is narrower than `i128`, and the
                    // widening cast preserves the value (sign-extending where unsigned).
                    CanonicalValue::Integer(*self as i128)
                }
            }
        )*
    };
}

canonical_candidate_for_int!(i8, i16, i32, i64, i128, u8, u16, u32, u64, usize, isize);

impl CanonicalCandidate for f32 {
    fn canonical_form(&self) -> CanonicalValue {
        // f32 → f64 is exact, so distinct f32 candidates stay distinct.
        CanonicalValue::Number(CanonicalNumber::new(f64::from(*self)))
    }
}

impl CanonicalCandidate for f64 {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::Number(CanonicalNumber::new(*self))
    }
}

impl<T: CanonicalCandidate + ?Sized> CanonicalCandidate for &T {
    fn canonical_form(&self) -> CanonicalValue {
        (*self).canonical_form()
    }
}

impl<T: CanonicalCandidate> CanonicalCandidate for Vec<T> {
    fn canonical_form(&self) -> CanonicalValue {
        CanonicalValue::List(
            self.iter()
                .map(CanonicalCandidate::canonical_form)
                .collect(),
        )
    }
}

/// The canonical form of an [`IntelligenceRequest`]: the unit of cache identity (todo.md
/// Phase 2, "canonical request representation").
///
/// Construct one with [`CanonicalRequest::from_request`]; two requests canonicalise equal
/// exactly when a deterministic backend would answer them identically. The canonical form is
/// deliberately independent of any backend: backend/model identity is mixed in separately by
/// [`crate::key::CacheKey`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CanonicalRequest {
    /// The canonicalised structured input.
    input: CanonicalValue,
    /// The kind of question asked.
    question: DecisionKind,
    /// The canonicalised candidates, in request order (order is significant: it fixes the
    /// left/right sides of a comparison).
    candidates: Vec<(Option<String>, CanonicalValue)>,
    /// The canonicalised supplementary evidence, in request order.
    evidence: Vec<CanonicalValue>,
    /// The free-form context string, taken verbatim.
    context: Option<String>,
    /// The requested minimum confidence, by bit pattern.
    minimum_confidence: Option<CanonicalNumber>,
    /// The maximum acceptable latency, in nanoseconds.
    max_latency_nanos: Option<u128>,
    /// Whether the request must be served locally.
    local_only: bool,
    /// The candidate bound.
    max_candidates: Option<u64>,
    /// The required capability tags, sorted and de-duplicated (they are a set).
    required_capabilities: Vec<String>,
}

impl CanonicalRequest {
    /// Canonicalises an intelligence request.
    #[must_use]
    pub fn from_request<T: CanonicalCandidate>(request: &IntelligenceRequest<T>) -> Self {
        let mut required_capabilities = request.constraints.required_capabilities.clone();
        required_capabilities.sort();
        required_capabilities.dedup();

        Self {
            input: CanonicalValue::from_value(&request.input.value),
            question: request.question,
            candidates: request
                .candidates
                .iter()
                .map(|candidate| (candidate.id.clone(), candidate.value.canonical_form()))
                .collect(),
            evidence: request
                .evidence
                .iter()
                .map(|evidence| CanonicalValue::from_value(&evidence.value))
                .collect(),
            context: request.context.clone(),
            minimum_confidence: request
                .confidence
                .map(|requirement| CanonicalNumber::new(requirement.minimum.value())),
            max_latency_nanos: request
                .constraints
                .max_latency
                .map(|latency| latency.as_nanos()),
            local_only: request.constraints.local_only,
            max_candidates: request.constraints.max_candidates.map(|bound| bound as u64),
            required_capabilities,
        }
    }

    /// The kind of question this request asks.
    #[must_use]
    pub fn question(&self) -> DecisionKind {
        self.question
    }

    /// The canonicalised structured input.
    #[must_use]
    pub fn input(&self) -> &CanonicalValue {
        &self.input
    }

    /// The number of candidates under consideration.
    #[must_use]
    pub fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    /// The requested minimum confidence, if any.
    #[must_use]
    pub fn minimum_confidence(&self) -> Option<f64> {
        self.minimum_confidence.map(CanonicalNumber::value)
    }

    /// The required capability tags, in canonical (sorted, de-duplicated) order.
    #[must_use]
    pub fn required_capabilities(&self) -> &[String] {
        &self.required_capabilities
    }

    /// Whether the request demands a local backend.
    #[must_use]
    pub fn is_local_only(&self) -> bool {
        self.local_only
    }

    /// Computes the canonical request digest under the stability contract of
    /// `digest::Fnv1a`: the same request always yields the same digest, across processes
    /// and releases. This is the input-side key for replay verification.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut digest = Fnv1a::new();
        digest.write_str("tpt-intellect/request/1");
        self.feed(&mut digest);
        digest.finish()
    }

    pub(crate) fn feed(&self, digest: &mut Fnv1a) {
        self.input.feed(digest);
        feed_decision_kind(digest, self.question);

        digest.write_len(self.candidates.len());
        for (id, value) in &self.candidates {
            match id {
                Some(id) => {
                    digest.write_bool(true);
                    digest.write_str(id);
                }
                None => digest.write_bool(false),
            }
            value.feed(digest);
        }

        digest.write_len(self.evidence.len());
        for evidence in &self.evidence {
            evidence.feed(digest);
        }

        match &self.context {
            Some(context) => {
                digest.write_bool(true);
                digest.write_str(context);
            }
            None => digest.write_bool(false),
        }

        match self.minimum_confidence {
            Some(confidence) => {
                digest.write_bool(true);
                confidence.feed(digest);
            }
            None => digest.write_bool(false),
        }

        match self.max_latency_nanos {
            Some(nanos) => {
                digest.write_bool(true);
                digest.write_u128(nanos);
            }
            None => digest.write_bool(false),
        }

        digest.write_bool(self.local_only);

        match self.max_candidates {
            Some(bound) => {
                digest.write_bool(true);
                digest.write_u64(bound);
            }
            None => digest.write_bool(false),
        }

        digest.write_len(self.required_capabilities.len());
        for capability in &self.required_capabilities {
            digest.write_str(capability);
        }
    }
}

fn feed_decision_kind(digest: &mut Fnv1a, question: DecisionKind) {
    // `DecisionKind` is `#[non_exhaustive]`, so unknown kinds (from future versions of
    // `tpt-intellect-core`) must still hash to something distinct rather than being conflated.
    let discriminant: u8 = match question {
        DecisionKind::Binary => 0,
        DecisionKind::Choice => 1,
        DecisionKind::Ranking => 2,
        DecisionKind::Score => 3,
        DecisionKind::Estimate => 4,
        DecisionKind::Classification => 5,
        DecisionKind::Prediction => 6,
        DecisionKind::Comparison => 7,
        _ => u8::MAX,
    };
    digest.write_u8(discriminant);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::time::Duration;
    use tpt_intellect_core::{
        Candidate, Confidence, ConfidenceRequirement, RequestConstraints, StructuredInput,
    };

    fn fields(pairs: &[(&str, f64)]) -> Value {
        Value::Fields(
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), Value::Number(*value)))
                .collect(),
        )
    }

    #[test]
    fn field_order_does_not_affect_canonical_equality() {
        let a = CanonicalValue::from_value(&fields(&[("x", 1.0), ("y", 2.0)]));
        let b = CanonicalValue::from_value(&fields(&[("y", 2.0), ("x", 1.0)]));
        assert_eq!(a, b);
    }

    #[test]
    fn field_content_still_matters() {
        let a = CanonicalValue::from_value(&fields(&[("x", 1.0), ("y", 2.0)]));
        let b = CanonicalValue::from_value(&fields(&[("x", 2.0), ("y", 1.0)]));
        assert_ne!(a, b);
    }

    #[test]
    fn numbers_are_keyed_by_bit_pattern() {
        assert_eq!(
            CanonicalNumber::new(f64::NAN),
            CanonicalNumber::new(f64::NAN)
        );
        assert_ne!(CanonicalNumber::new(0.0), CanonicalNumber::new(-0.0));

        // Two NaNs with different payloads are distinct identities.
        let other_nan = f64::from_bits(f64::NAN.to_bits() ^ 1);
        assert_ne!(
            CanonicalNumber::new(f64::NAN),
            CanonicalNumber::new(other_nan)
        );
    }

    #[test]
    fn number_bits_round_trip() {
        let n = CanonicalNumber::new(f64::NAN);
        assert_eq!(CanonicalNumber::from_bits(n.bits()), n);
    }

    #[test]
    fn integers_stay_exact_beyond_float_precision() {
        let a = CanonicalValue::Integer(i64::MAX as i128);
        let b = CanonicalValue::Integer((i64::MAX - 1) as i128);
        assert_ne!(a, b);
        assert_eq!(
            CanonicalValue::from_value(&Value::Number(f64::from(i32::MAX))),
            CanonicalValue::Number(CanonicalNumber::new(f64::from(i32::MAX)))
        );
    }

    #[test]
    fn to_value_is_lossless_for_canonicalisable_values() {
        let original = fields(&[("temperature", 21.5), ("ok", 1.0)]);
        let canonical = CanonicalValue::from_value(&original);
        let round_tripped = canonical.to_value();
        assert_eq!(CanonicalValue::from_value(&round_tripped), canonical);
    }

    #[test]
    fn candidate_order_is_preserved() {
        let base = StructuredInput::new(Value::Null);
        let request = |first: i32, second: i32| {
            IntelligenceRequest::new(base.clone(), DecisionKind::Comparison)
                .with_candidates(vec![Candidate::new(first), Candidate::new(second)])
        };
        let ab = CanonicalRequest::from_request(&request(1, 2));
        let ba = CanonicalRequest::from_request(&request(2, 1));
        assert_ne!(ab, ba);
        assert_eq!(ab, CanonicalRequest::from_request(&request(1, 2)));
    }

    #[test]
    fn capabilities_are_a_set_in_canonical_form() {
        let request = |caps: Vec<String>| {
            let constraints = RequestConstraints {
                required_capabilities: caps,
                ..RequestConstraints::default()
            };
            IntelligenceRequest::<()>::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
                .with_constraints(constraints)
        };
        let a = CanonicalRequest::from_request(&request(vec!["b".into(), "a".into(), "b".into()]));
        let b = CanonicalRequest::from_request(&request(vec!["a".into(), "b".into()]));
        assert_eq!(a, b);
        assert_eq!(a.required_capabilities(), ["a", "b"]);
    }

    #[test]
    fn constraint_fields_participate_in_identity() {
        let plain =
            IntelligenceRequest::<()>::new(StructuredInput::new(Value::Null), DecisionKind::Binary);
        let local =
            IntelligenceRequest::<()>::new(StructuredInput::new(Value::Null), DecisionKind::Binary)
                .with_confidence(ConfidenceRequirement::at_least(
                    Confidence::new(0.9).unwrap(),
                ))
                .with_constraints(RequestConstraints {
                    max_latency: Some(Duration::from_millis(10)),
                    local_only: true,
                    ..RequestConstraints::default()
                });

        assert_ne!(
            CanonicalRequest::from_request(&plain),
            CanonicalRequest::from_request(&local)
        );
        assert_eq!(
            CanonicalRequest::from_request(&local).minimum_confidence(),
            Some(0.9)
        );
        assert!(CanonicalRequest::from_request(&local).is_local_only());
        assert_eq!(CanonicalRequest::from_request(&plain).candidate_count(), 0);
    }

    proptest::proptest! {
        #[test]
        fn canonicalisation_is_deterministic(a in 0.0f64..100.0, b in 0.0f64..100.0) {
            let value = fields(&[("a", a), ("b", b)]);
            let first = CanonicalValue::from_value(&value);
            let second = CanonicalValue::from_value(&value);
            proptest::prop_assert_eq!(first, second);
        }
    }
}
