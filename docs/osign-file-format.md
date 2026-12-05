# osign 0.2 file format

- **Version:** 0.2.0
- **Status:** normative. Accepted through [RFC 0002](rfcs/0002-osign-v0.2.md), which records the design rationale.
- **Conformance corpus:** [`conformance/`](../conformance/README.md)
- **Reference implementation:** [`rust/osign-core`](../rust/osign-core/README.md) and the `osign` command-line tool
- **Schemas:** [`schema/osign.schema.json`](../schema/osign.schema.json) (pages), [`schema/osign-document.schema.json`](../schema/osign-document.schema.json) (manifests)

This document is everything an independent implementation needs to read osign files, to accept edits made by plain JSON Canvas tools, and to write byte-identical canonical output. Where this document and the RFC differ, this document wins. Where this document and the reference implementation differ, that is a bug in one of them; the conformance corpus decides.

## 1. Conventions

- **MUST**, **MUST NOT**, **SHOULD** and **MAY** follow [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119).
- *Object*, *member*, *array*, *string* and *number* are JSON terms ([RFC 8259](https://www.rfc-editor.org/rfc/rfc8259)).
- Paths such as `nodes[3].osign.transform.x` name members inside a file.
- Error categories are written in `code` (`json`, `structure`, …) and defined in §11.

## 2. Overview

osign is an open, git-friendly design file format. A design is stored as one or more **pages**. Every page is a strictly valid [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) file:

- The JSON Canvas fields of each node (`type`, integer `x`/`y`/`width`/`height`, `color`, `label`, `text`, `file`, `url`) are a faithful, flattened preview. Any JSON Canvas tool can show and edit it.
- Precise design data lives in one `osign` object per node: the node's kind, its parent, a parent-relative floating-point transform, its style and any extension data.
- Fields that exist in both layers (type, box, color) are **derived** from the `osign` layer when writing and **reconciled** when reading. An edit made in a plain JSON Canvas tool is applied instead of being overwritten (§7).
- Writing is **canonical**: the same document always produces the same bytes (§8), so diffs stay small and two tools never fight over formatting.
- **Unknown members are preserved** at every level (§9).

## 3. Files and documents

### 3.1 Pages

A page is a UTF-8 JSON file, conventionally named `*.canvas`. Its top level is an object with these members:

| Member | Type | Notes |
|---|---|---|
| `osign` | object | The **header** (§4). Required in files written by osign tools. |
| `nodes` | array of objects | §5. Treated as `[]` when absent. |
| `edges` | array of objects | §6. Treated as `[]` when absent. |
| anything else | any | Unknown members, preserved. |

A file with no `osign` member is a **plain JSON Canvas file**. Readers MUST accept it (§7.1); canonical writing adds a header.

### 3.2 Single-file form

A lone page whose header carries the full document header (`version`, `id`, `name`, `meta`, `resources`) is a one-page document. Use it for sharing, the clipboard and export. Assets MAY be inlined as `data:` URIs in this form.

### 3.3 Directory form

```
design.osign/
  document.json          the manifest: document header and ordered page list
  pages/
    <page-id>.canvas     one page per file
  assets/
    <sha256>.<ext>       content-addressed binary assets (images, fonts)
  .osign/                tool-local cache; MUST NOT be committed
  .gitignore             SHOULD contain ".osign/"
```

The **manifest** `document.json` is an object:

| Member | Type | Notes |
|---|---|---|
| `osign` | object | The document header (§4), required. |
| `pages` | array | Required. Page order. Each entry is an object with string `id` (unique within the manifest), string `name` and string `file`. Entries MAY carry other members, which are preserved. |
| anything else | any | Preserved. |

A page `file` MUST be a document-relative path: `/`-separated, not starting with `/`, with no empty, `.` or `..` segments, no `\` and no `:`. Page files SHOULD be named `pages/<page-id>.canvas`.

Each page in a directory document carries a minimal header so it can be identified on its own: `"osign": { "version": "0.2.0", "document": "<document id>", "page": "<page id>" }`.

A file whose top level has a `pages` member and no `nodes` member is a manifest. A reader asked to open a page MUST refuse a manifest (`manifest` error).

### 3.4 Assets

- Binary assets are stored once under `assets/`, named by the lowercase hexadecimal SHA-256 of their bytes plus a lowercase extension.
- Node `file` paths and image paints reference assets relative to the document root (`assets/9f86….png`).
- Content addressing is a convention. Readers MUST NOT reject a document whose asset names do not match their hashes; they MAY warn.

*Known limitation:* Obsidian resolves `file` paths relative to the vault root, so image previews only appear when the document root is the vault root.

## 4. Header

| Member | Type | Notes |
|---|---|---|
| `version` | string | Required. The osign version the file was written for (§10). Writers MUST write it; new and migrated files use `0.2.0`. |
| `id` | string | Document id. |
| `name` | string | Document name. |
| `meta` | object | Free-form metadata (`author`, `created_at`, …). |
| `resources` | object | Shared resources: `assets`, `tokens`, `fonts`, `components`, `colorSpace`. Preserved as JSON; their detailed semantics are outside this version. |
| `document`, `page` | string | Directory form only (§3.3). |
| `migratedFrom` | string | Written by migration from 0.1 (§12). |
| anything else | any | Preserved. |

## 5. Nodes

Each node has two layers.

```json
{
  "id": "card",
  "type": "group",
  "x": 120,
  "y": 140,
  "width": 321,
  "height": 132,
  "color": "#ffffff",
  "label": "Card",
  "osign": {
    "kind": "rect",
    "parent": "frame-1",
    "transform": { "x": 20, "y": 40, "width": 320.5, "height": 132 },
    "style": { "cornerRadius": 12, "fills": [ { "color": "#ffffff", "type": "solid" } ] }
  }
}
```

### 5.1 Canvas layer

| Member | Type | Role |
|---|---|---|
| `id` | string | Required, unique among the page's nodes. Canonical. |
| `type` | string | **Derived** (§7.4). |
| `x`, `y`, `width`, `height` | integer | **Derived**: the integer bounding box in canvas space (§7.4). |
| `color` | string | **Derived** from the style (§7.4). A JSON Canvas preset `"1"`–`"6"` or `#RGB`/`#RRGGBB`. |
| `label` | string | Canonical home of the node's name, for every kind. |
| `text` | string | Canonical home of text content, Markdown-escaped per §5.6. |
| `file` | string | Canonical home of the asset or file path. |
| `url` | string | Canonical home of a link target. |
| `subpath`, `background`, `backgroundStyle` | any | JSON Canvas members that osign does not interpret. Preserved. |
| `osign` | object | The osign layer. |
| anything else | any | Preserved. |

If `type`, `color`, `label`, `text`, `file` or `url` is present it MUST be a string, and `x`, `y`, `width` and `height` MUST be numbers; otherwise the file has a `structure` error.

### 5.2 osign layer

| Member | Type | Notes |
|---|---|---|
| `kind` | string | §5.3. When absent, the kind is chosen as for adoption (§7.2). |
| `parent` | string | The id of the parent node. Omitted for roots. This is the only containment relation. |
| `transform` | object | §5.4. When absent, all values are 0. |
| `style` | object | §5.5. |
| `visible` | boolean | Writers SHOULD omit it when `true`. |
| `locked` | boolean | Writers SHOULD omit it when `false`. |
| `clipsContent` | boolean | Frames clip their descendants to their (rounded) box unless this is `false`. Groups never clip. |
| `text` | object | Text style, §5.6. |
| `vector` | object | Paths for `vector` and `boolean` kinds, §5.3. |
| `layout`, `layoutItem` | object | **Reserved** for auto-layout (§13). Preserved. |
| `component`, `instanceOf` | any | **Reserved** for components (§13). Preserved. |
| `data` | object | Extensions, keyed by reverse-DNS name (`"com.example.plugin": {…}`). |
| anything else | any | Preserved. |

If a node has an `osign` member that is not an object, or `kind` or `parent` is present and not a string, or `transform` or `style` is present and not an object, the file has an `osign-layer` error.

*Known limitation:* hidden nodes (`visible: false`) still appear in JSON Canvas previews.

### 5.3 Kinds

| `kind` | Typical JSON Canvas `type` | Meaning |
|---|---|---|
| `frame` | group | A container that clips its content (see `clipsContent`). |
| `group` | group | A container whose bounds wrap its children. Does not clip. |
| `section` | group | A labeled, tinted canvas region with JSON Canvas group semantics. JSON Canvas groups are adopted as sections. |
| `rect`, `ellipse` | group | Shapes. |
| `vector` | group | `osign.vector.paths: [{ "d": "<SVG path data>", "windingRule": "nonzero" \| "evenodd" }]` in node-local units. |
| `boolean` | group | `osign.vector.operation`: `union`, `subtract`, `intersect` or `exclude`; its children are the operands. |
| `text` | text | Design text: glyphs only, no background. Content is literal (§5.6). |
| `note` | text | A JSON Canvas card: background, border and padded Markdown text. `color` tints the card. JSON Canvas text nodes are adopted as notes. |
| `image` | file | A placed image asset. Prefer an image fill on a `rect` when cropping is needed. |
| `component`, `instance` | group | Reserved for components (§13). Containers. |
| `link`, `file` | link / file | Embeds. |

The **containers** are `frame`, `group`, `section`, `component`, `instance` and `boolean`. Only containers adopt foreign nodes (§7.2).

Unknown kinds MUST be preserved. Their JSON Canvas `type` is derived from content like every other kind (§7.4).

### 5.4 Transform

| Member | Type | Notes |
|---|---|---|
| `x`, `y` | number | Top-left of the unrotated box, in the parent's coordinate space. |
| `width`, `height` | number | MUST NOT be negative. |
| `rotation` | number | Degrees, clockwise, about the box center. Omitted when 0. |
| anything else | any | Preserved. |

Each of the five members, when present, MUST be a number, and `width` and `height` MUST be ≥ 0; otherwise the file has an `osign-layer` error.

The **local matrix** of a node maps node-local points to parent space:

```
local = translate(x, y)                                              if rotation = 0
local = translate(x, y) · translate(w/2, h/2) · rotate(rotation) · translate(−w/2, −h/2)   otherwise
world = world(parent) · local          (world of a root = identity)
```

An affine matrix `[a, b, c, d, e, f]` maps `(x, y)` to `(a·x + c·y + e, b·x + d·y + f)`. `rotate(r)` is `[cos θ, sin θ, −sin θ, cos θ, 0, 0]` with `θ = r · (π / 180)`. `M · N` applies `N` first; its components are `[a1·a2 + c1·b2, b1·a2 + d1·b2, a1·c2 + c1·d2, b1·c2 + d1·d2, a1·e2 + c1·f2 + e1, b1·e2 + d1·f2 + f1]`. All arithmetic is IEEE-754 double precision.

### 5.5 Style

Colors are hex strings, `#RRGGBB` or `#RRGGBBAA`, in sRGB. A document MAY declare `"colorSpace": "display-p3"` in `resources`.

| Member | Type |
|---|---|
| `fills` | `Paint[]`, bottom to top |
| `strokes` | `Paint[]` |
| `strokeWeight` | number, or `{ "top", "right", "bottom", "left" }` |
| `strokeAlign` | `inside`, `center` or `outside` (default `center`) |
| `strokeCap` / `strokeJoin` / `strokeMiterLimit` | `none`, `round` or `square` / `miter`, `round` or `bevel` / number |
| `dashPattern` | number[] |
| `cornerRadius` | number, or `[tl, tr, br, bl]` |
| `cornerSmoothing` | 0–1 |
| `opacity` | 0–1, default 1 |
| `blendMode` | `normal`, `pass-through` (groups only), `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `color`, `luminosity` |
| `effects` | `Effect[]` |
| `canvasColor` | JSON Canvas color override (§7.4) |

**Paint:**

```jsonc
{ "type": "solid", "color": "#3366FF" }
{ "type": "linear" | "radial" | "angular" | "diamond",
  "stops": [ { "position": 0, "color": "#FFFFFF" }, { "position": 1, "color": "#000000" } ],
  "transform": [a, b, c, d, e, f] }          // gradient space → node unit square
{ "type": "image", "asset": "assets/<sha256>.png",
  "scaleMode": "fill" | "fit" | "crop" | "tile", "transform": [a, b, c, d, e, f], "scale": 1 }
// every paint also accepts "opacity" (0–1), "visible" (boolean) and "blendMode"
```

**Effect:**

```jsonc
{ "type": "dropShadow" | "innerShadow", "color": "#00000040",
  "offset": { "x": 0, "y": 4 }, "radius": 8, "spread": 0 }
{ "type": "layerBlur" | "backgroundBlur", "radius": 12 }
// every effect also accepts "visible" and "blendMode"
```

Gradient coordinates use the node's unit square before `transform` and node dimensions. A default linear ramp runs from `(0, 0.5)` to `(1, 0.5)`. Radial and angular centers are `(0.5, 0.5)`; the radial radius is `0.5`. Angular progress starts along positive x and increases clockwise in the y-down canvas. Diamond progress is `2 · (|x − 0.5| + |y − 0.5|)`. Stops are ordered by position; colors interpolate in sRGB and clamp outside the stop range. A single stop is a constant color. Gradient transforms must be finite and invertible.

Effect dimensions are node-local canvas units. Radius is twice the Gaussian sigma; zero is unblurred. Positive spread dilates the shadow mask; negative spread erodes it. Drop shadows derive from the unshadowed subtree alpha and draw behind it. Inner shadows derive from inverse alpha, are clipped to the subtree alpha and draw above its contents. Multiple shadows keep list order within each kind. Layer blurs apply after shadows and contents and before layer opacity and blend. Background blur samples the artwork already drawn and is clipped to the node's rounded rectangle (its ellipse for `ellipse` nodes). Clipping parents crop their descendants' effects. Bounds conservatively include three sigma of blur.

Unknown style members and unknown paint or effect types MUST be preserved.

### 5.6 Text

A node's text content is the JSON Canvas `text` member. Content is Unicode; line breaks are `\n`.

**Text style** (`osign.text`):

| Member | Type |
|---|---|
| `fontFamily` | string; references `resources.fonts` |
| `fontWeight` | 1–1000 |
| `fontStyle` | `normal` or `italic` |
| `fontSize` | number |
| `lineHeight` | `{ "unit": "px" \| "percent" \| "auto", "value": n }` |
| `letterSpacing` | `{ "unit": "px" \| "percent", "value": n }` |
| `textAlign` / `verticalAlign` | `left`, `center`, `right` or `justify` / `top`, `middle` or `bottom` |
| `textDecoration` / `textCase` | `none`, `underline` or `strikethrough` / `none`, `upper`, `lower` or `title` |
| `autoResize` | `none`, `width` or `height` |
| `truncate` | `ending`: in a fixed box, show only the lines that fit and end the last one with "…" |
| `openTypeFeatures` | `{ "liga": true, … }` |
| `runs` | **Reserved** for mixed styles: `[{ "start", "end", "style" }]`, offsets in Unicode scalar values over the unescaped content. |

Fills on a text node color its glyphs.

**Markdown escaping (normative).** JSON Canvas `text` is Markdown.

- Nodes with `kind: "note"` hold Markdown source. Writers MUST NOT escape it and readers MUST NOT unescape it.
- Every other kind holds literal text. Writers MUST escape it and readers MUST unescape it, so a Markdown viewer shows exactly what the designer typed.

*Escaping* inserts `\` before:

- each of `` \ ` * _ [ ] < > # | ~ = $ % & ^ { } ``, wherever it appears;
- `-` or `+` when it is the first character of a line after any leading spaces and tabs;
- `.` or `)` when it immediately follows a run of ASCII digits that starts a line after any leading spaces and tabs.

*Unescaping* removes every `\` that is followed by an ASCII punctuation character (U+0021–U+002F, U+003A–U+0040, U+005B–U+0060, U+007B–U+007E) and keeps that character. All other characters, including a `\` before anything else, are kept.

`unescape(escape(s)) = s` for every string. Text typed in a Markdown tool without escapes reads back literally: `**bold**` stays the literal characters `**bold**` and is written back as `\*\*bold\*\*`.

*Known limitation:* Markdown viewers may collapse leading indentation and repeated spaces. The content itself is preserved exactly.

## 6. Edges

Edges are standard JSON Canvas edges: `id`, `fromNode`, `fromSide`, `fromEnd`, `toNode`, `toSide`, `toEnd`, `color`, `label`. osign-specific details live in the edge's `osign` object (for example a prototype connection or an annotation); their semantics are outside this version and they are preserved. Edges MUST NOT express containment; that is `osign.parent`. Readers keep edges as JSON objects; a non-object edge is a `structure` error.

## 7. Reading

A reader turns a page into a document model: header, nodes (with layers as above), edges and unknown top-level members. Reading is deliberately tolerant of JSON Canvas edits. It proceeds in this order.

### 7.1 Classification and decoding

1. Parse the bytes as strict JSON (§8.1). Failures are `json` errors.
2. If the top level has no `osign` member and has `osign_version` equal to `0.1` or starting with `0.1.`, the file is osign 0.1 and MUST be migrated (§12), not read (`legacy` error). Any other top-level `osign_version` is an unknown member.
3. If the top level has `pages` and no `nodes`, it is a manifest (§3.3; `manifest` error when a page is expected).
4. The top level MUST be an object; `osign`, when present, MUST be an object; `nodes` and `edges`, when present, MUST be arrays; every node and edge MUST be an object; every node MUST have a string `id` (`structure` errors). Node ids MUST be unique (`duplicate-id`).
5. **Header.** With no `osign` member the header becomes `{ "version": "<the reader's version>" }`. A header without `version` is read as the reader's own version and gets that `version` (validation still reports it, §11). Otherwise `version` MUST be supported (§10; `version` error).
6. **Nodes.** For each node, record its canvas-layer `type` (default `group`), its box (each of `x`, `y`, `width`, `height` rounded to the nearest integer, ties away from zero, absent as 0), its `color` and whether a `type` member is present. Then take `label`, `text`, `file`, `url` and the `osign` layer apart as in §5. A node with no `osign` member is **foreign** and is adopted (§7.2).
7. Unescape `text` for every kind except `note` (§5.6).

### 7.2 Parents

Process nodes in file order.

- A node with an `osign` layer whose `parent` names a node that does not exist is **orphaned**: its parent is removed and its geometry is rebuilt from its canvas box (§7.4 step 2).
- A **foreign** node is **adopted**:
  - Its kind comes from its JSON Canvas `type`: `text` becomes `note`; `group` becomes `section`; `file` becomes `image` when the path ends, case-insensitively, in `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg` or `.avif`, and `file` otherwise; any other type (including `link`) becomes the kind of the same name. A missing `type` counts as `group`.
  - Its `color`, when present, is applied to its style as a color edit (§7.4 step 4).
  - Its parent is the container (§5.3) that appears **earlier** in the file and whose canvas box encloses the node's canvas box (edges may touch). If several do, the one with the smallest box area wins; on equal area, the one that appears last. With none, the node is a root.
  - Its geometry is rebuilt from its canvas box (§7.4 step 2).

### 7.3 Cycles and order

Then break parent cycles: for each node in file order that has not been visited, follow parent links, marking nodes as *on the current walk*. Stop at a root or at a node finished by an earlier walk. If the walk reaches a node already on the current walk, that node closes a cycle: its parent is removed and its geometry is rebuilt from its canvas box. Mark every node of the walk finished.

Then put the nodes in **canonical order**: a depth-first pre-order traversal where roots keep their relative file order and each node's children keep their relative file order. A parent therefore always precedes its children, and array order is JSON Canvas z-order (first = bottom).

### 7.4 Projection and reconciliation

The canvas layer is a function of the osign layer (the **projection**):

- **`type`:** `text` if the node has text content; otherwise `file` if it has `file`; otherwise `link` if it has `url`; otherwise `group`. It depends on content only, never on `kind`.
- **Box:** take the four corners of the node's `width × height` box through its world matrix (§5.4). Let `minX`, `minY`, `maxX`, `maxY` be their extremes. Snap each of the four to the nearest integer when it is within 1e-6 of it. Then `x = floor(minX)`, `y = floor(minY)`, `width = ceil(maxX) − x`, `height = ceil(maxY) − y`.
- **`color`:** `style.canvasColor` when it is a string. Otherwise, when the first entry of `style.fills` is an object with `"type": "solid"` and a string `color`, that color with any alpha removed (`#RGBA` → `#RGB`, `#RRGGBBAA` → `#RRGGBB`). Otherwise no color.

**Reconciliation.** When the canvas layer in the file disagrees with the projection, a JSON Canvas tool edited the file, and the reader MUST apply the edit. Visit nodes in canonical order, so each node's parent is already final:

1. If the node has an `osign` layer but no JSON Canvas `type` member, its canvas layer was never written by a JSON Canvas tool. Skip steps 2–5 for it: its canvas layer is simply derived on write.
2. **Rebuild** (adopted, orphaned and cycle-breaking nodes): the transform becomes `x, y` = the file box's top-left mapped through the inverse of the parent's world matrix, `width`, `height` = the file box size (negative sizes become 0), rotation 0.
3. Otherwise compare the file box with the projected box. If they are equal, nothing changes.
   - **Moved** (same width and height): map the difference `(file.x − projected.x, file.y − projected.y)` through the inverse of the parent world's linear part (no translation) and add it to `transform.x`, `transform.y`.
   - **Resized**, when the node's world matrix is axis-aligned (|b| and |c| below 1e-12): `x, y` = the file box's top-left through the inverse parent world; `width`, `height` = the absolute values of the file box size through the inverse parent linear part; rotation unchanged.
   - **Resized**, when rotated: multiply `width` by `file.width / max(projected.width, 1)` and `height` by `file.height / max(projected.height, 1)` (clamping at 0), project the box again, and translate by the remaining top-left difference as for a move.

   Because a parent's change is applied first, moving a group together with all its contents moves only the group. An axis-aligned resize takes the whole file box, so a child's projected box can then differ from the file by a pixel, and that child is reconciled in turn.
4. **Color** (nodes with an `osign` layer and a `type` member). If the file's `color` differs from the projected color:
   - a value starting with `#`: set the `color` of the first fill when it is `solid`, otherwise insert `{ "type": "solid", "color": <value> }` at the start of `fills` (creating `fills` if needed); remove `canvasColor`;
   - any other value: set `style.canvasColor` to it;
   - absent: remove `canvasColor` if present; otherwise, when the first fill is `solid`, remove it, and remove `fills` if it is now empty.
5. **Type.** If the file's `type` differs from the projected type, report it. The projected type is written back.

`label`, `text`, `file` and `url` are canonical in the canvas layer, so edits to them need no reconciliation.

Implementations MUST report each change, using these names: `adopted`, `orphaned`, `cycle-broken`, `moved`, `resized`, `recolored`, `retyped`. The corpus lists the expected changes for every edit case.

The box snapping makes projection insensitive to last-bit differences between math libraries in all but pathological cases; the corpus avoids such boundaries.

## 8. Canonical serialization

### 8.1 Strict JSON input

- Files MUST be [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259) JSON in UTF-8 without a byte-order mark.
- Object member names MUST be unique within each object, at every depth.
- Strings MUST NOT contain `\u` escapes of unpaired surrogates.
- Numbers are IEEE-754 double-precision values ([I-JSON](https://www.rfc-editor.org/rfc/rfc7493)). A number whose magnitude overflows a double is an error. Integers beyond ±2^53 are not preserved exactly; they become the nearest double.

Violations are `json` errors.

### 8.2 The canonical value

Canonical writing first builds a JSON value with members in this order. "Sorted" means sorted by comparing member names as sequences of UTF-16 code units (the order of ECMAScript `Array.prototype.sort` on strings, and of [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785)). Every nested value that is not listed below is **deep-sorted**: all objects inside it have their members sorted, at every depth; arrays keep their order.

**Top level:** `osign`, `nodes`, `edges`, then unknown members sorted. `nodes` and `edges` are always written, as `[]` when empty.

**Header:** `version`, `id`, `name`, `meta`, `resources` (each only when present), then the other members sorted. All values deep-sorted.

**Node**, nodes in canonical order (§7.3):

| Order | Member | Value |
|---|---|---|
| 1 | `id` | |
| 2 | `type` | projected |
| 3–6 | `x`, `y`, `width`, `height` | projected integers |
| 7 | `color` | projected; omitted when there is none |
| 8–11 | `label`, `text`, `file`, `url` | when present; `text` escaped per §5.6 unless the kind is `note` |
| 12–14 | `subpath`, `background`, `backgroundStyle` | when present, deep-sorted |
| 15 | `osign` | below |
| 16… | other members | sorted, deep-sorted |

**Node `osign` object:** `kind`; `parent` when present; `transform`; `style` when it has at least one member (deep-sorted); then the other members sorted and deep-sorted.

**Transform:** `x`, `y`, `width`, `height` (always), `rotation` only when it is not 0, then the other members sorted and deep-sorted.

**Edge:** `id`, `fromNode`, `fromSide`, `fromEnd`, `toNode`, `toSide`, `toEnd`, `color`, `label`, `osign` (each when present), then the other members sorted. All values deep-sorted.

**Manifest** (§3.3): `osign` (header order as above), `pages`, then the other members sorted. Each page entry: `id`, `name`, `file`, then the other members sorted. All values deep-sorted.

Nothing else is removed or added: for example `visible: true` stays if a file has it. A reader's model members that would collide with the members above (a key named `type` among unknown node members, say) are ignored on write.

### 8.3 Bytes

The canonical bytes are exactly what ECMAScript produces for the canonical value with

```js
JSON.stringify(value, null, 2) + "\n"
```

that is:

- **Layout.** 2-space indentation; one member or element per line; `"name": value` with one space after the colon; `,` at the end of every member and element but the last; empty objects and arrays written as `{}` and `[]`; LF line endings; one final `\n`; no other whitespace.
- **Strings.** Escape `"` as `\"`, `\` as `\\`, U+0008 as `\b`, U+0009 as `\t`, U+000A as `\n`, U+000C as `\f`, U+000D as `\r`, and every other character below U+0020 as `\u00xx` with lowercase hex. Write every other character, including `/`, U+007F and U+2028, as its UTF-8 bytes.
- **Numbers.** ECMAScript `Number::toString`: take the shortest decimal digit string `d₁…dₖ` and exponent `n` such that the value is `0.d₁…dₖ × 10ⁿ` and round-trips to the same double. Then:
  - `0` and `-0` are written `0`; negative values get a leading `-`;
  - `k ≤ n ≤ 21`: the digits followed by `n − k` zeros (`100`, `100000000000000000000`);
  - `0 < n ≤ 21`: the first `n` digits, `.`, the remaining digits (`320.5`);
  - `−6 < n ≤ 0`: `0.`, `−n` zeros, the digits (`0.000001`);
  - otherwise exponent form with `e`, an explicit sign and the exponent `n − 1`: `1e+21`, `1.5e-7`, `1.7976931348623157e+308`.

  So `1.0` is written `1`, `2.5E+3` is written `2500`, and integral values never have a fraction.

An ECMAScript implementation gets these bytes by building the canonical value with members in the canonical order and calling `JSON.stringify`, **except** that ECMAScript objects always enumerate integer-like member names (`"0"`, `"42"`) first in numeric order. Implementations in ECMAScript MUST serialize objects containing such names themselves.

### 8.4 Canonical form and formatting

A file is **canonical** when its bytes equal the canonical bytes of the document read from it. `osign fmt` reads a file (§7) and writes its canonical bytes; reading canonical bytes again yields no reconciliation and the same bytes.

## 9. Unknown members and losslessness

Readers MUST preserve, and canonical writers MUST write back, every member they do not interpret: at the top level, in the header, on nodes, inside node `osign` objects, inside transforms, inside styles and every other `osign` value, on edges, inside edge `osign` objects, in manifests and in manifest page entries. Canonical writing changes only:

- the order of members and the whitespace (§8);
- the textual form of numbers and escaped strings (§8.3);
- the derived canvas-layer members `type`, `x`, `y`, `width`, `height` and `color` (§7.4), and the Markdown escaping of non-note `text`;
- `rotation: 0` and an empty `style` object, which are omitted;
- a missing header, header `version`, `nodes` or `edges`, which are added.

A file that is already canonical is never changed. A JSON Canvas tool that drops unknown members when it saves a file (including `osign` objects) loses that data; osign readers then adopt the affected nodes as foreign nodes.

## 10. Versions and compatibility

- `version` is a [Semantic Versioning 2.0.0](https://semver.org) string: `MAJOR.MINOR.PATCH`, optionally followed by `-pre-release` and `+build` identifiers.
- The **compatibility level** of a version is `MAJOR.MINOR` while `MAJOR` is 0, and `MAJOR` from 1.0.0 on.
- A reader MUST refuse a file whose compatibility level it does not implement (`version` error) rather than misread it. A reader implementing osign 0.2 accepts every `0.2.x` version, including pre-releases such as `0.2.0-draft`, and refuses `0.1.0` (in a header), `0.3.0` and `1.0.0`. osign 0.1 files are recognized by their top-level `osign_version` and migrated (§12).
- From 1.0.0 on, a reader implementing `M.n` MUST read any `M.x` file, preserving the members it does not know, and MUST refuse other majors.
- Writers MUST NOT change the `version` of a file they reformat; they write their own version into new and migrated files. This document is version `0.2.0`.
- Changes within a compatibility level only add optional members with defaults that preserve the old meaning. Anything else needs a new level and a migration.

## 11. Validation and error categories

A page is **valid** when it reads without error (§7.1), conforms to JSON Canvas 1.0 (below) and, if it has a header, the header has a `version`. A plain JSON Canvas file with no header is valid when it conforms to JSON Canvas 1.0. Reconciliations are not errors. Canonical form is reported separately. A manifest is valid when it has an `osign` header with a supported `version`, and a `pages` array whose entries are objects with string `id`, `name` and `file`, unique ids, unique and document-relative files.

| Category | Meaning |
|---|---|
| `json` | Not strict JSON (§8.1): syntax, encoding, duplicate member names, number overflow, unpaired surrogates. |
| `structure` | Valid JSON in the wrong shape (§7.1 step 4, §5.1). |
| `duplicate-id` | Two nodes, or two manifest pages, share an id. |
| `osign-layer` | A malformed node `osign` object (§5.2, §5.4). |
| `version` | `version` missing, not a string, not SemVer, or an unsupported compatibility level. |
| `legacy` | An osign 0.1 file. |
| `manifest` | A manifest where a page is expected, or a malformed manifest. |
| `json-canvas` | A JSON Canvas 1.0 violation. Readers tolerate these where §7 defines a recovery; validators report them. |

**JSON Canvas 1.0 checks.** The top level is an object. `nodes`, when present, is an array of objects with: a unique string `id`; integer `x`, `y`, `width` and `height` (by value: `1.0` is an integer; magnitudes above 2^53 are not); `type` one of `text` (requiring a string `text`), `file` (requiring a string `file`; `subpath`, when present, a string starting with `#`), `link` (requiring a string `url`) or `group` (`label` and `background`, when present, strings; `backgroundStyle` one of `cover`, `ratio`, `repeat`); `color`, when present, `"1"`–`"6"` or `#RGB`/`#RRGGBB`. `edges`, when present, is an array of objects with: a unique string `id`; string `fromNode` and `toNode` naming existing nodes; `fromSide`/`toSide`, when present, one of `top`, `right`, `bottom`, `left`; `fromEnd`/`toEnd`, when present, `none` or `arrow`; `color` as for nodes; `label`, when present, a string. Unknown members are allowed.

Error messages are not specified. Conformance requires the category.

## 12. Migration from 0.1

osign 0.1 files have a top-level `osign_version` (`0.1.x`), flat nodes with `parentId`, absolute floating-point geometry and their own node types. They are not JSON Canvas. Migration is normative:

1. **Header.** `version` = `0.2.0`; `id`, `name`, `meta`, `resources` copied when present; `migratedFrom` = the old `osign_version`. `osign_version` and `canvas_version` are dropped; every other top-level member except `nodes` and `edges` is kept as an unknown member.
2. **Nodes** (each MUST be an object with a string `id`; ids MUST be unique):
   - `type` becomes `kind`, with `shape` renamed `rect`; a missing type is `group`.
   - `parentId` becomes `parent`. A `parentId` naming no node is dropped.
   - Geometry becomes parent-relative: `transform.x = x − parent.x` and `transform.y = y − parent.y` using the parent's absolute 0.1 position; `width` and `height` are copied (negative values become 0); missing numbers are 0.
   - For `text` nodes, `label` becomes the text content (empty when absent) and `osign.text` is `{ "autoResize": "none", "truncate": "ending" }`, matching how 0.1 viewers wrapped text. For other nodes `label` stays the label.
   - `file` is copied.
   - In `style`, `fill` becomes `fills: [{ "type": "solid", "color": <fill> }]`, `stroke` becomes `strokes: [{ "type": "solid", "color": <stroke> }]` and `borderRadius` becomes `cornerRadius`; other style members are kept.
   - `children` and `z_index` are dropped. Every remaining member (`layout`, `component`, `data`, unknown members) moves under `osign`.
3. **Order.** Nodes are stably sorted by `z_index` (missing = 0), then put in canonical order (§7.3).
4. **Edges.** Non-object edges are dropped. `fromNodeId`/`toNodeId` become `fromNode`/`toNode`. An edge labeled `contains` whose source is its target's parent duplicates containment and is dropped. The new edge has `id`, `fromNode`, `toNode` (each `null` when missing), `label` when present, and every other member under `osign`.

The migrated document is then written canonically. `osign migrate` does this; the corpus has the expected bytes for both 0.1 examples.

## 13. Reserved members and drafts

These members are reserved for later versions. Readers MUST preserve them; a reader that does not implement them SHOULD display the stored geometry and children as they are.

- `osign.layout`, `osign.layoutItem`: auto-layout (flow, wrap and grid).
- `osign.component`, `osign.instanceOf`, `resources.components`: components and instances. An instance's children are written into the file as ordinary nodes so JSON Canvas previews look right.
- Edge `osign` objects: prototype interactions and annotations.
- Header-level comment threads.
- `osign.text.runs`: mixed-style text.
- Variables and modes.

Design notes for some of these are tracked as RFCs. None is part of this version.

## 14. Conformance

- A **reader** conforms when it classifies and reads every corpus input as specified: `reject` cases with the listed error category, and `format` cases with the listed reconciliations.
- A **writer** conforms when it produces the expected bytes for every `canonical`, `format` and `migrate` case.
- A **validator** conforms when it reports the listed error categories.

The corpus format is described in [`conformance/README.md`](../conformance/README.md).

## 15. Known limitations

- JSON Canvas previews show axis-aligned bounding boxes: rotation, vectors, effects and fonts are not visible there, and hidden nodes are shown.
- Moving a parent changes the JSON Canvas `x`/`y` of every descendant, so raw diffs of large moves are long even though the osign layer changes once.
- Tools that strip unknown members on save lose osign data (§9).
