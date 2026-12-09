//! Typed, key-ordered attributes for IR facts (RFC-002 §8.12, §8.3, G-12).
//!
//! This is the IR's own attribute container. It is deliberately **not** the domain's
//! `MetadataMap` (`crates/architecture-domain/src/metadata.rs`): `architecture-ir`
//! depends on no workspace crate (DR-001), and §8.12 closes by stating that "the IR
//! keeps its own namespaced attribute path ... because `architecture-ir` does not
//! depend on Domain and a shared container crate would create the edge DR-001
//! refused". The two models therefore share the invariants below and no code.
//!
//! # Invariants (the six of §8.12, applied to the IR)
//!
//! 1. **`BTreeMap`, never `HashMap`.** Iteration is key order, so equal attributes
//!    produce identical bytes whatever the construction order (FR-IR-017,
//!    NFR-IR-001).
//! 2. **Finite floats only.** `NaN`, `+inf` and `-inf` are rejected **at
//!    construction** by [`FiniteFloat::new`] and [`AttributeValue::float`], so a
//!    canonical encoding can never contain a non-finite value and equality over
//!    attributes is total. A rejected float leaves the map unchanged, because the
//!    value that would hold it never exists.
//! 3. **Closed value domain with explicit `Null`.** Seven variants and no catch-all;
//!    `Null` is a value, and `Null` and an absent key are different facts. An
//!    unknown namespace is preserved as a `String`/`Nested` value rather than
//!    re-parsed (FR-IR-015).
//! 4. **No separate schema version.** §8.12 invariant 4 says a metadata shape change
//!    is a schema-version event **inside the IR schema axis**, so the encoding is
//!    delimited by [`crate::fact::IR_SCHEMA_VERSION`] on the document and not by a
//!    fifth constant here.
//! 5. **No crate dependency.** `BTreeMap`, `Vec` and the primitives are `std`.
//! 6. **Namespaced keys.** Attribute keys name their owner (`rust:visibility`,
//!    `cargo:dev`; §8.3, §8.10). The convention is documented, not enforced: the
//!    registry of namespaces belongs to the producers (RFC-003/RFC-004) and
//!    rejecting an unknown namespace here would break FR-IR-015's preservation.
//!
//! # Encoding
//!
//! Each value starts with a one-byte type tag, so the framing of a document never
//! depends on the shape of a neighbouring value:
//!
//! | Tag | Value | Payload |
//! | --- | --- | --- |
//! | `0x00` | `Null` | none |
//! | `0x01` | `Bool` | `0` or `1` |
//! | `0x02` | `Int` | 8 bytes, big-endian |
//! | `0x03` | `Float` | the 8 IEEE-754 bits, big-endian |
//! | `0x04` | `Str` | length-prefixed UTF-8 |
//! | `0x05` | `List` | 8-byte count, then the values |
//! | `0x06` | `Nested` | 8-byte entry count, then `(key, value)` pairs |
//!
//! A new variant is a new tag **and** a schema-version event (§8.12 invariant 3), so
//! the tag space is never reused.

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use std::collections::BTreeMap;
use std::fmt;

/// A type tag of [`AttributeValue`] in the canonical encoding.
mod tag {
    /// `AttributeValue::Null`.
    pub const NULL: u8 = 0x00;
    /// `AttributeValue::Bool`.
    pub const BOOL: u8 = 0x01;
    /// `AttributeValue::Int`.
    pub const INT: u8 = 0x02;
    /// `AttributeValue::Float`.
    pub const FLOAT: u8 = 0x03;
    /// `AttributeValue::Str`.
    pub const STR: u8 = 0x04;
    /// `AttributeValue::List`.
    pub const LIST: u8 = 0x05;
    /// `AttributeValue::Nested`.
    pub const NESTED: u8 = 0x06;
}

/// Error raised when an attribute value cannot be represented canonically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AttributeError {
    /// A float was `NaN` or an infinity. Neither has a canonical encoding, so the
    /// value is rejected instead of being smuggled into the document.
    NonFiniteFloat,
}

impl fmt::Display for AttributeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteFloat => write!(
                formatter,
                "attribute float must be finite: NaN and infinity have no canonical encoding"
            ),
        }
    }
}

impl std::error::Error for AttributeError {}

