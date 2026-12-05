//! Strict JSON input and canonical JSON output.
//!
//! Input: RFC 8259 JSON with no duplicate member names in any object. Numbers
//! are IEEE-754 doubles (I-JSON, RFC 7493); a number that overflows a double is
//! an error.
//!
//! Output: the bytes ECMAScript's `JSON.stringify(value, null, 2)` produces for
//! the same value with the same key order. Numbers are formatted by
//! ECMAScript's `Number::toString`, so `1.0` becomes `1`, `-0` becomes `0` and
//! `1e21` becomes `1e+21`. Strings escape only `"`, `\` and U+0000–U+001F
//! (`\b`, `\t`, `\n`, `\f`, `\r`, otherwise `\u00xx` in lowercase hex).

use std::fmt;

use serde::de::{Deserialize, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

use crate::error::{Error, ErrorKind};

/// Parses `bytes` as strict JSON: well-formed UTF-8 JSON with no duplicate
/// member names. Errors are in the [`ErrorKind::Json`] category.
pub fn parse_strict(bytes: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice::<Strict>(bytes)
        .map(|s| s.0)
        .map_err(|e| Error::new(ErrorKind::Json, "$", e.to_string()))
}

struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(Strict)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Value, E> {
        Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("number out of range"))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_owned()))
    }
    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut out = Vec::new();
        while let Some(Strict(v)) = seq.next_element()? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if out.contains_key(&key) {
                return Err(A::Error::custom(format!("duplicate member name {key:?}")));
            }
            let Strict(v) = map.next_value()?;
            out.insert(key, v);
        }
        Ok(Value::Object(out))
    }
}

/// Formats a number exactly as ECMAScript `Number::toString` does: the
/// shortest decimal that round-trips to the same double, integers without a
/// fraction, exponent notation only below 1e-6 or at 1e21 and above.
pub fn format_number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    assert!(v.is_finite(), "JSON numbers are finite");
    let sign = if v < 0.0 { "-" } else { "" };
    // Rust's `{:e}` writes the shortest round-trip digits: "d[.ddd]e[-]x".
    let sci = format!("{:e}", v.abs());
    let (mantissa, exp) = sci.split_once('e').expect("exponent form");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().expect("integer exponent") + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let e = if e >= 0 {
            format!("+{e}")
        } else {
            e.to_string()
        };
        if k == 1 {
            format!("{digits}e{e}")
        } else {
            format!("{}.{}e{e}", &digits[..1], &digits[1..])
        }
    };
    format!("{sign}{body}")
}

/// The canonical text of a JSON number value.
pub fn number_text(n: &Number) -> String {
    format_number(n.as_f64().expect("JSON numbers convert to f64"))
}

/// The canonical value of a JSON number: the double it denotes, as an exact
/// integer when it is integral and within ±2^53.
pub fn canonical_number(n: &Number) -> Number {
    let v = n.as_f64().expect("JSON numbers convert to f64");
    if v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
        Number::from(v as i64)
    } else {
        Number::from_f64(v).expect("finite")
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_value(v: &Value, depth: usize, out: &mut String) {
    let pad = |out: &mut String, d: usize| {
        for _ in 0..d {
            out.push_str("  ");
        }
    };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number_text(n)),
        Value::String(s) => write_string(s, out),
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Object(o) if o.is_empty() => out.push_str("{}"),
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                pad(out, depth + 1);
                write_value(item, depth + 1, out);
            }
            out.push('\n');
            pad(out, depth);
            out.push(']');
        }
        Value::Object(o) => {
            out.push_str("{\n");
            for (i, (k, item)) in o.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                pad(out, depth + 1);
                write_string(k, out);
                out.push_str(": ");
                write_value(item, depth + 1, out);
            }
            out.push('\n');
            pad(out, depth);
            out.push('}');
        }
    }
}

/// Serializes `v` with its keys in their current order, 2-space indentation
/// and canonical numbers and strings, followed by a single `\n`.
pub fn to_canonical_text(v: &Value) -> String {
    let mut out = String::new();
    write_value(v, 0, &mut out);
    out.push('\n');
    out
}

/// Recursively sorts object keys by their UTF-16 code units (the order
/// ECMAScript's `Array.prototype.sort` gives strings); arrays keep their order.
pub fn sort_deep(v: &Value) -> Value {
    match v {
        Value::Object(o) => ordered(o, &[]),
        Value::Array(a) => Value::Array(a.iter().map(sort_deep).collect()),
        Value::Number(n) => Value::Number(canonical_number(n)),
        other => other.clone(),
    }
}

/// Compares keys by UTF-16 code units.
pub fn key_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// An object with the `known` keys first (in that order, when present), then
/// every other key sorted by [`key_cmp`], skipping `skip`. Values are sorted
/// recursively.
pub fn ordered_skipping(src: &Map<String, Value>, known: &[&str], skip: &[&str]) -> Value {
    let mut out = Map::new();
    for k in known {
        if let Some(v) = src.get(*k) {
            out.insert((*k).to_owned(), sort_deep(v));
        }
    }
    let mut rest: Vec<&String> = src
        .keys()
        .filter(|k| !known.contains(&k.as_str()) && !skip.contains(&k.as_str()))
        .collect();
    rest.sort_by(|a, b| key_cmp(a, b));
    for k in rest {
        out.insert(k.clone(), sort_deep(&src[k]));
    }
    Value::Object(out)
}

/// [`ordered_skipping`] without skipped keys.
pub fn ordered(src: &Map<String, Value>, known: &[&str]) -> Value {
    ordered_skipping(src, known, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match_ecmascript() {
        for (v, s) in [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (320.5, "320.5"),
            (0.1, "0.1"),
            (0.1 + 0.2, "0.30000000000000004"),
            (100.0, "100"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.25e-7, "1.25e-7"),
            (9007199254740993.0, "9007199254740992"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
        ] {
            assert_eq!(format_number(v), s, "{v:?}");
        }
    }

    #[test]
    fn strings_match_json_stringify() {
        let mut out = String::new();
        write_string("a\"b\\c\n\t\u{1}\u{7f}é\u{2028}/", &mut out);
        assert_eq!(out, "\"a\\\"b\\\\c\\n\\t\\u0001\u{7f}é\u{2028}/\"");
    }

    #[test]
    fn duplicates_are_rejected_at_any_depth() {
        assert!(parse_strict(br#"{"a":1,"a":2}"#).is_err());
        assert!(parse_strict(br#"{"x":[{"b":{"c":1,"c":1}}]}"#).is_err());
        assert!(parse_strict(br#"{"a":1,"b":{"a":2}}"#).is_ok());
        assert!(parse_strict(br#"{"a":1e999}"#).is_err());
        assert!(parse_strict(br#"{"a":"\ud800"}"#).is_err());
    }

    #[test]
    fn keys_sort_by_utf16_code_units() {
        // U+1F600 sorts after U+FF5E by code point but before it in UTF-16.
        let mut keys = vec!["\u{1F600}", "\u{FF5E}", "a", "B", "aa"];
        keys.sort_by(|a, b| key_cmp(a, b));
        assert_eq!(keys, ["B", "a", "aa", "\u{1F600}", "\u{FF5E}"]);
    }
}
