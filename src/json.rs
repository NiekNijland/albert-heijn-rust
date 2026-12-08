//! Strict accessors over generic JSON values, with the error semantics of the PHP `Json` class.

use std::fmt::Write as _;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::error::{Error, Reason, Result};

pub(crate) type Object = Map<String, Value>;

/// Looks up `key` and treats JSON `null` like a missing key (PHP `??`).
pub(crate) fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object()?.get(key).filter(|v| !v.is_null())
}

/// The root field of a lookup by id: `data: null` or a null field is `not_found`, a missing
/// field is a malformed response.
pub(crate) fn lookup_root<'a>(data: &'a Value, key: &str, what: &str) -> Result<&'a Value> {
    let not_found = || {
        Error::new(
            Reason::NotFound,
            format!("AH did not return the requested {what}."),
        )
    };
    match data {
        Value::Null => Err(not_found()),
        Value::Object(map) => match map.get(key) {
            Some(Value::Null) => Err(not_found()),
            Some(value) => Ok(value),
            None => Err(Error::malformed(false)),
        },
        _ => Err(Error::malformed(false)),
    }
}

/// The root field `key` of GraphQL `data` as an object value.
pub(crate) fn root_object(data: &Value, key: &str) -> Result<Value> {
    object(field(data, key), false).map(|o| Value::Object(o.clone()))
}

/// The root field `key` of GraphQL `data` as a list of objects.
pub(crate) fn root_objects(data: &Value, key: &str) -> Result<Vec<Value>> {
    owned_objects(field(data, key))
}

pub(crate) fn object(value: Option<&Value>, outcome_unknown: bool) -> Result<&Object> {
    value
        .and_then(Value::as_object)
        .ok_or_else(|| Error::malformed(outcome_unknown))
}

pub(crate) fn objects(value: Option<&Value>) -> Result<Vec<&Object>> {
    let items = value
        .and_then(Value::as_array)
        .ok_or_else(|| Error::malformed(false))?;

    items.iter().map(|item| object(Some(item), false)).collect()
}

pub(crate) fn owned_objects(value: Option<&Value>) -> Result<Vec<Value>> {
    objects(value).map(|list| list.into_iter().map(|o| Value::Object(o.clone())).collect())
}

pub(crate) fn string(value: Option<&Value>) -> Result<&str> {
    value
        .and_then(Value::as_str)
        .ok_or_else(|| Error::malformed(false))
}

pub(crate) fn unsigned(value: Option<&Value>, minimum: u64) -> Result<u64> {
    value
        .and_then(Value::as_u64)
        .filter(|n| *n >= minimum)
        .ok_or_else(|| Error::malformed(false))
}

pub(crate) fn boolean(value: Option<&Value>) -> Result<bool> {
    value
        .and_then(Value::as_bool)
        .ok_or_else(|| Error::malformed(false))
}

pub(crate) fn boolean_or(value: Option<&Value>, default: bool) -> Result<bool> {
    value.map_or(Ok(default), |v| boolean(Some(v)))
}

/// Converts a euro amount to cents: non-negative finite numbers only, rounded half away from
/// zero.
pub(crate) fn cents(value: Option<&Value>) -> Result<Option<u64>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Value::Number(number) = value else {
        return Err(Error::malformed(false));
    };
    if let Some(euros) = number.as_u64() {
        return euros
            .checked_mul(100)
            .map(Some)
            .ok_or_else(|| Error::malformed(false));
    }

    number
        .as_f64()
        .and_then(float_to_cents)
        .map(Some)
        .ok_or_else(|| Error::malformed(false))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is range checked to 0..=2^53 before the cast"
)]
fn float_to_cents(euros: f64) -> Option<u64> {
    let cents = (euros * 100.0).round();

    (euros.is_finite() && (0.0..=9_007_199_254_740_992.0).contains(&cents)).then_some(cents as u64)
}

/// Serialises a value as canonical JSON: declared key order, two space indent, unescaped
/// slashes and unicode, trailing newline. This is the format of the `golden/` files.
///
/// # Errors
///
/// Returns [`Error`] with reason `invalid_response` when the value cannot be serialised.
pub fn to_canonical_json<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    let mut json = serde_json::to_string_pretty(value).map_err(|_error| Error::malformed(false))?;
    json.push('\n');

    Ok(json)
}

/// Percent-encodes a string like PHP's `rawurlencode` (RFC 3986).
pub(crate) fn rfc3986(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }

    encoded
}

#[cfg(test)]
mod tests {
    use super::{cents, rfc3986};
    use serde_json::json;

    #[test]
    fn it_encodes_like_rawurlencode() {
        assert_eq!(rfc3986("a b/é~-._"), "a%20b%2F%C3%A9~-._");
    }

    #[test]
    fn it_rounds_cents_half_away_from_zero() {
        assert_eq!(cents(Some(&json!(2.675))).unwrap(), Some(268));
        assert_eq!(cents(None).unwrap(), None);
        assert!(cents(Some(&json!(-0.5))).is_err());
        assert!(cents(Some(&json!("1"))).is_err());
    }

    proptest::proptest! {
        #[test]
        fn it_only_emits_unreserved_characters_and_escapes(input in "\\PC*") {
            let encoded = rfc3986(&input);

            proptest::prop_assert!(encoded
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'%' | b'0'..=b'9' | b'A'..=b'F')));
        }

        #[test]
        fn it_never_panics_on_any_amount(amount in proptest::num::f64::ANY) {
            drop(cents(Some(&json!(amount))));
        }
    }
}