/// A floating point value guaranteed to be finite.
///
/// The inner number is private, so the only way to build one is [`Self::new`] and it
/// rejects `NaN` and the infinities. That makes "no non-finite float in a canonical
/// encoding" structural rather than a convention (§8.12 invariant 2).
///
/// Equality is **bit-pattern equality**, not IEEE-754 arithmetic equality. The two
/// differ in exactly one case — `0.0` and `-0.0` compare equal as numbers but encode
/// to different bytes — and FR-IR-017 requires that equal contents produce identical
/// bytes, so equality has to follow the encoding. `NaN` is excluded by construction,
/// which is what makes the relation total and lets [`Eq`] hold.
#[derive(Debug, Clone, Copy)]
pub struct FiniteFloat(f64);

impl PartialEq for FiniteFloat {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for FiniteFloat {}

impl FiniteFloat {
    /// Build a finite float, or reject the value with
    /// [`AttributeError::NonFiniteFloat`].
    pub fn new(value: f64) -> Result<Self, AttributeError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(AttributeError::NonFiniteFloat)
        }
    }

    /// The number as an `f64`.
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for FiniteFloat {
    type Error = AttributeError;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<FiniteFloat> for f64 {
    fn from(value: FiniteFloat) -> Self {
        value.get()
    }
}

/// A single attribute value.
///
/// The variants are the whole vocabulary: nothing outside this shape can be stored
/// in a fact, which is what "typed" buys over an untyped JSON value (§8.12
/// invariant 3). Integers are `i64`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeValue {
    /// An explicit absence, distinct from an absent key.
    Null,
    /// A boolean.
    Bool(bool),
    /// A signed integer.
    Int(i64),
    /// A finite float, validated at construction.
    Float(FiniteFloat),
    /// A string.
    Str(String),
    /// An ordered sequence.
    List(Vec<AttributeValue>),
    /// A nested map with the same ordering and typing guarantees.
    Nested(AttributeMap),
}

impl AttributeValue {
    /// Build a float value, rejecting `NaN` and the infinities.
    pub fn float(value: f64) -> Result<Self, AttributeError> {
        FiniteFloat::new(value).map(Self::Float)
    }
}

impl From<bool> for AttributeValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for AttributeValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<FiniteFloat> for AttributeValue {
    fn from(value: FiniteFloat) -> Self {
        Self::Float(value)
    }
}

impl From<String> for AttributeValue {
    fn from(value: String) -> Self {
        Self::Str(value)
    }
}

impl From<&str> for AttributeValue {
    fn from(value: &str) -> Self {
        Self::Str(value.to_string())
    }
}

impl From<Vec<AttributeValue>> for AttributeValue {
    fn from(value: Vec<AttributeValue>) -> Self {
        Self::List(value)
    }
}

impl From<AttributeMap> for AttributeValue {
    fn from(value: AttributeMap) -> Self {
        Self::Nested(value)
    }
}

impl CanonicalEncode for AttributeValue {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        match self {
            Self::Null => encoder.push_u8(tag::NULL),
            Self::Bool(value) => {
                encoder.push_u8(tag::BOOL);
                encoder.push_bool(*value);
            }
            Self::Int(value) => {
                encoder.push_u8(tag::INT);
                encoder.push_i64(*value);
            }
            Self::Float(value) => {
                encoder.push_u8(tag::FLOAT);
                encoder.push_finite_float(*value);
            }
            Self::Str(value) => {
                encoder.push_u8(tag::STR);
                encoder.push_str(value);
            }
            Self::List(values) => {
                encoder.push_u8(tag::LIST);
                encoder.push_len(values.len());
                for value in values {
                    value.encode_canonical(encoder);
                }
            }
            Self::Nested(map) => {
                encoder.push_u8(tag::NESTED);
                map.encode_canonical(encoder);
            }
        }
    }
}

/// An ordered map of namespaced attribute entries.
///
/// Backed by a [`BTreeMap`] on purpose: the canonical encoding needs a defined key
/// order, and an incidental map order would make two equal maps encode to different
/// bytes (§8.12 invariant 1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttributeMap(BTreeMap<String, AttributeValue>);

impl AttributeMap {
    /// An empty map.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Insert an entry, returning the value it replaced.
    pub fn insert(
        &mut self,
        key: impl Into<String>,
        value: impl Into<AttributeValue>,
    ) -> Option<AttributeValue> {
        self.0.insert(key.into(), value.into())
    }

