# RFC 0002: osign v0.2

- **Status:** accepted (2026-12-05), with the amendments listed in §15
- **Replaces:** osign 0.1.0 (a migration is defined in §12)
- **Normative specification:** [osign 0.2 file format](../osign-file-format.md). This RFC records the design and its rationale; where the two differ, the specification wins.
- **Reference implementation:** [`rust/osign-core`](../../rust/osign-core/README.md) (codec, canonical writer, JSON Canvas validator, reconciliation, migration) and the `osign` command-line tool.
- **Conformance corpus:** [`conformance/`](../../conformance/README.md)

## 1. Goals

1. **Every osign file is a valid [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) file.** This is a hard requirement, checked by a conformance validator.
2. **JSON Canvas tools get a faithful preview and can edit it safely.** osign readers pick up their edits instead of overwriting them.
3. **Git-native.** Serialization is canonical (two writers produce identical bytes), diffs stay readable, and the structure allows a semantic merge driver.
4. **Collaboration-friendly.** Every property is an independently mergeable value: one parent pointer, sibling order given by array position, one value per property. This maps directly onto CRDTs.
5. **Lossless.** Unknown fields survive at every level.
6. **Self-contained.** Everything needed to render lives in the document, so it works offline and air-gapped.

### Why a new version

osign 0.1 is **not** valid JSON Canvas:
- Its node `type` values (`frame`, `shape`, `component`, …) aren't allowed.
- Text nodes lack `text`.
- Edges use `fromNodeId`/`toNodeId`.
- Coordinates may be fractional.

The bundled 0.1 examples fail validation with 25 and 152 violations.

## 2. Terminology

- **MUST**, **SHOULD** and **MAY** follow RFC 2119.
- A **document** is one design (§3). A **page** is one JSON Canvas file inside it.
- **Canvas layer:** the JSON Canvas fields of a node. **osign layer:** the node's `osign` object.

## 3. Documents and files

A document is either a **directory** or a **single file**.

### 3.1 Directory form (default for saved documents)

```
design.osign/
  document.json          document header and page list
  pages/
    <page-id>.canvas     one page; each is a complete, valid JSON Canvas file
  assets/
    <sha256>.<ext>       content-addressed binary assets (images, fonts)
  .osign/                tool-local cache (collaboration history, thumbnails); MUST NOT be committed
  .gitignore             SHOULD contain ".osign/"
```

`document.json`:

```json
{
  "osign": {
    "version": "0.2.0",
    "id": "doc-…",
    "name": "Checkout flow",
    "meta": { "created_at": "…" },
    "resources": { "tokens": [ … ], "fonts": [ … ], "components": [ … ] }
  },
  "pages": [ { "id": "page-1", "name": "Flows", "file": "pages/page-1.canvas" } ]
}
```

- `pages` order is page order.
- Every page file carries a minimal header so it can be identified on its own: `{ "osign": { "version": "0.2.0", "document": "doc-…", "page": "page-1" }, "nodes": […], "edges": […] }`.

### 3.2 Single-file form

A lone `.canvas` file whose top-level `osign` object carries the full header (`version`, `id`, `name`, `meta`, `resources`) is a one-page document. It's used for sharing, clipboard and export. Converting between the two forms is lossless.

### 3.3 Assets

- Binary assets are stored once, under `assets/`, named by the lowercase hex SHA-256 of their bytes plus an extension.
- Node `file` paths and image paints reference assets **relative to the document root** (`assets/9f86….png`).
- In the single-file form, assets MAY be inlined as `data:` URIs.
- *Known limitation:* Obsidian resolves `file` paths relative to the vault root, so image previews only appear when the document root is the vault root.

## 4. Two layers per node

```json
{
  "id": "card",
  "type": "group",
  "x": 120, "y": 140, "width": 321, "height": 132,
  "color": "#ffffff",
  "label": "Card",
  "osign": {
    "kind": "rect",
    "parent": "frame-1",
    "transform": { "x": 20, "y": 40, "width": 320.5, "height": 132 },
    "style": { "fills": [ { "type": "solid", "color": "#ffffff" } ], "cornerRadius": 12 }
  }
}
```

