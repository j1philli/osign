# osign

osign is an open, git-friendly design file format. Every osign page is a strictly valid [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) file, so any JSON Canvas tool can open it, while each node carries precise design data (kind, parent, transform, style) in an `osign` object. Files have one canonical byte form, so diffs stay small, and unknown fields are preserved.

The current version is **osign 0.2.0**.

| Part | Status | Where |
|---|---|---|
| Specification | 0.2.0, normative | [`docs/osign-file-format.md`](docs/osign-file-format.md) |
| Design rationale | RFC 0002, accepted | [`docs/rfcs/0002-osign-v0.2.md`](docs/rfcs/0002-osign-v0.2.md) |
| JSON Schemas | 0.2 | [`schema/osign.schema.json`](schema/osign.schema.json) (pages), [`schema/osign-document.schema.json`](schema/osign-document.schema.json) (manifests) |
| Conformance corpus | 0.2, 69 cases | [`conformance/`](conformance/README.md) |
| Reference implementation | Rust crate `osign-core` 0.2.0 | [`rust/osign-core`](rust/osign-core/README.md) |
| Command-line tool | `osign validate`, `fmt`, `migrate` | [`rust/osign-cli`](rust/osign-cli) |
| Examples | 0.2 | [`examples/hello-world.canvas`](examples/hello-world.canvas), [`examples/mobile-app.canvas`](examples/mobile-app.canvas) |
| Viewer | **legacy, osign 0.1 only** | [below](#legacy-v01-viewer) |

Start with the [overview](docs/osign-overview.md).

## The `osign` tool

Build it with a Rust toolchain (1.88 or later):

```bash
cargo install --path rust/osign-cli
osign validate examples/hello-world.canvas   # osign 0.2 and strict JSON Canvas 1.0 checks
osign fmt design.canvas                      # rewrite in canonical form (--check to only check)
osign migrate old.osign.json                 # convert an osign 0.1 file to old.canvas
```

`osign fmt` and `osign validate` also accept plain JSON Canvas files (for example from Obsidian) and document manifests (`document.json`).

## Tests

```bash
cargo test        # Rust unit, property and CLI tests, and the whole conformance corpus
```

CI runs the same command on every pull request (`.github/workflows/rust.yml`).

## Implementing osign

An independent implementation should be able to work from the specification alone. It defines:

- the page and directory forms, every node field and kind, styles and text;
- how the JSON Canvas fields are derived from the osign layer, and how edits made by JSON Canvas tools are reconciled on read;
- the canonical bytes, which equal ECMAScript `JSON.stringify(value, null, 2) + "\n"` with a fixed member order;
- unknown-field preservation, versions and compatibility, error categories and the migration from 0.1.

Run the [conformance corpus](conformance/README.md) against your implementation. If the specification and the corpus disagree, please open an issue.

## Repository layout

- `docs/`: overview, specification, RFCs, and the legacy 0.1 format guide (`docs/legacy/`)
- `schema/`: JSON Schemas for 0.2; `schema/legacy/` holds the 0.1 schema
- `conformance/`: the conformance corpus
- `rust/`: `osign-core` (library) and `osign-cli` (the `osign` binary); `Cargo.toml` at the root is the workspace
- `examples/`: 0.2 example pages (`*.canvas`), the 0.1 originals (`*.osign.json`) and their images
- `shared/`, `shared-ui/`, `web-app/` and the Kotlin Toolchain files: the legacy viewer

## Legacy v0.1 viewer

This repository also contains a small viewer built with Kotlin Multiplatform and Compose Multiplatform, compiled to Kotlin/Wasm with the [Kotlin Toolchain](https://kotlin-toolchain.org/) (formerly Amper). **It only reads osign 0.1 files** (`examples/*.osign.json`) and cannot open osign 0.2 pages. It is kept as a demo and is not maintained as part of the 0.2 release.

- `project.yaml`, `common.module-template.yaml`, `compose.module-template.yaml`, `libs.versions.toml`, `kotlin`/`kotlin.bat`: Kotlin Toolchain configuration and wrapper scripts (`./kotlin` provisions its own JDK)
- `shared/`: osign 0.1 models, `parseOsign` and validation, with JVM tests
- `shared-ui/`: Compose UI (file picking, pan/zoom canvas, inspector)
- `web-app/`: the Wasm entry point and `index.html`
- `build-web.sh`: builds the web app into `web-app-dist/`

With [`just`](https://github.com/casey/just): `just build`, `just test` (JVM tests; the toolchain can't run Kotlin/Wasm tests yet, [KTC-5576](https://youtrack.jetbrains.com/issue/KTC-5576)), `just web` (serves the viewer at http://127.0.0.1:8080). In the viewer, click **Open files** and select an `.osign.json` document together with any images it references (for example `examples/mobile-app.osign.json` with `examples/resources/mobile/*.png`); relative asset paths are matched by file name.

`.github/workflows/pages.yml` deploys this legacy viewer to GitHub Pages from `main` when Pages is set to **GitHub Actions**. `./kotlin update` updates the toolchain.

## License

osign (the specification, schemas, corpus and code) is released under the [MIT License](LICENSE).

osign builds on [JSON Canvas](https://jsoncanvas.org/), an open format created by [Obsidian](https://obsidian.md/) and also published under the MIT License.
