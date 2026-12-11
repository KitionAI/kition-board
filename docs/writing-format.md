# Board writing format

How a model writes Kition Board documents: the tools it calls, how it names what it changes, the
values commands take, and the diagrams the kit lays out itself. The model-facing version is
[agent/guide.md](../agent/guide.md): its start section, its tables of commands and values, and its
examples, every one of which a test runs as written (`bindings/headless/tests/one_way.rs`). This
page adds what is too long for the guide.

## What a model writes

A model never writes the file bytes. It calls the kit's agent tools (prefix `board`): it reads with
`board_inspect` (the pages, with their ids) and `board_query` (elements with their `frame`, text
and style), writes with `board_run` (steps of one engine command each, `{command, params, as?}`),
and checks with `board_check`. One way per thing:

- **Ids.** An element is `shape:<id>`, a page `page:<id>` (a new board's first page is
  `page:first`), a comment thread `thread:<id>` and a comment `comment:<id>`, in every read,
  parameter and answer. A command that makes an object answers its `{id}`, or `{ids}` in the order
  given when it makes several; a later step of the same run uses it as `"$name"` after `as`.
- **Where.** A command that works on a page takes `page`; one on elements takes `id` or `ids`.
  A run's `target`, a step's `at.part` and `on` are refused.
- **A box** is one `frame {x, y, width, height, rotation?}` in board units (px), stored, read and
  written alike; a text leaves out `width` and `height` to size itself. **A point** is `[x, y]`.
- **One command per change.** Make with `element.add` (shapes, texts, frames, strokes),
  `connector.add`, `image.insert`, `card.add`, `arrange.group`; move, size and turn with
  `element.transform`; put into frames and groups with `element.reparent`; restack with
  `arrange.*`; change the look with `element.style`, the text with `element.setText`, a
  connector's label with `connector.setLabel`, a mind map with `mindmap.*`; delete and copy with
  `edit.delete` and `edit.duplicate`. The editor's own commands (`element.move`, `frame.add`,
  `edit.paste`, …) are refused to an agent, each naming the one it uses instead (`kit.json`
  `agent.editorOnly`).

## Whole diagrams

- **A whole diagram without coordinates:** `diagram.add {page, nodes, edges?, direction?, at?}`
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
- **A diagram from text:** `diagram.import {page, format, text, at?}` reads the text in the engine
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

## Themes, layouts and other named values

Parameters that take one of a fixed list of names (themes, layouts, presets, styles, kinds, modes,
units and similar), from the command schemas. A parameter not listed here takes free values; its
schema says which.

| Parameter | Values | Used by |
| --- | --- | --- |
| `align` | `left`, `center`, `right` | `element.add`, `element.style` |
| `connectorKind` | `straight`, `elbow`, `curved` | `element.add`, `element.style`, `connector.add {style}`, `connector.getRoute` |
| `dashStyle` | `solid`, `dashed`, `dotted` | `element.add`, `element.style` |
| `direction` | `both`, `right`, `left`, `down` | `mindmap.setDirection` |
| `fillStyle` | `none`, `solid`, `semi`, `pattern` | `element.add`, `element.style` |
| `fontFamily` | `sans`, `serif`, `mono` | `element.add`, `element.style` |
| `format` | `png`, `svg`, `pdf` | `file.export` |
| `edge` | `left`, `center`, `right`, `top`, `middle`, `bottom` | `arrange.align` |
| `kind` | `note`, `table`, `board`, `file`, `link` | `card.add`, `card.setTarget` |
| `kind` | `shape`, `text`, `frame`, `stroke` | `element.add` |
| `shapeStyle` | `default`, `sticky`, `mindNode`, `flowNode`, `imagePlaceholder` | `element.add`, `element.set` |
| `shapeKind` | `rectangle`, `ellipse`, `triangle`, `diamond`, `hexagon`, `pill`, `parallelogram`, `star`, `cloud`, `heart`, `xBox`, `checkBox`, `check`, `arrowLeft`, `arrowRight`, `arrowUp`, `arrowDown`, `line`, `pentagon`, `octagon`, `trapezoid`, `rightTriangle`, `cross`, `chevron`, `arrowLeftRight`, `arrowUpDown`, `callout`, `braceLeft`, `braceRight`, `document`, `multiDocument`, `predefinedProcess`, `cylinder`, `manualInput`, `manualOperation`, `delay`, `display`, `offPage`, `storedData`, `internalStorage`, `summingJunction`, `orJunction`, `note`, `actor` | `element.add`, `diagram.add` |
| `strokeSize` | `small`, `medium`, `large`, `extraLarge` | `element.add`, `element.style` |
| `template` | `mindmap`, `flowchart`, `roadmap`, `kanban`, `retrospective`, `storyboard` | `template.insert` |
| `textFormat` | `plain`, `markdown` | `element.add` |

