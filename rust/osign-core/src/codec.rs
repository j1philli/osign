//! Reading and canonical writing of osign 0.2 pages.
//!
//! Reading is tolerant of edits made by plain JSON Canvas tools: when the
//! JSON Canvas layer of a node disagrees with what its `osign` layer derives,
//! the reader applies the edit and reports a [`Reconciliation`]. Writing is
//! canonical: the same document always produces the same bytes (specification
//! § "Canonical serialization").

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Number, Value};

use crate::error::{Error, ErrorKind, fail};
use crate::geom::{Affine, IntBox, int_box, local_matrix};
use crate::json::{self, ordered, ordered_skipping};
use crate::model::{Document, Node, OSIGN_VERSION, Transform, is_container_kind};

/// A change applied while reading because the JSON Canvas layer and the osign
/// layer disagreed: someone edited the file with a plain JSON Canvas tool.
#[derive(Debug, Clone, PartialEq)]
pub enum Reconciliation {
    /// A node without an `osign` layer was adopted (parent chosen by containment).
    Adopted { id: String, parent: Option<String> },
    /// The JSON Canvas box moved; the transform was translated.
    Moved { id: String },
    /// The JSON Canvas box changed size; the transform was resized.
    Resized { id: String },
    /// The JSON Canvas `color` changed; the style was updated.
    Recolored { id: String },
    /// The file's JSON Canvas `type` differs from the type derived from content.
    /// The derived type wins on write.
    Retyped {
        id: String,
        file_type: String,
        derived_type: String,
    },
    /// The node's parent does not exist; it became a root at its canvas position.
    Orphaned { id: String, missing_parent: String },
    /// The node closed a parent cycle; it became a root at its canvas position.
    CycleBroken { id: String },
}

impl Reconciliation {
    /// The node the change applies to.
    pub fn id(&self) -> &str {
        match self {
            Reconciliation::Adopted { id, .. }
            | Reconciliation::Moved { id }
            | Reconciliation::Resized { id }
            | Reconciliation::Recolored { id }
            | Reconciliation::Retyped { id, .. }
            | Reconciliation::Orphaned { id, .. }
            | Reconciliation::CycleBroken { id } => id,
        }
    }

    /// The specification's name for this kind of change: `adopted`, `moved`,
    /// `resized`, `recolored`, `retyped`, `orphaned` or `cycle-broken`.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Reconciliation::Adopted { .. } => "adopted",
            Reconciliation::Moved { .. } => "moved",
            Reconciliation::Resized { .. } => "resized",
            Reconciliation::Recolored { .. } => "recolored",
            Reconciliation::Retyped { .. } => "retyped",
            Reconciliation::Orphaned { .. } => "orphaned",
            Reconciliation::CycleBroken { .. } => "cycle-broken",
        }
    }
}

impl std::fmt::Display for Reconciliation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reconciliation::Adopted {
                id,
                parent: Some(p),
            } => {
                write!(f, "{id}: adopted plain JSON Canvas node into {p}")
            }
            Reconciliation::Adopted { id, parent: None } => {
                write!(f, "{id}: adopted plain JSON Canvas node as a root")
            }
            Reconciliation::Moved { id } => write!(f, "{id}: moved by a JSON Canvas edit"),
            Reconciliation::Resized { id } => write!(f, "{id}: resized by a JSON Canvas edit"),
            Reconciliation::Recolored { id } => write!(f, "{id}: recolored by a JSON Canvas edit"),
            Reconciliation::Retyped {
                id,
                file_type,
                derived_type,
            } => write!(
                f,
                "{id}: JSON Canvas type {file_type:?} will be written as {derived_type:?}"
            ),
            Reconciliation::Orphaned { id, missing_parent } => {
                write!(f, "{id}: parent {missing_parent:?} is missing; now a root")
            }
            Reconciliation::CycleBroken { id } => {
                write!(f, "{id}: closed a parent cycle; now a root")
            }
        }
    }
}

/// The result of reading a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub document: Document,
    pub reconciled: Vec<Reconciliation>,
    /// The file had no `osign` header: it is plain JSON Canvas, adopted whole.
    pub plain_json_canvas: bool,
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// What the JSON Canvas layer of a node said, kept for reconciliation.
struct Seen {
    ty: String,
    bx: IntBox,
    color: Option<String>,
    /// Geometry must be rebuilt from `bx` (adopted, orphaned or cycle-broken).
    from_canvas: bool,
    has_osign: bool,
    /// The node has a JSON Canvas `type`. JSON Canvas tools always write one,
    /// so a node with an `osign` layer and no `type` was never edited by one:
    /// its canvas layer is derived, never reconciled.
    canvas_layer: bool,
}

