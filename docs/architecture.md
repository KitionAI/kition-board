# Board kit design: schema `kit.board` 1, `.kboard`, cards, editor interface, commands

This is the design reference of the Board kit: the KDM schema, the `.kboard` file, cards, the
editor's interface to the engine, and the commands, agent tools and check catalogue. Code
comments cite its sections as "design note <section>". Requirement ids (M3, N7, PT10, ...) are
rows of the Kition kit requirements table; KHP-000x and the A, AX, LK and PV ids are Kit Harness
Protocol rows.

## 0. Overview

- The kit is a Rust engine implementing kition-base's `KitDocument` over `kition_kit::session`
  (engine contract 2), compiled to WebAssembly (`kition-board-kit`, `bindings/wasm`) for the
  editor and built as the headless `kition-board` executable (`bindings/headless`) for agents.
- **The KDM state is the document; the file holds its content, not its history.** A `.kboard` file
  is a ZIP of the KDM state's content (`content.json`: its state, nothing else; section 2;
  kition-base rule M16b, data model 7.4). A picture is a reference to an asset the host keeps
  (`kition-asset:<sha256>`, the kit asset standard); its bytes are never in the file or in the
  changes. The history lives with the
  host (its stored snapshot and checkpoints). An unchanged board saves to the same bytes.
- **Bound connector ends are derived** from the target's box and the stored anchor (1.4).
- **Repairs are deterministic** (1.5).
- **The editor draws nothing of its own:** it draws each element with the engine's SVG fragment
  and sends every change as one engine command at the end of a gesture (section 4).

## 1. Schema `kit.board` 1

### 1.1 The schema

`crates/kdm/kdm-model/model/schema.json`. There is no reader for another schema version.

```json
{
  "kdm": 1,
  "kit": "kit.board",
  "schemaVersion": 1,
  "root": "Board",
  "types": {
    "Board": { "fields": {
      "title": { "kind": "string" },
      "size":  { "kind": "json", "optional": true },
      "pages": { "kind": "list", "of": "Page" } } },
    "Page": { "fields": {
      "name": { "kind": "string" },
      "elements": { "kind": "list", "of": "Element" } } },
    "Element": { "fields": {
      "kind":        { "kind": "enum", "values": ["shape", "text", "stroke", "connector", "image", "card", "frame", "group"] },
      "id":          { "kind": "string", "optional": true, "readOnly": true },
      "frame":       { "kind": "map", "position": true },
      "locked":      { "kind": "boolean", "optional": true },
      "parent":      { "kind": "ref", "of": "Element", "optional": true },
      "key":         { "kind": "string", "optional": true },
      "shapeKind":   { "kind": "string", "optional": true },
      "shapeStyle":  { "kind": "string", "optional": true },
      "strokeColor": { "kind": "json", "type": "kdm.Color", "optional": true },
      "fillColor":   { "kind": "json", "type": "kdm.Color", "optional": true },
      "fillStyle":   { "kind": "string", "optional": true },
      "dashStyle":   { "kind": "string", "optional": true },
      "strokeSize":  { "kind": "string", "optional": true },
      "opacity":     { "kind": "number", "optional": true },
      "roundness":   { "kind": "number", "optional": true },
      "text":        { "kind": "text", "marks": {
                         "bold":   { "expand": "after" },
                         "italic": { "expand": "after" },
                         "link":   { "expand": "none" } } },
      "textFormat":  { "kind": "enum", "values": ["plain", "markdown"], "optional": true },
      "fontSize":    { "kind": "number", "optional": true },
      "fontFamily":  { "kind": "enum", "values": ["sans", "serif", "mono"], "optional": true },
      "align":   { "kind": "enum", "values": ["left", "center", "right"], "optional": true },
      "points":      { "kind": "json", "optional": true },
      "start":       { "kind": "json", "optional": true },
      "end":         { "kind": "json", "optional": true },
      "waypoints":   { "kind": "json", "optional": true },
      "labelPosition": { "kind": "number", "optional": true },
      "connectorKind": { "kind": "string", "optional": true },
      "startArrowhead": { "kind": "string", "optional": true },
      "endArrowhead":   { "kind": "string", "optional": true },
      "connectorRole":  { "kind": "string", "optional": true },
      "mindMapBranchAxis": { "kind": "string", "optional": true },
      "mindMapBranchSide": { "kind": "string", "optional": true },
      "mindMapDirection":  { "kind": "string", "optional": true },
      "mindMapCollapsed":  { "kind": "boolean", "optional": true },
      "image":       { "kind": "json", "optional": true },
      "altText":     { "kind": "string", "optional": true },
      "card":        { "kind": "json", "optional": true },
      "sourceRefIds": { "kind": "json", "optional": true } } },
    "CommentThread": "kition_kdm::comment::COMMENT_THREAD_TYPE_JSON",
    "Comment":       "kition_kdm::comment::COMMENT_TYPE_JSON"
  }
}
```

The two comment types are the kition-base constants `COMMENT_THREAD_TYPE_JSON` and `COMMENT_TYPE_JSON` (`crates/kition-kdm/src/comment.rs`); threads are free objects found by type (`kition_kdm::comment::threads`), so `Board` has no thread list (M23: content never references a comment). The file passes `M6` (`check-schema`), and a test keeps it equal to the Rust constant (K12).

`Board.size` (`{ "width", "height" }` in board units, written by `create(name, width, height)`) is the document the board was made as, from the origin: renders, thumbnails and `inspect().area` show exactly it while the content stays inside, and grow with a 40-unit margin only on a side the content goes past. A board without one is framed by its content plus the margin, at least 1920 × 1080 (`regressions/issue-1`).

### 1.2 Fields

| Field | Kind | Values and units | Why |
| --- | --- | --- | --- |
| `kind` | enum | `shape`, `text`, `stroke`, `connector`, `image`, `card`, `frame`, `group`; read-only after creation | frames and groups are kinds of their own, as in both common interchange formats |
| `id` | string | the element's own object id, read-only | what an agent names it by: `shape:<id>` (the schema's `toolId`); repair rule V10 writes it when missing |
| `frame` | map | members `x`, `y`, `width`?, `height`?, `rotation`?, read and written as one `{ x, y, width?, height?, rotation? }` (the canvas kits' one `frame`, decision D2), board units (1 unit = 1 CSS pixel at 100%): top-left of the unturned box in world coordinates (not relative to `parent`), its size (both ≥ 0) and its turn in degrees clockwise about its centre (absent: 0) | M3/H4: each member is its own value (section 1.3), and a command writes only the members it changes, so a concurrent move and resize both apply. On `text`: without `width` and `height` = auto width (one line per paragraph, measured with the engine's text metrics); with them = fixed width: the lines wrap at `width`, and the box is `height` or the wrapped lines' height, whichever is taller (`geometry::text_size`). Empty on `stroke`, `connector`, `group` (their geometry is `points` / `start`+`end` / their members) |
| `start`, `end` | json | `{ "point": [x, y], "binding"?: { "target": "<element id>", "anchor": [ax, ay] } }`; `anchor` normalised to the target's unrotated box, each in [0, 1] | M3/H4: an end and its binding are one value (a concurrent rebind and drag cannot leave a binding pointing one way and a point another) |
| `waypoints` | json | `[[x, y], ...]`, world coordinates, in path order; absent = automatic route (no bends is never stored as an empty list, M28) | multi-point connectors |
| `labelPosition` | number | 0..1 along the route, default 0.5 | the label itself is the element's `text` |
| `card` | json | section 3.2 | cards |
| `textFormat` | enum | `plain` (default) or `markdown` | Markdown text; when `markdown`, marks are not used (the syntax is in the text) |
| `text` marks | text | `bold`, `italic` (`expand: after`), `link` (`expand: none`, value `{ "href": string }`) | M4c; same shape as khp `spec/sets/model.md` M4c's example |
| `fontFamily`, `align` | enum | as listed; defaults `sans`, `center` in shapes and `left` in `text` | hand-drawn fonts are not modelled |
| `roundness` | number | corner radius in board units, ≥ 0; absent = the shape's default | |
| `strokeColor`, `fillColor` | json, `kdm.Color` | a named colour `{ "preset": … }` (`ink`, `gray`, `purple`, `green`, `orange`, `red`, `yellow`, `blue`, `white`) or `{ "rgb": "#RRGGBB" }`; no `alpha` (`opacity` stays separate) | named colours stay named so themes can restyle them |
| `points` | json | `[[x, y], ...]` world coordinates | arrays instead of objects: a 50-point stroke is about half the bytes |
| `image` | json | `{ asset, mime, name?, size, pixelWidth?, pixelHeight? }`: the asset reference every kit stores (KitModel M30, kition-kdm's `AssetRef`) with the pixel size beside it; `asset` is `kition-asset:<sha256>` (64 lower-case hex), `mime` one of PNG, JPEG, GIF, WebP, SVG, `size` the byte count, `name` the file's name, `pixelWidth` × `pixelHeight` the pixel size (`kition_board_kdm::asset::ImageRef`) | the reference and the properties stored with it; the host keeps the bytes, once per workspace |
| `altText` | string | free text | its own register, editable without touching the picture |
| `key` | string | an authoring id (`[A-Za-z_][A-Za-z0-9_]*`), unique per page among live elements | V8 |
| `shapeStyle` | string | `default`, `sticky`, `mindNode`, `flowNode`, `imagePlaceholder` | |
| `shapeKind` | string | one of the 44 shapes, in four groups of the shape library: basic (16), flowchart (14), arrows (7), marks (7) (`SHAPE_KINDS`, `SHAPE_GROUPS`) | `string`, not `enum`, so a new shape is not a schema change (M5) |
| `CommentThread`, `Comment` | types | KitCommon's anchor (CM-C3): on elements `{ ids, page, point?, quote?, label? }` (all on one page; `point` from the first element's top-left corner, its box's top-right corner without one; `quote` the words of the element's text the thread is about, kept as they were), or on a page `{ page, point, label? }` (board units) | H10: the shared comment types; the `comment.*` commands (5.1) write them |
| Others | | `title`, `pages`, `name`, `elements`, `parent`, `rotation` (degrees, about the box centre), `locked`, `fillStyle`, `dashStyle`, `strokeSize`, `opacity` (0..1), `fontSize`, `connectorKind`, `startArrowhead` and `endArrowhead` (one of nine: `none`, `arrow`, `dot`, `triangle`, `triangleOpen`, `diamond`, `diamondOpen`, `circleOpen`, `bar`; `ARROWHEADS`, strings like `shapeKind`), `connectorRole`, the four mind-map fields, `sourceRefIds` | |

