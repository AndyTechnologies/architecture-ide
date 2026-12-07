//! Conversion between the typed domain metadata and `serde_json::Value`.
//!
//! The domain owns the metadata model — [`MetadataMap`], [`MetadataValue`],
//! [`FiniteFloat`] and the schema version — and deliberately has no JSON
//! dependency. This module is the frontier where that model meets a concrete
//! serialisation: it turns domain metadata into JSON and back, and it is the only
//! place in the workspace where that translation lives, so no caller reimplements
//! it.
//!
//! **Transport never sees the domain metadata type directly.** A transport carries
//! bytes or a JSON-shaped value and converts through this module; the typed domain
//! value stays the source of truth inside the domain and its consumers.
//!
//! The conversion is total in the domain-to-JSON direction and fallible in the
//! JSON-to-domain direction, because a `serde_json::Value` can hold shapes the
//! domain model cannot represent: an integer beyond `i64`, or (from a non-JSON
//! source) a non-finite float.

use architecture_domain::{FiniteFloat, MetadataError, MetadataMap, MetadataValue};
use serde_json::{Map, Number, Value};

/// Error raised when a JSON value cannot become domain metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MetadataConversionError {
    /// The JSON number is a float that the domain refuses (not finite).
    ///
    /// `serde_json` cannot itself produce a non-finite number, so this exists to
    /// map the domain invariant faithfully at the boundary instead of unwrapping.
    NonFiniteFloat,
    /// The JSON number is an integer outside the `i64` range the domain stores.
    ///
    /// It is rejected rather than approximated as a float, so no precision is lost
    /// silently.
    IntegerOutOfRange,
    /// A bare value was converted as if it were a metadata map.
    ExpectedObject,
}

impl std::fmt::Display for MetadataConversionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFiniteFloat => write!(
                f,
                "metadata float must be finite: NaN and infinity have no canonical encoding"
            ),
            Self::IntegerOutOfRange => {
                write!(f, "JSON integer is outside the i64 metadata range")
            }
            Self::ExpectedObject => write!(f, "metadata map requires a JSON object"),
        }
    }
}

impl std::error::Error for MetadataConversionError {}

impl From<MetadataError> for MetadataConversionError {
    fn from(error: MetadataError) -> Self {
        match error {
            MetadataError::NonFiniteFloat => Self::NonFiniteFloat,
            // `MetadataError` is `#[non_exhaustive]`. The finite-float rule is the
            // only rejection the domain has; a future reason gets its own arm here.
            // Until then a value the domain refuses is reported through the typed
            // error rather than panicking.
            _ => Self::NonFiniteFloat,
        }
    }
}

/// Convert a metadata map into a JSON object.
///
/// The key order of the result is the map's order, so the encoding is
/// deterministic.
#[must_use]
pub fn to_json(map: &MetadataMap) -> Value {
    Value::Object(to_json_object(map))
}

/// Convert a single metadata value into a JSON value.
#[must_use]
pub fn to_json_value(value: &MetadataValue) -> Value {
    match value {
        MetadataValue::Null => Value::Null,
        MetadataValue::Bool(flag) => Value::Bool(*flag),
        MetadataValue::Int(number) => Value::Number(Number::from(*number)),
        // `FiniteFloat` guarantees the number has a JSON representation; the
        // fallback is unreachable and kept so the conversion never panics.
        MetadataValue::Float(finite) => {
            Number::from_f64(finite.get()).map_or(Value::Null, Value::Number)
        }
        MetadataValue::Str(text) => Value::String(text.clone()),
        MetadataValue::List(items) => {
            Value::Array(items.iter().map(to_json_value).collect::<Vec<_>>())
        }
        MetadataValue::Nested(nested) => to_json(nested),
    }
}

/// Convert a JSON object into a metadata map.
pub fn from_json(value: &Value) -> Result<MetadataMap, MetadataConversionError> {
    match value {
        Value::Object(object) => from_json_object(object),
        _ => Err(MetadataConversionError::ExpectedObject),
    }
}

/// Convert a single JSON value into a metadata value.
pub fn from_json_value(value: &Value) -> Result<MetadataValue, MetadataConversionError> {
    match value {
        Value::Null => Ok(MetadataValue::Null),
        Value::Bool(flag) => Ok(MetadataValue::Bool(*flag)),
        Value::Number(number) => from_json_number(number),
        Value::String(text) => Ok(MetadataValue::Str(text.clone())),
        Value::Array(items) => items
            .iter()
            .map(from_json_value)
            .collect::<Result<Vec<_>, _>>()
            .map(MetadataValue::List),
        Value::Object(object) => from_json_object(object).map(MetadataValue::Nested),
    }
}

fn to_json_object(map: &MetadataMap) -> Map<String, Value> {
    map.iter()
        .map(|(key, value)| (key.clone(), to_json_value(value)))
        .collect()
}

fn from_json_object(object: &Map<String, Value>) -> Result<MetadataMap, MetadataConversionError> {
    let mut entries = Vec::with_capacity(object.len());
    for (key, value) in object {
        entries.push((key.clone(), from_json_value(value)?));
    }
    Ok(entries.into_iter().collect())
}

