# osign overview

## What osign is

osign is an open, JSON-based, git-friendly design file format.

- **Every osign page is a valid [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) file.** Any JSON Canvas tool, such as Obsidian, can open it and shows a faithful flattened preview: boxes, labels, text, images and links.
- **Design data rides along.** Each node carries one `osign` object with its kind (`frame`, `rect`, `text`, …), its parent, a precise parent-relative transform, its style and any extension data.
- **Edits from JSON Canvas tools are kept.** If someone moves, resizes or recolors a node in a plain JSON Canvas tool, osign readers apply that edit to the design data instead of overwriting it.
- **One canonical byte form.** Two tools writing the same design produce the same bytes, so git diffs are small and formatting never churns.
- **Lossless and self-contained.** Unknown fields survive at every level, and everything needed to render a design lives in the document.

## Design principles

- Open, documented and stable: a written specification, a conformance corpus and an MIT-licensed reference implementation.
- Git-first and offline-friendly.
- A small core with well-defined extension points (`osign.data`, reserved members for layout, components and prototypes).
- Viewer-first: no external fetches are needed to render a document.

## A minimal page

```json
{
  "osign": {
    "version": "0.2.0",
    "name": "Hello"
  },
  "nodes": [
    {
      "id": "frame",
      "type": "group",
      "x": 0,
      "y": 0,
      "width": 400,
      "height": 300,
      "color": "#ffffff",
      "label": "Frame",
      "osign": {
        "kind": "frame",
        "transform": {
          "x": 0,
          "y": 0,
          "width": 400,
          "height": 300
        },
        "style": {
          "fills": [
            {
              "color": "#ffffff",
              "type": "solid"
            }
          ]
        }
      }
    },
    {
      "id": "title",
      "type": "text",
      "x": 40,
      "y": 40,
      "width": 200,
      "height": 32,
      "text": "Hello, osign",
      "osign": {
        "kind": "text",
        "parent": "frame",
        "transform": {
          "x": 40,
          "y": 40,
          "width": 200,
          "height": 32
        },
        "text": {
          "fontSize": 24
        }
      }
    }
  ],
  "edges": []
}
```

The top-level fields (`type`, `x`, `y`, `width`, `height`, `color`) are what JSON Canvas tools read. They are derived from the `osign` layer when the file is written.

## Where to go next

- [File format specification](osign-file-format.md): the normative rules, including canonical bytes, reconciliation, versions and migration.
- [RFC 0002](rfcs/0002-osign-v0.2.md): why the format looks like this.
- [Conformance corpus](../conformance/README.md): test files for independent implementations.
- [`osign-core`](../rust/osign-core/README.md): the Rust reference implementation and the `osign` command-line tool.