**Canvas-layer fields that are canonical** (stored only here):
- `id`
- `label`: the node's name, for every kind
- `text`: text content, escaped per §8.3
- `file`, `url`, `subpath`, `background`, `backgroundStyle`

**Canvas-layer fields that are derived** from the osign layer: `type`, `x`, `y`, `width`, `height`, `color`.

**osign-layer fields:**

| Key | Type | Notes |
|---|---|---|
| `kind` | string | §5 |
| `parent` | string | Omitted for roots. The only containment relation. |
| `transform` | object | §6 |
| `visible` | bool | Omitted when `true`. |
| `locked` | bool | Omitted when `false`. |
| `clipsContent` | bool | Frames clip descendants to their rounded box unless `false`; groups do not clip. |
| `style` | object | §7 |
| `text` | object | Text style, §8 |
| `layout`, `layoutItem` | object | Reserved for auto-layout (future RFC); preserved |
| `component` | object | Reserved for component and instance data (future RFC; §10); preserved |
| `vector` | object | Paths for `vector`/`boolean` kinds, §5 |
| `data` | object | Extensions, namespaced by reverse-DNS key (`"com.acme.plugin": {…}`) |

*Known limitation:* hidden nodes (`visible: false`) still appear in JSON Canvas previews.

### 4.1 Derivation (normative)

**`type`:**
- `text` if the node has text content.
- Otherwise `file` if it has `file`.
- Otherwise `link` if it has `url`.
- Otherwise `group`.
- `type` depends on content only, never on `kind`, so unknown kinds project the same way.

**`x`, `y`, `width`, `height`:**
- The box is the smallest integer box enclosing the node's world-space axis-aligned bounds.
- Each bound is first snapped to the nearest integer when within 1e-6.
- Then `x = floor(minX)` and `width = ceil(maxX) − x`; the same for `y` and `height`.

**`color`:**
- If `style.canvasColor` is present, use it (a JSON Canvas preset `"1"`–`"6"`, or hex).
- Otherwise, if the first fill is `solid`, use its color, reduced to `#RGB`/`#RRGGBB` (alpha dropped).
- Otherwise omit `color`.

### 4.2 Reconciliation (normative)

When a derived field differs from the value derived from the osign layer, a JSON Canvas tool edited the file. Readers MUST apply the edit, processing nodes parents-first:

| Change | Reader action |
|---|---|
| Box moved, size unchanged | Translate `transform` by the delta, converted into the parent's space. A group moved together with its contents therefore moves only the group. |
| Box resized | Set the size. Rotated nodes scale proportionally. |
| `color` changed to hex | Replace the first solid fill, or insert one. |
| `color` changed to a preset | Set `style.canvasColor`. |
| `color` removed | Remove `canvasColor` if present, otherwise the first solid fill. |
| Node has no `osign` object | **Adopt** it, keeping its JSON Canvas presentation. `text` becomes `note`, `group` becomes `section`, `link` stays `link`, and a `file` node becomes `image` (image extension) or `file`. Parent is the smallest container (`frame`, `group`, `section`, `component`, `instance`, `boolean`) that encloses its box and appears earlier in the array. |
| `parent` refers to a missing node | Make the node a root at its current canvas position. |
| Parent cycle | Break it at the node where it's detected. |
| Node has an `osign` object but no JSON Canvas `type` | Nothing to reconcile: no JSON Canvas tool wrote it. The canvas layer is derived on write. |

## 5. Kinds

| `kind` | JSON Canvas `type` | Notes |
|---|---|---|
| `frame` | group | Clips content; may hold `layout`. |
| `group` | group | Bounds wrap its children. |
| `rect`, `ellipse` | group | |
| `vector` | group | `osign.vector.paths: [{ "d": "<SVG path data>", "windingRule": "nonzero" \| "evenodd" }]`, in node-local units |
| `boolean` | group | `osign.vector.operation`: `union` \| `subtract` \| `intersect` \| `exclude`; operands are its children |
| `text` | text | Design text: glyphs only, no background. |
| `note` | text | A JSON Canvas card: background, border and padded Markdown-source text. `color` tints the card. Nodes adopted from JSON Canvas `text` become notes. |
| `section` | group | A labeled, tinted canvas region (JSON Canvas group semantics). The label is drawn above the box. Nodes adopted from JSON Canvas `group` become sections. |
| `image` | file | Prefer an image fill on a `rect` for cropping; `image` is a placed asset. |
| `component`, `instance` | group | §10 |
| `link`, `file` | link / file | Embeds |