fn from_json_number(number: &Number) -> Result<MetadataValue, MetadataConversionError> {
    if let Some(integer) = number.as_i64() {
        return Ok(MetadataValue::Int(integer));
    }
    if number.is_u64() {
        // A `u64` above `i64::MAX`: the domain stores `i64`, and reading it as an
        // `f64` would round it, so it is refused.
        return Err(MetadataConversionError::IntegerOutOfRange);
    }
    let float = number
        .as_f64()
        .ok_or(MetadataConversionError::IntegerOutOfRange)?;
    FiniteFloat::new(float)
        .map(MetadataValue::Float)
        .map_err(MetadataConversionError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested() -> MetadataMap {
        let mut map = MetadataMap::new();
        map.insert("count", MetadataValue::Int(2));
        map.insert("flag", MetadataValue::Bool(true));
        map
    }

    /// One representative of each variant, paired with its JSON encoding.
    fn every_variant() -> Vec<(MetadataValue, Value)> {
        vec![
            (MetadataValue::Null, serde_json::json!(null)),
            (MetadataValue::Bool(true), serde_json::json!(true)),
            (MetadataValue::Int(-9), serde_json::json!(-9)),
            (
                MetadataValue::Float(FiniteFloat::new(1.5).unwrap()),
                serde_json::json!(1.5),
            ),
            (
                MetadataValue::Str("text".to_string()),
                serde_json::json!("text"),
            ),
            (
                MetadataValue::List(vec![MetadataValue::Null, MetadataValue::Int(1)]),
                serde_json::json!([null, 1]),
            ),
            (
                MetadataValue::Nested(nested()),
                serde_json::json!({"count": 2, "flag": true}),
            ),
        ]
    }

    /// Every variant, in both directions: domain to JSON produces the declared
    /// shape, and JSON to domain recovers the identical value.
    #[test]
    fn every_variant_converts_in_both_directions() {
        let variants = every_variant();
        assert_eq!(
            variants.len(),
            7,
            "Null, Bool, Int, Float, Str, List, Nested"
        );

        for (domain, json) in variants {
            assert_eq!(
                to_json_value(&domain),
                json,
                "domain to JSON for {domain:?}"
            );
            assert_eq!(
                from_json_value(&json).unwrap(),
                domain,
                "JSON to domain for {json}"
            );
        }
    }

    /// A map carrying every variant converts in both directions with a defined key
    /// order, so the encoding is byte-stable.
    #[test]
    fn a_metadata_map_converts_in_both_directions_with_a_defined_key_order() {
        let mut map = MetadataMap::new();
        for (index, (domain, _)) in every_variant().into_iter().enumerate() {
            map.insert(format!("v{index}"), domain);
        }

        let json = to_json(&map);

        assert_eq!(
            json.to_string(),
            r#"{"v0":null,"v1":true,"v2":-9,"v3":1.5,"v4":"text","v5":[null,1],"v6":{"count":2,"flag":true}}"#
        );
        assert_eq!(from_json(&json).unwrap(), map);
        assert_eq!(to_json(&from_json(&json).unwrap()), json);
        assert_eq!(to_json(&MetadataMap::new()), serde_json::json!({}));
        assert_eq!(
            from_json(&serde_json::json!({})).unwrap(),
            MetadataMap::new()
        );
    }

    /// An integral float stays a float: it is never narrowed to an integer by the
    /// JSON round trip.
    #[test]
    fn an_integral_float_does_not_become_an_integer() {
        let domain = MetadataValue::Float(FiniteFloat::new(2.0).unwrap());
        let json = to_json_value(&domain);

        assert_eq!(json, serde_json::json!(2.0));
        assert_eq!(from_json_value(&json).unwrap(), domain);
        assert_ne!(from_json_value(&json).unwrap(), MetadataValue::Int(2));
    }

    /// Integers outside the domain's `i64` range are refused instead of being
    /// rounded, in a bare value and inside a map, and the map conversion stores
    /// nothing on rejection.
    #[test]
    fn integers_outside_the_i64_range_are_rejected() {
        let number = serde_json::json!(u64::MAX);

        assert_eq!(
            from_json_value(&number).unwrap_err(),
            MetadataConversionError::IntegerOutOfRange
        );
        assert_eq!(
            from_json(&serde_json::json!({"big": u64::MAX})).unwrap_err(),
            MetadataConversionError::IntegerOutOfRange
        );
        assert!(
            from_json(&serde_json::json!({"ok": 1, "big": u64::MAX})).is_err(),
            "a map carrying an out-of-range integer must be refused as a whole"
        );
        assert!(from_json(&serde_json::json!({"ok": 1})).is_ok());
    }

    /// A bare value is not a metadata map, and the domain's float rule is mapped
    /// rather than unwrapped.
    #[test]
    fn a_non_object_is_not_a_metadata_map() {
        assert_eq!(
            from_json(&serde_json::json!([1, 2])).unwrap_err(),
            MetadataConversionError::ExpectedObject
        );
        assert_eq!(
            MetadataConversionError::from(MetadataError::NonFiniteFloat),
            MetadataConversionError::NonFiniteFloat
        );
    }

    /// Each error says what went wrong, in the words the domain uses for floats.
    #[test]
    fn conversion_errors_explain_themselves() {
        assert_eq!(
            MetadataConversionError::NonFiniteFloat.to_string(),
            "metadata float must be finite: NaN and infinity have no canonical encoding"
        );
        assert_eq!(
            MetadataConversionError::IntegerOutOfRange.to_string(),
            "JSON integer is outside the i64 metadata range"
        );
        assert_eq!(
            MetadataConversionError::ExpectedObject.to_string(),
            "metadata map requires a JSON object"
        );
    }
}
