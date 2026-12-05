//! A plain JSON Canvas tool (e.g. Obsidian) edits only the JSON Canvas layer.
//! osign must pick those edits up instead of overwriting them.

use osign_core::{Reconciliation, codec, model::*};
use serde_json::{Value, json};

fn node(id: &str, kind: &str, parent: Option<&str>, x: f64, y: f64, w: f64, h: f64) -> Node {
    Node {
        id: id.into(),
        kind: kind.into(),
        parent: parent.map(String::from),
        transform: Transform {
            x,
            y,
            width: w,
            height: h,
            rotation: 0.0,
        },
        ..Default::default()
    }
}

fn sample() -> Document {
    let mut frame = node("frame", "frame", None, 100.5, 100.25, 800.0, 600.0);
    frame.label = Some("Hero".into());
    frame.style.insert(
        "fills".into(),
        json!([{ "type": "solid", "color": "#ffffff" }]),
    );
    let mut card = node("card", "rect", Some("frame"), 40.0, 40.0, 300.0, 200.0);
    card.style.insert("cornerRadius".into(), json!(12));
    let mut title = node("title", "text", Some("card"), 16.0, 16.0, 200.5, 24.0);
    title.text = Some("Hello".into());
    let mut tilted = node("tilted", "rect", Some("frame"), 400.0, 100.0, 100.0, 50.0);
    tilted.transform.rotation = 30.0;
    Document {
        header: json!({ "version": OSIGN_VERSION, "id": "doc" })
            .as_object()
            .unwrap()
            .clone(),
        nodes: vec![frame, card, title, tilted],
        edges: vec![],
        extra: Default::default(),
    }
}

fn edit(doc: &Document, f: impl FnOnce(&mut Vec<Value>)) -> (Document, Vec<Reconciliation>) {
    let mut v: Value = serde_json::from_str(&codec::write(doc)).unwrap();
    f(v["nodes"].as_array_mut().unwrap());
    let read = codec::from_value(v).unwrap();
    (read.document, read.reconciled)
}

fn find<'a>(nodes: &'a mut [Value], id: &str) -> &'a mut Value {
    nodes.iter_mut().find(|n| n["id"] == id).unwrap()
}

#[test]
fn moving_a_group_with_its_contents_moves_only_the_group() {
    // Obsidian moves a group and every node inside it by the same delta.
    let doc = sample();
    let (out, events) = edit(&doc, |nodes| {
        for n in nodes.iter_mut() {
            n["x"] = json!(n["x"].as_i64().unwrap() + 50);
            n["y"] = json!(n["y"].as_i64().unwrap() - 20);
        }
    });
    assert_eq!(events, vec![Reconciliation::Moved { id: "frame".into() }]);
    let f = &out.nodes[0].transform;
    assert_eq!((f.x, f.y), (150.5, 80.25));
    // Children keep their precise relative transforms.
    assert_eq!(out.nodes[1].transform, doc.nodes[1].transform);
    assert_eq!(out.nodes[2].transform, doc.nodes[2].transform);
}

#[test]
fn moving_a_single_child_updates_its_relative_position() {
    let (out, events) = edit(&sample(), |nodes| {
        let n = find(nodes, "title");
        n["x"] = json!(n["x"].as_i64().unwrap() + 7);
    });
    assert_eq!(events, vec![Reconciliation::Moved { id: "title".into() }]);
    assert_eq!(out.nodes[2].transform.x, 23.0);
}

#[test]
fn resizing_and_recoloring_and_retexting() {
    let (out, events) = edit(&sample(), |nodes| {
        let n = find(nodes, "card");
        n["width"] = json!(320);
        n["color"] = json!("4");
        find(nodes, "frame")["color"] = json!("#000000");
        find(nodes, "title")["text"] = json!("Hello, *world*");
    });
    assert!(events.contains(&Reconciliation::Resized { id: "card".into() }));
    assert!(events.contains(&Reconciliation::Recolored { id: "card".into() }));
    assert!(events.contains(&Reconciliation::Recolored { id: "frame".into() }));
    let card = &out.nodes[1];
    assert_eq!(card.transform.width, 320.0);
    assert_eq!(card.style["canvasColor"], "4");
    assert_eq!(card.style["cornerRadius"], 12, "unrelated style survives");
    assert_eq!(out.nodes[0].style["fills"][0]["color"], "#000000");
    // Text lives only in the JSON Canvas layer, so there is nothing to reconcile.
    assert_eq!(out.nodes[2].text.as_deref(), Some("Hello, *world*"));
}

