//! The in-memory document model.

use serde_json::{Map, Value};

/// The format version this crate writes into new and migrated documents.
pub const OSIGN_VERSION: &str = "0.2.0";

/// Node geometry relative to the parent's coordinate space.
/// `rotation` is in degrees, clockwise, about the node's center.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Transform {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Node {
    pub id: String,
    /// osign node kind: `frame`, `group`, `section`, `rect`, `ellipse`, `vector`,
    /// `boolean`, `text`, `note`, `image`, `component`, `instance`, `link`, `file`,
    /// or an unknown kind (preserved verbatim).
    pub kind: String,
    pub parent: Option<String>,
    /// JSON Canvas `label`. Canonical home of the node name for every kind.
    pub label: Option<String>,
    /// JSON Canvas `text`, unescaped. Canonical home of text content.
    pub text: Option<String>,
    /// JSON Canvas `file`. Canonical home of the asset path.
    pub file: Option<String>,
    /// JSON Canvas `url`.
    pub url: Option<String>,
    pub transform: Transform,
    /// Unknown keys inside `osign.transform`. Keys that name a [`Transform`]
    /// field are ignored on write.
    pub transform_extra: Map<String, Value>,
    /// `osign.style`: paints, strokes, radii, effects… Preserved as JSON.
    pub style: Map<String, Value>,
    /// Every other key inside the node's `osign` object (`text`, `layout`,
    /// `component`, `data`, future fields). `kind`, `parent`, `transform` and
    /// `style` are ignored on write.
    pub osign_extra: Map<String, Value>,
    /// JSON Canvas keys osign does not derive (`subpath`, `background`,
    /// `backgroundStyle`) and unknown node keys. Keys the writer derives or
    /// reads from the model (`id`, `type`, `x`, `y`, `width`, `height`, `color`,
    /// `label`, `text`, `file`, `url`, `osign`) are ignored on write.
    pub canvas_extra: Map<String, Value>,
}

impl Node {
    /// The JSON Canvas `type` this node is projected to. It depends only on
    /// content, never on `kind`, so unknown kinds project consistently.
    pub fn canvas_type(&self) -> &'static str {
        if self.text.is_some() {
            "text"
        } else if self.file.is_some() {
            "file"
        } else if self.url.is_some() {
            "link"
        } else {
            "group"
        }
    }

    /// The JSON Canvas `color` derived from the style.
    pub fn canvas_color(&self) -> Option<String> {
        if let Some(Value::String(c)) = self.style.get("canvasColor") {
            return Some(c.clone());
        }
        let first = self.style.get("fills")?.as_array()?.first()?;
        if first.get("type")?.as_str()? != "solid" {
            return None;
        }
        // JSON Canvas colors are #RGB/#RRGGBB: drop the alpha of #RGBA/#RRGGBBAA.
        let c = first.get("color")?.as_str()?;
        Some(match c.len() {
            5 if c.starts_with('#') => c[..4].to_string(),
            9 if c.starts_with('#') => c[..7].to_string(),
            _ => c.to_string(),
        })
    }

    /// Kinds that can adopt foreign nodes by containment.
    pub fn is_container(&self) -> bool {
        is_container_kind(&self.kind)
    }
}

/// Kinds that can adopt foreign nodes by containment (specification §
/// "Reconciliation").
pub fn is_container_kind(kind: &str) -> bool {
    matches!(
        kind,
        "frame" | "group" | "section" | "component" | "instance" | "boolean"
    )
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Document {
    /// The top-level `osign` object: version, id, name, meta, resources, …
    pub header: Map<String, Value>,
    /// Nodes in canonical order: depth-first pre-order, siblings back-to-front.
    /// This is exactly JSON Canvas z-order (first = bottom).
    pub nodes: Vec<Node>,
    /// Edges are passed through verbatim (canonical key order on write).
    pub edges: Vec<Map<String, Value>>,
    /// Unknown top-level keys. `osign`, `nodes` and `edges` are ignored on write.
    pub extra: Map<String, Value>,
}

impl Document {
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    /// Children of `parent` (None = roots) in z-order.
    pub fn children(&self, parent: Option<&str>) -> Vec<&Node> {
        self.nodes
            .iter()
            .filter(|n| n.parent.as_deref() == parent)
            .collect()
    }

    /// Canonical pre-order indices. Unreachable nodes (missing parent, cycle)
    /// keep their relative place at the end.
    pub fn canonical_order(&self) -> Vec<usize> {
        let n = self.nodes.len();
        let index: std::collections::HashMap<&str, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.id.as_str(), i))
            .collect();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for (i, node) in self.nodes.iter().enumerate() {
            match node.parent.as_deref() {
                None => roots.push(i),
                Some(p) => {
                    if let Some(&pi) = index.get(p) {
                        children[pi].push(i);
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(n);
        let mut taken = vec![false; n];
        let mut stack: Vec<usize> = roots.into_iter().rev().collect();
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut taken[i], true) {
                continue;
            }
            out.push(i);
            stack.extend(children[i].iter().rev().copied());
        }
        out.extend((0..n).filter(|i| !taken[*i]));
        out
    }

    /// Re-sorts nodes by hierarchy while preserving relative sibling order.
    pub fn canonicalize_order(&mut self) {
        let out = self.canonical_order();
        if out.iter().enumerate().all(|(at, &i)| at == i) {
            return;
        }
        let mut old: Vec<Option<Node>> = std::mem::take(&mut self.nodes)
            .into_iter()
            .map(Some)
            .collect();
        self.nodes = out.into_iter().map(|i| old[i].take().unwrap()).collect();
    }
}
