# Board writing format

How a model writes Kition Board documents: the steps it sends, how it names what it changes,
what a new document starts with, the named values commands accept, and worked examples.
The package ships the short version for models as [agent/guide.md](../agent/guide.md); this file is
the complete reference it is drawn from. Everything below comes from the engine itself
(its 58 commands and their parameter schemas, and what `inspect` reports) and from the guide.

## What a model writes

A model never writes the file bytes. It calls the kit's agent tools (prefix `board`), and the
engine applies each change, keeps it in undo history and saves the file:

| Tool | Use it to |
| --- | --- |
| `board_inspect {path}` | See the board: its pages with their ids and element counts, and a preview |
| `board_query {path, follow, fields?}` | List elements with their ids: `follow: "pages.0.elements"` reads the first page's elements (positions count from 0), with `fields` such as `kind`, `text`, `position`, `size`, `parent`, `shapeStyle`, `start`, `end` |
| `board_commands {path, query}` | Find commands by keywords (`element`, `connector`, `frame`, `mindmap`, `layout`, `page`); at most 12 answers |
| `board_run {path, steps}` | Run 1 to 50 steps `{command, params}` in order |
| `board_batch` | Set fields through the object model (ids from `board_query`) |
| `board_check {path}` | List problems: disconnected flow nodes, elements outside their frame, overlaps, connectors crossing nodes, labels that overflow, empty frames, mind nodes without a label, broken cards and pictures |
| `board_create {path}` | Make a new, empty board |

## Syntax

A step is one engine command with its parameters, as JSON:

```json
{"command": "<command id>", "params": {"<name>": <value>}}
```

`board_run` takes a list of steps and runs them in order, stopping at the first failure. Parameter
names, types and required fields come from each command's schema; `board_commands` returns them.
Commands by namespace (the part of the id before the first dot):

| Namespace | Commands | Change the document | Open to the agent | Examples |
| --- | ---: | ---: | ---: | --- |
| `arrange` | 2 | 2 | 2 | `arrange.group`, `arrange.ungroup` |
| `card` | 2 | 2 | 2 | `card.add`, `card.setTarget` |
| `connector` | 5 | 4 | 5 | `connector.add`, `connector.bind`, `connector.setLabel`, `connector.getRoute` |
| `diagram` | 3 | 2 | 3 | `diagram.add`, `diagram.import`, `diagram.getPreview` |
| `edit` | 4 | 3 | 4 | `edit.undo`, `edit.redo`, `edit.copy` |
| `element` | 12 | 11 | 12 | `element.duplicate`, `element.delete`, `element.add` |
| `file` | 5 | 0 | 5 | `file.export`, `file.print`, `file.inspect`, `file.properties`, `file.render` |
| `frame` | 2 | 2 | 2 | `frame.add`, `frame.fit` |
| `image` | 2 | 2 | 2 | `image.insert`, `image.setAlt` |
| `layout` | 5 | 5 | 5 | `layout.align`, `layout.distribute`, `layout.stack`, `layout.apply` |
| `link` | 1 | 1 | 1 | `link.retarget` |
| `mindmap` | 5 | 5 | 5 | `mindmap.addChild`, `mindmap.addSibling`, `mindmap.move`, `mindmap.collapse` |
| `page` | 6 | 5 | 6 | `page.add`, `page.rename`, `page.duplicate` |
| `shape` | 1 | 0 | 1 | `shape.previews` |
| `stroke` | 1 | 1 | 1 | `stroke.add` |
| `template` | 1 | 1 | 1 | `template.insert` |
| `text` | 1 | 1 | 1 | `text.mark` |

### How things are addressed

- **Elements are addressed by id**, a UUID string. Get them from `board_query` or from a command's
  answer: `element.add` answers `{"created": [id, …]}` in the order you gave the elements.
- **Ids are only known after a call answers.** A later step in the same `board_run` cannot refer to
  an element an earlier step made: there are no references such as `$0.created.0`, and `key` is an
  authoring label, not an id. Make the elements, read the ids from the answer, then connect them in
  the next call.
- **Pages**: `page` parameters take a page id from `board_inspect`; without one, a command acts on
  the shown page. In `board_inspect`'s `target` and in diagnostics, `page` counts from 1.