#[test]
fn rotated_nodes_round_trip_and_reconcile() {
    let doc = sample();
    let (same, events) = codec::parse(&codec::write(&doc)).unwrap();
    assert!(events.is_empty());
    assert_eq!(same.nodes[3].transform, doc.nodes[3].transform);
    let (out, events) = edit(&doc, |nodes| {
        let n = find(nodes, "tilted");
        n["x"] = json!(n["x"].as_i64().unwrap() + 10);
    });
    assert_eq!(
        events,
        vec![Reconciliation::Moved {
            id: "tilted".into()
        }]
    );
    assert_eq!(out.nodes[3].transform.rotation, 30.0);
    assert!((out.nodes[3].transform.x - 410.0).abs() < 1e-9);
}

#[test]
fn foreign_nodes_are_adopted_by_containment() {
    let (out, events) = edit(&sample(), |nodes| {
        // Dropped inside the card's box (card is a rect, not a container) → belongs to the frame.
        nodes.push(json!({ "id": "note", "type": "text", "x": 160, "y": 160, "width": 100, "height": 40, "text": "TODO", "color": "1" }));
        // Outside everything → root.
        nodes.push(json!({ "id": "img", "type": "file", "x": 2000, "y": 0, "width": 64, "height": 64, "file": "a/b.PNG" }));
    });
    assert!(events.contains(&Reconciliation::Adopted {
        id: "note".into(),
        parent: Some("frame".into())
    }));
    assert!(events.contains(&Reconciliation::Adopted {
        id: "img".into(),
        parent: None
    }));
    let note = out.nodes.iter().find(|n| n.id == "note").unwrap();
    assert_eq!(note.kind, "note");
    assert_eq!((note.transform.x, note.transform.y), (59.5, 59.75));
    assert_eq!(
        out.nodes.iter().find(|n| n.id == "img").unwrap().kind,
        "image"
    );
    // And the next write is stable.
    let once = codec::write(&out);
    let (again, ev) = codec::parse(&once).unwrap();
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(codec::write(&again), once);
}

#[test]
fn deleting_a_parent_orphans_children_in_place() {
    let doc = sample();
    let before: Value = serde_json::from_str(&codec::write(&doc)).unwrap();
    let (out, events) = edit(&doc, |nodes| nodes.retain(|n| n["id"] != "card"));
    assert!(events.contains(&Reconciliation::Orphaned {
        id: "title".into(),
        missing_parent: "card".into()
    }));
    let after: Value = serde_json::from_str(&codec::write(&out)).unwrap();
    let pos = |v: &Value| {
        let n = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "title")
            .unwrap()
            .clone();
        (n["x"].clone(), n["y"].clone())
    };
    assert_eq!(pos(&before), pos(&after));
}

#[test]
fn unknown_fields_survive_everywhere() {
    let src = r#"{
      "osign": { "version": "0.2.0", "zzz": [3, {"b": 1, "a": 2}] },
      "nodes": [
        { "id": "a", "type": "group", "x": 0, "y": 0, "width": 10, "height": 10, "background": "bg.png",
          "obsidianThing": true,
          "osign": { "kind": "frame", "transform": {"x": 0, "y": 0, "width": 10, "height": 10},
                     "layout": {"mode": "flex"}, "data": {"plugin": {"x": 1}} } }
      ],
      "edges": [ { "id": "e", "fromNode": "a", "toNode": "a", "weird": 1 } ],
      "topLevelThing": "keep me"
    }"#;
    let (doc, events) = codec::parse(src).unwrap();
    assert!(events.is_empty());
    let out = codec::write(&doc);
    for needle in [
        "\"zzz\"",
        "\"obsidianThing\"",
        "\"background\": \"bg.png\"",
        "\"layout\"",
        "\"plugin\"",
        "\"weird\"",
        "\"topLevelThing\"",
    ] {
        assert!(out.contains(needle), "lost {needle}\n{out}");
    }
}
