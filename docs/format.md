# The board file format

What a Kition Board file holds. The sections outside the generated part are written by hand; see
kition-sdk's `docs/platform/kit-format-page.md` for what each holds, and
`docs/platform/data-architecture.md` for the layers they build on.

## The file and its entries

Kition Board edits one kind of file, **`.kboard`**, Kition's own board file, media type
`application/vnd.kition.board+zip`. It is the Kition document file of `KitModel` M25 to M27, read
and written by kition-sdk's `kition-container` (`crates/formats/kboard` holds this format's
parameters). A ZIP whose entries are, in this order:

| Entry | Compression | Content |
| --- | --- | --- |
| `mimetype` | stored, first, no extra field | `application/vnd.kition.board+zip` |
| `meta.json` | DEFLATE | `format` (`kition.board`), `formatVersion` (1), `kit` (`kit.board`), `kdm` (1), `schemaVersion` (the document's minimum schema version), `docId` |
| `content.json` | DEFLATE, level 6 | the board's content in the KDM content encoding: the objects below, their state and nothing else |

Every entry carries the ZIP's fixed date, so the same content is the same bytes. The file holds no
history, no view of the board (the page shown, the camera) and no picture bytes: a picture is an
asset reference (`{"asset": "kition-asset:<sha256>", "mime": …}`, `KitModel` M30) in its
element's `image`, and the host keeps the bytes. The kit adds no entry of its own; any other entry
with a safe name is kept byte for byte and written back after these.

A reader refuses a file, opening nothing, with one of three codes: `not-a-board` (no stored
`mimetype` first entry naming the board's media type, or a `meta.json` that names another format),
`newer-version` (a newer `formatVersion`, or a minimum schema version newer than the kit's) and
`damaged` (a missing entry, an unsafe or repeated entry name, encryption, ZIP64, a size or count
over the limits, a `meta.json` whose `docId` is not the content's).

A new board is a `.kboard` (`kit.json` `creates`, 1920 × 1080). PNG, SVG and PDF are exports
(`file.export`); the kit opens no other file format.

## The kit's own value types

The values that are not shared types, with an example of each. Every member is lower camel case
and every word value lower camel case (`KitModel` M28); a member that is not set is left out.

A board is one `Board` object (the id `board`) with an ordered list of `Page`s, each with an
ordered list of `Element`s from back to front. An element's `kind` says which fields it uses:

| `kind` | Geometry | Content |
| --- | --- | --- |
| `shape` | `frame` | `text` (its label), `textFormat` |
| `text` | `frame` (without `width` and `height`: auto width) | `text`, `textFormat` |
| `stroke` | `points` | |
| `connector` | `start`, `end`, `waypoints` | `text` (its label), `labelPosition` |
| `image` | `frame` | `image`, `alt` |
| `card` | `frame` (no `rotation`) | `card`, `text` (its caption) |
| `frame` | `frame` (no `rotation`) | `text` (its title) |
| `group` | none: its box is its members' | |

Every page and element holds its own id in `id` (read-only): an agent names them `page:<id>` and
`shape:<id>`. A `frame` is `{ x, y, width, height, rotation? }`: the unturned box's top-left corner
and size in world coordinates and its turn. `parent` names the frame or group an element is in;
frames stay world coordinates. The style
fields are words or colours: `shapeKind` one of 44 shapes (`rectangle`, `ellipse`, `diamond`,
`rightTriangle`, `storedData`, …), `shapeStyle` (`default`, `sticky`, `mindNode`, `flowNode`,
`imagePlaceholder`), `fillStyle`, `dashStyle`, `strokeSize` (`small`, `medium`, `large`, `extraLarge`),
`connectorKind` (`straight`, `elbow`, `curved`), `startArrowhead` and `endArrowhead` (`none`,
`arrow`, `dot`, `triangle`, `triangleOpen`, `diamond`, `diamondOpen`, `circleOpen`, `bar`),
`connectorRole` (`mindMapBranch`) and the mind-map fields. `strokeColor` and `fillColor` are the shared colour type `kdm.Color`: a named colour,
`{ "preset": "purple" }` (`ink`, `gray`, `purple`, `green`, `orange`, `red`, `yellow`, `blue`,
`white`), which a theme restyles, or `{ "rgb": "#RRGGBB" }`, which is never restyled. `key` is an authoring id, unique on its page
(`start`, or `a>b#1` for a connector).

A **connector end** (`start`, `end`): a free end is a point; a bound end also names the element
and the point of its unrotated box it is bound to, and its `point` is a cache of where it was last
drawn:

```json
"start": { "point": [160, 40] }
"end":   { "point": [400, 40], "binding": { "target": "<element id>", "anchor": [0, 0.5] } }
```

A **card** (`card`), told apart by `kind`: a workspace file, or a web address:

```json
{ "kind": "note", "target": { "path": "../plans/Roadmap.md", "docId": "<document id>" }, "view": { "heading": ["Plan", "Risks"] } }
{ "kind": "link", "url": "https://kition.ai", "title": "Kition" }
```

A **picture** (`image`): the shared asset reference with the picture's pixel size beside it. The
board always stores `size`, the byte count:

```json
{ "asset": "kition-asset:<sha256>", "mime": "image/png", "name": "chart.png", "size": 48213, "pixelWidth": 640, "pixelHeight": 480 }
```

**Text.** An element's `text` is a string, or its runs when a run carries a mark: `bold` and
`italic` (`true`), and `link` (`{ "href": "https://…" }`). A text whose `textFormat` is `markdown`
holds Markdown and its marks are not used.

## Units

A board keeps its domain's units, not points (`KitModel` M29): it is an infinite canvas on a screen,
and one board unit is one CSS pixel at 100% zoom (the unit `px` in the tables below).

| Value | Unit |
| --- | --- |
| a `frame`'s `x`, `y`, `width`, `height`, `points`, an end's `point`, `waypoints`, `roundness`, `fontSize`, `Board.size` | board units, y down; frames and points are world coordinates |
| a `frame`'s `rotation` | degrees, clockwise on the screen, about the box's centre |
| `opacity` | a fraction, 1 being opaque |
| `labelPosition` | a fraction of the connector's route from its start |
| a binding's `anchor` | fractions of the target's unrotated box, `[0, 0]` its top-left corner |
| a picture's `pixelWidth`, `pixelHeight` | pixels of the picture; its `size` is a count of bytes |
| a comment's `created` | an ISO 8601 UTC date |

## Kept members

None: the board reads no interchange format, so it keeps nothing it does not model. The container
keeps entries it does not know (above).

## What can be linked to

A link's `view` (`KitLinks` LR-S2) names a place on a board as the kit's views do (`file.render`'s
`target`): `page`, a `Page`'s id (or its number counted from 1, as diagnostics give it); at most one
of `frame`, a frame `Element`'s id (its box), `objectId`, any `Element`'s id (its bounds), and
`area`, `[x0, y0, x1, y1]` in board units. Object ids stay the same for the object's lifetime and
on every replica.

## Round trip

The board has no interchange format to read: `.kboard` is its only file and keeps everything the
schema describes. PNG, SVG and PDF are written from the board's drawing and are not read back. A
Markdown outline or a Mermaid flowchart (`diagram.import`) is made into elements once; nothing links
the elements to the text afterwards.

<!-- kition-format:begin (generated by kition-sdk tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.board`, schema version 1). The root type is `Board`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Board`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `pages` | list | `Page` |  |
| `size` | json | members `width`, `height` | optional, The size the board was made as, in board units from the origin: renders, thumbnails and the area show it while the content stays inside. Absent when the board is framed by its content. |
| `title` | string |  |  |

`Board.size` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | pixels | required | The width, from the origin. |
| `height` | number | pixels | required | The height, from the origin. |

### `Comment`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  | optional |
| `name` | string |  | optional |

### `CommentThread`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | **not described** |  |
| `comments` | list | `Comment` |  |
| `resolved` | boolean |  | optional |

### `Element`

tool id `shape:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `align` | enum | one of `left`, `center`, `right` | optional |
| `alt` | string |  | optional |
| `card` | json | [`Card`](#card) | optional, What a card points at: a workspace file or a web address. |
| `connectorKind` | string |  | optional |
| `connectorRole` | string |  | optional |
| `dashStyle` | string |  | optional |
| `end` | json | [`End`](#end) | optional, A connector's end. |
| `endArrowhead` | string |  | optional |
| `fillColor` | json | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) | optional, The fill colour, as strokeColor. |
| `fillStyle` | string |  | optional |
| `fontFamily` | enum | one of `sans`, `serif`, `mono` | optional |
| `fontSize` | number |  | optional, ≥ 1, ≤ 1000, The text size in board units. |
| `frame` | json | members `x`, `y`, `width`, `height`, `rotation` | optional, position, The element's box `{ x, y, width, height, rotation? }` in board units (px), world coordinates, y down: the top-left corner of the unturned box, its size and its turn. A text without width and height sizes itself to its letters; every other box has both. Absent on strokes, connectors and groups. |
| `id` | string |  | optional, read-only, The element's own object id: what `shape:<id>` names. |
| `image` | json | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref); members `mime`, `size`, `pixelWidth`, `pixelHeight` | optional, A picture: the asset reference of its bytes, which the host keeps, with the picture's pixel size beside it. |
| `key` | string |  | optional |
| `kind` | enum | one of `shape`, `text`, `stroke`, `connector`, `image`, `card`, `frame`, `group` | read-only |
| `labelPosition` | number |  | optional, ≥ 0, ≤ 1, Where a connector's label sits, a fraction of the route from its start; absent means 0.5, the middle. |
| `locked` | boolean |  | optional, "locked" |
| `mindMapBranchAxis` | string |  | optional |
| `mindMapBranchSide` | string |  | optional |
| `mindMapCollapsed` | boolean |  | optional, "collapsed" |
| `mindMapDirection` | string |  | optional |
| `opacity` | number |  | optional, ≥ 0, ≤ 1, A fraction, 1 being opaque. |
| `parent` | ref | `Element` | optional, position |
| `points` | json | array of [`Point`](#point) | optional, A stroke's points in drawing order, at least two. |
| `roundness` | number |  | optional, ≥ 0, ≤ 100000, The corner radius in board units; absent means the shape's default. |
| `shapeKind` | string |  | optional |
| `shapeStyle` | string |  | optional |
| `sourceRefIds` | json | array of string | optional, Ids of the sources the element was made from, at most 16; kept with the element and copied with it. |
| `start` | json | [`End`](#end) | optional, A connector's start. |
| `startArrowhead` | string |  | optional |
| `strokeColor` | json | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) | optional, The line or text colour: one of the board's named colours, { "preset": "ink" \| "gray" \| "purple" \| "green" \| "orange" \| "red" \| "yellow" \| "blue" \| "white" }, which a theme restyles, or { "rgb": "#RRGGBB" }, never restyled. |
| `strokeSize` | string |  | optional |
| `text` | text | rich text (marks below) |  |
| `textFormat` | enum | one of `plain`, `markdown` | optional |
| `waypoints` | json | array of [`Point`](#point) | optional, A connector's bends in path order; absent for an automatic route. |

`Element.frame` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number (≥ -1000000, ≤ 1000000) | pixels | required | The left edge of the unturned box. |
| `y` | number (≥ -1000000, ≤ 1000000) | pixels | required | The top edge of the unturned box. |
| `width` | number (≥ 0, ≤ 100000) | pixels |  | The unturned box's width; absent with height on a text that sizes itself. |
| `height` | number (≥ 0, ≤ 100000) | pixels |  | The unturned box's height; on a text with a width, at least its lines' height. |
| `rotation` | number (≥ -3600, ≤ 3600) | degrees |  | Degrees clockwise about the box's centre; absent means 0. Shapes, texts and pictures turn; frames and cards do not. |

`Element.image` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mime` | string |  | required | image/png, image/jpeg, image/gif, image/webp or image/svg+xml. |
| `size` | integer |  | required | The picture's size in bytes; a board always stores it. |
| `pixelWidth` | integer | pixels |  | The picture's width in its own pixels, above 0; given with pixelHeight. |
| `pixelHeight` | integer | pixels |  | The picture's height in its own pixels, above 0; given with pixelWidth. |

`Element.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `bold` | after | boolean |  |
| `italic` | after | boolean |  |
| `link` | none | object: `href` |  |

### `Page`

tool id `page:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `elements` | list | `Element` |  |
| `id` | string |  | optional, read-only, The page's own object id: what `page:<id>` names. |
| `name` | string |  |  |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `Binding`

What a connector end is bound to: an element, at a point of its unrotated box.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `target` | string |  | required | The id of the element the end is bound to. |
| `anchor` | [number (≥ 0, ≤ 1), number (≥ 0, ≤ 1)] |  | required | The point on the target's unrotated box, `[ax, ay]`, `[0, 0]` its top-left corner and `[1, 1]` its bottom-right. |

### `Card`

A card's target, told apart by `kind`: a workspace file shown as a note, table, board or file card, or a web address (`link`).

Value: object tagged by `kind`: `note`, `table`, `board`, `file`, `link`.

Told apart by `kind`:

- `note`: `target`: [`CardTarget`](#cardtarget); `view`: object (optional)
- `table`: `target`: [`CardTarget`](#cardtarget); `view`: object (optional)
- `board`: `target`: [`CardTarget`](#cardtarget); `view`: object (optional)
- `file`: `target`: [`CardTarget`](#cardtarget); `view`: object (optional)
- `link`: `url`: string; `title`: string (optional)

### `CardTarget`

The workspace file a card shows.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `path` | string |  | required | The file's path, relative to the board's folder or rooted with `/`; never a host path or a URI. |
| `docId` | string |  |  | The target document's id, when known, so a host can follow a moved target. |

### `End`

A connector end: a point, and the element it is bound to when it is. A bound end's point is a cache: readers draw the end where the ray from the target's centre through the anchor leaves the target's outline.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `point` | [`Point`](#point) |  | required | Where the end is (bound: where it was last drawn). |
| `binding` | [`Binding`](#binding) |  |  | The element the end is bound to; absent for a free end. |

### `Point`

A point `[x, y]` in board units, world coordinates, y down.

Value: [number, number].

## Shared types

The shared types this format stores, defined in kition-sdk:

- [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref)
- [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor)

## Not yet described

The schema does not yet describe 1 values (KitModel M31); their shape is the kit's code:

- `CommentThread.anchor`

<!-- kition-format:end -->

## A minimal file

A `content.json` with one page holding a frame, two shapes in it (one label partly bold) and a
connector bound to both, with short ids for reading (a real file's ids are UUIDs, the board's
always `board`):

```json
{
  "kdm": 1,
  "kit": "kit.board",
  "docId": "01a18a90-f63b-766f-ba5b-794fcb84f314",
  "schemaVersion": 1,
  "objects": {
    "board": { "$type": "Board", "title": "Plan", "size": { "width": 1920, "height": 1080 }, "pages": ["p1"] },
    "p1": { "$type": "Page", "id": "p1", "name": "Page 1", "elements": ["f1", "a", "b", "c1"] },
    "f1": { "$type": "Element", "id": "f1", "kind": "frame", "frame": { "x": 0, "y": 0, "width": 640, "height": 320 }, "text": "Sprint" },
    "a": {
      "$type": "Element", "id": "a", "kind": "shape", "parent": "f1", "shapeKind": "rectangle", "shapeStyle": "flowNode",
      "frame": { "x": 60, "y": 120, "width": 160, "height": 80 },
      "text": [{ "insert": "Plan", "attributes": { "bold": true } }, { "insert": " it" }]
    },
    "b": {
      "$type": "Element", "id": "b", "kind": "shape", "parent": "f1", "shapeKind": "ellipse", "fillColor": { "preset": "yellow" },
      "frame": { "x": 420, "y": 120, "width": 160, "height": 80 }, "text": "Build"
    },
    "c1": {
      "$type": "Element", "id": "c1", "kind": "connector", "endArrowhead": "arrow",
      "start": { "point": [220, 160], "binding": { "target": "a", "anchor": [1, 0.5] } },
      "end": { "point": [420, 160], "binding": { "target": "b", "anchor": [0, 0.5] } }
    }
  }
}
```

- `kdm`, `kit`, `docId`, `schemaVersion`: the KDM version, the kit, the document's id (the one
  `meta.json` names) and its minimum schema version.
- `objects`: every object by its id; `board` is the root.
- The board: its title, the size it was made as (1920 × 1080 board units from the origin) and its
  pages in order.
- The page: its name and its elements from back to front.
- The frame: its own id (`id`, the same as its key in `objects`), its box (`frame`: its top-left
  corner, width and height, in board units) and its title.
- The shapes: each in the frame (`parent`), with its shape, style, box and label; the first label's
  runs carry a `bold` mark on "Plan", the second label is plain text, so it is a string.
- The connector: an arrow at its end, each end bound to a shape at a point of its box (the right
  middle of `a`, the left middle of `b`), its `point` where it was last drawn.
