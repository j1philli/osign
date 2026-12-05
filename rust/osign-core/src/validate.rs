//! Whole-file validation: what `osign validate` reports.
//!
//! A page is **valid** when it is strict JSON, reads without error (structure,
//! ids, osign layer, version) and conforms to JSON Canvas 1.0. Reconciliations
//! are not errors: they describe edits made by plain JSON Canvas tools, which
//! the format accepts. Whether the bytes are canonical is reported separately.

use crate::codec::{self, Reconciliation};
use crate::error::{Error, ErrorKind};
use crate::{canvas, json, manifest};
use serde_json::Value;

/// What kind of file was validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// An osign 0.2 page (has an `osign` header).
    Page,
    /// A plain JSON Canvas file with no `osign` header. osign reads it by
    /// adopting every node.
    PlainJsonCanvas,
    /// A document manifest (`document.json`).
    Manifest,
    /// An osign 0.1 file.
    Legacy,
    /// Not JSON, or not readable far enough to tell.
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub kind: FileKind,
    pub errors: Vec<Error>,
    pub reconciliations: Vec<Reconciliation>,
    /// `Some(true)` when the input bytes are already canonical. `None` when the
    /// file could not be read far enough to say.
    pub canonical: Option<bool>,
}

impl Report {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    /// True if some error has category `kind`.
    pub fn has(&self, kind: ErrorKind) -> bool {
        self.errors.iter().any(|e| e.kind == kind)
    }
}

/// Validates the bytes of a page or a manifest.
pub fn validate(bytes: &[u8]) -> Report {
    let mut report = Report {
        kind: FileKind::Unknown,
        errors: Vec::new(),
        reconciliations: Vec::new(),
        canonical: None,
    };
    let value = match json::parse_strict(bytes) {
        Ok(v) => v,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };
    if codec::is_legacy(&value) {
        report.kind = FileKind::Legacy;
        report.errors.push(Error::new(
            ErrorKind::Legacy,
            "$",
            "osign 0.1 file (not JSON Canvas); run `osign migrate`",
        ));
        return report;
    }
    if codec::is_manifest(&value) {
        report.kind = FileKind::Manifest;
        report.errors = manifest::validate(&value);
        if report.errors.is_empty() {
            let out =
                json::to_canonical_text(&manifest::to_value(value.as_object().expect("validated")));
            report.canonical = Some(out.as_bytes() == bytes);
        }
        return report;
    }
    if let Some(Value::Object(h)) = value.get("osign")
        && !h.contains_key("version")
    {
        report.errors.push(Error::new(
            ErrorKind::Version,
            "osign.version",
            "required (the reader assumes its own version)",
        ));
    }
    report.errors.extend(
        canvas::validate(&value)
            .into_iter()
            .map(|v| Error::new(ErrorKind::JsonCanvas, v.path, v.message)),
    );
    match codec::from_value(value) {
        Ok(read) => {
            report.kind = if read.plain_json_canvas {
                FileKind::PlainJsonCanvas
            } else {
                FileKind::Page
            };
            report.canonical = Some(codec::write(&read.document).as_bytes() == bytes);
            report.reconciliations = read.reconciled;
        }
        // Reading errors come first: they explain the JSON Canvas violations
        // that usually accompany them.
        Err(e) => report.errors.insert(0, e),
    }
    report
}