Which fields each kind uses (others stay absent; a command refuses them with `invalid-params`):

| kind | geometry | content | style |
| --- | --- | --- | --- |
| `shape` | `frame` | `text` (label), `textFormat` | `shapeKind`, `shapeStyle`, colours, fill, dash, stroke, opacity, roundness, font fields; mind-map fields for `mindNode` |
| `text` | `frame` (width and height optional) | `text`, `textFormat` | font fields, `strokeColor` (text colour), opacity |
| `stroke` | `points` | — | `strokeColor`, `strokeSize`, `opacity` (the highlighter is the pen with its own default style; no field marks it) |
| `connector` | `start`, `end`, `waypoints` | `text` (label), `labelPosition` | `connectorKind`, arrowheads, `connectorRole`, `dashStyle`, `strokeSize`, `strokeColor` |
| `image` | `frame` | `image`, `altText` | `opacity` |
| `card` | `frame` (no turn) | `card`, `text` (optional caption) | `fillColor`, `strokeColor` |
| `frame` | `frame` (no turn) | `text` (title) | `fillColor`, `strokeColor` |
| `group` | none (bounds derived from children) | — | — |

### 1.3 Coupled geometry in one `json` register (H4, M3)

Kit-standard has no `atomic` groups (`spec/sets/model.md`: `json` is "for coupled values (a transform)"); requirement M3 0.2 is "coupled values in one json register, reviewed one by one". The review record M3 asks for:

| Coupled values | Register | What a split would allow | Why the rest stays separate |
| --- | --- | --- | --- |
| x and y; width and height | `frame` (a map: each member its own value) | A writer's x with another's y; an aspect nobody chose (a resized square becomes a strip) | A move writes `x` and `y` together and a resize `width` and `height` together, in one transaction, so two moves (or two resizes) at once collide on the same members rather than mix. The size and the position stay separate: a concurrent move and resize both apply and give a valid box (resize from the top-left handle writes both in one transaction, so one writer still wins both). The turn (`rotation`) is separate too |
| an end's point and its binding | `start`, `end` | A binding to shape B with a point at shape A | `start` and `end` separate: a concurrent drag of each end is two people's intents, both valid |
| route bends | `waypoints` | — (one list, replaced whole) | separate from the ends: moving a bound target changes the ends, not the bends |
| a card's type and target | `card` | A note card naming a `.ktable` | — |
| stroke points | `points` | — (one list) | — |

`rotation` stays its own register: any rotation with any box is valid.

### 1.4 Bound ends are derived

