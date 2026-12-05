use osign_core::codec;
use serde_json::json;
#[test]
fn markdown_notes_preserve_escapes_and_source_across_save_and_reopen() {
    let source = "# Title\n\n**bold** and \\*literal\\*\n\n`a\\b`\n\n1. Item";
    let input = json!({"nodes":[{"id":"note","type":"text","text":source,"x":0,"y":0,"width":200,"height":100}],"edges":[]});
    let (doc, _) = codec::parse(&input.to_string()).unwrap();
    assert_eq!(doc.nodes[0].text.as_deref(), Some(source));
    let saved = codec::to_value(&doc);
    assert_eq!(saved["nodes"][0]["text"], source);
    let (reopened, _) = codec::parse(&saved.to_string()).unwrap();
    assert_eq!(reopened.nodes[0].text.as_deref(), Some(source));
}

#[test]
fn design_text_stays_literal_in_markdown_viewers() {
    let mut doc = osign_core::model::Document::default();
    doc.header
        .insert("version".into(), osign_core::OSIGN_VERSION.into());
    let source = "**literal** \\*exact\\*";
    doc.nodes.push(osign_core::model::Node {
        id: "text".into(),
        kind: "text".into(),
        text: Some(source.into()),
        transform: osign_core::model::Transform {
            width: 200.0,
            height: 100.0,
            ..Default::default()
        },
        ..Default::default()
    });
    let saved = codec::to_value(&doc);
    assert_eq!(
        saved["nodes"][0]["text"],
        osign_core::markdown::escape(source)
    );
    let (reopened, _) = codec::parse(&saved.to_string()).unwrap();
    assert_eq!(reopened.nodes[0].text.as_deref(), Some(source));
}