- **Sticky notes, flow-chart nodes and mind-map nodes are shapes** with a `shapeStyle`: `sticky`,
  `flowNode`, `mindNode`. There is no element kind `sticky`.
- A shape belongs to a frame through `parent` (the frame's id). Moving the frame moves it.
- **A route before it is written:** `connector.getRoute` answers how connectors would be drawn
  (new ones between `from` and `to`, stored ones by `id` with an end, the route kind or the bends
  replaced, or stored ones with `move: {ids, delta}`), with the corners each route turns at, its
  resolved ends, arrowheads and label place, and changes nothing.
- **A mind-map node moves with what is below it:** `mindmap.move {node, parent, index?, side?}`
  puts it under another node of the same map (`index`: its place among the new parent's other
  children, 0 first; last when absent) or, with its own parent, at another place among its
  siblings, and lays the map out again. The root does not move, a node does not go under itself or
  a node below it, nor into another map; under a two-way map's root `side` (`left`, `right`) says
  which side, else it keeps the side its branch was on. Do not move nodes with `element.move`: the
  next layout puts them back.
- A `text` without `size` is one line per paragraph, as wide as its longest line; with `size` its
  lines wrap at the width and its box grows downward to hold them (the height given is the least).
- **A whole diagram without coordinates:** `diagram.add {nodes, edges?, direction?, at?, page?}`
  makes a flow chart from `nodes` (`{key, text?, shapeKind?}`: a key unique in the list, the label (the
  key by default), the shape, rectangle by default) and `edges` (`{from, to, text?}` between keys;
  `from` = `to` is a loop). Each node is a `flowNode` shape sized to its text (wrapped at 200
  units, at least 120 × 56; a diamond, an ellipse and the shapes whose label takes part of their box
  get more room); the chart is laid out in layers growing `direction` (`down`, `right`, `up`,
  `left`), with cycles broken for the layering only (an edge back up enters its node from below),
  parts that share no edge side by side, and nodes joined to nothing in a grid after them; each edge
  is an elbow connector with an arrowhead, bound to the facing sides of its nodes, spread along a
  side when several meet there, and routed through the gaps between boxes. Without `at` (the chart's
  centre) it goes 80 units right of the page's content. It answers `nodes` (each key's id), `edges`,
  `created` and `area` (`{x, y, width, height}`). At most 500 nodes and 1000 edges; keys at most 200 characters, texts and
  labels 1000; an edge's long passages through layers at most 20000 in all.
- **Tidy up:** `layout.apply {ids?, page?, direction?}` lays existing boxes (shapes, texts,
  pictures, cards) and the connectors among them out with the same layout, its top-left corner where
  theirs was, and changes nothing else. With `ids` (a frame: what it holds), those; without, every
  box of the page joined to another by a connector. It keeps where they are, and lists under
  `skipped` with a `reason`: locked elements and those in a locked frame (`locked`), mind-map nodes
  (`mind-map`), groups and their members (`group`), turned elements (`rotated`), frames (`frame`).
  Elements in a frame are laid out with that frame's elements only and stay in it; the frame grows
  to hold them. Without `direction` it keeps the way most of the connectors go.
