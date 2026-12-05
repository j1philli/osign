//! Migration from osign 0.1 (flat `parentId`, absolute float geometry,
//! `frame`/`shape`/… node types, `fromNodeId` edges) to osign 0.2.
//!
//! The rules are normative: specification § "Migration from 0.1".

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::error::{Error, ErrorKind, fail};
use crate::model::{Document, Node, OSIGN_VERSION, Transform};

/// Top-level 0.1 keys the migration consumes. Every other top-level key is
/// carried over unchanged.
const V01_TOP_KEYS: &[&str] = &[
    "osign_version",
    "canvas_version",
    "id",
    "name",
    "meta",
    "resources",
    "nodes",
    "edges",
];

/// True if `v` is an osign 0.1 file: its `osign_version` starts with `0.1`.
pub fn is_v01(v: &Value) -> bool {
    v.get("osign_version")
        .and_then(Value::as_str)
        .is_some_and(|s| s == "0.1" || s.starts_with("0.1."))
}

/// Converts an osign 0.1 document to an osign 0.2 document.
pub fn migrate_v01(v: &Value) -> Result<Document, Error> {
    let Some(top) = v.as_object() else {
        return fail(ErrorKind::Structure, "$", "top level must be an object");
    };
    if !is_v01(v) {
        return fail(
            ErrorKind::Version,
            "osign_version",
            "not an osign 0.1 file (expected `osign_version` 0.1.x)",
        );
    }
    let mut header = Map::new();
    header.insert("version".into(), OSIGN_VERSION.into());
    for k in ["id", "name", "meta", "resources"] {
        if let Some(x) = top.get(k) {
            header.insert(k.into(), x.clone());
        }
    }
    header.insert("migratedFrom".into(), top["osign_version"].clone());

    let empty = vec![];
    let raw_nodes = match top.get("nodes") {
        None => &empty,
        Some(Value::Array(a)) => a,
        Some(_) => return fail(ErrorKind::Structure, "nodes", "must be an array"),
    };
    let abs: HashMap<&str, (f64, f64)> = raw_nodes
        .iter()
        .filter_map(|n| {
            Some((
                n.get("id")?.as_str()?,
                (
                    n.get("x").and_then(Value::as_f64).unwrap_or(0.0),
                    n.get("y").and_then(Value::as_f64).unwrap_or(0.0),
                ),
            ))
        })
        .collect();

    let mut ids = HashSet::new();
    let mut nodes: Vec<(f64, usize, Node)> = Vec::new();
    for (i, n) in raw_nodes.iter().enumerate() {
        let Some(mut o) = n.as_object().cloned() else {
            return fail(
                ErrorKind::Structure,
                format!("nodes[{i}]"),
                "must be an object",
            );
        };
        let s = |o: &mut Map<String, Value>, k: &str| {
            o.remove(k).and_then(|v| v.as_str().map(String::from))
        };
        let f = |o: &mut Map<String, Value>, k: &str| {
            o.remove(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
        };
        let Some(id) = s(&mut o, "id") else {
            return fail(ErrorKind::Structure, format!("nodes[{i}].id"), "required");
        };
        if !ids.insert(id.clone()) {
            return fail(
                ErrorKind::DuplicateId,
                format!("nodes[{i}]"),
                format!("duplicate node id {id:?}"),
            );
        }
        let ty = s(&mut o, "type").unwrap_or_else(|| "group".into());
        let (x, y, width, height) = (
            f(&mut o, "x"),
            f(&mut o, "y"),
            f(&mut o, "width").max(0.0),
            f(&mut o, "height").max(0.0),
        );
        let z = o.remove("z_index").and_then(|v| v.as_f64()).unwrap_or(0.0);
        // A parent that does not exist leaves the node a root at its absolute position.
        let parent = s(&mut o, "parentId").filter(|p| abs.contains_key(p.as_str()));
        o.remove("children");
        let label = s(&mut o, "label");
        let file = s(&mut o, "file");

        let kind = match ty.as_str() {
            "shape" => "rect".to_string(),
            other => other.to_string(),
        };
        let (px, py) = parent
            .as_deref()
            .and_then(|p| abs.get(p))
            .copied()
            .unwrap_or((0.0, 0.0));
        let mut node = Node {
            id,
            kind,
            parent,
            transform: Transform {
                x: x - px,
                y: y - py,
                width,
                height,
                rotation: 0.0,
            },
            file,
            ..Default::default()
        };
        // In 0.1 a text node's label *was* its content.
        if ty == "text" {
            node.text = Some(label.unwrap_or_default());
            // 0.1 viewers wrapped inside the fixed box and ellipsized the last visible line.
            o.insert(
                "text".into(),
                json!({ "autoResize": "none", "truncate": "ending" }),
            );
        } else {
            node.label = label;
        }
        if let Some(Value::Object(mut st)) = o.remove("style") {
            if let Some(fill) = st.remove("fill") {
                st.insert("fills".into(), json!([{ "type": "solid", "color": fill }]));
            }
            if let Some(stroke) = st.remove("stroke") {
                st.insert(
                    "strokes".into(),
                    json!([{ "type": "solid", "color": stroke }]),
                );
            }
            if let Some(r) = st.remove("borderRadius") {
                st.insert("cornerRadius".into(), r);
            }
            node.style = st;
        }
        // layout, component, data and anything unknown move under `osign`.
        node.osign_extra = o;
        nodes.push((z, i, node));
    }
    // 0.1 ordered siblings by z_index, then array position.
    nodes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));

    let parent_of: HashMap<String, Option<String>> = nodes
        .iter()
        .map(|(_, _, n)| (n.id.clone(), n.parent.clone()))
        .collect();
    let mut edges = Vec::new();
    for e in top.get("edges").and_then(Value::as_array).unwrap_or(&empty) {
        let Some(mut o) = e.as_object().cloned() else {
            continue;
        };
        let from = o.remove("fromNodeId").or_else(|| o.remove("fromNode"));
        let to = o.remove("toNodeId").or_else(|| o.remove("toNode"));
        // "contains" edges duplicated the parent relation; 0.2 uses `osign.parent`.
        let is_containment = o.get("label").and_then(Value::as_str) == Some("contains")
            && to
                .as_ref()
                .and_then(Value::as_str)
                .and_then(|t| parent_of.get(t))
                .cloned()
                .flatten()
                .as_deref()
                == from.as_ref().and_then(Value::as_str);
        if is_containment {
            continue;
        }
        let mut out = Map::new();
        out.insert("id".into(), o.remove("id").unwrap_or(Value::Null));
        out.insert("fromNode".into(), from.unwrap_or(Value::Null));
        out.insert("toNode".into(), to.unwrap_or(Value::Null));
        if let Some(l) = o.remove("label") {
            out.insert("label".into(), l);
        }
        if !o.is_empty() {
            out.insert("osign".into(), Value::Object(o));
        }
        edges.push(out);
    }

    let extra = top
        .iter()
        .filter(|(k, _)| !V01_TOP_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut doc = Document {
        header,
        nodes: nodes.into_iter().map(|(_, _, n)| n).collect(),
        edges,
        extra,
    };
    doc.canonicalize_order();
    Ok(doc)
}

/// Reads 0.1 bytes (strict JSON) and returns canonical 0.2 bytes.
pub fn migrate_bytes(bytes: &[u8]) -> Result<String, Error> {
    let v = crate::json::parse_strict(bytes)?;
    migrate_v01(&v).map(|d| crate::codec::write(&d))
}
