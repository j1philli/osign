//! Strict JSON Canvas 1.0 conformance checks (https://jsoncanvas.org/spec/1.0/).
//! Violations are reported in the `json-canvas` error category.

use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Violation {
    pub path: String,
    pub message: String,
}

fn v(path: impl Into<String>, message: impl Into<String>) -> Violation {
    Violation {
        path: path.into(),
        message: message.into(),
    }
}

/// Integers are judged by value, as every JSON number is a double: `1.0` is
/// the integer 1, and magnitudes above 2^53 are not exact integers.
fn is_int(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(n))
        if n.as_f64().is_some_and(|f| f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_992.0))
}

fn check_color(path: &str, c: Option<&Value>, out: &mut Vec<Violation>) {
    match c {
        None => {}
        Some(Value::String(s)) => {
            let preset = matches!(s.as_str(), "1" | "2" | "3" | "4" | "5" | "6");
            let hex = s.starts_with('#')
                && matches!(s.len(), 4 | 7)
                && s[1..].chars().all(|c| c.is_ascii_hexdigit());
            if !preset && !hex {
                out.push(v(
                    path,
                    format!("color {s:?} is neither a preset \"1\"-\"6\" nor #RGB/#RRGGBB hex"),
                ));
            }
        }
        Some(_) => out.push(v(path, "color must be a string")),
    }
}

fn opt_str(path: &str, key: &str, o: &serde_json::Map<String, Value>, out: &mut Vec<Violation>) {
    if let Some(x) = o.get(key)
        && !x.is_string()
    {
        out.push(v(format!("{path}.{key}"), "must be a string"));
    }
}

fn req_str(path: &str, key: &str, o: &serde_json::Map<String, Value>, out: &mut Vec<Violation>) {
    match o.get(key) {
        Some(Value::String(_)) => {}
        _ => out.push(v(format!("{path}.{key}"), "required string")),
    }
}

fn one_of(
    path: &str,
    key: &str,
    o: &serde_json::Map<String, Value>,
    allowed: &[&str],
    out: &mut Vec<Violation>,
) {
    if let Some(x) = o.get(key)
        && !x.as_str().is_some_and(|s| allowed.contains(&s))
    {
        out.push(v(
            format!("{path}.{key}"),
            format!("must be one of {allowed:?}"),
        ));
    }
}

/// Returns every way `doc` deviates from JSON Canvas 1.0. Empty = conformant.
/// Extra keys are allowed (the spec does not forbid them).
pub fn validate(doc: &Value) -> Vec<Violation> {
    let mut out = Vec::new();
    let Some(top) = doc.as_object() else {
        return vec![v("$", "top level must be an object")];
    };
    let mut node_ids = HashSet::new();
    match top.get("nodes") {
        None => {}
        Some(Value::Array(nodes)) => {
            for (i, n) in nodes.iter().enumerate() {
                let p = format!("nodes[{i}]");
                let Some(o) = n.as_object() else {
                    out.push(v(&p, "node must be an object"));
                    continue;
                };
                match o.get("id").and_then(Value::as_str) {
                    Some(id) => {
                        if !node_ids.insert(id.to_string()) {
                            out.push(v(&p, format!("duplicate node id {id:?}")));
                        }
                    }
                    None => out.push(v(format!("{p}.id"), "required string")),
                }
                for k in ["x", "y", "width", "height"] {
                    if !is_int(o.get(k)) {
                        out.push(v(format!("{p}.{k}"), "required integer"));
                    }
                }
                check_color(&format!("{p}.color"), o.get("color"), &mut out);
                match o.get("type").and_then(Value::as_str) {
                    Some("text") => req_str(&p, "text", o, &mut out),
                    Some("file") => {
                        req_str(&p, "file", o, &mut out);
                        if let Some(s) = o.get("subpath")
                            && !s.as_str().is_some_and(|s| s.starts_with('#'))
                        {
                            out.push(v(
                                format!("{p}.subpath"),
                                "must be a string starting with '#'",
                            ));
                        }
                    }
                    Some("link") => req_str(&p, "url", o, &mut out),
                    Some("group") => {
                        opt_str(&p, "label", o, &mut out);
                        opt_str(&p, "background", o, &mut out);
                        one_of(
                            &p,
                            "backgroundStyle",
                            o,
                            &["cover", "ratio", "repeat"],
                            &mut out,
                        );
                    }
                    Some(t) => out.push(v(
                        format!("{p}.type"),
                        format!("unknown node type {t:?} (text|file|link|group)"),
                    )),
                    None => out.push(v(format!("{p}.type"), "required string")),
                }
            }
        }
        Some(_) => out.push(v("nodes", "must be an array")),
    }
    match top.get("edges") {
        None => {}
        Some(Value::Array(edges)) => {
            let mut edge_ids = HashSet::new();
            for (i, e) in edges.iter().enumerate() {
                let p = format!("edges[{i}]");
                let Some(o) = e.as_object() else {
                    out.push(v(&p, "edge must be an object"));
                    continue;
                };
                match o.get("id").and_then(Value::as_str) {
                    Some(id) => {
                        if !edge_ids.insert(id.to_string()) {
                            out.push(v(&p, format!("duplicate edge id {id:?}")));
                        }
                    }
                    None => out.push(v(format!("{p}.id"), "required string")),
                }
                for k in ["fromNode", "toNode"] {
                    match o.get(k).and_then(Value::as_str) {
                        Some(id) if node_ids.contains(id) => {}
                        Some(id) => out.push(v(
                            format!("{p}.{k}"),
                            format!("references missing node {id:?}"),
                        )),
                        None => out.push(v(format!("{p}.{k}"), "required string")),
                    }
                }
                for k in ["fromSide", "toSide"] {
                    one_of(&p, k, o, &["top", "right", "bottom", "left"], &mut out);
                }
                for k in ["fromEnd", "toEnd"] {
                    one_of(&p, k, o, &["none", "arrow"], &mut out);
                }
                check_color(&format!("{p}.color"), o.get("color"), &mut out);
                opt_str(&p, "label", o, &mut out);
            }
        }
        Some(_) => out.push(v("edges", "must be an array")),
    }
    out
}
