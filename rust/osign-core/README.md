# osign-core

The reference implementation of the [osign 0.2 file format](../../docs/osign-file-format.md), in Rust. MIT licensed.

It covers the core format only:

- `codec`: reading pages (including plain JSON Canvas files), reconciling edits made by JSON Canvas tools, and canonical writing.
- `json`: strict JSON input (duplicate member names are errors) and canonical JSON output, byte-identical to ECMAScript `JSON.stringify(value, null, 2)`.
- `canvas`: strict JSON Canvas 1.0 checks.
- `validate`: whole-file validation with the specification's error categories.
- `manifest`: document manifests (`document.json`) of the directory form.
- `migrate`: osign 0.1 to 0.2 migration.
- `markdown`: escaping of literal text for JSON Canvas `text`.
- `version`: the `version` field and compatibility levels.

Layout, components, prototypes, comments, rendering and merging are not part of it. Their data is preserved as opaque JSON.

```rust
let bytes = std::fs::read("design.canvas")?;
let report = osign_core::validate(&bytes);
for error in &report.errors {
    eprintln!("{error}");
}
let read = osign_core::read(&bytes)?;
for change in &read.reconciled {
    println!("{change}");
}
std::fs::write("design.canvas", osign_core::write(&read.document))?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

## The `osign` tool

`rust/osign-cli` builds a small command-line tool on this crate:

```
osign validate <file>...                  check osign 0.2 and strict JSON Canvas 1.0 conformance
osign fmt [--check] <file>...             rewrite pages and manifests in canonical form
osign migrate <in.osign.json> [-o <out>] [--force]
                                          convert an osign 0.1 file to a 0.2 page
```

Install it from a checkout with `cargo install --path rust/osign-cli`.

## Tests

`cargo test` at the repository root runs the unit tests, property tests (2,000 random documents write, read back and rewrite to identical bytes and pass the JSON Canvas checks), the CLI tests and the [conformance corpus](../../conformance/README.md).
