# osign conformance corpus

Language-neutral test cases for the [osign 0.2 file format](../docs/osign-file-format.md). An implementation that passes every case reads, validates, formats and migrates files the same way as the reference implementation. The Rust test `rust/osign-core/tests/conformance.rs` runs the whole corpus on every change.

## Layout

```
manifest.json   every case: what to run, on which file, and what to expect
valid/          files that read successfully, with their expected canonical bytes
invalid/        files that must be rejected, each with an expected error category
migrate/        osign 0.1 files and their expected 0.2 bytes
```

Every file belongs to exactly one or two cases in `manifest.json`. Expected outputs are byte-exact: compare bytes, not parsed JSON.

## Case kinds

`manifest.json` has `"format": "0.2.0"` and a `cases` array. Each case has an `id`, a `kind`, an `input` path relative to this directory and a `description`.

| `kind` | Run | Expect |
|---|---|---|
| `canonical` | Validate `input`. | No errors; the bytes are already canonical. |
| `format` | Read `input` and write it canonically (`osign fmt`). Manifests (`document.json`) are formatted as manifests. | The output equals the bytes of `expected`. Validating `input` reports exactly the error categories in `errors` (none when absent). Reading `input` reports exactly the changes in `reconciliations` (`kind` and node `id`, in any order). |
| `reject` | Validate `input`. | At least one error, with the category in `error`. |
| `migrate` | Migrate the osign 0.1 `input` (`osign migrate`). | The output equals the bytes of `expected`. |

For `canonical`, `format` and `migrate`, the expected output is itself a fixed point: it validates with no errors, is canonical, and reads with no reconciliations.

Error categories (`json`, `structure`, `duplicate-id`, `osign-layer`, `version`, `legacy`, `manifest`, `json-canvas`) and reconciliation names (`adopted`, `orphaned`, `cycle-broken`, `moved`, `resized`, `recolored`, `retyped`) are defined in the specification, §7.4 and §11. Error messages are not compared.

## What is covered

- **Canonical bytes:** key order at every level, unknown members everywhere, number and string formatting, Markdown escaping of text versus notes, node order, manifests.
- **Projection:** derived JSON Canvas type, integer boxes under rotation and nesting, colors from fills and presets.
- **Reconciliation:** moves, resizes (including rotated nodes), recoloring, color removal, retyping, adoption of foreign nodes by containment, orphans and parent cycles, a plain Obsidian file, fractional coordinates written by other tools.
- **Rejection:** malformed JSON, wrong shapes, duplicate ids, malformed osign layers, every version rule, 0.1 files, malformed manifests and JSON Canvas violations.
- **Migration:** both public 0.1 examples and a file exercising every migration rule.

## Adding cases

Add the files, add an entry to `manifest.json`, and run `cargo test` from the repository root. A case that the reference implementation fails is either a bug in the implementation or in the specification; fix one of them in the same change.