/// Reads a page from bytes: strict JSON, then [`from_value`].
pub fn read(bytes: &[u8]) -> Result<Read, Error> {
    from_value(json::parse_strict(bytes)?)
}

/// Reads a page from a string. See [`read`].
pub fn parse(src: &str) -> Result<(Document, Vec<Reconciliation>), Error> {
    read(src.as_bytes()).map(|r| (r.document, r.reconciled))
}

/// Reads and canonically re-writes a page: what `osign fmt` does.
pub fn canonicalize(bytes: &[u8]) -> Result<String, Error> {
    read(bytes).map(|r| write(&r.document))
}

/// True if `top` is an osign 0.1 file: no `osign` header and a top-level
/// `osign_version` of `0.1` or `0.1.x`. Any other top-level `osign_version` is
/// an unknown member.
pub fn is_legacy(top: &Value) -> bool {
    top.get("osign").is_none() && crate::migrate::is_v01(top)
}

/// True if `top` is a document manifest (`document.json`): a `pages` member
/// and no `nodes` member.
pub fn is_manifest(top: &Value) -> bool {
    top.get("pages").is_some() && top.get("nodes").is_none()
}

/// Reads a page from an already-parsed JSON value.
///
/// Note that `serde_json::from_str::<Value>` silently keeps the last of
/// duplicate member names; use [`read`] to reject them.
pub fn from_value(v: Value) -> Result<Read, Error> {
    if is_legacy(&v) {
        return fail(
            ErrorKind::Legacy,
            "$",
            "osign 0.1 file (top-level `osign_version`); run `osign migrate`",
        );
    }
    if is_manifest(&v) {
        return fail(
            ErrorKind::Manifest,
            "$",
            "document manifest; open one of its pages",
        );
    }
    let Value::Object(mut top) = v else {
        return fail(ErrorKind::Structure, "$", "top level must be an object");
    };
    let (header, plain_json_canvas) = match top.remove("osign") {
        Some(Value::Object(mut h)) => {
            // A header without a version is read as this reader's level and
            // written with one; validation still reports it.
            if !h.contains_key("version") {
                h.insert("version".into(), OSIGN_VERSION.into());
            }
            crate::version::check(h.get("version"), "osign")?;
            (h, false)
        }
        Some(_) => return fail(ErrorKind::Structure, "osign", "must be an object"),
        None => {
            let mut h = Map::new();
            h.insert("version".into(), OSIGN_VERSION.into());
            (h, true)
        }
    };
    let raw_nodes = match top.remove("nodes") {
        None => Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return fail(ErrorKind::Structure, "nodes", "must be an array"),
    };
    let edges = match top.remove("edges") {
        None => Vec::new(),
        Some(Value::Array(a)) => a
            .into_iter()
            .enumerate()
            .map(|(i, e)| match e {
                Value::Object(m) => Ok(m),
                _ => fail(
                    ErrorKind::Structure,
                    format!("edges[{i}]"),
                    "must be an object",
                ),
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return fail(ErrorKind::Structure, "edges", "must be an array"),
    };
    let mut ids = HashSet::new();
    let mut nodes = Vec::with_capacity(raw_nodes.len());
    let mut seen = Vec::with_capacity(raw_nodes.len());
    for (i, nv) in raw_nodes.into_iter().enumerate() {
        let (node, s) = decode_node(nv, i, &mut ids)?;
        nodes.push(node);
        seen.push(s);
    }
    let (document, reconciled) = reconcile(header, nodes, seen, edges, top);
    Ok(Read {
        document,
        reconciled,
        plain_json_canvas,
    })
}

fn adopt_kind(ty: &str, file: Option<&str>) -> String {
    match ty {
        "file" => {
            let lower = file.unwrap_or("").to_ascii_lowercase();
            let is_image = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif"]
                .iter()
                .any(|ext| lower.ends_with(ext));
            if is_image { "image" } else { "file" }.to_string()
        }
        // JSON Canvas cards and groups keep their JSON Canvas presentation.
        "text" => "note".into(),
        "group" => "section".into(),
        other => other.to_string(),
    }
}

fn color_to_style(color: &str, style: &mut Map<String, Value>) {
    if color.starts_with('#') {
        let fill = serde_json::json!({ "type": "solid", "color": color });
        match style.get_mut("fills").and_then(Value::as_array_mut) {
            Some(fills) => {
                let first_is_solid = fills
                    .first()
                    .and_then(|f| f.get("type"))
                    .and_then(Value::as_str)
                    == Some("solid");
                if first_is_solid {
                    fills[0]["color"] = Value::String(color.to_string());
                } else {
                    fills.insert(0, fill);
                }
            }
            None => {
                style.insert("fills".into(), Value::Array(vec![fill]));
            }
        }
        style.remove("canvasColor");
    } else {
        style.insert("canvasColor".into(), Value::String(color.to_string()));
    }
}

fn remove_color(style: &mut Map<String, Value>) {
    if style.remove("canvasColor").is_some() {
        return;
    }
    if let Some(fills) = style.get_mut("fills").and_then(Value::as_array_mut)
        && fills
            .first()
            .and_then(|f| f.get("type"))
            .and_then(Value::as_str)
            == Some("solid")
    {
        fills.remove(0);
        if fills.is_empty() {
            style.remove("fills");
        }
    }
}

/// Removes an optional string member; any other JSON type is an error.
fn take_str(
    o: &mut Map<String, Value>,
    k: &str,
    path: &str,
    kind: ErrorKind,
) -> Result<Option<String>, Error> {
    match o.remove(k) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => fail(kind, format!("{path}.{k}"), "must be a string"),
    }
}

/// Removes an optional number member; any other JSON type is an error.
fn take_num(
    o: &mut Map<String, Value>,
    k: &str,
    path: &str,
    kind: ErrorKind,
) -> Result<Option<f64>, Error> {
    match o.remove(k) {
        None => Ok(None),
        Some(Value::Number(n)) => Ok(n.as_f64()),
        Some(_) => fail(kind, format!("{path}.{k}"), "must be a number"),
    }
}

fn decode_node(nv: Value, i: usize, ids: &mut HashSet<String>) -> Result<(Node, Seen), Error> {
    let p = format!("nodes[{i}]");
    let Value::Object(mut o) = nv else {
        return fail(ErrorKind::Structure, p, "must be an object");
    };
    let st = ErrorKind::Structure;
    let Some(id) = take_str(&mut o, "id", &p, st)? else {
        return fail(st, format!("{p}.id"), "required");
    };
    if !ids.insert(id.clone()) {
        return fail(
            ErrorKind::DuplicateId,
            &p,
            format!("duplicate node id {id:?}"),
        );
    }
    let canvas_layer = o.contains_key("type");
    let ty = take_str(&mut o, "type", &p, st)?.unwrap_or_else(|| "group".into());
    // Foreign tools may write fractional coordinates; round rather than reject.
    let mut num = |k: &str| -> Result<i64, Error> {
        Ok(take_num(&mut o, k, &p, st)?.unwrap_or(0.0).round() as i64)
    };
    let bx = IntBox {
        x: num("x")?,
        y: num("y")?,
        width: num("width")?,
        height: num("height")?,
    };
    let color = take_str(&mut o, "color", &p, st)?;
    let label = take_str(&mut o, "label", &p, st)?;
    let text = take_str(&mut o, "text", &p, st)?;
    let file = take_str(&mut o, "file", &p, st)?;
    let url = take_str(&mut o, "url", &p, st)?;
    let osign = o.remove("osign");
    let mut node = Node {
        id,
        label,
        text,
        file,
        url,
        canvas_extra: o,
        ..Default::default()
    };
    let ly = ErrorKind::OsignLayer;
    let op = format!("{p}.osign");
    let observed = match osign {
        Some(Value::Object(mut os)) => {
            node.kind = take_str(&mut os, "kind", &op, ly)?
                .unwrap_or_else(|| adopt_kind(&ty, node.file.as_deref()));
            node.parent = take_str(&mut os, "parent", &op, ly)?;
            match os.remove("transform") {
                None => {}
                Some(Value::Object(mut t)) => {
                    let tp = format!("{op}.transform");
                    let mut f = |k: &str| -> Result<f64, Error> {
                        Ok(take_num(&mut t, k, &tp, ly)?.unwrap_or(0.0))
                    };
                    node.transform = Transform {
                        x: f("x")?,
                        y: f("y")?,
                        width: f("width")?,
                        height: f("height")?,
                        rotation: f("rotation")?,
                    };
                    if node.transform.width < 0.0 || node.transform.height < 0.0 {
                        return fail(ly, tp, "width and height must not be negative");
                    }
                    node.transform_extra = t;
                }
                Some(_) => return fail(ly, format!("{op}.transform"), "must be an object"),
            }
            match os.remove("style") {
                None => {}
                Some(Value::Object(s)) => node.style = s,
                Some(_) => return fail(ly, format!("{op}.style"), "must be an object"),
            }
            node.osign_extra = os;
            Seen {
                ty,
                bx,
                color,
                from_canvas: false,
                has_osign: true,
                canvas_layer,
            }
        }
        Some(_) => return fail(ly, op, "must be an object"),
        None => {
            node.kind = adopt_kind(&ty, node.file.as_deref());
            if let Some(c) = &color {
                color_to_style(c, &mut node.style);
            }
            Seen {
                ty,
                bx,
                color,
                from_canvas: true,
                has_osign: false,
                canvas_layer,
            }
        }
    };
    if node.kind != "note" {
        node.text = node.text.map(|t| crate::markdown::unescape(&t));
    }
    Ok((node, observed))
}

fn contains(c: IntBox, b: IntBox) -> bool {
    c.x <= b.x
        && c.y <= b.y
        && i128::from(c.x) + i128::from(c.width) >= i128::from(b.x) + i128::from(b.width)
        && i128::from(c.y) + i128::from(c.height) >= i128::from(b.y) + i128::from(b.height)
}

fn reconcile(
    header: Map<String, Value>,
    mut nodes: Vec<Node>,
    mut seen: Vec<Seen>,
    edges: Vec<Map<String, Value>>,
    top: Map<String, Value>,
) -> (Document, Vec<Reconciliation>) {
    let mut events = Vec::new();

    // 1. Parents: drop missing parents, adopt foreign nodes by containment.
    let index: HashMap<String, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    for i in 0..nodes.len() {
        if seen[i].has_osign {
            if let Some(p) = nodes[i].parent.clone()
                && !index.contains_key(&p)
            {
                nodes[i].parent = None;
                seen[i].from_canvas = true;
                events.push(Reconciliation::Orphaned {
                    id: nodes[i].id.clone(),
                    missing_parent: p,
                });
            }
        } else {
            // JSON Canvas semantics: a node belongs to the smallest container
            // that encloses it and comes earlier in the array (below it).
            let b = seen[i].bx;
            let parent = (0..i)
                .filter(|&j| is_container_kind(&nodes[j].kind) && contains(seen[j].bx, b))
                .min_by_key(|&j| {
                    (
                        i128::from(seen[j].bx.width) * i128::from(seen[j].bx.height),
                        std::cmp::Reverse(j),
                    )
                });
            nodes[i].parent = parent.map(|j| nodes[j].id.clone());
            events.push(Reconciliation::Adopted {
                id: nodes[i].id.clone(),
                parent: nodes[i].parent.clone(),
            });
        }
    }

    // 2. Cycles: walk each parent chain once, in array order. Reaching a node
    //    already on the current walk closes a cycle; that node becomes a root.
    let mut state = vec![0u8; nodes.len()];
    let mut path = Vec::new();
    for start in 0..nodes.len() {
        if state[start] != 0 {
            continue;
        }
        path.clear();
        let mut cursor = Some(start);
        while let Some(i) = cursor {
            if state[i] == 2 {
                break;
            }
            if state[i] == 1 {
                nodes[i].parent = None;
                seen[i].from_canvas = true;
                events.push(Reconciliation::CycleBroken {
                    id: nodes[i].id.clone(),
                });
                break;
            }
            state[i] = 1;
            path.push(i);
            cursor = nodes[i].parent.as_ref().map(|p| index[p]);
        }
        for &i in &path {
            state[i] = 2;
        }
    }
    drop(index);

    // 3. Canonical order, carrying the observations along.
    let mut doc = Document {
        header,
        nodes,
        edges,
        extra: top,
    };
    let order = doc.canonical_order();
    let mut seen: Vec<Option<Seen>> = seen.into_iter().map(Some).collect();
    let seen: Vec<Seen> = order.iter().map(|&i| seen[i].take().unwrap()).collect();
    doc.canonicalize_order();

    // 4. Geometry, color and type, parents first.
    let mut world: HashMap<String, Affine> = HashMap::new();
    for (node, s) in doc.nodes.iter_mut().zip(&seen) {
        let parent_world = node
            .parent
            .as_ref()
            .map(|p| world[p.as_str()])
            .unwrap_or(Affine::IDENTITY);
        let trusted = s.canvas_layer || !s.has_osign;
        if s.from_canvas && trusted {
            let (x, y) = parent_world.inverse().apply(s.bx.x as f64, s.bx.y as f64);
            node.transform = Transform {
                x,
                y,
                width: s.bx.width.max(0) as f64,
                height: s.bx.height.max(0) as f64,
                rotation: 0.0,
            };
        } else if s.has_osign && s.canvas_layer {
            reconcile_geometry(node, s.bx, &parent_world, &mut events);
        }
        world.insert(
            node.id.clone(),
            parent_world.then(local_matrix(&node.transform)),
        );

        if s.has_osign && s.canvas_layer {
            if s.color != node.canvas_color() {
                match &s.color {
                    Some(c) => color_to_style(c, &mut node.style),
                    None => remove_color(&mut node.style),
                }
                events.push(Reconciliation::Recolored {
                    id: node.id.clone(),
                });
            }
            if s.ty != node.canvas_type() {
                events.push(Reconciliation::Retyped {
                    id: node.id.clone(),
                    file_type: s.ty.clone(),
                    derived_type: node.canvas_type().into(),
                });
            }
        }
    }
    (doc, events)
}

fn reconcile_geometry(
    node: &mut Node,
    file: IntBox,
    parent_world: &Affine,
    events: &mut Vec<Reconciliation>,
) {
    let expected = int_box(
        &parent_world.then(local_matrix(&node.transform)),
        node.transform.width,
        node.transform.height,
    );
    if expected == file {
        return;
    }
    let t = &mut node.transform;
    if expected.width == file.width && expected.height == file.height {
        let (dx, dy) = parent_world.inverse_vector(
            (i128::from(file.x) - i128::from(expected.x)) as f64,
            (i128::from(file.y) - i128::from(expected.y)) as f64,
        );
        t.x += dx;
        t.y += dy;
        events.push(Reconciliation::Moved {
            id: node.id.clone(),
        });
        return;
    }
    let world = parent_world.then(local_matrix(t));
    if world.is_axis_aligned() {
        let (x, y) = parent_world.inverse().apply(file.x as f64, file.y as f64);
        let (w, h) = parent_world.inverse_vector(file.width as f64, file.height as f64);
        *t = Transform {
            x,
            y,
            width: w.abs(),
            height: h.abs(),
            rotation: t.rotation,
        };
    } else {
        // Rotated: scale the unrotated box by the bounding-box ratio, then align the corner.
        t.width = (t.width * file.width as f64 / expected.width.max(1) as f64).max(0.0);
        t.height = (t.height * file.height as f64 / expected.height.max(1) as f64).max(0.0);
        let now = int_box(&parent_world.then(local_matrix(t)), t.width, t.height);
        let (dx, dy) = parent_world.inverse_vector(
            (i128::from(file.x) - i128::from(now.x)) as f64,
            (i128::from(file.y) - i128::from(now.y)) as f64,
        );
        t.x += dx;
        t.y += dy;
    }
    events.push(Reconciliation::Resized {
        id: node.id.clone(),
    });
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Canonical key order of the header (`osign` object).
pub const HEADER_KEYS: &[&str] = &["version", "id", "name", "meta", "resources"];
/// Canonical key order of a node.
pub const NODE_KEYS: &[&str] = &[
    "id",
    "type",
    "x",
    "y",
    "width",
    "height",
    "color",
    "label",
    "text",
    "file",
    "url",
    "subpath",
    "background",
    "backgroundStyle",
    "osign",
];
/// Canonical key order of a node's `osign` object.
pub const NODE_OSIGN_KEYS: &[&str] = &["kind", "parent", "transform", "style"];
/// Canonical key order of `osign.transform`.
pub const TRANSFORM_KEYS: &[&str] = &["x", "y", "width", "height", "rotation"];
/// Canonical key order of an edge.
pub const EDGE_KEYS: &[&str] = &[
    "id", "fromNode", "fromSide", "fromEnd", "toNode", "toSide", "toEnd", "color", "label", "osign",
];
/// Canonical key order of the top level.
pub const TOP_KEYS: &[&str] = &["osign", "nodes", "edges"];

fn num(v: f64) -> Value {
    Number::from_f64(v)
        .map(|n| Value::Number(json::canonical_number(&n)))
        .unwrap_or(Value::Null)
}

fn node_value(n: &Node, w: Affine) -> Value {
    let t = &n.transform;
    let b = int_box(&w, t.width, t.height);
    let mut o = Map::new();
    o.insert("id".into(), n.id.clone().into());
    o.insert("type".into(), n.canvas_type().into());
    o.insert("x".into(), b.x.into());
    o.insert("y".into(), b.y.into());
    o.insert("width".into(), b.width.into());
    o.insert("height".into(), b.height.into());
    if let Some(c) = n.canvas_color() {
        o.insert("color".into(), c.into());
    }
    let text = n.text.as_deref().map(|text| {
        if n.kind == "note" {
            text.to_owned()
        } else {
            crate::markdown::escape(text)
        }
    });
    for (k, v) in [
        ("label", &n.label),
        ("text", &text),
        ("file", &n.file),
        ("url", &n.url),
    ] {
        if let Some(v) = v {
            o.insert(k.into(), v.clone().into());
        }
    }
    for k in ["subpath", "background", "backgroundStyle"] {
        if let Some(v) = n.canvas_extra.get(k) {
            o.insert(k.into(), json::sort_deep(v));
        }
    }

    let mut os = Map::new();
    os.insert("kind".into(), n.kind.clone().into());
    if let Some(p) = &n.parent {
        os.insert("parent".into(), p.clone().into());
    }
    let mut tv = Map::new();
    tv.insert("x".into(), num(t.x));
    tv.insert("y".into(), num(t.y));
    tv.insert("width".into(), num(t.width));
    tv.insert("height".into(), num(t.height));
    if t.rotation != 0.0 {
        tv.insert("rotation".into(), num(t.rotation));
    }
    if let Value::Object(rest) = ordered_skipping(&n.transform_extra, &[], TRANSFORM_KEYS) {
        tv.extend(rest);
    }
    os.insert("transform".into(), Value::Object(tv));
    if !n.style.is_empty() {
        os.insert("style".into(), ordered(&n.style, &[]));
    }
    if let Value::Object(rest) = ordered_skipping(&n.osign_extra, &[], NODE_OSIGN_KEYS) {
        os.extend(rest);
    }
    o.insert("osign".into(), Value::Object(os));

    if let Value::Object(rest) = ordered_skipping(&n.canvas_extra, &[], NODE_KEYS) {
        o.extend(rest);
    }
    Value::Object(o)
}

/// The canonical JSON value of a document. Key order is significant: pass it
/// to [`json::to_canonical_text`] (or use [`write`]) to get canonical bytes.
pub fn to_value(doc: &Document) -> Value {
    let mut world: HashMap<&str, Affine> = HashMap::new();
    let nodes = doc
        .canonical_order()
        .into_iter()
        .map(|i| {
            let n = &doc.nodes[i];
            let parent_world = n
                .parent
                .as_deref()
                .and_then(|p| world.get(p))
                .copied()
                .unwrap_or(Affine::IDENTITY);
            let w = parent_world.then(local_matrix(&n.transform));
            world.insert(&n.id, w);
            node_value(n, w)
        })
        .collect();
    let mut top = Map::new();
    top.insert("osign".into(), ordered(&doc.header, HEADER_KEYS));
    top.insert("nodes".into(), Value::Array(nodes));
    top.insert(
        "edges".into(),
        Value::Array(doc.edges.iter().map(|e| ordered(e, EDGE_KEYS)).collect()),
    );
    if let Value::Object(rest) = ordered_skipping(&doc.extra, &[], TOP_KEYS) {
        top.extend(rest);
    }
    Value::Object(top)
}

/// Writes the canonical bytes of a document.
pub fn write(doc: &Document) -> String {
    json::to_canonical_text(&to_value(doc))
}
