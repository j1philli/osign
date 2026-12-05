//! The document manifest (`document.json`) of the directory form.
//!
//! ```json
//! {
//!   "osign": { "version": "0.2.0", "id": "doc-1", "name": "Checkout" },
//!   "pages": [ { "id": "page-1", "name": "Flows", "file": "pages/page-1.canvas" } ]
//! }
//! ```

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::codec::HEADER_KEYS;
use crate::error::{Error, ErrorKind};
use crate::json::{self, ordered};

/// Canonical key order of a page entry.
pub const PAGE_KEYS: &[&str] = &["id", "name", "file"];

/// True if `path` is a safe document-relative path: `/`-separated, not
/// absolute, no empty, `.` or `..` segments, no backslashes, no URI scheme.
pub fn is_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
}

/// Every problem with a manifest. Empty means valid.
pub fn validate(v: &Value) -> Vec<Error> {
    let mut out = Vec::new();
    let m = ErrorKind::Manifest;
    let Some(top) = v.as_object() else {
        return vec![Error::new(m, "$", "top level must be an object")];
    };
    match top.get("osign") {
        Some(Value::Object(h)) => {
            if let Err(e) = crate::version::check(h.get("version"), "osign") {
                out.push(e);
            }
            for k in ["id", "name"] {
                if h.get(k).is_some_and(|v| !v.is_string()) {
                    out.push(Error::new(m, format!("osign.{k}"), "must be a string"));
                }
            }
        }
        Some(_) => out.push(Error::new(m, "osign", "must be an object")),
        None => out.push(Error::new(m, "osign", "required")),
    }
    match top.get("pages") {
        Some(Value::Array(pages)) => {
            let mut ids = HashSet::new();
            let mut files = HashSet::new();
            for (i, page) in pages.iter().enumerate() {
                let p = format!("pages[{i}]");
                let Some(o) = page.as_object() else {
                    out.push(Error::new(m, p, "must be an object"));
                    continue;
                };
                for k in PAGE_KEYS {
                    if !o.get(*k).is_some_and(Value::is_string) {
                        out.push(Error::new(m, format!("{p}.{k}"), "required string"));
                    }
                }
                if let Some(id) = o.get("id").and_then(Value::as_str)
                    && !ids.insert(id)
                {
                    out.push(Error::new(
                        ErrorKind::DuplicateId,
                        &p,
                        format!("duplicate page id {id:?}"),
                    ));
                }
                if let Some(file) = o.get("file").and_then(Value::as_str) {
                    if !is_relative_path(file) {
                        out.push(Error::new(
                            m,
                            format!("{p}.file"),
                            format!("{file:?} is not a document-relative path"),
                        ));
                    } else if !files.insert(file) {
                        out.push(Error::new(
                            m,
                            format!("{p}.file"),
                            format!("{file:?} is listed twice"),
                        ));
                    }
                }
            }
        }
        Some(_) => out.push(Error::new(m, "pages", "must be an array")),
        None => out.push(Error::new(m, "pages", "required")),
    }
    out
}

/// The canonical value of a manifest object.
pub fn to_value(top: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    if let Some(Value::Object(h)) = top.get("osign") {
        out.insert("osign".into(), ordered(h, HEADER_KEYS));
    }
    if let Some(Value::Array(pages)) = top.get("pages") {
        let pages = pages
            .iter()
            .map(|p| match p {
                Value::Object(o) => ordered(o, PAGE_KEYS),
                other => json::sort_deep(other),
            })
            .collect();
        out.insert("pages".into(), Value::Array(pages));
    }
    if let Value::Object(rest) = json::ordered_skipping(top, &[], &["osign", "pages"]) {
        out.extend(rest);
    }
    Value::Object(out)
}

/// Validates a manifest and returns its canonical bytes.
pub fn canonicalize(bytes: &[u8]) -> Result<String, Error> {
    let v = json::parse_strict(bytes)?;
    if let Some(e) = validate(&v).into_iter().next() {
        return Err(e);
    }
    Ok(json::to_canonical_text(&to_value(
        v.as_object().expect("validated"),
    )))
}