- **A diagram from text:** `diagram.import {format, text, at?, page?}` reads the text in the engine
  and makes the diagram in one step (one undo), centred at `at` or 80 units right of the page's
  content. `format: "outline"` is a Markdown outline: each line a heading (`#` to `######` and a
  space) or a list item (`-`, `*`, `+`, or a number with `.` or `)`, and a space; indented with
  spaces, a tab counting to the next multiple of 4). A heading goes under the nearest heading before
  it of a smaller level, an item under the nearest item before it indented less, else under the
  heading it follows. It becomes one mind map growing right, laid out by the mind-map layout: the
  first heading is the root (without a heading, the only top-level item; several top-level items
  get a root named `Outline`), and every other top-level entry goes under the root, in order. Any
  other line, and a heading or item without text, is refused. `format: "mermaid"` is the flowchart
  subset of Mermaid: a first line `flowchart` or `graph` with `TD`, `TB`, `BT`, `LR` or `RL` (down by
  default); statements per line or separated by `;`; `%%` comments; node ids of letters, digits and
  `_` (and `-` between them); shapes `A[text]` rectangle, `A(text)` rounded rectangle (`roundness`
  16), `A{text}` diamond, `A((text))` ellipse, `A([text])` pill, `A[[text]]` predefined process,
  `A[(text)]` cylinder, `A{{text}}` hexagon, `A[/text/]` parallelogram, `A[/text\]` trapezoid (a
  bare id: a rectangle showing the id); quoted text, `<br>` as a line break, `#quot;` and the other
  codes; edges `-->` arrow, `---` line, `-.->` and `-.-` dotted, `==>` and `===` heavy, each also
  longer and with `<` for an arrow at the start; labels `-->|text|` or `-- text -->` (`-. text .->`,
  `== text ==>`); chains `A --> B --> C`; `&` lists (an edge from each to each); `subgraph id`,
  `subgraph id [title]`, `subgraph "title"` … `end`, nested up to 8, with `direction` inside. Each
  node is a `flowNode` shape sized to its text and each edge an elbow connector, laid out as
  `diagram.add` lays out; each subgraph is laid out as a block of its own inside a frame with its
  title (32 units around), so a frame overlaps no other frame or node; a node belongs to the
  innermost subgraph it is first named in. Styling is left out and counted: `style`, `classDef`,
  `class` and `linkStyle` lines and a `:::name` class after a node. Refused with `line N:` and what
  was not understood: any other diagram type (`sequenceDiagram`, `classDiagram`, …), `click`,
  `@{…}` shapes, `>text]`, `[\text\]`, `[\text/]`, `(((text)))`, `--o` and
  `--x` ends, `~~~`, an edge to a subgraph, a node and a subgraph with one id, `end` outside a
  subgraph, a subgraph without `end`. At most 100000 characters, 500 nodes and 1000 edges; a refused
  text changes nothing. It answers `created`, `area` and `ignored` (how many lines had styling that
  was left out; 0 for an outline), and for an outline `root`, `nodes` and
  `branches` (in the outline's order), for a flowchart `nodes` (each Mermaid id's element), `edges`
  and `frames` (each subgraph's frame). `diagram.getPreview {format, text}` answers what the import
  would make (`svg` drawn by the engine, `area`, `width`, `height`, `nodes`, `edges`, `frames`,
  `ignored`)
  without writing anything, or the same refusal.

## Text writing format

kition-sdk `docs/platform/data-model.md` (section 9.3) plans a Mermaid-like format that the kit compiles
into document operations. The engine has none yet, so a model writes through the commands above.

## Defaults

What a new, empty document starts with:

- File name `Untitled board.kboard`, size 1920 × 1080 (`kit.json` `creates`).

What `board_inspect` reports for a new document made at that size (generated from the engine; lists shortened to 20 entries):

```json
{
  "area": {
    "height": 1080,
    "unit": 1,
    "width": 1920,
    "x": 0,
    "y": 0
  },
  "assets": [],
  "canRedo": false,
  "canUndo": false,
  "elements": 0,
  "page": "01a1a5c9-71b4-77ea-9045-89f42e550af6",
  "pages": [
    {
      "elements": 0,
      "id": "01a1a5c9-71b4-77ea-9045-89f42e550af6",
      "name": "Page 1"
    }
  ],
  "title": "Untitled board"
}
```

## Themes, layouts and other named values

Parameters that take one of a fixed list of names (themes, layouts, presets, styles, kinds, modes,
units and similar), from the command schemas. A parameter not listed here takes free values; its
schema says which.

| Parameter | Values | Used by |
| --- | --- | --- |
| `align` | `left`, `center`, `right` | `element.add`, `element.style` |
| `connectorKind` | `straight`, `elbow`, `curved` | `element.add`, `element.style`, `connector.add`, `connector.getRoute` |
| `dashStyle` | `solid`, `dashed`, `dotted` | `element.add`, `element.style`, `stroke.add` |
| `direction` | `both`, `right`, `left`, `down` | `mindmap.setDirection` |
| `fillStyle` | `none`, `solid`, `semi`, `pattern` | `element.add`, `element.style` |
| `fontFamily` | `sans`, `serif`, `mono` | `element.add`, `element.style` |
| `format` | `png`, `svg`, `pdf` | `file.export` |
| `horizontal` | `left`, `center`, `right` | `layout.align` |
| `kind` | `note`, `table`, `board`, `file`, `link` | `card.add`, `card.setTarget` |
| `kind` | `shape`, `text`, `frame`, `stroke` | `element.add` |
| `kind` | `shape`, `text`, `stroke`, `connector`, `image`, `card`, `frame` | `element.getStyle` |
| `shapeStyle` | `default`, `sticky`, `mindNode`, `flowNode`, `imagePlaceholder` | `element.add`, `element.getStyle` |
| `shapeKind` | `rectangle`, `ellipse`, `triangle`, `diamond`, `hexagon`, `pill`, `parallelogram`, `star`, `cloud`, `heart`, `xBox`, `checkBox`, `check`, `arrowLeft`, `arrowRight`, `arrowUp`, `arrowDown`, `line`, `pentagon`, `octagon`, `trapezoid`, `rightTriangle`, `cross`, `chevron`, `arrowLeftRight`, `arrowUpDown`, `callout`, `braceLeft`, `braceRight`, `document`, `multiDocument`, `predefinedProcess`, `cylinder`, `manualInput`, `manualOperation`, `delay`, `display`, `offPage`, `storedData`, `internalStorage`, `summingJunction`, `orJunction`, `note`, `actor` | `element.add`, `diagram.add` |
| `strokeSize` | `small`, `medium`, `large`, `extraLarge` | `element.add`, `element.style`, `stroke.add` |
| `template` | `mindmap`, `flowchart`, `roadmap`, `kanban`, `retrospective`, `storyboard` | `template.insert` |
| `textFormat` | `plain`, `markdown` | `element.add` |
| `units` | `scalar`, `utf16` | `text.mark` |
| `vertical` | `top`, `center`, `bottom` | `layout.align` |

## Examples

### Example 1: add a step to a flow chart

`board_query {"path": "plan.kboard", "follow": "pages.0.elements", "fields": ["kind", "text", "position", "parent"]}`
lists the frame `Sprint` (`01a18a90-…e169c1`, at 0,0, 640 × 320) holding flow nodes `Plan` and
`Build` (`01a18a90-…11c5e1`, at 420,120), joined by a connector. Add `Ship` to the frame:

```json
{"tool": "board_run", "arguments": {"path": "plan.kboard", "steps": [
  {"command": "element.add", "params": {"elements": [{"kind": "shape", "shapeStyle": "flowNode",
    "parent": "01a18a90-f63d-74f3-bebb-52aee9e169c1", "position": [780, 120], "size": [160, 80], "text": "Ship"}]}}
]}}
{"tool": "board_check", "arguments": {"path": "plan.kboard"}}
```

It answers `{"created": ["01a18a95-a876-…"]}`, and the check warns that `Ship` has no connector and
reaches outside `Sprint`, with fixes. Run them with the new id:

```json
{"tool": "board_run", "arguments": {"path": "plan.kboard", "steps": [
  {"command": "connector.add", "params": {"from": {"element": "01a18a90-f63e-7428-86a6-6e459211c5e1", "anchor": [1, 0.5]},
    "to": {"element": "01a18a95-a876-7716-b136-47cc59a663c6", "anchor": [0, 0.5]}}},
  {"command": "frame.fit", "params": {"id": "01a18a90-f63d-74f3-bebb-52aee9e169c1"}}
]}}
{"tool": "board_check", "arguments": {"path": "plan.kboard"}}
```

The check now finds nothing wrong.

### Example 2: a mind map on a new board

```json
{"tool": "board_create", "arguments": {"path": "ideas.kboard"}}
{"tool": "board_run", "arguments": {"path": "ideas.kboard", "steps": [
  {"command": "element.add", "params": {"elements": [{"kind": "shape", "shapeStyle": "mindNode", "position": [0, 0], "text": "Launch"}]}}
]}}
```

It answers the root's id. Branch from it and lay the map out:

```json
{"tool": "board_run", "arguments": {"path": "ideas.kboard", "steps": [
  {"command": "mindmap.addChild", "params": {"node": "01a18a95-f2c9-72e1-ba55-52cd7449e7eb", "text": "Audience"}},
  {"command": "mindmap.addChild", "params": {"node": "01a18a95-f2c9-72e1-ba55-52cd7449e7eb", "text": "Channels"}},
  {"command": "layout.mindmap", "params": {"root": "01a18a95-f2c9-72e1-ba55-52cd7449e7eb"}}
]}}
{"tool": "board_check", "arguments": {"path": "ideas.kboard"}}
```

Each `mindmap.addChild` answers the new node (`node`) and its connector (`created`); the check finds
nothing wrong. To put "Channels" under "Audience" instead, as its first child:

```json
{"tool": "board_run", "arguments": {"path": "ideas.kboard", "steps": [
  {"command": "mindmap.move", "params": {"node": "01a18a95-f2c9-72e1-ba55-5c0e0d3f6a10", "parent": "01a18a95-f2c9-72e1-ba55-5b1c2d3e4f50", "index": 0}}
]}}
```

### Example 3: a flow chart without coordinates

```json
{"tool": "board_run", "arguments": {"path": "release.kboard", "steps": [
  {"command": "diagram.add", "params": {
    "nodes": [
      {"key": "start", "text": "Start", "shapeKind": "pill"},
      {"key": "build", "text": "Build it"},
      {"key": "test", "text": "Do the tests pass?", "shapeKind": "diamond"},
      {"key": "fix", "text": "Fix the bugs"},
      {"key": "ship", "text": "Release", "shapeKind": "pill"}],
    "edges": [
      {"from": "start", "to": "build"}, {"from": "build", "to": "test"},
      {"from": "test", "to": "ship", "text": "yes"}, {"from": "test", "to": "fix", "text": "no"},
      {"from": "fix", "to": "test"}]}}
]}}
```

It answers `{"nodes": {"start": "<id>", …}, "edges": […], "created": […], "area": {"x", "y", "width", "height"}}`,
and the check finds nothing wrong. After moving shapes around by hand, lay them out again with the
ids `nodes` gave:

```json
{"tool": "board_run", "arguments": {"path": "release.kboard", "steps": [
  {"command": "layout.apply", "params": {"ids": ["<nodes.start>", "<nodes.build>", "<nodes.test>", "<nodes.fix>", "<nodes.ship>"]}}
]}}
```

### Example 4: a diagram from a Mermaid flowchart

```json
{"tool": "board_run", "arguments": {"path": "plan.kboard", "steps": [
  {"command": "diagram.import", "params": {"format": "mermaid",
    "text": "flowchart LR\n  subgraph web [Web app]\n    ui[Screens] --> client[API client]\n  end\n  client -->|REST| api[API] --> db[(Database)]"}}
]}}
```

It answers `{"format": "mermaid", "nodes": {"ui": "<id>", …}, "edges": […], "frames": {"web":
"<id>"}, "created": […], "area": {"x", "y", "width", "height"}}`. The same call with `"format": "outline"` and
`"text": "# Plan\n- Research\n  - Interviews\n- Build"` makes a mind map and answers `root`, `nodes`
and `branches`.

## Workflow

1. `board_inspect`, then `board_query {follow: "pages.0.elements"}` to get ids and positions.
2. `board_commands` with keywords; use only command ids it returned.
3. `board_run` a few steps; take new ids from the answer. For a new diagram, `diagram.add` first
   (no coordinates), or `diagram.import` when the diagram is already an outline or a Mermaid
   flowchart; edit an existing one with the other commands; never add back what the person
   deleted.
4. `board_check` after drawing. On `board.overlap`, `board.connector-crosses-node` or
   `board.overlapping-label`, run `layout.apply` on the diagram's elements (or without `ids` for the
   page's connected boxes) and check again. Most other diagnostics carry a `fix` (`connector.add`,
   `frame.fit`, …): run it with the ids it names.

## Pitfalls

- A step that fails stops the call and the kit undoes the steps before it, so the board is as it was
  before the call and nothing is saved. Read `error.index` for the failing step, fix it, and send the
  whole run again.
- An element placed partly outside its frame is reported (`board.outside-frame`); run
  `frame.fit {id}` on the frame, or move the element.
- A flow node with no connector is reported (`board.disconnected-node`).
- Elements that overlap, and connectors that cross a node, are reported: `layout.apply` lays them out
  again. Placing shapes by hand, leave space between them (shapes are 160 × 100 by default) and use
  `anchor` (`[x, y]` on the box, each 0 to 1) to choose the side a connector leaves from.