Rule: **when an end has a `binding` whose target exists on the same page, every reader (the engine's view, render, export, inspect, check) computes the end point from the target's `frame`, `shapeKind` and the `anchor`: it is the point where the ray from the target box's centre through the anchor's point leaves the target's outline; the stored `point` is ignored.** Commands still write the freshly computed `point` (so a reader of the raw KDM JSON, such as `state_json` or a third-party tool, sees a near value), but nothing depends on it being current.

- The outline (`kition_board_kdm::outline::outline_point`, the one derivation every reader and every cache write goes through): the ellipse inscribed in the box for `ellipse`, `summingJunction` and `orJunction`; the polygon of `outline::POLYGONS` for a shape in that table, and the hexagon and the parallelogram with the insets they are drawn with; for the curved `document`, `delay`, `display` and `storedData`, whose curves are fixed fractions of the box, the polygon of `outline::CURVES`, each Bezier of the drawing sampled at equal steps (within 0.3% of the box of the drawn curve; used for ends only, the renderer still draws the curves); the box for every other shape (the star, cloud, heart, cylinder, pill, multiDocument, note, the single arrows, the open marks) and every other kind. Rectangles, sticky notes, frames, cards, pictures and text therefore resolve exactly to the anchor's point on the box, as they always did. An anchor at the centre, a box with a zero side, or anything not finite resolves to the anchor's point on the box.
- The anchor stays a point on the box (`nearest_edge_anchor` picks it when a connector is dropped on an element's body, facing the other end), so a board written before ends met outlines keeps its anchors and draws its ends on the outline without any write; a save of it without edits writes the same bytes. A new `shapeKind` (`element.set`) writes the bound ends' cached points on the new outline in the same command.
- The editor derives the same point with the outlines the engine answers in `shape.previews` (`outline` per shape; `web/src/board/outline.ts`); until that answer arrives it uses the box.

- No repair transaction runs after a move: when the shapes of a connector move, the connector is drawn between them with no system change.
- An unbound end, or a binding whose target is gone or on another page, uses `point` (and the repair in 1.5 clears the binding).
- Connector routing (straight, elbow, curved) is computed from the ends and `waypoints` at read time, in `crates/engine/model`; nothing derived is stored. An elbow without waypoints leaves and enters through the sides its ends are bound to (the side an anchor is on, `geometry::anchor_side`; a free end, a corner or the centre goes sideways toward the other end), going 24 units straight out first where a side faces away; it does not route around other elements.

### Live editing

A host negotiates `live-editing` and starts the Board engines at the sequence of a common file and KDM state checkpoint. It orders opaque change batches and acknowledges each writer with the exact bytes it accepted. A late editor opens the saved file and snapshot together, then receives subsequent batches. Batches carry pictures as references, never bytes; every editor reads the bytes from the host's asset store. A matching pair keeps the same version. Undo and redo submit changes in the writer's own history.

Board uses the page conflict class. Scope strings are compact JSON. In this table, `object(p,i)` denotes `{"type":"object","page":p,"id":i}` and `page(p)` denotes `{"type":"page","page":p}`.

| Edit | Scopes and duration |
| --- | --- |
| Move, resize, rotate, style, delete or change an existing element | Hold `object(pageId,elementId)` for the gesture through its command, or for the duration of a single command. A multi-object command acquires every target before it writes. |
| Change a group or frame | Also hold its descendants' object IDs and `page(containerId)`. Members acquire `object(ancestorId,memberId)` for each ancestor. Independent siblings can be edited together. |
| Type text or apply a character mark in a label | No lease. The label is an `Element.text` field. Live input sends character edits, including the displayed base when an input method finishes composition. The object's geometry has a separate lease. |
| Add an ordinary element | No lease. New elements have fresh IDs. |
| Change stacking order, add or remove a frame | Hold `object(pageId,"order:"+pageId)` through the change to `Page.elements`. Existing targets also take their object leases. |
| Add, copy, move or delete pages | Hold `object("board","order:pages")` through the page-list write. Moving or deleting a page also takes `page(pageId)`. Renaming takes the page lease. |
| Comment | A new thread takes no lease (it is new). Replying, editing, resolving, moving or deleting holds `thread:<threadId>`, taken with the `comment` permission, which a person who may only comment has; a comment command never holds the board's content. |

Selection and scalar text offsets travel as presence. The SDK overlay locates objects on the visible page, text carets and ranges, held objects, and author outlines in a history preview. On remote deletion the editor clears removed IDs from the selection and closes an open label with a notice. The engine renders exports, previews and print PDFs from the document scene.

### 1.5 Validation and repair (M4, E14)

Deterministic, run after open, import of changes, undo and redo, written as one `system` transaction only when something is wrong (a healthy board writes nothing). Every rule depends only on the state, never on arrival order or actor, so the same state repairs alike however it was reached (M4 test: `repairs_are_deterministic_whatever_order_the_edits_came_in`, plus one synthetic case per rule, each a broken board written without the session's repair, as a file written elsewhere can hold it; `crates/kdm/kdm-model/tests/repair.rs`). A command's own transaction ends healthy: `kition_board_model::run` runs the same repair at the end of every command, so a command never leaves a state for the next import or reopen to change (a KDM state would otherwise disagree with its own copy recovered after a crash; `regressions/issue-coedit-local-edit-left-a-repair`).

Board also validates rebased transactions during live editing. The author exports the repair with the transaction, so every reader receives the same result.

| # | State | Repair |
| --- | --- | --- |
| V1 | A list entry (`pages`, `elements`) naming no live object | drop the entry |
| V2 | A live element on no page's list, or on a deleted page | delete the element and its descendants |
| V3 | The same element in two lists | keep it in the list whose page id sorts first; drop the others |
| V4 | `parent` names a deleted element, an element on another page, or a kind that cannot contain (only `frame` and `group` can) | clear `parent` (the element keeps its world position) |
| V5 | A `parent` cycle (a merge can make one even though commands refuse them) | clear `parent` on the element of the cycle whose id sorts first |
| V6 | A `binding` naming a deleted element, an element on another page, or a non-bindable kind (`stroke`, `connector`, `group`) | remove `binding`, keep `point` (set to the last derived value in the same transaction) |
| V7 | An `anchor` outside [0, 1] | clamp |
| V8 | Duplicate `key` on a page (two writers created the same key) | clear `key` on the element whose id sorts later |
| V9 | An empty `group` (no children) | delete it |

Not repaired: a picture whose `image` names no asset (drawn as a placeholder, reported by `board.image-no-asset`), an invalid `card` value (drawn as an "invalid card" placeholder, reported by `check`), anything in comment threads (`kition_kdm::comment` owns them).

### 1.6 Performance rules

- **P1:** one object per element; no element data in a `map`.
- **P3:** an interactive transaction touches at most 10,000 objects; a command or paste over that is refused with `board.too-many-objects` (`invalid-params`), never split silently.
- **P4:** the KDM runs inside the WebAssembly module.
- **Crash recovery:** the host's history store (`<workspace>/.kition/docs/<docId>/`) keeps the KDM state's history; the `.kboard` file keeps the content as last saved (section 2).

### 1.7 Stored values

What a `.kboard`'s `content.json` holds follows kition-base's `KitModel` M28 to M31 (`docs/format.md` is the format page, generated in part from the schema), and it is the same JSON that commands take and answer, `inspect` reports and the editor reads (one value, one JSON form). `bindings/wasm/tests/stored_values.rs` scans a board holding every element kind, every shape, arrowhead, shape style and connector role for them.

- **Form.** Member names are lower camelCase (`shapeKind`, `labelPosition`, `mindMapBranchAxis`). A value that is one of a fixed set of words is a lower camelCase string: `shapeKind` (`rightTriangle`, `arrowLeftRight`, `summingJunction`, …), `shapeStyle` (`mindNode`, `flowNode`, `imagePlaceholder`), `startArrowhead` and `endArrowhead` (`triangleOpen`, `diamondOpen`, `circleOpen`), `connectorRole` (`mindMapBranch`), and the single words of `kind`, `fillStyle`, `dashStyle`, `strokeSize`, `connectorKind`, `fontFamily`, `align`, `textFormat`, the mind-map fields and `card.kind`. A member that is not set is left out, never `null`.
- **Assets.** A picture's `image` is the shared asset reference (`{"asset":"kition-asset:<sha256>","mime","size","name"?}`, `KitModel` M30) with the pixel size (`pixelWidth`, `pixelHeight`) beside it.

Units. A board keeps its domain's units, not points (M29): it is an infinite canvas on a screen, and one board unit is one CSS pixel at 100% zoom.

| Value | Unit |
| --- | --- |
| a `frame`, `points`, a connector's `start.point` and `end.point`, `waypoints`, `roundness`, `fontSize`, `Board.size`, a comment anchor's `point` | board units (1 unit = 1 CSS pixel at 100% zoom), y down; positions and points are world coordinates |
| `rotation` | degrees, clockwise on the screen, about the box centre |
| `opacity` | a fraction, 0 to 1 |
| `labelPosition` | a fraction of the connector's route, 0 to 1 from its start |
| A binding's `anchor` | fractions of the target's unrotated box, `[0, 0]` its top-left corner, `[1, 1]` its bottom-right |
| A picture's `pixelWidth`, `pixelHeight` | pixels of the picture; `size` is its byte count |
| A colour (`kdm.Color`) | `{ "rgb": "#RRGGBB" }` in upper case, or a named colour `{ "preset": … }` |

## 2. The `.kboard` file (H12)

### 2.1 Layout

The Kition document file of KitModel M25 to M27, read and written by kition-base's `kition-container` with the board's format (`kition_board_kboard::BOARD`). A ZIP archive (PKZIP, no ZIP64). Entries, in this order:

| Entry | Compression | Content | Required |
| --- | --- | --- | --- |
| `mimetype` | STORE, first entry, no extra field | the ASCII bytes `application/vnd.kition.board+zip`, no newline | yes |
| `meta.json` | DEFLATE | section 2.2 | yes |
| `content.json` | DEFLATE, level 6 | the document's content: the KDM content encoding (kition-base data model 7.4, M16b), the state and nothing else | yes |

No picture bytes: a picture's `image` names an asset the host keeps (`kition-asset:<sha256>`). A copy
sent to someone else is a package the host makes with the assets the board names (the kit asset
standard); the host unpacks it before it gives the board to the engine, which reads only the board.

`mimetype` first, uncompressed, is the ODF/EPUB convention: a host or the requirement N7 check reads the first local header (the name `mimetype` at byte offset 30, the 32-byte MIME from offset 38) and knows a `.kboard` without unzipping. `meta.json` and `content.json` are deflated, `content.json` at a fixed level. No entry carries a time, so the same parts give the same bytes for one build (across builds, the unzipped `content.json` is the same).

**No history in the file** (kition-base data model 7.3, 7.4, rule M16b). `content.json` is `KdmState::content_snapshot()`, never `snapshot()`: the current state under the same docId and object ids, one object per line, and no version, lineage, actor, origin or time. No deleted text or elements, no overwritten value. There is no change log. What the host keeps is the host's: the desktop app stores the session's `snapshot()` (the state and its version) and checkpoints in `<workspace>/.kition/docs/<docId>/` (`host/kdmStateRead`, `host/kdmStateWrite`).

### 2.2 `meta.json`

```json
{
  "format": "kition.board",
  "formatVersion": 1,
  "kit": "kit.board",
  "kdm": 1,
  "schemaVersion": 1,
  "docId": "8c1e…"
}
```

| Field | Use |
| --- | --- |
| `format`, `formatVersion` | the container; a newer `formatVersion` is refused as too new |
| `kit` | the kit the file is for |
| `kdm`, `schemaVersion` | copies for hosts that do not load KDM; the engine trusts the content's own meta (M5, M20) and refuses a mismatch as `not-a-board` |
| `docId` | copy of the KDM `docId` (M7) so a host can index the file without the engine; it must name the content's document, or the file is damaged |

Only what identifies and describes the content: no time, no per-save counter, no writer version, no title copy (the title is in the content), no thumbnail (it would be rewritten on every save and duplicate what the engine's `render` gives).

### 2.3 Save, open, a file and its history

- **Save** (`save()` returns the whole file, the host writes it, `markSaved` after; contract E4, kition-base rules E4/H4): `save` writes the KDM state's `content_snapshot()` as `content.json`, pictures as references (the host's asset store keeps their bytes, also for undo). A save writes nothing into the KDM state: no edit, no undo step, no revision; Undo after a save takes back the last edit. An unchanged board saves to the same bytes. `KitModel::export` writes the same file.
- **Open** (`open`, no store): check `mimetype`, read `meta.json`, load `content.json` (same docId and object ids, on a new line of changes), then validate (1.5). Opening never writes the file.
- **Open with the stored KDM state** (`openWithKdmState(name, bytes, snapshot, blobs)`, `blobs` empty: a board has none; `kition_kit::session::take_file`, the contract of kition-base's `KitModel.openKdmState`): the stored KDM state, with the file taken into it. When both hold the same state (the usual case), the stored KDM state opens as it is. Otherwise (the file was edited elsewhere, or the store is older) the file's state is written over the stored KDM state as one `system` transaction labelled `import`, keyed by object id: objects only the file has are created under their ids, differing fields set (`kition_kit::session::write_state`: text by character and mark, lists by item), objects the file lacks deleted. A file of another document, or a stored KDM state that does not open, opens as the file alone.
- **Crash safety:** the host writes atomically (temp file + rename); the engine never edits the file in place.
- **External changes** (`reconcile_reread`): a file changed on disk while open is taken into the live KDM state as in "open with the stored KDM state" (nothing when the states are equal, else its state as one `system` `import` transaction), keeping the undo histories and the page the editor shows.
- **Identity and forks** (Kit Process Protocol 5.6, KitModel M7a; `kition_board_kdm::file::embedded_kdm_state` and `replace_kdm_state`, served as `file.identity` and `file.fork`): the file embeds its KDM state as its content, so a byte copy is the same document. Its identity is the docId of `content.json` (`meta.json`'s copy must agree, or the file is damaged); an empty file has none. A fork writes the content of the SDK's copy under a new docId as `content.json`, `meta.json`'s `docId` set to the copy's; unknown entries are kept. Cards' `target.fileId`, a host's hint, stays as it is.

### 2.4 Limits and damaged files (Q7, E2)

The reader refuses, as `not-a-board` or `damaged` (opens nothing, never panics): a missing or wrong `mimetype`; a missing `meta.json` or `content.json` (so a file of an older layout, `content.bin` or a snapshot and a change log, is not read); a `content.json` outside the KDM content encoding's rules (data model 7.4, C16); a `meta.json` whose `docId` is not the content's; an entry name containing `..`, `\`, a leading `/`, or a drive letter; duplicate names; encrypted entries; ZIP64; more than 100,000 entries; a declared uncompressed size over 2 GiB for the archive or 512 MiB for one entry; a deflate ratio over 100:1 on `meta.json`. The limits are guards, not measured sizes.

**Unknown entries** (another safe name) are kept byte for byte and written back on save, and the file opens normally (F4).

### 2.5 MIME and manifest format

`formats: [{ "id": "kboard", "extensions": ["kboard"], "mime": "application/vnd.kition.board+zip", "role": "edit" }]` (N6, N7).

### 2.6 Tests that define the file

Zip round trip (open → save → open gives the same `state_json`, M15); an unchanged board saves to the same bytes and reopens with the same object ids; the repair on open is in the next save; a file taken into a stored KDM state that holds its state (nothing) and one that does not (by its state); the refusals in 2.4 as synthetic damaged files; an unknown entry survives a save (`crates/kdm/kdm-model/tests/file.rs`, `crates/formats/kboard/src/tests.rs`); no history in the file: the content holds no version or origin and none of a typed-then-deleted text, a deleted element and an overwritten value (each found in the session's change log first); an unchanged board saves to the same bytes; a file opened without a store keeps its docId and object ids and edits; Undo after a save takes back the last edit; opening on a stored KDM state that holds the file's state, and on one that does not (`bindings/wasm/tests/content_file.rs`, feature `board.file.content-only`); no picture bytes in the file or the changes, pictures as asset references (`bindings/wasm/tests/blobs.rs`); open and save at 5,000 elements within a time budget (`crates/kdm/kdm-model/tests/perf.rs`); every committed sample (`conformance/`, `cases/`, `web/public/sample/`) loads and saves to its own bytes (`crates/kdm/kdm-model/tests/samples.rs`).

## 3. Cards (H5, KHP-0005)

### 3.1 Types

| `card.kind` | Target | Drawn |
| --- | --- | --- |
| `note` | a `.md`/`.markdown` file | by the engine: the kind's badge, the target's name and path |
| `table` | a `.ktable` file | as `note`, with a slot rectangle for a preview of the target (3.5) |
| `board` | a `.kboard` file other than this one | as `table` |
| `file` | any other workspace file | as `note` |
| `link` | a URL | by the engine: the person's title or the URL's host name, and the URL |

- **No nesting:** `card.add` refuses this board as its own target (`invalid-params`).
- **Read-only:** a card shows its target; nothing is edited inside it.
- **Caption:** the element's `text` is an optional caption drawn under the card.

### 3.2 The `card` value

```json
{
  "kind": "note",
  "target": { "path": "../plans/Roadmap.md", "fileId": "f_93a1…" },
  "view": { "heading": ["Plan", "Risks"] }
}
```

| Key | Type | Rule |
| --- | --- | --- |
| `kind` | `note` \| `table` \| `board` \| `file` \| `link` | set at creation from the target's extension (`.md`/`.markdown` → `note`, `.ktable` → `table`, `.kboard` → `board`, else `file`) unless given; `card.setTarget` may change it |
| `target.path` | string | relative to the board's folder, or root-anchored with a leading `/`, by the lent-path rules (`kition_kit::host::resolve_lent_path`, KHP-0005 HC-P2); never absolute, never a host URI. Absent for `link` |
| `target.fileId` | string, optional | the file id the host that wrote the card gives the target, when it gives one: only a hint within that host, to follow a target it renamed or moved while the board was closed; the path decides (KitLinks LR4). Never the target's KDM `docId` (document-data A7); the engine writes none |
| `view` | object, optional | where in the target: `heading` (path) and `blockId` for notes; the KHP-0004 A24 `target` shape (`page`, `object`, `range`) for tables and boards |
| `title` | string, optional | `link` cards: the person's title (kits have no network, so there is no unfurl) |
| `url` | string, optional | `link` cards only; `http`, `https`, `mailto` schemes; anything else is refused at `card.add` |

Handles are never stored (KHP-0002 FA5). Links on a board are its cards only.

### 3.3 Target state and how a missing target is reported

The engine knows a target's state from a lent `host::size` on the handle (headless, or a host that answers `kitionHost.size`):

| State | `board_check` |
| --- | --- |
| resolved, readable | — |
| the host says the target does not exist | `board.card-target-missing` (error; fix `card.setTarget` or `edit.delete`) |
| the host lends no files, or the reader has no right to read | **no diagnostic**: the reader cannot tell missing from unreadable, and an error for every co-editor without the file would be noise |

The editor asks the host whether a selected card's file is there (`host/describe`, capability `describe-file`), and the card's panel says when it is not; a host that cannot tell says nothing.

A card stores no document id of its target, so nothing tells a card that its path now holds another file than the one it was made for: the path decides (KitLinks LR4).

### 3.4 Insertion and rename

- **Insert:** the editor's card tool places a file or link card and runs `card.add`.
- **Agent:** `board_run card.add { page, file: <file, access read>, kind?, view?, frame? }` (A28 typed parameter) or `{ url, title? }`.
- **Rename and move:** the host's `link.retarget { from, to }` on the board (KHP-0005 LK2) rewrites `card.target.path` of matching cards in one transaction, keeps `fileId`, `view` and caption; idempotent.

### 3.5 Previews in the page

A table or board card's fragment carries a `slot` rectangle for a preview of the target (4.2). Headless renders and exports draw the card without a preview.

## 4. Editor interface: R2c

### 4.1 Shape

The page holds kit-editor's shell, the board editor (`web/src`: the canvas, its gestures, snapping, the spatial index, the viewport, connection handles; the tool rail, whose Shape button (showing the shape it draws next) opens the shape picker beside the rail, with all 44 shapes in their four groups and a search, its groups and pictures from `shape.previews`, which the editor asks for once when the board opens and shares with the page KDM state's outlines and the style panel's Shape row; the selection bar; the style panel on the right, whose first line says what it styles (the selection's count and kind, or what the drawing tool in hand makes next) and whose sections follow that context: Fill, Line, Text, Opacity for shapes, Line and Opacity for connectors (their route and ends in Line), Fill and Text for sticky notes, Text for text, Line and Opacity for pen and highlighter), and a **page KDM state** of the KDM relayed to the worker's KDM state. The worker runs `BoardDocument` (WebAssembly). The editor:

- reads geometry, hierarchy, selection targets and culling bounds from the page KDM state (bound ends derived per 1.4, on the outlines `shape.previews` answers, read once when the board opens; a connector end dropped on a shape with an outline of its own is pinned on the ray from its centre through the pointer);
- draws each element with **the engine's SVG fragment**, never its own shape code;
- sends **every change to the document as one engine command** at the end of a gesture; it never writes the page KDM state itself (a page-KDM-state write would be a second writer of document logic).

### 4.2 `elementSvg` (engine extra)

```text
elementSvg(request: string) -> string          // JSON in, JSON out (extras, K6)

request:  { "ids": ["<element id>", ...],      // at most 500 per call
            "lod": "full" | "low",             // "low": text as bars, for letters too small on screen to read
            "known": { "<id>": <rev>, ... } }  // fragments the page already has
answer:   { "fragments": [ { "id", "rev", "svg", "box": [x0, y0, x1, y1], "frame": "local" | "world", "size"?: [w, h], "slot"?: [x0, y0, x1, y1], "text"?: { ... }, "letters"?: n } ],
            "unchanged": ["<id>", ...],
            "missing": ["<id>", ...],
            "fontEpoch": n }
```

| Rule | Detail |
| --- | --- |
| Coordinates | `svg` of a boxed kind is in the element's **local** frame: origin at the frame's top-left corner, unturned. The editor places it with a transform from the page KDM state, so a move or rotation needs no new fragment. Connectors and strokes have world coordinates (their geometry is their appearance) |
| `rev` (appearance revision) | moves whenever a fragment's text or box changes; an element's own position and rotation are not in a local fragment, so moving it keeps its revision; a connector's route is, so moving its target moves it. Revisions come from one counter per document and never repeat |
| Cache | the editor caches fragments by `(id, rev)` and asks only for the visible elements whose `rev` it lacks, so panning and zooming fetch nothing |
| Colours | tokens are emitted as CSS custom properties with a literal fallback (`fill="var(--kb-stroke-purple, #5645d4)"`); a theme change restyles without invalidating the cache. Hex colours are literal. In the dark scheme, the host's or the person's choice for the document area (View › Document theme), `web/src/app.css` gives the properties the engine's dark palette (`style::DARK_PALETTE`: lines and text at WCAG AA on the dark paper `#1e1e1e`), and the minimap is drawn with the extra `renderScheme(scheme, x, y, scale, width, height)`; `render`, `renderArea`, `file.render` and `file.export` are always light, and nothing about the scheme is stored |
| Text | shaped and wrapped by the engine with real font metrics, one `tspan` per line with explicit `x` and `y`. The page, the engine and an export have the same files (`resources` in `kit.json`): Inter, or Lora for `serif` and JetBrains Mono for `mono` and for code in Markdown, then for all three Droid Sans Fallback and Nanum Gothic; a file is read once a text needs it |
| Level of detail | per element, by the size of its letters on screen: `letters` is the size of the largest ones a fragment draws (absent when it draws none), and an element whose letters are smaller than 6 screen pixels is drawn `low` (`READABLE` in `web/src/board/layer.ts`), so a title is still a title in a view of the whole board while its small print is bars. The low fragments of every element are fetched once, the first time one is needed |
| Text frame | a fragment that holds text has `text`: `{ area: [x0, y0, x1, y1], size, weight, family, lineHeight, align, valign, wrap, color }`, where its text is laid out (a shape's label inside its label box's padding, centred top to bottom; a text from its top, wrapping only with a fixed width; a frame's title above it; a card's caption under it; a connector's label centred on its place along the route, in world coordinates). `family` is the CSS `font-family` list the SVG names. The editor's text box takes its geometry from here (4.3); it moves the revision like the drawing does |
| Slots | a table or board card's fragment has a `slot` rectangle (3.5) |
| Images | the fragment carries the picture's asset reference (`<image data-asset="kition-asset:<sha256>">` over the missing-picture placeholder, `<g data-placeholder>`), never the bytes; the editor resolves it through the host's asset store (`web/src/board/pictures.ts`) and hides the placeholder once the picture shows. What the engine draws itself (`render`, `renderScheme`, `file.render`, `file.export`, `file.print`) inlines the bytes the editor handed it with the `addPicture(reference, bytes)` extra (`wantedPictures()` lists the shown pictures it lacks); without them (headless) it draws the placeholder |
| Hit testing | the fragments are real DOM: clicks hit painted geometry through the browser's own SVG hit testing, and the editor adds a margin of 4.5 screen pixels round a boxed element's outline, the smallest hollow shape round a press where nothing is painted, a frame by its line and title only, and locked elements as the empty canvas (`web/src/board/hit.ts`, 4.3); marquee and culling use `box` |

The other extras are `textMetrics(request)` (the engine's line layout, its line height and CSS family: what a new text's box starts with), `wantedPictures()` and `addPicture(reference, bytes)` (the bytes of the pictures the engine draws itself, from the host's asset store). Contract members `render`/`renderArea` draw the same scene as raster (minimap, agent previews, thumbnails).

### 4.3 Gestures and commits

- **During a gesture** (drag, resize, rotate, draw, connect), the editor changes only its own view: it transforms cached fragments (scale for resize, approximate until commit), draws the pen stroke itself, and draws every connector the gesture changes (the one being drawn, re-attached or bent, and those bound to moving elements) as the engine answers `connector.getRoute` for it: the engine's own SVG of the connector after the gesture's command, its real route, arrowheads and label. Those questions are the only calls a gesture makes before it ends (one in flight at a time, the latest position waiting behind it, all of a move's connectors in one); nothing is written until the gesture ends.
- **Gestures** (`web/src/canvas/gestures/`, one file each with `down`, `move`, `up` and `cancel`): `BoardCanvas` dispatches the pointer to them. A press stays a press until the pointer has moved 4 screen pixels (pan, pen, highlighter and eraser start at once); a release before that is a click (a shape tool's click makes its default size centred on the pointer). Escape, or the browser taking the pointer, cancels any gesture: it puts back what it changed (a marquee the selection from before it, a pan the view), the preview goes and the pointer capture is released. The selection overlay follows the preview (moved, resized, scaled or turned with it) and the handles that start other gestures wait until it ends. With the select tool the element under the pointer is outlined and shows the move cursor. Any printable character typed with one shape, sticky note, text or mind-map node selected opens its text box with that character as the whole text (the caret after it), lower-case tool letters, q and ? included; with nothing selected, several selected, or one element that takes no text (a connector, a frame, a stroke, a picture, a card), letters pick tools. Right after an element's text box closes or a selection bar menu closes, while it stays selected, letters are tool keys again (a press on the canvas or another selection ends that). In a text box Enter, Escape (not while an input method composes) or a press elsewhere commits; a box has the focus, its text selected, from the moment it shows, so every letter typed after it is kept; an Escape or Enter that reaches the canvas while a box is open commits the box too. A double-click on the empty canvas opens a new text there. A drawing tool goes back to Select after it made something, unless tool lock is on (Q, a tool letter like the others; a pill at the top of the canvas says so and turns it off). A shape picker cell dragged onto the canvas makes that shape there: its default box (160 × 100) centred where it is let go, previewed while the pointer is over the canvas, one `element.add` (in the frame under it), selected; the picker closes and the tool goes back to Select unless tool lock is on. A click on a cell makes it the shape tool's and closes the picker; Escape or a press outside closes it too. An empty page shows three short sentences that presses go through, gone once the page holds an element; `?` (or Keyboard shortcuts in the top bar's ⋯ menu) lists the keys.
- **Selection and transforms by hand**: a press with the select tool hits what is painted under it (a filled shape's inside, a hollow shape's line, any text, a connector's or stroke's hit path), else a boxed element's outline within 4.5 screen pixels (the engine's outline from `shape.previews`, else its box), else the smallest hollow shape round it that is no larger than the view; a frame is hit only by its line and its title (for an untitled frame, the start of its title line, where the overlay writes "Double-click to name"), and a locked element counts as the empty canvas (a drag from it is a marquee; a click on it still selects it; the canvas menu takes it). A press on an element outside the selection selects it at once (Shift or Cmd/Ctrl adds it); a release without a drag on a selected element takes it out (Shift or Cmd/Ctrl) or narrows a selection of several to it. A selection of several (or one group or stroke) is drawn as one frame round it all with the eight handles on it and a thin outline of each member in its own shape (a shape by its outline, a connector along its route, a group by its members). A marquee selects, as it goes, what its box touches, or with Cmd/Ctrl held (read at every move) only what it encloses; Shift adds to the selection; a frame is selected only when enclosed whole, a mind-map branch and a locked element never, and what a selected frame or group holds is not selected besides it. A move snaps within 8 screen pixels while the pointer is slower than 0.5 px/ms (the browser's event times), not with Cmd/Ctrl held; Shift keeps it on the axis it has gone further along. A move, a marquee or a resize held within 8 screen pixels of the canvas's edge scrolls the view after 200 ms (easing in over 200 ms, up to 25 px per 60 Hz frame by how deep the pointer is, times 0.612 on an axis under 1000 px; `web/src/canvas/edgeScroll.ts`), the gesture following the board under the resting pointer without snapping. Arrow keys nudge by 1 (Shift 10; a lone mind-map node walks its map instead, below); a run of nudges while any arrow is held is previewed and lands as one `element.move` when the last arrow is let go (or another key, a press or the page losing focus ends it): one undo step. A resize handle dragged past the opposite side flips the box over it and the cursor with it (the stored box is normalised; nothing is mirrored). Shift on a handle keeps the aspect, Alt keeps the centre (the opposite side moves as far the other way), for one element's handles and a selection's bounds alike. The hover outline of a connector is its route as `connector.getRoute` answers it. A shape being drawn is previewed as the engine's picture of it from `shape.previews` stretched to the box (its lines one width), and Shift draws it square. A click on a grouped element selects the outermost group; a double-click selects the member one level down and the canvas keeps that group open, so presses on its members select them, until the selection leaves it; a double-click on a selected member that is not a group opens its text; Escape selects the open group and closes it (opening its parent group, if any). A frame's title shows the move cursor and drags the frame; a double-click on it opens its text box; a drag on a frame's empty inside is a marquee and a click there selects the frame.
- **Connectors by hand**: near a shape's edge (within 12 screen pixels, inside or out) the select tool shows the shape's four side midpoints on its outline (a shape's, not a mind-map node's, and not on the one selected shape, whose connection handles 24 pixels out and resize handles are there); one pressed and dragged starts a connector from that side, a click on it selects the shape. The connector tool over a shape, and the connect and re-attach gestures over their target, outline it with its own outline (`shape.previews`'s outline, not a rectangle) and show its four midpoints. An end within 16 screen pixels of a midpoint snaps to it (also just outside the shape); else within 16 pixels of the outline under the pointer it goes there; else deep inside an element it binds to the centre with no anchor (the engine faces it toward the other end); else it is free. A connector drawn from a handle takes the drawing style's route like the tool's; let go over the empty canvas, its end stays free where it was let go. A selected connector is highlighted along its line (the path `connector.getRoute` answers), with its two end handles and a point in the middle of each segment (an elbow's inner, axis-aligned ones; one that would sit on the connector's label slides along its segment to just beside the label's glyphs, or is left out when the segment has no room), and no box; a segment's middle point dragged adds a bend there, a bend dragged moves (`connector.setWaypoints`), and a double-click on a bend removes it. An elbow's middle point moves its segment sideways and its corners become its bends; a double-click on an elbow's bend goes back to the automatic route. A connector with both ends free is dragged whole like any element; one with a bound end drawn live by the engine while its shapes move. Deleting an element frees the ends bound to it where they are drawn (rule V6 at the source).
- **Mind maps, pen and eraser by hand**: with one mind-map node selected the arrow keys go from node to node instead of nudging it, by the map's direction: toward the root to the parent, away from it to the shown child nearest across, the two others to the sibling drawn before or after on the same side (the root of a two-way map goes left or right to its nearest child on that side); with no node that way nothing happens. Delete takes a node with everything below it and the branches into and below it in one `element.delete` and selects its parent (the siblings keep their places until the next layout). Space pressed and let go folds or unfolds the selected node's branch (`mindmap.collapse`); a Space held to pan does not. A node that is not a root, pressed without Shift or Cmd/Ctrl and not within a selection of several, is dragged with what is below it (the branch into it hidden); over another node of its map that node is outlined (it would become its last child), between two children of a node (in their column, up to half a gap past the first and last) a line marks the gap; let go there, one `mindmap.move`; let go elsewhere or where it already is, nothing changes. A root dragged carries its whole map (`element.move` of every node). A branch counts as the empty canvas for a press and the hover outline, and has no end or bend handles. The pen's line while drawing is drawn in the stroke's own colour (the theme's variable for its token), width in board units (the engine's `small` 1.5, `medium` 2.5, `large` 4, `extraLarge` 7) and opacity; a click without a drag adds a dot (a stroke 0.05 units long, drawn round). The eraser is a round cursor 16 pixels across (the canvas cursor hidden); it takes ink only: the unlocked strokes (pen and highlighter) painted under its centre, also under another element, fade to 20% and are deleted together on release (one `element.delete`; Escape shows them again); nothing else fades or goes. A mind-map node being dragged, with what moves with it, is drawn over the other elements (`ElementLayer.setRaised`) until the gesture ends.
- **At the end**, one command (`element.move { ids, delta }`, `element.resize`, `connector.add`, `stroke.add`, …) with the explicit targets (PT10); one gesture = one command = one undo step labelled with the command title (PT4). Bound connectors of moved shapes are recomputed by the engine in the same transaction (1.4).
- **No flicker:** the editor keeps the gesture's transform as a pending override until the relay delivers the command's change, then drops the override and swaps in the new fragments. A refused command drops the override (the element returns) and shows the error.
- **Text:** a focused text box over the element (UI-K6), placed where the engine lays the text out (the fragment's text frame, 4.2): in the element's own frame, in board units, turned with it and scaled by the zoom, so it wraps where the engine wraps at every zoom. Same font, size, weight, line height, alignment and colour; no padding or border of its own. It grows with its text and never scrolls: a text grows downward (an auto-width one to the right); a label stays centred in its shape while it fits, then grows downward past it (the shape does not grow, and the engine draws the committed label by its own rule). While it is open the element's text is hidden and its outline and fill stay (`.board-editing`), and the selection shows no handles. The bar of a shape's label or a text floats above the element, outside it (below it when the canvas has no room above), and holds the marks, the text size (smaller, larger, through the sizes 8–120) and the text colour (the palette's tokens), each sent at once as one `element.style` (a new text takes them when it is made; a shape's text colour is its line colour, `strokeColor`). The text tool: a click makes an auto-width text whose first line is centred on the pointer; a drag across of 24 screen pixels or more makes a fixed-width text as wide as the drag (`size` [width, one line]). Dragging a text's left or right handle gives it a fixed width (its stored height kept, one line when it had none); the text is not stretched while the handle moves. An Enter during an IME composition does not commit: the composition is tracked as well as `isComposing`, because WebKit reports that Enter with `isComposing: false` (`web/src/board/ime.ts`). Outside a live session typing stays local; commit (blur, Escape, or Enter without composition) runs `element.setText { id, text }`, which the engine applies as a minimal diff on the KDM `text` (so concurrent typing into one label keeps both, KDM sequence merge; marks on characters the edit does not touch stay).
- **Marks in a label** (`web/src/canvas/TextEditor.tsx`): over a shape's label or a text whose `textFormat` is not `markdown` (a Markdown label writes its emphasis as Markdown), a bar above the text box offers Bold (Cmd/Ctrl+B), Italic (Cmd/Ctrl+I) and Link (Cmd/Ctrl+K: a field for the address, `https://` added to a bare host and an `http`, `https` or `mailto` scheme sent in lower case, as `text.mark` takes it; an empty address removes the link), on the text box's selection; Cmd is the key on a Mac and Ctrl elsewhere, as kit-editor's shortcuts, and the keys are taken only while the bar is shown and no composition is under way. The text box stays a plain text box: the label's stored marks (read from the page KDM state's runs) and the marks made while typing wait beside the text as `{ start, end, mark, value }` in UTF-16 offsets of the current text and move with each edit before them (`web/src/board/marks.ts`; bold and italic grow with typing at their end, as the schema's `expand: after`; a link does not). An edit is placed at the text box's caret (it ends at `selectionEnd`), so typing inside a run of identical characters moves a mark by exactly what was typed before it, and no boundary falls inside a surrogate pair. The stored text itself changes by `element.setText`, which compares the old and new text from both ends (kition-base's `diff_text`): typing inside such a run is stored at the run's end, where a stored mark beside it can take the typed character (`board.editing`'s recorded difference). A bar button is pressed when every character of the selection (or the one before the caret) has that mark, stored or waiting. The focus moving between the text box and the link field does not close the box (Cmd/Ctrl+K with the field already open moves the focus to it), and a press on the canvas commits and closes the box whatever has the focus. On commit the editor runs `element.setText` when the text changed, then one `text.mark { id, range, mark, value?, units: "utf16" }` per waiting mark in the order they were made (a refused one does not stop the others, and a notice names the refusals); the engine has no command that writes a text and its marks together, so a label edit with marks is one undo step for the text and one per mark. The engine's fragment shows the marks once committed.
- **Selection bar** (`web/src/canvas/SelectionBar.tsx`): with the select tool, a bar floats next to the selection, centred on it and clear of its handles: above it, else below it when there is no room above or above would cover another element and below would not, else past the elements it would cover; it is hidden while a gesture drags, while a text box is open (the text box's bar shows) and while the canvas menu is open. Its controls follow `element.getStyle`'s fields: the fill colour; the line colour with the dashes (one "text and line colour" for shapes, whose text colour is `strokeColor`; the text colour for a text); the text size (the text box's sizes); a connector's route and its two arrowheads; with several elements, align (`layout.align`), distribute (`layout.distribute`, three or more) and Tidy up (`layout.apply` on the selection: the boxes laid out again with the connectors among them; with nothing selected the Arrange menu's Tidy up does the page's connected boxes); and a menu with Duplicate, Lock or Unlock, the stacking order (`element.reorder`) and Delete. Each control is one command, one undo step, and the keys go back to the canvas after it; a locked selection shows only the menu (Delete off, as in the canvas menu).
- **From text** (`web/src/panels/FromTextDialog.tsx`): Insert › From text… (the editor's own row near the end of the Insert menu, not the engine's parameter dialog) opens a dialog: the format (Outline, Mermaid) and the text on the left, each format with a small example of the host's language and keeping its own text, the preview on the right. The preview is `diagram.getPreview`, asked 250 ms after the last keystroke (a later answer replaces an earlier one, never the other way round) and drawn as the engine's SVG scaled to fit; a refusal shows its message (`line N: …`) over the last good preview dimmed to 15%, and Insert waits until the text shown has been read without error. Under the preview: its counts, and how many lines had styling the import leaves out (`ignored`). Insert, or Cmd/Ctrl+Enter in the text, runs one `diagram.import { format, text, at }` with `at` putting the result (the preview's box) in free space nearest the middle of the view (`BoardCanvasApi.freeSpot`: the middle, else the nearest spot on a grid of half the result's size, 12 steps out each way, whose box with 40 units round it meets nothing on the shown page, else right of the page's content), scrolls the view so the result is whole in it (`reveal`: at the view's zoom, zooming out only when it must), selects a mind map's nodes or a flow chart's outermost elements, closes the dialog and gives the keys back to the canvas; a refused insert shows its error in the dialog. A read-only board has no From text row.
- **Shape type** (`web/src/panels/StylePanel.tsx`): when every selected element is an unlocked shape whose `shapeStyle` is the default or `flowNode`, the style panel's Shape row lists the library's 44 shapes in its four groups (`shape.previews`); choosing one runs `element.set { id, set: { shapeKind } }` on each selected shape whose type differs. Box, label, style and bound connectors stay, and the connectors' ends move to the new outline in the same command (1.4). `element.style` does not take `shapeKind` and `element.set` takes one id, so changing several shapes is one undo step per shape.
- **Clipboard** (`web/src/board/clipboard.ts`): Cmd/Ctrl+C copies the selection with `edit.copy` (a reading command, so also in a read-only board); the editor keeps the engine's payload and also writes it to the system clipboard as text prefixed `kition-board:` when the browser lets it (an embedded frame or headless WebKit may refuse). Cmd/Ctrl+X is that copy, then `element.delete`; like Delete, it does nothing (the selection kept) when something in the selection, or inside it, is locked, as the canvas menu has Cut and Delete off. Cmd/Ctrl+V is not taken by the editor's key handler, so the browser's `paste` event follows on the focused canvas and carries the system clipboard without a permission prompt: a picture in it wins (below); else a `kition-board:` text, when the last copy here reached the system clipboard or there is none here; else the copy kept here. Where a browser sends no `paste` event, the key pastes the copy kept here after 50 ms, and a late event of the same key is dropped. One `edit.paste { page, payload, at }` puts the copies' top-left at the pointer (the middle of the view when the pointer is outside the canvas), each further paste at the same place 16 units on (a new copy starts again), and selects the copies' outermost elements. The payload names a picture by its asset reference, and the host keeps a workspace's assets once for every board, so a picture copied on another board shows here too. A read-only board neither cuts nor pastes.
- **Alt-drag duplicate:** Alt held during a move, from the press or pressed during the drag turns it into a copy: the originals stay drawn where they are, a dashed box shows where the copies land, and the drop runs one `element.duplicate { ids, offset }` on the unlocked elements the move would move (copies of a frame or a group take what is inside; a connector goes along only when it is selected, and its ends bound to copied elements are bound to their copies; copies are never locked). Releasing Alt before the drop makes it a move again. A copy does not snap; Cmd/Ctrl turns a move's snapping off.
- **Canvas menu** (`web/src/canvas/CanvasMenu.tsx`, kit-editor's `ContextMenu`): a right-click on an element outside the selection selects it first; on elements the menu offers Copy, Cut, Paste, Duplicate, Bring to front, Bring forward, Send backward, Send to back (`element.reorder`), Group, Ungroup, Lock or Unlock (`element.lock`) and Delete, each one command on the elements the menu opened on, and a row that cannot apply is off (Cut, Delete and Group when something in the selection is locked); on the empty canvas Paste (at the right-click) and Select all; in a read-only board Copy only. The menu's Paste reads the system clipboard's text with `navigator.clipboard.readText` only when it could be newer than the copy here, and waits for it at most 500 ms.
- **Menus** (`web/src/menus.ts`, icons in `web/src/commandIcons.ts`): one catalog drawn as the menu bar in Menus and as the ribbon in Classic, after the SDK's File menu. Edit: Undo, Redo, Cut, Copy, Paste, Duplicate, Delete, Select all. Insert: the rail's tools in the rail's order (Shape, Sticky note, Mind map, Text, Connector, Pen, Highlighter, Frame, Picture, Card, Link card; each picks its tool as a click on the rail does), then From text… and From preset… (the preset gallery). Arrange: Rotate, Fit frame to content, Group, Ungroup, Order ▸ (Bring to front, Bring forward, Send backward, Send to back: `element.reorder` with its `placement`), Lock, Tidy up, Align ▸. Page: Add, Rename, Duplicate, Delete, Move page. View: Zoom in, Zoom out, Zoom to fit, Actual size (the frame's zoom commands), Minimap and Style panel (shown or hidden; never saved), Document theme ▸ (Same as the app, Light, Dark: the document area's own scheme, `web/src/documentTheme.ts`, the person's choice, kept in the browser's storage). The clipboard rows, Select all, Duplicate, Delete, Group, Ungroup, Lock and Fit frame to content run on the selection what their keys or the canvas menu run (with nothing selected the engine's rows open their parameters dialog); Duplicate page and Delete page act on the page shown, as its tab's menu does. The top bar's right end is the frame's own (save state, Ask Agent, ⋯ with Keyboard shortcuts); the board adds no buttons there. A read-only board keeps File and View (zoom, the minimap and the document's theme).
- **Pasted and dropped pictures:** a paste whose clipboard holds a picture file (PNG, JPEG, GIF, WebP, SVG) and a drop of picture files on the canvas each go to the host's asset store (`asset.put`) and make one `image.insert { page, image, position, size }` per picture with its reference, the picture tool's path (`web/src/board/pictures.ts`): centred on the pointer (or the drop point), at its natural size limited to 800 units on its longer side, each further picture 24 units on; a dropped file's name is its alternative text. A picture refused (larger than 64 MiB, or not a picture) is reported as the picture tool reports one, and nothing is inserted. A host without the asset store (`asset.put`, `asset.get`) takes no picture: the editor refuses it with a notice ("Pictures cannot be added here") and never puts the bytes into the board instead. The canvas takes every drag that carries files (in a read-only board it takes none of them, without inserting), so the browser never opens a dropped file in the editor's frame; a dropped file that is not a picture gets a notice naming it.
- **Comments** (`web/src/canvas/CommentPins.tsx`, `web/src/board/comments.ts`; by hand: `web/tests/comments-by-hand.mjs`): the editor frame's comments button (with the number of open threads) and panel, over `comment.list` and the other `comment.*` commands. New comment comes from the panel's button, Mod+Alt+M (also in a text box), the canvas menu on elements, the selection bar's comment button and the text box's bar. It goes, in this order: at the point of the board the canvas menu was opened at (the empty canvas's menu has that row, for the editor after Paste and Select all, and for a person who may only comment); on the element whose text box is open, carrying the words selected there as the anchor's `quote` (a thread is on the element, never on a range of its text); on the selected elements; else the editor asks for a place: the pointer is a crosshair, a hint says so, a press on the board puts the thread at that point of the shown page and Escape cancels it. While the comment is written its place stays marked (the elements outlined with a dashed line, or a dashed dot at the point). A thread's place is named by its element's first line of text, or "A point on <page>". Each open thread on the shown page has a pin (Tessera's `CommentMarker`, its bottom-left corner on the spot): at the point on its first element (the box's top-right corner without one), so it moves and is resized with the element, or at its point on the page; pins on one spot step aside. A press on a pin shows its thread beside the pin, on its right (not over the element), and selects it in the panel; closing it lets the selection go. Selecting a thread in the panel shows its page and scrolls its spot into view, its elements selected, and its pin is drawn stronger. A resolved thread has no pin unless it is selected in the panel after it was resolved; a thread whose elements are gone has none either and the panel marks it "Its place was deleted"; Undo of the deletion brings the pin back. A board has no way to move an element to another page, so a thread never follows one there. A person who may only comment (a read-only board with `canComment`) has the panel, selects, has the selection bar with the comment button alone and the canvas menu's New comment, is asked for a place the same way, and writes threads; nothing else of the board changes. A viewer sees the pins and opens a thread beside its pin, and has no New comment.
- **The person's view** (`web/src/board/viewState.ts`): with a host that keeps view states (capability `view-state`), the page shown and the camera (`{ v: 1, page, camera: { x, y, zoom } }`, the view's top-left corner in board units) are read before the canvas draws and put back: the page with `page.activate`, the camera kept to the page's content (the middle of the view moved into the content's box; the zoom within the canvas's limits). A remembered page that is gone leaves the first page, its content fitted. The view is written a second after it rests, at once when the page changes and when the page goes away, and after each save; never into the file, and for a read-only person too.
- **Undo/redo:** `edit.undo`/`edit.redo` on the engine, from kit-editor's Undo and Redo buttons and Cmd/Ctrl+Z, Cmd/Ctrl+Shift+Z. The person's Undo takes back only the person's steps and an agent's only the agent's. A preset is one `diagram.addPreset`, so one step.
- The board editor's tools are **editor tools** (`KitTool` in TypeScript, KHP-0003 PT-P1), and KHP-0003 PT1–PT10 apply to them (roles `select`, `hand`, `zoom`, `place` for cards and images, `transform`, `draw` for pen and shapes, `text-edit` for labels).

## 5. Commands, agent tools, check

### 5.1 Commands

Conventions: every command has an id, title, menu path or none, shortcut or none, `mutates`, `enabled` (E6) and a `ParameterSchemaSpec` (E7, AX5); a parameter that names a workspace file is typed `file` with `access` and `accept` (KHP-0002 A28, requirement FA1); targets are explicit ids, never "the selection" (PT10); empty or malformed params answer a typed `invalid-params`, never a panic (E3); a key the schema does not name is refused (E7a). Geometry in board units; ids are KDM ids.

| Group | Command | Params (summary) | Notes |
| --- | --- | --- | --- |
| Elements | `element.add` | `{ page, elements: [{ kind, position?, size?, text?, style fields…, key? }] }` | ids are assigned by the engine and answered |
| | `element.set` | `{ id, set: { field: value } }` | only fields valid for the kind (1.2 table); a new `shapeKind` moves the ends bound to the shape onto its new outline in the same transaction; the style panel's Shape row runs it once per selected shape (4.3) |
| | `element.delete` | `{ ids }` | deletes descendants of frames and groups; connectors bound to them keep their last point (V6) |
| | `element.move` | `{ ids, delta: [dx, dy] }` or `{ ids, to: [x, y] }` | recomputes bound connectors (1.4) |
| | `element.resize` | `{ id, frame: { x, y, width, height } }` or `{ ids, frame }` | |
| | `element.rotate` | `{ ids, angle, about?: "each" \| "selection" }` | `angle` in degrees, clockwise |
| | `element.style` | `{ ids, style: { strokeColor?, fillColor?, … } }` | colours: `kdm.Color`, `{ preset: <named colour> }` or `{ rgb: "#RRGGBB" }` |
| | `element.getStyle` | `{ ids }` | `mutates: false` |
| | `shape.previews` | `{ size? }` (8 to 128, 28 by default) → `{ groups: [{ id, shapes: [{ shape, svg, outline? }] }] }` | `mutates: false`; the four groups of `SHAPE_GROUPS` and one SVG per shape, `size` × `size * 0.75`, drawn by the renderer's `shapes::outline` in `currentColor`, unfilled: the editor asks once when the board opens, and its shape picker shows these and its style panel's Shape row lists their groups, so it has no shape drawing or shape table of its own. `outline` is what a bound end meets (1.4): `"ellipse"`, the polygon's corners as `[fx, fy]` fractions of the box, or `{ "slant": [fx, fy] }` (the parallelogram, inset `min(w * fx, h * fy)`); absent for the box |
| | `element.setText` | `{ id, text }` | minimal diff on the KDM text |
| | `text.mark` | `{ id, range: [start, end], mark: "bold" \| "italic" \| "link", value?, units? }` | Unicode scalar offsets for agents, UTF-16 (`units: "utf16"`) for the editor (M18); `value` `null` removes the mark, a link's is `{ href }` (http, https or mailto); the editor's marks bar sends one per mark after `element.setText` (4.3) |
| | `element.duplicate` | `{ ids, offset? }` | |
| | `element.reorder` | `{ ids, placement: front \| forward \| backward \| back }` | |
| | `element.lock` | `{ ids, locked }` | |
| | `arrange.group` / `arrange.ungroup` | `{ ids }` → new `group` id / `{ groupIds }` | |
| Frames | `frame.add` | `{ page, frame: { x, y, width, height }, text?, children? }` → `{ id, children }` | |
| | `frame.fit` | `{ id }` | fix hint of `board.outside-frame` |
| Strokes | `stroke.add` | `{ page, points, style? }` | |
| Connectors | `connector.add` | `{ page, from: end, to: end, text?, connectorKind?, arrowheads?, waypoints? }`, `end` = `{ element, anchor? }` or `{ point }` | |
| | `connector.bind` | `{ id, terminal: start \| end, to: end }` | what the message of `board.dangling-binding` names |
| | `connector.setLabel` | `{ id, text, labelPosition? }` | |
| | `connector.setWaypoints` | `{ id, waypoints }` | |
| | `connector.getRoute` | `{ connectors: [{ id?, from?, to?, connectorKind?, startArrowhead?, endArrowhead?, labelPosition?, waypoints?, text?, style? }], move?: { ids, delta } }` → `{ connectors: [{ id?, points, path, start?, end?, heads, svg, box, text? }] }` | `mutates: false`; at most 500 connectors. Each entry is a new connector between `from` and `to` (resolved as `connector.add` resolves them) or a stored one (`id`) with what the entry gives replacing its fields (`from` or `to` alone is a `connector.bind` of that end); `move` takes elements (and what is inside them) as moved by `delta`, as `element.move` moves them. Answers each as the board would draw it after that command: the corners its route turns at, its path, its arrowheads (end, kind, tip, arrival direction, length, half width), its resolved ends, its SVG and box and its label's text frame, from the scene's own connector drawing (`fragment::connector_drawn`), so the editor's previews (4.3) are the line the command then leaves. Ends on elements must be on one page |
| Cards | `card.add` | `{ page, file?: file(read), url?, title?, kind?, view?, position?, size?, text? }` | 3.4; refuses this board as target |
| | `card.setTarget` | `{ id, file?: file(read), url?, title?, kind?, view? }` | fix hint of both card checks |
| Images | `image.insert` | `{ page, image: { asset, mime, size, name?, pixelWidth?, pixelHeight? }, position?, size?, altText? }` → `{ created, asset }` | `image.asset` (and the answer's `asset`) is the `kition-asset:<sha256>` the host's asset store answered; the board stores the reference, never the bytes, and reads no file. Without `size` the picture takes its pixel size (at most 800 wide), else 320 × 240 |
| | `image.setAlt` | `{ id, altText }` | |
| Layout | `layout.align` | `{ ids, horizontal?: left \| center \| right, vertical?: top \| center \| bottom }` | one or both |
| | `layout.distribute` | `{ ids, axis: horizontal \| vertical }` | |
| | `layout.stack` | `{ ids, axis, gap? }` | |
| | `layout.mindmap` | `{ root }` | |
| | `layout.apply` | `{ ids?, page?, direction? }` → `{ moved, updated, skipped: [{ id, reason }] }` | "Tidy up" (Arrange menu; the selection bar's Align menu for several): the boxes `ids` names (a frame: what it holds), else every box of `page` (the shown page) joined to another by a connector, laid out again with `diagram.add`'s layered layout (`crates/engine/model/src/layered.rs`), with the connectors among them re-routed; its top-left corner stays. Left where they are, with a reason: locked elements and those in a locked frame, mind-map nodes, groups and their members, turned elements, frames. Each frame's elements are a layout of their own and stay in it; the frame grows to hold them (32 around). Without `direction`, the way most of its connectors go. One undo step; plan "Board usable by hand", stage 6A |
| Diagrams | `diagram.add` | `{ page?, nodes: [{ key, text?, shapeKind? }], edges?: [{ from, to, text? }], direction?: down \| right \| up \| left, at? }` → `{ created, nodes: { key: id }, edges, area }` | a flow chart without coordinates: each node a `flowNode` shape sized to its measured text, laid out in layers (longest-path layering after cycles are broken by a depth-first walk, barycentre ordering kept at the fewest crossings, positions by pooled adjacent violators, long edges through dummies straightened where they fit), each edge an elbow bound to its nodes' facing sides, spread along a side, turning on a track of its own where turns would share a line, given its turns as bends only where the straight line between its ends would cross a box; loops on the far side. `at` is the centre, else 80 right of the content. At most 500 nodes, 1000 edges, 20000 dummies; typed `invalid-params` naming the node or edge for a missing or repeated key, an unknown key, field or shape. `diagram::add_spec` takes a parsed `Spec` (for a text format) |
| | `diagram.import` | `{ format: outline \| mermaid, text, at?, page? }` → outline `{ format, created, root, nodes: [id], branches: [id], area }`, mermaid `{ format, created, nodes: { id: element }, edges: [id], frames: { subgraph: frame }, area, ignored }` (outline `ignored` is 0) | a diagram from text in one undo step (`crates/engine/model/src/import.rs`, parsers written here in `markdown.rs` and `mermaid.rs`). `outline`: headings and nested list items (`-`, `*`, `+`, `1.` / `1)`, spaces or tabs) as one mind map growing right, laid out by the mind-map layout (the first heading is the root, else the only top-level item; several top-level items and no heading get a root named Outline; other lines are refused). `mermaid`: `graph` / `flowchart` with TD, TB, BT, LR, RL; the shapes `[ ]`, `( )` (roundness 16), `{ }`, `(( ))`, `([ ])`, `[[ ]]`, `[( )]`, `{{ }}`, `[/ /]`, `[/ \]`; `-->`, `---`, `-.->`, `-.-`, `==>`, `===`, longer and two-headed forms, labels as `\|text\|` or `-- text -->`, chains, `&` lists, quoted text, `%%` comments, `subgraph` … `end` (nested, with `direction`) laid out as a block of its own and framed, so a frame overlaps no other frame or node; styling (`style`, `classDef`, `class`, `linkStyle` lines, `:::` classes) left out and counted in `ignored`; everything else (other diagram types, click, unknown shapes, circle and cross ends) refused with `line N:` and what. `at` is the centre, else 80 right of the content. At most 100000 characters, 500 nodes, 1000 edges, 8 nested subgraphs |
| | `diagram.getPreview` | `{ format, text }` → `{ format, svg, area, width, height, nodes, edges, frames, ignored }` (reading) | what `diagram.import` would make: the import's own `read` and `place` on a scratch board (the binding's `diagram_preview`, `bindings/wasm/src/scene.rs`), drawn with the editor's fragments (`scene_svg_css`: colours `var(--kb-…, #light)`), centred on the origin, with 32 units around; the same text refused with the same error; this board is neither read nor written |
| Mind maps | `mindmap.addChild`, `mindmap.addSibling`, `mindmap.collapse`, `mindmap.setDirection` | `{ node, … }` | |
| | `mindmap.move` | `{ node, parent, index?, side? }` | a node with what is below it under another node of its map, or to another place among its siblings (its branch re-attached and moved in the page's list); never the root, never under itself or below itself, never into another map |
| Pages | `page.add`, `page.rename`, `page.duplicate`, `page.delete`, `page.move` | | |
| | `page.activate` | `{ page }` | `mutates: false`, editor; the active page is view state (M2). When the shown page goes (a delete, an undo, an agent's step, a co-editor), the editor shows the page the person came from to a page they made with `page.add { activate }`, else the page before it (or the one that took its place); a redo or an undo that brings it back shows it again. The editor's page tabs under the canvas run these commands |
| Clipboard | `edit.copy` | `{ ids }` → payload (`application/x-kition-board+json`) | `mutates: false` |
| | `edit.paste` | `{ page, payload, at? }` → `{ created }` | a picture pastes as its asset reference; a payload picture whose `image` is not a reference is refused (`invalid-params`) |
| Presets | `diagram.addPreset` | `{ page, preset: mindmap \| flowchart \| roadmap \| kanban \| retrospective \| storyboard, at? }` | |
| Files | `file.export` | `{ format: png \| svg \| pdf, pages?, frame?, scale?, background?, fit? }` | a page (`pages`, by number from 1; a range for PDF, one PDF page each) or one frame, drawn from the engine's scene, answered as base64; `scale` and `fit` are PNG's, `background` (a colour object `{ "rgb": "#RRGGBB" }` or `"transparent"`; white when absent) PNG's and SVG's, and a parameter that does not apply to the format is refused (KitCommon CM-F3); the SVG is the scene as usvg writes it (its arcs as cubic curves); the editor's export dialog is the SDK's (File ▸ Export…, Mod+Shift+E), which writes the file next to the board through the host (`exportFile`, which keeps existing files) |
| | `file.print` | `{ pages?, copies? }` | every page (or `pages`) as one PDF, answered as `file.export` answers a file; File ▸ Print… hands it to the host's print |
| | `file.inspect`, `file.properties` | `{}` | the whole board's structure (title, pages, element counts), and its facts as `{ facts, metadata }` for File ▸ Properties… (a board has no metadata to change) |
| | `file.render` | a view (a page, a frame, an element or an area) | a PNG for looking at the board, without changing it |
| Links | `link.retarget` | `{ from, to }` | KHP-0005 LK2; host-run with origin `system` |
| Comments | `comment.list` | `{ resolved?, author? }` → `{ threads: [{ id, anchor, resolved, comments, orphaned? }] }` | `mutates: false`; `anchor.page` is where a thread shows now (its first element's page), `orphaned` when its elements or page are gone |
| | `comment.add` | `{ anchor, body, mentions?, author?, name?, created? }` → `{ id }` | the thread's id; anchor on elements of one page or a point of a page (1.2), never the page shown; written as the caller (`author`, `name` and `created` only the page's own person gives); `created` now by default (`kition_board_model::comments`) |
| | `comment.reply`, `comment.edit`, `comment.resolve`, `comment.move`, `comment.delete` | `{ id, ... }` → a reply's `{ id }`, else `{}` | for agents as for the person (KitCommon CM-C2a); a reply; a comment's new text by its author only; resolved or open again; another anchor; one comment (the last takes the thread) or the whole thread. The one permission rule applies by the session's comment role (KitCommon CM-C12, `KitSession::comment_caller`, set by the editor with `setCommentRole`); `comment.add`, `comment.reply` and `comment.edit` take `mentions` (CM-C13), kept as the `Comment`'s `mentions`. Each writes only comment threads: one undo step, never the board's content (`collaboration.comments.commands`) |
| Edit | `edit.undo`, `edit.redo` | `{ scope? }` | per person and per agent |

The parameter schemas in `crates/engine/model/src/spec.rs` are the reference; this table summarises them.

### 5.2 Agent tools

From the manifest's `agent: { prefix: "board", tools: "document" }`: `board_inspect`, `board_commands`, `board_run`, `board_query`, `board_batch`, `board_check`, plus `board_create`, `board_export` (KHP-0004 A41) and the draft tools (`drafts: true`, A35). `board_inspect` reports the board's pages, frames and element counts; `preview: true` (A39, AX7) adds the engine's `render` of the page or a target. `board_query` follows the object model (`objectModel: true`) and `board_batch` runs the KDM batch (AX4). The agent's guide is `agent/guide.md`.

### 5.3 `board_check`: 13 codes

Each code has a synthetic trigger file in `conformance/` and an entry in the package's `agent/checks.json` (KHP-0004 A38, AX6); errors first (A21–A23).

| Code | Severity | Target | Fix |
| --- | --- | --- | --- |
| `board.card-target-missing` | error | card | — |
| `board.image-no-asset` | error | image | — |
| `board.dangling-binding` | error | connector | — |
| `board.label-overflow` | warning | element | — |
| `board.missing-glyphs` | warning | element | — |
| `board.overlapping-label` | warning | element | `layout.stack` |
| `board.overlap` | warning | element | `layout.stack` |
| `board.disconnected-node` | warning | element | — |
| `board.missing-label` | warning | element | — |
| `board.outside-frame` | warning | element | `frame.fit` |
| `board.connector-crosses-node` | info | connector | — |
| `board.empty-frame` | info | frame | — |
| `board.invalid-value` | warning | element | — |

A fix is a step to run as it is. Where the author has to give a value (a node's label, what a connector's end reaches, which file a card shows), there is none, and the message or the guide says which command takes it.

`board.missing-glyphs` names the characters of an element's text (a card's heading and address too) that none of the kit's fonts for that text has: the editor's page may find them in a font of the computer, but what the engine draws (previews, thumbnails, exports) shows an empty box for each. The kit takes no fonts of the computer.

`board.invalid-value` is the SDK's: a stored value the schema does not allow, on its object at the path of its field. `board.card-target-missing` follows 3.3 (only when the reader knows). `board.dangling-binding` reports the current state and the ends a file had dangling that opening detached.

## 6. Not in the kit

- Comments are on elements and points of a page, not on a range of an element's text; pins on one spot step aside rather than gather into one with a count, and a pin is not dragged to another place (`comment.move` moves a thread).
- Text authoring formats are only the Markdown outline and Mermaid's flowchart subset of `diagram.import` (5.1); the graph layout is `diagram.add` and `layout.apply`.
- No import or export of Excalidraw or JSON Canvas files.
- Cards do not open their target on click, and the editor does not fill a card's preview slot.