Unknown kinds MUST be preserved. Like every kind, their JSON Canvas `type` is derived from content (§4.1).

## 6. Structure and geometry

- **Order:** array order is z-order (JSON Canvas: first = bottom). The canonical order is a depth-first pre-order traversal with siblings back-to-front, so a parent always precedes its children.
- **Transform:** relative to the parent.
  - `x`/`y` is the top-left of the unrotated box.
  - `width`/`height` are ≥ 0.
  - `rotation` is in degrees, clockwise, about the box center. It's omitted when 0.
  - World matrix = parent world × translate(x, y) × translate(w/2, h/2) × rotate(r) × translate(−w/2, −h/2).

## 7. Style

Colors are hex strings, `#RRGGBB` or `#RRGGBBAA`, in sRGB. A document MAY declare `"colorSpace": "display-p3"` in `resources`.

| Key | Type |
|---|---|
| `fills` | `Paint[]`, bottom to top |
| `strokes` | `Paint[]` |
| `strokeWeight` | number, or `{ top, right, bottom, left }` |
| `strokeAlign` | `inside` \| `center` \| `outside` (default `center`) |
| `strokeCap` / `strokeJoin` / `strokeMiterLimit` | `none`\|`round`\|`square` / `miter`\|`round`\|`bevel` / number |
| `dashPattern` | number[] |
| `cornerRadius` | number, or `[tl, tr, br, bl]` |
| `cornerSmoothing` | 0–1 |
| `opacity` | 0–1, default 1 |
| `blendMode` | `normal`, `pass-through` (groups only), `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity` |
| `effects` | `Effect[]` |
| `canvasColor` | JSON Canvas color override (§4.1) |

**Paint:**

```jsonc
{ "type": "solid", "color": "#3366FF" }
{ "type": "linear" | "radial" | "angular" | "diamond",
  "stops": [ { "position": 0, "color": "#FFFFFF" }, { "position": 1, "color": "#000000" } ],
  "transform": [a, b, c, d, e, f] }          // gradient space → node unit square
{ "type": "image", "asset": "assets/<sha256>.png",
  "scaleMode": "fill" | "fit" | "crop" | "tile", "transform": [a, b, c, d, e, f], "scale": 1 }
// every paint also accepts: "opacity" (0–1), "visible" (bool), "blendMode"
```

**Effect:**

```jsonc
{ "type": "dropShadow" | "innerShadow", "color": "#00000040",
  "offset": { "x": 0, "y": 4 }, "radius": 8, "spread": 0 }
{ "type": "layerBlur" | "backgroundBlur", "radius": 12 }
// every effect also accepts: "visible", "blendMode"
```

Gradient coordinates use the node unit square before `transform` and node dimensions. A default linear ramp runs from `(0, 0.5)` to `(1, 0.5)`. Radial and angular centers are `(0.5, 0.5)`; radial radius is `0.5`. Angular progress starts along positive x and increases clockwise in the y-down canvas. Diamond progress is `2 * (abs(x - 0.5) + abs(y - 0.5))`. Stops are ordered by position; colors interpolate in sRGB and clamp outside the stop range. A single stop is a constant color. Transforms must be finite and invertible.

Effect dimensions are node-local canvas units. Radius is twice Gaussian sigma; zero is unblurred. Positive spread dilates the shadow mask, negative spread erodes it. Drop shadows derive from the unshadowed subtree alpha and draw behind it; inner shadows derive from inverse alpha and are clipped to subtree alpha, above its contents. Multiple shadows retain list order within each kind. Layer blurs apply after shadows/contents and before layer opacity/blend. Background blur samples already drawn artwork and is clipped to the node's rounded rectangle (ellipse for ellipse nodes). Clipping parents crop their descendants' effects. Bounds conservatively include three sigma of blur.

This model mirrors Figma's paint, stroke and effect structure on purpose, to keep import lossless.

## 8. Text

### 8.1 Content

A text node's content is the JSON Canvas `text` field, escaped per §8.3. Content is plain Unicode; line breaks are `\n`.