    /// The value stored under `key`, if any.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&AttributeValue> {
        self.0.get(key)
    }

    /// Number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the map holds no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Iterate the entries in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &AttributeValue)> {
        self.0.iter()
    }

    /// The underlying ordered map.
    #[must_use]
    pub fn as_map(&self) -> &BTreeMap<String, AttributeValue> {
        &self.0
    }
}

impl From<BTreeMap<String, AttributeValue>> for AttributeMap {
    fn from(value: BTreeMap<String, AttributeValue>) -> Self {
        Self(value)
    }
}

impl FromIterator<(String, AttributeValue)> for AttributeMap {
    fn from_iter<I: IntoIterator<Item = (String, AttributeValue)>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl CanonicalEncode for AttributeMap {
    fn encode_canonical(&self, encoder: &mut CanonicalEncoder) {
        encoder.push_len(self.0.len());
        for (key, value) in &self.0 {
            encoder.push_str(key);
            value.encode_canonical(encoder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tag table in the module documentation is part of the pinned layout, so it
    /// is asserted byte by byte: neither a reordered variant nor a reused tag can
    /// pass this test unnoticed.
    #[test]
    fn value_type_tags_are_the_documented_ones() {
        assert_eq!(AttributeValue::Null.canonical_bytes(), [0x00]);
        assert_eq!(AttributeValue::Bool(true).canonical_bytes(), [0x01, 0x01]);
        assert_eq!(AttributeValue::Bool(false).canonical_bytes(), [0x01, 0x00]);

        let mut int = vec![0x02];
        int.extend_from_slice(&1_i64.to_be_bytes());
        assert_eq!(AttributeValue::from(1_i64).canonical_bytes(), int);

        let mut float = vec![0x03];
        float.extend_from_slice(&1.5_f64.to_bits().to_be_bytes());
        assert_eq!(AttributeValue::float(1.5).unwrap().canonical_bytes(), float);

        let mut string = vec![0x04];
        string.extend_from_slice(&1_u64.to_be_bytes());
        string.push(b'a');
        assert_eq!(AttributeValue::from("a").canonical_bytes(), string);

        let mut list = vec![0x05];
        list.extend_from_slice(&1_u64.to_be_bytes());
        list.push(0x00);
        assert_eq!(
            AttributeValue::from(vec![AttributeValue::Null]).canonical_bytes(),
            list
        );

        let mut nested = vec![0x06];
        nested.extend_from_slice(&1_u64.to_be_bytes());
        nested.extend_from_slice(&1_u64.to_be_bytes());
        nested.push(b'a');
        nested.push(0x00);
        assert_eq!(
            AttributeValue::from(AttributeMap::from_iter([(
                "a".to_string(),
                AttributeValue::Null
            )]))
            .canonical_bytes(),
            nested
        );
    }

    /// Equal attributes encode identically whatever the insertion order, including
    /// the nested map.
    #[test]
    fn key_order_replaces_insertion_order() {
        let mut forward = AttributeMap::new();
        forward.insert("a:first", 1_i64);
        forward.insert(
            "b:second",
            AttributeValue::from(attribute_map(&[("c", 3_i64.into()), ("d", 4_i64.into())])),
        );
        forward.insert("e:third", "x");

        let mut backward = AttributeMap::new();
        backward.insert("e:third", "x");
        backward.insert(
            "b:second",
            AttributeValue::from(attribute_map(&[("d", 4_i64.into()), ("c", 3_i64.into())])),
        );
        backward.insert("a:first", 1_i64);

        assert_eq!(forward.canonical_bytes(), backward.canonical_bytes());
        assert_eq!(forward.canonical_hash(), backward.canonical_hash());
        assert_eq!(forward, backward);

        let keys: Vec<&str> = forward.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, vec!["a:first", "b:second", "e:third"]);
    }

    /// `Null` and an absent key are different facts (§8.12 invariant 3).
    #[test]
    fn explicit_null_is_not_an_absent_key() {
        let with_null = attribute_map(&[("a", AttributeValue::Null)]);
        let absent = AttributeMap::new();

        assert!(with_null.get("a").is_some());
        assert!(absent.get("a").is_none());
        assert_ne!(with_null.canonical_bytes(), absent.canonical_bytes());
    }

    fn attribute_map(pairs: &[(&str, AttributeValue)]) -> AttributeMap {
        AttributeMap::from_iter(
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_string(), value.clone())),
        )
    }
}
