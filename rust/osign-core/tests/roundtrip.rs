//! Property: any document writes as strict JSON Canvas, reads back with no
//! reconciliation, and re-writes to identical bytes.

use osign_core::{canvas, codec, json, model::*};
use proptest::prelude::*;
use serde_json::{Value, json};

fn coord() -> impl Strategy<Value = f64> {
    prop_oneof![
        (-5000i32..5000).prop_map(f64::from),
        (-500_000i32..500_000).prop_map(|v| f64::from(v) / 100.0),
        -1.0e5f64..1.0e5,
    ]
}

fn size() -> impl Strategy<Value = f64> {
    prop_oneof![(0i32..2000).prop_map(f64::from), 0.0f64..2000.0]
}

fn content() -> impl Strategy<Value = (Option<String>, Option<String>, Option<String>)> {
    prop_oneof![
        Just((None, None, None)),
        ".{0,40}".prop_map(|t| (Some(t), None, None)),
        "[a-z/]{1,20}\\.png".prop_map(|f| (None, Some(f), None)),
        "https://[a-z]{1,10}\\.com".prop_map(|u| (None, None, Some(u))),
    ]
}

fn style() -> impl Strategy<Value = serde_json::Map<String, Value>> {
    (
        proptest::option::of("#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})"),
        proptest::option::of(0u8..40),
        any::<bool>(),
    )
        .prop_map(|(fill, radius, preset)| {
            let mut s = serde_json::Map::new();
            if let Some(c) = fill {
                s.insert(
                    "fills".into(),
                    json!([{ "type": "solid", "color": c }, { "type": "linear", "stops": [] }]),
                );
            }
            if let Some(r) = radius {
                s.insert("cornerRadius".into(), json!(r));
            }
            if preset {
                s.insert("canvasColor".into(), json!("3"));
            }
            s
        })
}