### 8.2 Text style (`osign.text`)

| Key | Type |
|---|---|
| `fontFamily` | string; references `resources.fonts` |
| `fontWeight` | 1–1000 |
| `fontStyle` | `normal` \| `italic` |
| `fontSize` | number |
| `lineHeight` | `{ "unit": "px" \| "percent" \| "auto", "value": n }` |
| `letterSpacing` | `{ "unit": "px" \| "percent", "value": n }` |
| `textAlign` / `verticalAlign` | `left`\|`center`\|`right`\|`justify` / `top`\|`middle`\|`bottom` |
| `textDecoration` / `textCase` | `none`\|`underline`\|`strikethrough` / `none`\|`upper`\|`lower`\|`title` |
| `autoResize` | `none` \| `width` \| `height` |
| `truncate` | `ending`: in a fixed box, show only the lines that fit and end the last with "…" (0.1 viewer behavior) |
| `openTypeFeatures` | `{ "liga": true, … }` |
| `runs` | **Reserved.** Mixed styles are a future addition: `[{ "start", "end", "style" }]`, with offsets in Unicode scalar values over the unescaped content. |

Fills on a text node color its glyphs.

### 8.3 Markdown escaping (normative)

JSON Canvas `text` is Markdown. Nodes with `kind: "note"` preserve that Markdown source unchanged: writers MUST NOT escape it and readers MUST NOT unescape it. Notes adopted from a foreign JSON Canvas follow the same rule. Formatting is a display operation; editor offsets and stored content refer to the source.

Every other kind, including design text layers (`kind: "text"`) and unknown kinds, contains literal Unicode. **Writers MUST escape and readers MUST unescape** that text, so Markdown viewers show exactly what the designer typed. The rules below apply to literal text, not notes.

**Escaping:** insert `\` before:
- Any of `` \ ` * _ [ ] < > # | ~ = $ % & ^ { } ``, wherever it appears.
- `-` or `+` as the first non-blank character of a line.
- `.` or `)` immediately after a run of digits that starts a line (after optional blanks).

