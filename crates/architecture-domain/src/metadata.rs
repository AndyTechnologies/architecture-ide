//! Typed, key-ordered, versioned metadata for domain attributes.
//!
//! Language and adapter metadata used to be carried as `serde_json::Value`, which
//! made the domain depend on a JSON implementation and left key order undefined.
//! [`MetadataMap`] and [`MetadataValue`] replace it with a closed, typed model:
//!
//! - the map is a [`BTreeMap`], so the canonical encoding has a defined key order
//!   and two maps built from the same pairs encode to identical bytes;
//! - the value is a closed enum, so nothing outside the declared shape can be
//!   stored in domain state;
//! - floats are [`FiniteFloat`], so a canonical encoding can never carry `NaN` or
//!   an infinity;
//! - the encoding is delimited by [`METADATA_SCHEMA_VERSION`].
//!
//! This module holds no JSON, no validation beyond the finite-float rule and no
//! business rules. Converting between this model and a JSON representation is a
//! frontier concern and lives in `architecture-models`.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::BTreeMap;
use std::fmt;

/// Version of the canonical metadata encoding.
///
/// A consumer that reads metadata stamps this version in whatever carrier it
/// uses, so a later change to the model is distinguishable rather than silently
/// misinterpreted. It is the schema of [`MetadataMap`], not of any enclosing
/// message.
pub const METADATA_SCHEMA_VERSION: u32 = 1;

/// Error raised when a metadata value cannot be represented canonically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MetadataError {
    /// A float was `NaN` or an infinity. Neither has a canonical encoding, so the
    /// value is rejected instead of being smuggled into domain state.
    NonFiniteFloat,
}

impl fmt::Display for MetadataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteFloat => write!(
                f,
                "metadata float must be finite: NaN and infinity have no canonical encoding"
            ),
        }
    }
}

impl std::error::Error for MetadataError {}

/// A floating point value guaranteed to be finite.
///
/// The inner number is private, so the only ways to build one are [`Self::new`]
/// and deserialisation, and both reject `NaN` and the infinities. That makes the
/// "no non-finite float in domain state" invariant structural rather than a
/// convention.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FiniteFloat(f64);

impl FiniteFloat {
    /// Build a finite float, or reject the value with [`MetadataError::NonFiniteFloat`].
    pub fn new(value: f64) -> Result<Self, MetadataError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(MetadataError::NonFiniteFloat)
        }
    }

    /// The number as an `f64`.
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for FiniteFloat {
    type Error = MetadataError;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<FiniteFloat> for f64 {
    fn from(value: FiniteFloat) -> Self {
        value.get()
    }
}

impl Serialize for FiniteFloat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for FiniteFloat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f64::deserialize(deserializer)?;
        Self::new(value).map_err(de::Error::custom)
    }
}

/// A single metadata value.
///
/// The variants are the whole vocabulary: unknown shapes cannot be stored, which
/// is what "typed" buys over an untyped JSON value. Integers are `i64`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MetadataValue {
    /// An explicit absence.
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
    List(Vec<MetadataValue>),
    /// A nested map with the same ordering and typing guarantees.
    Nested(MetadataMap),
}

impl MetadataValue {
    /// Build a float value, rejecting `NaN` and the infinities.
    pub fn float(value: f64) -> Result<Self, MetadataError> {
        FiniteFloat::new(value).map(Self::Float)
    }
}

impl From<bool> for MetadataValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for MetadataValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<FiniteFloat> for MetadataValue {
    fn from(value: FiniteFloat) -> Self {
        Self::Float(value)
    }
}

impl From<String> for MetadataValue {
    fn from(value: String) -> Self {
        Self::Str(value)
    }
}

impl From<&str> for MetadataValue {
    fn from(value: &str) -> Self {
        Self::Str(value.to_string())
    }
}

impl From<Vec<MetadataValue>> for MetadataValue {
    fn from(value: Vec<MetadataValue>) -> Self {
        Self::List(value)
    }
}

impl From<MetadataMap> for MetadataValue {
    fn from(value: MetadataMap) -> Self {
        Self::Nested(value)
    }
}

/// An ordered, typed map of metadata entries.
///
/// Backed by a [`BTreeMap`] on purpose: the canonical encoding needs a defined key
/// order, and an incidental map order would make two equal maps encode to
/// different bytes. The type serialises transparently as a plain object, so field
/// shapes on the wire keep the form they had before the type was introduced; what
/// changes is that the content is typed and the key order is the key order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MetadataMap(BTreeMap<String, MetadataValue>);

impl MetadataMap {
    /// The encoding version this map serialises under.
    pub const SCHEMA_VERSION: u32 = METADATA_SCHEMA_VERSION;

    /// An empty map.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Insert an entry, returning the value it replaced.
    pub fn insert(
        &mut self,
        key: impl Into<String>,
        value: impl Into<MetadataValue>,
    ) -> Option<MetadataValue> {
        self.0.insert(key.into(), value.into())
    }

    /// The value stored under `key`, if any.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&MetadataValue> {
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
    pub fn iter(&self) -> impl Iterator<Item = (&String, &MetadataValue)> {
        self.0.iter()
    }

    /// The underlying ordered map.
    #[must_use]
    pub fn as_map(&self) -> &BTreeMap<String, MetadataValue> {
        &self.0
    }

    /// Consume the wrapper, yielding the underlying ordered map.
    #[must_use]
    pub fn into_map(self) -> BTreeMap<String, MetadataValue> {
        self.0
    }
}

impl From<BTreeMap<String, MetadataValue>> for MetadataMap {
    fn from(value: BTreeMap<String, MetadataValue>) -> Self {
        Self(value)
    }
}

