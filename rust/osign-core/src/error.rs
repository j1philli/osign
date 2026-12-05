//! Error categories shared by the reader, the validator and the conformance
//! corpus. The category names are part of the specification (see
//! `docs/osign-file-format.md`, "Error categories"); messages are not.

use std::fmt;

/// The category of a problem found while reading or validating a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ErrorKind {
    /// Not well-formed JSON: syntax errors, invalid UTF-8, lone surrogate
    /// escapes, numbers outside the IEEE-754 double range, or duplicate member
    /// names in any object.
    Json,
    /// The JSON is well formed but does not have the shape of an osign page:
    /// the top level is not an object, `osign`, `nodes` or `edges` has the
    /// wrong type, a node or edge is not an object, a node has no string `id`,
    /// or a JSON Canvas field osign reads has the wrong JSON type.
    Structure,
    /// Two nodes share an `id`.
    DuplicateId,
    /// A node's `osign` object is malformed: not an object, a non-string
    /// `kind` or `parent`, a malformed `transform`, or a non-object `style`.
    OsignLayer,
    /// The header `version` is missing, is not a string, is not a version
    /// number, or names a compatibility level this reader does not implement.
    Version,
    /// An osign 0.1 file. It is not JSON Canvas and must be migrated.
    Legacy,
    /// A document manifest (`document.json`) where a page was expected, or a
    /// malformed manifest.
    Manifest,
    /// The file violates JSON Canvas 1.0. Reported by validation only: the
    /// tolerant reader accepts and reconciles such files where it can.
    JsonCanvas,
}

impl ErrorKind {
    /// The category name used in the specification and the conformance corpus.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Json => "json",
            ErrorKind::Structure => "structure",
            ErrorKind::DuplicateId => "duplicate-id",
            ErrorKind::OsignLayer => "osign-layer",
            ErrorKind::Version => "version",
            ErrorKind::Legacy => "legacy",
            ErrorKind::Manifest => "manifest",
            ErrorKind::JsonCanvas => "json-canvas",
        }
    }

    /// Every category, in specification order.
    pub const ALL: [ErrorKind; 8] = [
        ErrorKind::Json,
        ErrorKind::Structure,
        ErrorKind::DuplicateId,
        ErrorKind::OsignLayer,
        ErrorKind::Version,
        ErrorKind::Legacy,
        ErrorKind::Manifest,
        ErrorKind::JsonCanvas,
    ];

    /// Parses a category name.
    pub fn from_name(name: &str) -> Option<ErrorKind> {
        Self::ALL.into_iter().find(|k| k.as_str() == name)
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A problem found while reading or validating a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    /// A JSON path such as `nodes[3].osign.transform`, or `$` for the whole file.
    pub path: String,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, path: impl Into<String>, message: impl Into<String>) -> Self {
        Error {
            kind,
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} [{}]", self.path, self.message, self.kind)
    }
}

impl std::error::Error for Error {}

pub(crate) fn fail<T>(
    kind: ErrorKind,
    path: impl Into<String>,
    message: impl Into<String>,
) -> Result<T, Error> {
    Err(Error::new(kind, path, message))
}