**Unescaping:** a `\` followed by any ASCII punctuation character is removed. Every other character is kept.

**Guarantees:**
- `unescape(escape(s)) == s` for all strings.
- Text typed in a Markdown tool without escapes reads back literally; for example, `**bold**` stays as the literal characters `**bold**`.

*Known limitation:* Markdown viewers may collapse leading indentation and repeated spaces. The content itself is preserved byte-exact.

## 9. Edges

Edges are standard JSON Canvas edges (`fromNode`, `toNode`, sides, ends, `color`, `label`). osign uses them for prototype connections and annotations, with details under the edge's `osign` object (for example `{ "kind": "prototype", "trigger": "click", "action": "navigate", "destination": "frame-2" }`). Edges MUST NOT express containment.

## 10. Components (direction; details in a future RFC)

- Component definitions are `component` nodes, indexed in `resources.components`.
- Instances store **overrides** as the source of truth: a map from component-node path to property overrides.
- An instance's children are **written into the file** as ordinary nodes, so JSON Canvas previews look right. Each one is marked with `osign.instanceOf`. Like coordinates, they're derived: readers rebuild them from the component and the overrides, and reconcile edits made to them as overrides.

## 11. Canonical serialization (normative)

The exact rules are in [specification §8](../osign-file-format.md#8-canonical-serialization). In short:

- Input is strict JSON: UTF-8, no duplicate member names, numbers are IEEE-754 doubles.
- Members are written in a fixed order:
  - **Top level:** `osign`, `nodes`, `edges`, then other members.
  - **Header:** `version`, `id`, `name`, `meta`, `resources`, then other members.
  - **Node:** `id`, `type`, `x`, `y`, `width`, `height`, `color`, `label`, `text`, `file`, `url`, `subpath`, `background`, `backgroundStyle`, `osign`, then other members.
  - **Node `osign` object:** `kind`, `parent`, `transform`, `style`, then other members.
  - **Transform:** `x`, `y`, `width`, `height`, `rotation`, then other members.
  - **Edge:** `id`, `fromNode`, `fromSide`, `fromEnd`, `toNode`, `toSide`, `toEnd`, `color`, `label`, `osign`, then other members.
  - **Everywhere else**, including all "other members" and everything nested in style, text and extension data: sorted by UTF-16 code units, recursively.
- The bytes are exactly ECMAScript's `JSON.stringify(value, null, 2) + "\n"`: 2-space indentation, LF, a trailing newline, minimal string escaping, and numbers in `Number::toString` form (integral values as integers, `-0` as `0`).
- `rotation: 0` and an empty `style` are omitted. Writers SHOULD NOT write `visible: true` or `locked: false`; canonical formatting keeps them if present.

## 12. Compatibility and versioning

- **Unknown members MUST be preserved** at every level: top level, header, nodes, node `osign` objects, transforms, styles and other `osign` values, edges and manifests.
- `version` follows SemVer. Its compatibility level is `MAJOR.MINOR` before 1.0 and `MAJOR` from 1.0. Readers MUST refuse levels they do not implement. From 1.0, readers MUST read a higher minor version, preserving unknown members. Details: [specification §10](../osign-file-format.md#10-versions-and-compatibility).
- **Migration from 0.1** ([specification §12](../osign-file-format.md#12-migration-from-01)):
  - Node types become kinds (`shape` becomes `rect`).
  - A text node's `label` becomes its `text`.
  - `style.fill` and `style.stroke` become `fills` and `strokes`; `borderRadius` becomes `cornerRadius`.
  - Absolute geometry becomes parent-relative.
  - `children` and `"contains"` edges are dropped in favor of `osign.parent`.
  - `fromNodeId`/`toNodeId` become `fromNode`/`toNode`.
  - `layout`, `component` and `data` move under `osign`.

## 13. Git integration (informative)

- **Derived coordinates are noisy in diffs.** JSON Canvas coordinates are absolute, so moving a parent rewrites every descendant's `x`/`y` (101 changed lines for a frame with 99 children). The osign layer changes once.
- **Recommended merge setup:**
  - A semantic merge driver (`*.canvas merge=<driver>`) that replays both sides against the merge base, merges independent edits, and reports only true conflicts. One property per value, one parent pointer and array-position ordering make this possible.
  - A `textconv` diff driver that prints semantic changes ("frame-1 moved +37,0").
- **What a semantic driver can resolve:** a prototype driver merged cleanly where git's line merge conflicted: a frame moved on one branch with a child moved on the other; both branches adding layers to the same parent; reorder plus resize of one layer; non-overlapping edits to the same text. It reported true conflicts: the same property changed differently on both sides, and overlapping text edits.
- This repository does not ship a merge or diff driver. Canonical formatting (`osign fmt`) is enough to keep diffs stable.

## 14. Open items for later RFCs

- Auto-layout (flow, wrap and grid) in `layout` and `layoutItem`.
- Component definitions, instances and overrides in detail.
- Variables and modes.
- Prototyping interactions on edges.
- Comments.
- Mixed-style text runs.
- Vector path details beyond §5 and boolean operation semantics.

## 15. Amendments at acceptance

The proposal was accepted with these changes, made so that an independent implementation can produce canonical bytes from the text alone:

1. **Key order** (§11) now matches existing canonical files: transforms are written `x`, `y`, `width`, `height`, `rotation` instead of lexically, and `url` precedes `subpath`.
2. **Numbers and strings** are defined by ECMAScript `JSON.stringify`, so integral values never carry a fraction anywhere in the file, not only in transforms. Member names sort by UTF-16 code units.
3. **Strict input:** duplicate member names, number overflow and unpaired surrogates are errors.
4. **Versions** (§12) use compatibility levels: before 1.0 the minor version is breaking. The release version is `0.2.0`; files marked `0.2.0-draft` remain readable.
5. **Unknown kinds** project their JSON Canvas `type` from content, as §4.1 always did; the contradicting sentence in §5 was removed.
6. **Transforms** keep unknown members, and malformed `osign` layers are errors instead of being silently dropped.
7. **Notes and sections** (§4.2, §5, §8.3): plain JSON Canvas text cards are adopted as Markdown notes and groups as sections, and only non-note text is escaped.
8. **Nodes without a JSON Canvas `type`** are derived rather than reconciled, so a tool that writes only the osign layer does not lose its colors.
9. **Error categories** and a **conformance corpus** define reader, writer and validator conformance.