impl FromIterator<(String, MetadataValue)> for MetadataMap {
    fn from_iter<I: IntoIterator<Item = (String, MetadataValue)>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for MetadataMap {
    type Item = (String, MetadataValue);
    type IntoIter = std::collections::btree_map::IntoIter<String, MetadataValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a MetadataMap {
    type Item = (&'a String, &'a MetadataValue);
    type IntoIter = std::collections::btree_map::Iter<'a, String, MetadataValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::node::NodeAttributes;

    fn metadata(pairs: &[(&str, MetadataValue)]) -> MetadataMap {
        let mut map = MetadataMap::new();
        for (key, value) in pairs {
            map.insert(*key, value.clone());
        }
        map
    }

    /// Same pairs, different insertion order: equal maps and byte-identical
    /// canonical encodings, so no incidental map order can leak into an encoding.
    #[test]
    fn metadata_maps_with_the_same_pairs_in_any_order_are_equal_and_encode_identically() {
        let ascending = metadata(&[
            ("alpha", MetadataValue::Int(1)),
            ("beta", MetadataValue::Str("two".to_string())),
            (
                "gamma",
                MetadataValue::List(vec![MetadataValue::Null, MetadataValue::Bool(true)]),
            ),
        ]);
        let scrambled = metadata(&[
            (
                "gamma",
                MetadataValue::List(vec![MetadataValue::Null, MetadataValue::Bool(true)]),
            ),
            ("beta", MetadataValue::Str("two".to_string())),
            ("alpha", MetadataValue::Int(1)),
        ]);

        assert_eq!(ascending, scrambled);
        assert_eq!(ascending.len(), 3);

        let left = serde_json::to_string(&ascending).unwrap();
        let right = serde_json::to_string(&scrambled).unwrap();
        assert_eq!(left, right);
        assert_eq!(left, r#"{"alpha":1,"beta":"two","gamma":[null,true]}"#);
    }

    /// A float that is not finite has no canonical encoding, so construction
    /// rejects it with the typed error and nothing is inserted.
    #[test]
    fn non_finite_floats_are_rejected_with_a_typed_error() {
        for non_finite in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                MetadataValue::float(non_finite).unwrap_err(),
                MetadataError::NonFiniteFloat
            );
            assert_eq!(
                FiniteFloat::new(non_finite).unwrap_err(),
                MetadataError::NonFiniteFloat
            );
        }

        assert_eq!(
            MetadataError::NonFiniteFloat.to_string(),
            "metadata float must be finite: NaN and infinity have no canonical encoding"
        );

        // A rejected float leaves the map unchanged: nothing is stored.
        let mut map = MetadataMap::new();
        if let Ok(value) = MetadataValue::float(f64::NAN) {
            map.insert("ratio", value);
        }
        assert!(map.is_empty(), "a rejected float must not reach the map");
        assert!(map.get("ratio").is_none());

        assert_eq!(
            MetadataValue::float(1.5).unwrap(),
            MetadataValue::Float(FiniteFloat::new(1.5).unwrap())
        );
        assert_eq!(FiniteFloat::new(1.5).unwrap().get(), 1.5);
        assert!(MetadataValue::float(0.0).is_ok());
    }

    /// Nested maps and lists survive serialisation unchanged, including the empty
    /// containers and a list inside a list.
    #[test]
    fn nested_and_list_values_survive_a_serde_round_trip() {
        let mut inner = MetadataMap::new();
        inner.insert("flag", MetadataValue::Bool(false));
        inner.insert("count", MetadataValue::Int(-7));

        let mut outer = MetadataMap::new();
        outer.insert("nested", MetadataValue::Nested(inner));
        outer.insert(
            "list",
            MetadataValue::List(vec![
                MetadataValue::Null,
                MetadataValue::Str("text".to_string()),
                MetadataValue::Float(FiniteFloat::new(2.25).unwrap()),
                MetadataValue::List(vec![MetadataValue::Int(1)]),
                MetadataValue::Nested(MetadataMap::new()),
            ]),
        );

        let json = serde_json::to_string(&outer).unwrap();
        let recovered: MetadataMap = serde_json::from_str(&json).unwrap();

        assert_eq!(recovered, outer);
        assert_eq!(
            json,
            r#"{"list":[null,"text",2.25,[1],{}],"nested":{"count":-7,"flag":false}}"#
        );
    }

    /// The encoding is versioned and the version travels with the type, so a
    /// consumer can tell which metadata schema it is reading.
    #[test]
    fn metadata_schema_version_delimits_the_encoding() {
        assert_eq!(METADATA_SCHEMA_VERSION, 1);
        assert_eq!(MetadataMap::SCHEMA_VERSION, METADATA_SCHEMA_VERSION);
    }

    /// The attribute map is flattened into the node encoding, so the typed values
    /// must survive that path too.
    #[test]
    fn node_attributes_carry_metadata_extras_through_a_serde_round_trip() {
        let mut extra = MetadataMap::new();
        extra.insert("loc", MetadataValue::Int(42));
        extra.insert(
            "tags",
            MetadataValue::List(vec![MetadataValue::Str("a".to_string())]),
        );

        let attributes = NodeAttributes {
            language: Some("rust".to_string()),
            extension: None,
            ecosystem: None,
            version: None,
            is_workspace_root: None,
            features: None,
            extra,
        };

        let json = serde_json::to_string(&attributes).unwrap();
        let recovered: NodeAttributes = serde_json::from_str(&json).unwrap();

        assert_eq!(recovered, attributes);
        assert!(
            json.contains(r#""loc":42"#),
            "flattened extras missing: {json}"
        );
        assert!(
            json.contains(r#""tags":["a"]"#),
            "flattened list extra missing: {json}"
        );
    }
}
