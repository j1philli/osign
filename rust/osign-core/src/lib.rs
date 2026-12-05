//! osign-core: the reference implementation of the osign 0.2 file format.
//!
//! osign is an open, git-friendly design file format. Every osign page is a
//! strictly valid [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) file.
//! The JSON Canvas fields (`type`, integer `x/y/width/height`, `color`,
//! `label`, `text`, `file`, `url`) are a faithful preview any JSON Canvas tool
//! can render and edit. Precise design data lives under a single `osign` key
//! per node. Fields that exist in both layers (geometry, type, color) are
//! *derived* from the `osign` layer on write and *reconciled* on read, so edits
//! made by a plain JSON Canvas tool are picked up instead of discarded.
//!
//! The specification is `docs/osign-file-format.md` in the
//! [osign repository](https://github.com/j1philli/osign); the conformance
//! corpus in `conformance/` is checked by this crate's tests.
//!
//! ```
//! let src = r#"{"nodes":[{"id":"a","type":"text","text":"Hi","x":0,"y":0,"width":80,"height":40}]}"#;
//! let read = osign_core::codec::read(src.as_bytes()).unwrap();
//! assert!(read.plain_json_canvas);
//! let canonical = osign_core::codec::write(&read.document);
//! assert!(osign_core::validate(canonical.as_bytes()).is_valid());
//! ```

pub mod canvas;
pub mod codec;
pub mod error;
pub mod geom;
pub mod json;
pub mod manifest;
pub mod markdown;
pub mod migrate;
pub mod model;
pub mod validate;
pub mod version;

pub use codec::{Read, Reconciliation, read, write};
pub use error::{Error, ErrorKind};
pub use model::{Document, Node, OSIGN_VERSION, Transform};
pub use validate::{FileKind, Report, validate};