fn document() -> impl Strategy<Value = Document> {
    let node = (
        prop::sample::select(vec![
            "frame",
            "group",
            "rect",
            "ellipse",
            "text",
            "image",
            "component",
            "mystery-kind",
        ]),
        coord(),
        coord(),
        size(),
        size(),
        prop_oneof![3 => Just(0.0), 1 => -180.0f64..180.0, 1 => Just(90.0)],
        proptest::option::of(".{0,12}"),
        content(),
        style(),
        any::<bool>(),
        any::<prop::sample::Index>(),
    );
    proptest::collection::vec(node, 0..40).prop_map(|specs| {
        let mut nodes: Vec<Node> = Vec::new();
        for (i, (kind, x, y, w, h, rot, label, (text, file, url), style, extra, parent)) in
            specs.into_iter().enumerate()
        {
            // Choosing an earlier node as parent keeps the list in valid pre-order after canonicalize.
            let parent = if i == 0 || parent.index(3) == 0 {
                None
            } else {
                Some(nodes[parent.index(i)].id.clone())
            };
            let mut n = Node {
                id: format!("n{i}"),
                kind: kind.into(),
                parent,
                label,
                text,
                file,
                url,
                transform: Transform {
                    x,
                    y,
                    width: w,
                    height: h,
                    rotation: rot,
                },
                style,
                ..Default::default()
            };
            if extra {
                n.osign_extra
                    .insert("data".into(), json!({ "k": [1, "two", null] }));
                n.canvas_extra
                    .insert("foreign".into(), json!({ "z": 1, "a": 2 }));
            }
            nodes.push(n);
        }
        let mut doc = Document {
            header: json!({ "version": OSIGN_VERSION, "id": "d" })
                .as_object()
                .unwrap()
                .clone(),
            nodes,
            edges: vec![],
            extra: Default::default(),
        };
        if doc.nodes.len() >= 2 {
            doc.edges.push(
                json!({ "id": "e1", "fromNode": "n0", "toNode": "n1", "toEnd": "arrow" })
                    .as_object()
                    .unwrap()
                    .clone(),
            );
        }
        doc.canonicalize_order();
        doc
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]
    #[test]
    fn write_parse_write_is_identity(doc in document()) {
        let out = codec::write(&doc);
        let materialized = json::to_canonical_text(&codec::to_value(&doc));
        prop_assert_eq!(&out, &materialized);
        let violations = canvas::validate(&serde_json::from_str(&out).unwrap());
        prop_assert!(violations.is_empty(), "{:?}", violations);
        let (back, events) = codec::parse(&out).unwrap();
        prop_assert!(events.is_empty(), "{:?}", events);
        prop_assert_eq!(codec::write(&back), out);
        for (a, b) in doc.nodes.iter().zip(&back.nodes) {
            prop_assert_eq!(&a.transform, &b.transform);
        }
    }
}

#[test]
fn canonical_order_is_linear_and_keeps_unreachable_nodes_last() {
    // Shuffled input: children before parents, an orphan and a two-node cycle.
    let mk = |id: &str, parent: Option<&str>| Node {
        id: id.into(),
        kind: "rect".into(),
        parent: parent.map(String::from),
        ..Default::default()
    };
    let mut doc = Document {
        nodes: vec![
            mk("c2", Some("b")),
            mk("orphan", Some("missing")),
            mk("b", Some("a")),
            mk("x", Some("y")),
            mk("a", None),
            mk("c1", Some("b")),
            mk("y", Some("x")),
            mk("z", None),
        ],
        ..Default::default()
    };
    doc.canonicalize_order();
    let ids: Vec<&str> = doc.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c2", "c1", "z", "orphan", "x", "y"]);

    // 200k nodes in a deep-ish tree canonicalize quickly (was quadratic).
    let mut big = Document::default();
    for i in 0..200_000 {
        let parent = if i % 100 == 0 {
            None
        } else {
            Some(format!("n{}", i - i % 100))
        };
        big.nodes.push(Node {
            id: format!("n{i}"),
            parent,
            ..Default::default()
        });
    }
    big.nodes.reverse();
    let t = std::time::Instant::now();
    big.canonicalize_order();
    assert!(t.elapsed().as_secs_f64() < 2.0, "took {:?}", t.elapsed());
    // Roots keep their input order (reversed here); each root is followed by its children.
    assert_eq!(big.nodes[0].id, "n199900");
    assert_eq!(big.nodes[1].parent.as_deref(), Some("n199900"));
}

#[test]
fn writing_unsorted_nodes_matches_writing_sorted_nodes() {
    let mk = |id: &str, parent: Option<&str>| Node {
        id: id.into(),
        kind: "rect".into(),
        parent: parent.map(str::to_owned),
        ..Default::default()
    };
    let doc = Document {
        nodes: vec![
            mk("child", Some("root")),
            mk("orphan", Some("missing")),
            mk("b", Some("a")),
            mk("root", None),
            mk("a", Some("b")),
        ],
        ..Default::default()
    };
    let before = doc.clone();
    let order = doc.canonical_order();
    assert_eq!(order, vec![3, 0, 1, 2, 4]);
    let mut sorted = doc.clone();
    sorted.canonicalize_order();
    assert_eq!(codec::write(&doc), codec::write(&sorted));
    assert_eq!(doc, before);
}

#[test]
fn reserved_keys_in_extension_maps_never_override_the_model() {
    let mut node = Node {
        id: "n".into(),
        kind: "text".into(),
        text: Some("*literal*".into()),
        ..Default::default()
    };
    node.canvas_extra
        .insert("label".into(), json!("extension label"));
    node.canvas_extra.insert("x".into(), json!(99));
    node.canvas_extra
        .insert("osign".into(), json!({"kind": "frame"}));
    node.osign_extra.insert("kind".into(), json!("frame"));
    node.osign_extra.insert("transform".into(), json!(null));
    node.transform_extra.insert("x".into(), json!(42));
    node.transform_extra.insert("skew".into(), json!(1.0));
    let mut doc = Document {
        nodes: vec![node],
        ..Default::default()
    };
    doc.header.insert("version".into(), json!(OSIGN_VERSION));
    doc.extra
        .insert("nodes".into(), json!({"overridden": true}));
    let out: Value = serde_json::from_str(&codec::write(&doc)).unwrap();
    let n = &out["nodes"][0];
    assert!(n.get("label").is_none());
    assert_eq!(n["x"], 0);
    assert_eq!(n["osign"]["kind"], "text");
    assert_eq!(
        n["osign"]["transform"],
        json!({"x": 0, "y": 0, "width": 0, "height": 0, "skew": 1})
    );
    assert!(out["nodes"].is_array());
}

#[test]
fn unknown_transform_keys_survive_a_round_trip() {
    let src = r#"{"osign":{"version":"0.2.0"},"nodes":[{"id":"a","type":"group","x":0,"y":0,"width":10,"height":10,
        "osign":{"kind":"rect","transform":{"x":0,"y":0,"width":10,"height":10,"skew":{"x":5},"anchor":"center"}}}],"edges":[]}"#;
    let (doc, events) = codec::parse(src).unwrap();
    assert!(events.is_empty());
    assert_eq!(doc.nodes[0].transform_extra["anchor"], "center");
    let out = codec::write(&doc);
    assert!(out.contains("\"anchor\": \"center\""), "{out}");
    assert_eq!(codec::write(&codec::parse(&out).unwrap().0), out);
}
