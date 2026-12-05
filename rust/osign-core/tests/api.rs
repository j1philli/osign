//! Classification, versions and error categories of the public API.

use osign_core::{ErrorKind, FileKind, codec, migrate, validate};
use serde_json::json;

#[test]
fn plain_json_canvas_is_adopted_and_gets_a_header() {
    let read = codec::read(
        br#"{"nodes":[{"id":"x","type":"text","text":"hello","x":0,"y":0,"width":20,"height":10}]}"#,
    )
    .unwrap();
    assert!(read.plain_json_canvas);
    assert_eq!(read.document.header["version"], osign_core::OSIGN_VERSION);
    assert_eq!(read.document.nodes[0].kind, "note");
}

#[test]
fn legacy_and_manifests_are_refused_by_the_page_reader() {
    let legacy = json!({"osign_version":"0.1.0","nodes":[{"id":"f","type":"frame","x":0,"y":0,"width":100,"height":100}],"edges":[]});
    let err = codec::from_value(legacy.clone()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Legacy);
    assert!(migrate::is_v01(&legacy));
    assert!(migrate::migrate_v01(&legacy).is_ok());
    assert_eq!(
        codec::read(br#"{"pages":[]}"#).unwrap_err().kind,
        ErrorKind::Manifest
    );
    assert!(codec::read(br#"{"osign":{"version":"0.2.0"},"pages":[],"nodes":[]}"#).is_ok());
}

#[test]
fn migrate_refuses_files_that_are_not_0_1() {
    let err = migrate::migrate_v01(&json!({"osign":{"version":"0.2.0"},"nodes":[]})).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Version);
}

#[test]
fn version_levels() {
    for ok in ["0.2.0", "0.2.9", "0.2.0-draft", "0.2.1+meta"] {
        let src = format!(r#"{{"osign":{{"version":"{ok}"}},"nodes":[]}}"#);
        assert!(codec::read(src.as_bytes()).is_ok(), "{ok}");
    }
    for bad in ["0.1.0", "0.3.0", "1.0.0", "0.2", "latest"] {
        let src = format!(r#"{{"osign":{{"version":"{bad}"}},"nodes":[]}}"#);
        assert_eq!(
            codec::read(src.as_bytes()).unwrap_err().kind,
            ErrorKind::Version,
            "{bad}"
        );
    }
}

#[test]
fn validation_reports_kind_and_canonical_state() {
    let report = validate(b"{\"nodes\":[]}");
    assert_eq!(report.kind, FileKind::PlainJsonCanvas);
    assert!(report.is_valid());
    assert_eq!(report.canonical, Some(false));
    let canonical = codec::write(&codec::read(b"{\"nodes\":[]}").unwrap().document);
    let report = validate(canonical.as_bytes());
    assert_eq!(
        (report.kind, report.canonical),
        (FileKind::Page, Some(true))
    );
    let report = validate(b"{\"pages\":[]}");
    assert_eq!(report.kind, FileKind::Manifest);
    assert!(report.has(ErrorKind::Manifest));
}

#[test]
fn every_category_name_round_trips() {
    for kind in ErrorKind::ALL {
        assert_eq!(ErrorKind::from_name(kind.as_str()), Some(kind));
    }
}
