//! The command table (design note 5.1): id, title, menu, shortcut, whether it changes the board,
//! and the parameters as a DeepSeek Harness `ParameterSchemaSpec` (requirements E7, A5). Commands
//! with a schema are offered to agents; editor-only commands have none.

use kition_kit::KitCommand;
use serde_json::{Value, json};

use crate::fields::{
    ARROWHEADS, COLOR_TOKENS, CONNECTOR_KINDS, DASH_STYLES, FILL_STYLES, FONT_FAMILIES, MIND_MAP_DIRECTIONS, SHAPE_KINDS, SHAPE_STYLES, STROKE_SIZES,
    TEXT_ALIGNS,
};

/// The bounds of `shape.previews`'s `size` (a picture's width in pixels) and its default.
pub const PREVIEW_SIZES: (f64, f64) = (8.0, 128.0);
pub const PREVIEW_SIZE: f64 = 28.0;

/// One command of the table.
pub struct Spec {
    pub id: &'static str,
    pub title: &'static str,
    pub menu: Option<&'static [&'static str]>,
    pub shortcut: Option<&'static str>,
    pub mutates: bool,
    /// Offered to agents (it has a parameter schema).
    pub agent: bool,
    /// Reads workspace files through the host (`kition-board`'s SANDBOXED list).
    pub reads_files: bool,
}

const fn spec(id: &'static str, title: &'static str, menu: Option<&'static [&'static str]>) -> Spec {
    Spec { id, title, menu, shortcut: None, mutates: true, agent: true, reads_files: false }
}

const EDIT: Option<&'static [&'static str]> = Some(&["Edit"]);
const INSERT: Option<&'static [&'static str]> = Some(&["Insert"]);
const ARRANGE: Option<&'static [&'static str]> = Some(&["Arrange"]);
const ALIGN: Option<&'static [&'static str]> = Some(&["Arrange", "Align"]);
const PAGE: Option<&'static [&'static str]> = Some(&["Page"]);

/// Every command, in menu order.
pub const COMMANDS: &[Spec] = &[
    Spec { shortcut: Some("Cmd+Z"), ..spec("edit.undo", "Undo", EDIT) },
    Spec { shortcut: Some("Cmd+Shift+Z"), ..spec("edit.redo", "Redo", EDIT) },
    Spec { shortcut: Some("Cmd+D"), ..spec("element.duplicate", "Duplicate", EDIT) },
    Spec { shortcut: Some("Delete"), ..spec("element.delete", "Delete", EDIT) },
    Spec { mutates: false, ..spec("edit.copy", "Copy", None) },
    spec("edit.paste", "Paste", None),
    spec("element.add", "Create elements", None),
    spec("element.set", "Update an element", None),
    spec("element.move", "Move", None),
    spec("element.resize", "Resize", None),
    spec("element.rotate", "Rotate", ARRANGE),
    spec("element.style", "Style", None),
    Spec { mutates: false, ..spec("element.getStyle", "Read style", None) },
    Spec { mutates: false, ..spec("shape.previews", "Shape library", None) },
    spec("element.setText", "Edit text", None),
    spec("text.mark", "Format text", None),
    spec("frame.add", "Frame", INSERT),
    spec("stroke.add", "Draw a stroke", None),
    spec("connector.add", "Connector", INSERT),
    spec("template.insert", "Template", None),
    Spec { reads_files: true, ..spec("card.add", "Card", INSERT) },
    spec("image.insert", "Picture", INSERT),
    spec("connector.bind", "Attach connector end", None),
    spec("connector.setLabel", "Connector label", None),
    spec("connector.setWaypoints", "Connector bends", None),
    Spec { mutates: false, ..spec("connector.getRoute", "Connector route", None) },
    Spec { reads_files: true, ..spec("card.setTarget", "Change card target", None) },
    spec("image.setAlt", "Alternative text", None),
    spec("frame.fit", "Fit frame to content", ARRANGE),
    Spec { shortcut: Some("Cmd+G"), ..spec("arrange.group", "Group", ARRANGE) },
    Spec { shortcut: Some("Cmd+Shift+G"), ..spec("arrange.ungroup", "Ungroup", ARRANGE) },
    spec("element.reorder", "Order", ARRANGE),
    spec("element.lock", "Lock", ARRANGE),
    spec("layout.align", "Align", ALIGN),
    spec("layout.distribute", "Distribute", ALIGN),
    spec("layout.stack", "Stack", ALIGN),
    spec("layout.apply", "Tidy up", ARRANGE),
    spec("diagram.add", "Diagram", None),
    spec("diagram.import", "Diagram from text", None),
    Spec { mutates: false, ..spec("diagram.getPreview", "Diagram from text preview", None) },
    spec("layout.mindmap", "Lay out mind map", None),
    spec("mindmap.addChild", "Add branch", None),
    spec("mindmap.addSibling", "Add sibling", None),
    spec("mindmap.collapse", "Collapse branch", None),
    spec("mindmap.setDirection", "Mind map direction", None),
    spec("mindmap.move", "Move mind-map node", None),
    spec("page.add", "New page", PAGE),
    spec("page.rename", "Rename page", PAGE),
    spec("page.duplicate", "Duplicate page", PAGE),
    spec("page.delete", "Delete page", PAGE),
    spec("page.move", "Move page", PAGE),
    Spec { mutates: false, ..spec("page.activate", "Show page", None) },
    Spec { mutates: false, ..spec("file.export", "Export", None) },
    Spec { mutates: false, ..spec("file.print", "Print", None) },
    Spec { mutates: false, ..spec("file.inspect", "Inspect", None) },
    Spec { mutates: false, ..spec("file.properties", "Properties", None) },
    Spec { mutates: false, ..spec("file.render", "Preview a view", None) },
    spec("link.retarget", "Retarget links", None),
    Spec { mutates: false, ..spec("comment.list", "List comment threads", None) },
    spec("comment.add", "Add a comment", None),
    spec("comment.reply", "Reply to a comment", None),
    spec("comment.edit", "Edit a comment", None),
    spec("comment.resolve", "Resolve a comment thread", None),
    spec("comment.move", "Move a comment thread", None),
    spec("comment.delete", "Delete a comment", None),
];

/// The command `id`.
pub fn find(id: &str) -> Option<&'static Spec> {
    COMMANDS.iter().find(|spec| spec.id == id)
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn required(mut node: Value) -> Value {
    if let Some(object) = node.as_object_mut() {
        object.insert("required".into(), json!(true));
    }
    node
}

fn choice(values: &[&str], description: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": description })
}

fn ids(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

fn number(minimum: f64, maximum: f64, description: &str) -> Value {
    json!({"type":"number", "minimum":minimum, "maximum":maximum, "description":description})
}

/// A number in a unit: `px` (board units), `deg` (clockwise on the screen) or `ratio` (0 to 1).
fn measure(minimum: f64, maximum: f64, unit: &str, description: &str) -> Value {
    json!({"type":"number", "unit":unit, "minimum":minimum, "maximum":maximum, "description":description})
}

/// A position and size `{ x, y, width, height }` in board units (`params::frame`).
fn frame_value(description: &str) -> Value {
    let coordinate = || required(measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "In board units"));
    let side = || required(measure(0.0, crate::params::MAX_DIMENSION, "px", "In board units"));
    json!({ "type": "object", "additionalProperties": false, "description": description, "properties": {
        "x": coordinate(), "y": coordinate(), "width": side(), "height": side(),
    } })
}

/// A rectangle a read answers `{ x, y, width, height }`, in board units.
fn area_output(description: &str) -> Value {
    let member = || json!({ "type": "number", "unit": "px", "required": true });
    json!({ "type": "object", "required": true, "additionalProperties": false, "description": description, "properties": {
        "x": member(), "y": member(), "width": member(), "height": member(),
    } })
}

/// A point the engine reads with `params::point`: `[x, y]` or `{ "x", "y" }` (a size, `[width, height]`
/// or `{ "width", "height" }`, when the description starts with `[width, height]`), in board units.
fn pair(description: &str) -> Value {
    let (a, b) = if description.starts_with("[width, height]") { ("width", "height") } else { ("x", "y") };
    let (min, max) = if a == "width" { (0.0, crate::params::MAX_DIMENSION) } else { (-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE) };
    bounded_pair(a, b, min, max, description)
}

fn bounded_pair(a: &str, b: &str, min: f64, max: f64, description: &str) -> Value {
    let item = measure(min, max, "px", "One component");
    json!({
        "oneOf": [
            { "type": "array", "items": item },
            { "type": "object", "additionalProperties": false, "properties": { a: required(item.clone()), b: required(item.clone()) } },
        ],
        "description": description,
    })
}

fn points(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "array", "items": measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "Coordinate") }, "description": description })
}

fn page() -> Value {
    text("The page's id; the shown page when absent")
}

/// A range of page numbers (KitCommon CM-F2 `pages`).
fn pages(description: &str) -> Value {
    text(description)
}

/// A colour field: the shared `kdm.Color`, a named colour or an RGB colour.
fn color(description: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": format!("{description}: {{ \"preset\": <name> }} with a name of {}, or {{ \"rgb\": \"#RRGGBB\" }}", COLOR_TOKENS.join(", ")),
        "properties": {
            "preset": choice(COLOR_TOKENS, "A named colour, which the theme restyles"),
            "rgb": text("#RRGGBB, never restyled"),
        },
    })
}

fn style_properties() -> Value {
    json!({
        "strokeColor": color("Line or text colour"),
        "fillColor": color("Fill colour"),
        "fillStyle": choice(FILL_STYLES, "How the shape is filled"),
        "dashStyle": choice(DASH_STYLES, "Line dashes"),
        "strokeSize": choice(STROKE_SIZES, "Line weight"),
        "opacity": measure(0.0, 1.0, "ratio", "0 to 1"),
        "roundness": measure(0.0, crate::params::MAX_DIMENSION, "px", "Corner radius in board units"),
        "fontSize": measure(1.0, 1000.0, "px", "Text size in board units"),
        "fontFamily": choice(FONT_FAMILIES, "Typeface"),
        "align": choice(TEXT_ALIGNS, "Text alignment"),
        "connectorKind": choice(CONNECTOR_KINDS, "Connector route"),
        "startArrowhead": choice(ARROWHEADS, "Arrowhead at the start"),
        "endArrowhead": choice(ARROWHEADS, "Arrowhead at the end"),
    })
}

/// The style fields a connector takes (`connectors::create` refuses the others).
fn connector_style() -> Value {
    let all = style_properties();
    let properties: serde_json::Map<String, Value> =
        ["strokeColor", "strokeSize", "dashStyle", "opacity", "connectorKind", "startArrowhead", "endArrowhead"]
            .into_iter()
            .filter_map(|field| Some((field.to_owned(), all.get(field)?.clone())))
            .collect();
    json!({ "type": "object", "additionalProperties": false, "description": "The connector's style", "properties": properties })
}

fn end(description: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": format!("{description}: {{ element, anchor? }} to attach to an element (anchor [0..1, 0..1] on its box, the nearest edge when absent), or {{ point: [x, y] }}"),
        "properties": {
            "element": text("The element to attach to"),
            "anchor": pair("[x, y] on the element's box, clamped to 0 to 1"),
            "point": pair("A free end at [x, y]"),
        },
    })
}

/// A pasted connector end: `binding.target` names an element (of the payload or of the board).
fn end_binding() -> Value {
    json!({ "type": "object", "additionalProperties": true, "properties": {
        "binding": { "type": "object", "additionalProperties": true, "properties": { "target": text("The element the end is bound to") } },
    } })
}

fn element_spec() -> Value {
    let mut properties = json!({
        "kind": required(choice(&["shape", "text", "frame", "stroke"], "What to make (connectors, pictures, cards and groups have their own commands)")),
        "position": pair("[x, y] of the top-left corner, in board units (shape, text, frame)"),
        "size": pair("[width, height] (shape 160 × 100 and frame 640 × 400 by default; text sizes itself)"),
        "text": text("The label, text or frame title"),
        "points": points("A stroke's points, at least two"),
        "rotation": measure(-3600.0, 3600.0, "deg", "Clockwise about the centre"),
        "parent": text("A frame or group to put it in"),
        "key": text("An authoring id, unique on the page"),
        "shapeKind": choice(SHAPE_KINDS, "The shape (rectangle by default); a line runs along its box's longer side (rotation turns it)"),
        "shapeStyle": choice(SHAPE_STYLES, "The shape's role"),
        "textFormat": choice(&["plain", "markdown"], "How the text is written"),
    });
    if let (Some(target), Some(style)) = (properties.as_object_mut(), style_properties().as_object()) {
        for (key, value) in style {
            target.insert(key.clone(), value.clone());
        }
    }
    json!({ "type": "object", "additionalProperties": false, "properties": properties })
}

fn update_properties() -> Value {
    let mut properties = style_properties();
    if let Some(object) = properties.as_object_mut() {
        object.insert("position".into(), pair("[x, y] in board units"));
        object.insert("size".into(), pair("[width, height] in board units"));
        object.insert("rotation".into(), measure(-3600.0, 3600.0, "deg", "Clockwise about the centre"));
        object.insert("labelPosition".into(), measure(0.0, 1.0, "ratio", "Where along the route"));
        object.insert("points".into(), points("Stroke points"));
        object.insert("parent".into(), text("A frame or group UUID"));
        for schema in object.values_mut() {
            *schema = json!({"oneOf":[schema.clone(), {"type":"null"}]});
        }
    }
    properties
}

/// A comment anchor (`crate::comments::anchor`): elements on one page, or a page and a point.
fn comment_anchor() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": "Where the thread is: { ids, point? } on elements (the pin follows the first one when it moves), or { page, point } on a page",
        "properties": {
            "ids": ids("The elements the thread is on, all on one page"),
            "page": text("The page: the elements' page when ids are given, else the page the point is on"),
            "point": pair("[x, y] in board units: from the first element's top-left corner, else on the page; the element's top-right corner when absent"),
            "label": text("A short name of the place, shown with the thread"),
        },
    })
}

/// The thread a comment command acts on.
fn thread_id() -> Value {
    required(text("The thread's id, as comment.list answers it"))
}

/// The author of a new or changed comment: the caller (the page's own person names themselves).
fn comment_author() -> Value {
    text("The principal writing it: the caller (by default)")
}

/// The `ParameterSchemaSpec` of command `id` (`None` for editor-only commands).
pub fn schema(id: &str) -> Option<Value> {
    let schema = match id {
        // Whose step (KitModel M12a, engine rule E14a): by default the scope of whoever runs it.
        "edit.undo" => {
            json!({ "scope": choice(&["person", "agent"], "Whose last step to undo: the person's or the agent's. By default the scope of whoever runs it (an agent undoes only its own steps)") })
        }
        "edit.redo" => {
            json!({ "scope": choice(&["person", "agent"], "Whose last undone step to redo: the person's or the agent's. By default the scope of whoever runs it") })
        }
        "element.add" => json!({
            "page": page(),
            "elements": required(json!({ "type": "array", "items": element_spec(), "description": "The elements to make, back to front" })),
        }),
        "element.set" => json!({
            "id": required(text("The element")),
            "set": required(json!({ "type": "object", "additionalProperties": true, "properties": update_properties(), "description": "Fields to set: position [x, y], size [width, height], rotation, parent, key, points, shapeKind, shapeStyle, style fields, labelPosition, mind-map fields; null clears an optional field" })),
        }),
        "element.delete" => json!({ "ids": required(ids("The elements; what is inside frames and groups goes with them")) }),
        "element.move" => json!({
            "ids": required(ids("The elements; what is inside them moves along")),
            "delta": pair("[dx, dy] to move by"),
            "to": pair("[x, y] for the selection's top-left corner (instead of delta)"),
            "reparent": { "type": "boolean", "description": "Each moved element takes the frame its centre lands in (and leaves a frame it is moved out of)" },
        }),
        "element.resize" => json!({
            "id": text("The element (or ids)"),
            "ids": ids("Elements to scale together (instead of id)"),
            "frame": required(frame_value("The new position and size: the element's unrotated box, or the area the selection covers with ids")),
        }),
        "element.rotate" => json!({
            "ids": required(ids("The elements")),
            "angle": required(measure(-3600.0, 3600.0, "deg", "How far to turn, clockwise")),
            "about": choice(&["each", "selection"], "Each about its own centre (default) or all about the selection's centre"),
        }),
        "element.style" => json!({
            "ids": required(ids("The elements; each takes the fields its kind uses")),
            "style": required(json!({ "type": "object", "additionalProperties": false, "properties": style_properties() })),
        }),
        "element.getStyle" => json!({
            "ids": ids("The elements (instead of kind)"),
            "kind": choice(&["shape", "text", "stroke", "connector", "image", "card", "frame"], "A new element's kind, for its defaults (instead of ids)"),
            "shapeStyle": choice(SHAPE_STYLES, "The new shape's role"),
        }),
        "shape.previews" => json!({
            "size": number(PREVIEW_SIZES.0, PREVIEW_SIZES.1, "Each picture's width in pixels, 8 to 128 (28 by default); its height is three quarters of it"),
        }),
        "element.setText" => json!({
            "id": required(text("A shape, text, connector, card or frame")),
            "text": required(text("The whole new text")),
            "baseText": text("The label visible before this typing, when the editor may have received a newer label"),
        }),
        "text.mark" => json!({
            "id": required(text("The element")),
            "range": required(json!({ "type": "array", "items": { "type": "integer", "minimum": 0 }, "description": "[start, end) in characters" })),
            "mark": required(choice(&["bold", "italic", "link"], "The mark")),
            "value": json!({ "type": "json", "description": "true (bold, italic), { href } (link), or null to remove" }),
            "units": choice(&["scalar", "utf16"], "How range counts: characters (default) or UTF-16 code units"),
        }),
        "element.duplicate" => json!({ "ids": required(ids("The elements")), "offset": pair("[dx, dy] of the copies (24, 24 by default)") }),
        "edit.paste" => json!({
            "page": page(),
            "payload": required(json!({ "type": "object", "additionalProperties": true, "description": "A edit.copy payload (application/x-kition-board+json)", "properties": {
                "elements": { "type": "array", "description": "The copied elements", "items": { "type": "object", "additionalProperties": true, "properties": {
                    "ref": text("The copied element's id"),
                    "start": end_binding(),
                    "end": end_binding(),
                } } },
            } })),
            "at": pair("[x, y] for the copies' top-left corner"),
        }),
        "element.reorder" => json!({
            "ids": required(ids("The elements")),
            "placement": required(choice(&["front", "forward", "backward", "back"], "Where in the stacking order")),
        }),
        "element.lock" => json!({ "ids": required(ids("The elements")), "locked": required(json!({ "type": "boolean" })) }),
        "arrange.group" => json!({ "ids": required(ids("The elements to group")) }),
        "arrange.ungroup" => json!({ "groupIds": required(ids("The groups")) }),
        "frame.add" => json!({
            "page": page(),
            "frame": required(frame_value("The frame's position and size")),
            "text": text("The frame's title"),
            "children": ids("Elements to put in the frame"),
        }),
        "frame.fit" => {
            json!({ "id": required(text("The frame")), "padding": measure(0.0, 10000.0, "px", "Space around the content (32 by default)") })
        }
        "stroke.add" => json!({
            "page": page(),
            "points": required(points("The stroke's points, at least two")),
            "style": json!({ "type": "object", "additionalProperties": false, "properties": {
                "strokeColor": color("Ink colour"), "strokeSize": choice(STROKE_SIZES, "Line weight"), "dashStyle": choice(DASH_STYLES, "Solid (default), dashed or dotted"),
                "opacity": measure(0.0, 1.0, "ratio", "0 to 1") } }),
        }),
        "connector.add" => json!({
            "page": page(),
            "from": required(end("The start")),
            "to": required(end("The end")),
            "text": text("The label"),
            "connectorKind": choice(CONNECTOR_KINDS, "The route"),
            "startArrowhead": choice(ARROWHEADS, "Arrowhead at the start (none by default)"),
            "endArrowhead": choice(ARROWHEADS, "Arrowhead at the end (arrow by default)"),
            "waypoints": points("Bends in path order"),
            "key": text("An authoring id, unique on the page"),
            "style": connector_style(),
        }),
        "connector.bind" => json!({
            "id": required(text("The connector")),
            "terminal": required(choice(&["start", "end"], "Which end")),
            "to": required(end("Where the end goes")),
        }),
        "connector.setLabel" => json!({
            "id": required(text("The connector")),
            "text": required(text("The label; empty removes it")),
            "labelPosition": measure(0.0, 1.0, "ratio", "Where along the route, 0 to 1 (0.5 by default)"),
        }),
        "connector.setWaypoints" => {
            json!({ "id": required(text("The connector")), "waypoints": required(points("Bends in path order; empty for an automatic route")) })
        }
        "connector.getRoute" => json!({
            "connectors": required(json!({ "type": "array", "description": "The connectors to draw, at most 500: each a stored one (id) with what replaces its fields, or a new one between from and to", "items": { "type": "object", "additionalProperties": false, "properties": {
                "id": text("A connector to start from: its stored ends, fields and label, each replaced by what the entry gives (from or to alone moves that end, as connector.bind)"),
                "from": end("The start (required without id)"),
                "to": end("The end (required without id)"),
                "connectorKind": choice(CONNECTOR_KINDS, "The route"),
                "startArrowhead": choice(ARROWHEADS, "Arrowhead at the start"),
                "endArrowhead": choice(ARROWHEADS, "Arrowhead at the end"),
                "labelPosition": measure(0.0, 1.0, "ratio", "Where the label sits along the route, 0 to 1"),
                "waypoints": points("Bends in path order"),
                "text": text("The label"),
                "style": connector_style(),
            } } })),
            "move": json!({ "type": "object", "additionalProperties": false, "description": "Draw as if these elements (and what is inside them) were moved by delta, as element.move would move them", "properties": {
                "ids": required(ids("The elements taken as moved")),
                "delta": required(pair("[dx, dy] they are moved by")),
            } }),
        }),
        "card.add" | "card.setTarget" => {
            let mut properties = json!({
                "file": text("A workspace file, relative to the board's folder or rooted with /"),
                "url": text("An http, https or mailto address (instead of file)"),
                "kind": choice(&["note", "table", "board", "file", "link"], "The card's kind (from the file's extension when absent)"),
                "view": json!({ "type": "object", "additionalProperties": true, "description": "Where in the target: { heading: [...] }, { blockId }, { page }" }),
                "title": text("A link card's title"),
            });
            if let Some(object) = properties.as_object_mut() {
                if id == "card.add" {
                    object.insert("page".into(), page());
                    object.insert("position".into(), pair("[x, y]; right of the content when absent"));
                    object.insert("size".into(), pair("[width, height]; 320 × 200 by default"));
                    object.insert("text".into(), text("A caption under the card"));
                } else {
                    object.insert("id".into(), required(text("The card")));
                }
            }
            properties
        }
        "image.insert" => json!({
            "page": page(),
            "image": required(json!({ "type": "object", "additionalProperties": false, "description": "The picture's asset reference, as the host's asset store answered it (Kit UI protocol section 7k, asset.put); the board stores the reference, never the bytes", "properties": {
                "asset": required(text("kition-asset:<sha256>: the asset's address")),
                "mime": required(choice(&kition_board_kdm::asset::PICTURE_MIMES, "The picture's type")),
                "size": required(json!({ "type": "integer", "minimum": 0, "maximum": crate::cards::MAX_IMAGE_BYTES, "description": "The picture's size in bytes" })),
                "name": text("The picture's file name"),
                "pixelWidth": json!({ "type": "integer", "unit": "px", "minimum": 1, "description": "The picture's width in its own pixels (with pixelHeight)" }),
                "pixelHeight": json!({ "type": "integer", "unit": "px", "minimum": 1, "description": "The picture's height in its own pixels (with pixelWidth)" }),
            } })),
            "position": pair("[x, y]; right of the content when absent"),
            "size": pair("[width, height]; from the picture, at most 800 wide, when absent"),
            "alt": text("Alternative text"),
        }),
        "image.setAlt" => json!({ "id": required(text("The picture")), "alt": required(text("Alternative text; empty removes it")) }),
        "layout.align" => json!({
            "ids": required(ids("The elements")),
            "horizontal": choice(&["left", "center", "right"], "Line up the left edges, the centres or the right edges (with vertical, or alone)"),
            "vertical": choice(&["top", "center", "bottom"], "Line up the top edges, the centres or the bottom edges (with horizontal, or alone)"),
        }),
        "layout.distribute" => {
            json!({ "ids": required(ids("Three or more elements")), "axis": required(choice(&["horizontal", "vertical"], "Direction")) })
        }
        "layout.stack" => json!({
            "ids": required(ids("The elements")),
            "axis": required(choice(&["horizontal", "vertical"], "Direction")),
            "gap": measure(0.0, 10000.0, "px", "Space between (24 by default)"),
        }),
        "diagram.add" => json!({
            "page": page(),
            "nodes": required(json!({ "type": "array", "description": "The boxes, at most 500, laid out for you (no coordinates)", "items": { "type": "object", "additionalProperties": false, "properties": {
                "key": required(text("A name for the node, unique in this list; edges and the answer use it")),
                "text": text("Its label (the key by default)"),
                "shapeKind": choice(SHAPE_KINDS, "Its shape (rectangle by default; diamond for a decision, pill or ellipse for a start or an end)"),
            } } })),
            "edges": json!({ "type": "array", "description": "The connectors, at most 1000, each from one node's key to another's (the same key: a loop)", "items": { "type": "object", "additionalProperties": false, "properties": {
                "from": required(text("The key of the node it starts at")),
                "to": required(text("The key of the node it points to")),
                "text": text("Its label"),
            } } }),
            "direction": choice(crate::layered::DIRECTIONS, "Where the diagram grows: down (default), right, up or left"),
            "at": pair("[x, y] for the diagram's centre; right of the page's content when absent"),
        }),
        "diagram.import" => json!({
            "page": page(),
            "format": required(choice(crate::import::FORMATS, "outline: a Markdown outline (headings and nested list items) made into one mind map; mermaid: a Mermaid flowchart (graph or flowchart) made into a laid-out flow chart")),
            "text": required(text("The outline or the flowchart, at most 100000 characters; a line it does not understand is refused with its number")),
            "at": pair("[x, y] for the diagram's centre; right of the page's content when absent"),
        }),
        "diagram.getPreview" => json!({
            "format": required(choice(crate::import::FORMATS, "outline (a Markdown outline) or mermaid (a Mermaid flowchart), as diagram.import takes it")),
            "text": required(text("The text diagram.import would read")),
        }),
        "layout.apply" => json!({
            "ids": ids("The boxes to lay out with the connectors among them (a frame: what it holds); when absent, every box on the page joined to another by a connector"),
            "page": text("The page whose connected boxes to lay out, when ids is absent; the shown page by default"),
            "direction": choice(crate::layered::DIRECTIONS, "Where the diagram grows (the way most of its connectors go now, when absent)"),
        }),
        "template.insert" => json!({
            "page": page(),
            "template": required(choice(&["mindmap", "flowchart", "roadmap", "kanban", "retrospective", "storyboard"], "The starting structure")),
            "at": pair("[x, y] for the template's centre; right of the content when absent"),
        }),
        "edit.copy" => json!({
            "ids": required(ids("The elements to copy; the answer is a board clipboard payload for edit.paste")),
        }),
        "page.activate" => json!({
            "page": required(text("The id of the page to show (view state, not an undo step)")),
        }),
        "link.retarget" => json!({
            "from": required(text("The workspace path cards link to now, a file or a folder (KitLinks LK2)")),
            "to": required(text("The workspace path they link to instead; a folder's cards keep the rest of their path")),
        }),
        "file.export" => json!({
            "format": required(choice(&["png", "svg", "pdf"], "The file to write")),
            "pages": pages("The pages, by number from 1 in the board's order: \"2\", or a range such as \"1-3,5\" (one page for png and svg, any for pdf); the shown page when absent"),
            "frame": text("One frame and what is in it, instead of the whole page; it must be on the page exported"),
            "scale": { "type": "number", "minimum": 0.1, "maximum": 8.0, "default": 2.0, "description": "Formats: png. Pixels per board unit, 0.1 to 8 (2 by default)" },
            "background": {
                "oneOf": [
                    { "type": "object", "additionalProperties": false, "properties": { "rgb": required(text("#RRGGBB")) } },
                    { "type": "string", "enum": ["transparent"] },
                ],
                "default": { "rgb": "#FFFFFF" },
                "description": "Formats: png, svg. The colour behind the board, a colour object { \"rgb\": \"#RRGGBB\" }, or \"transparent\" (white by default; a PDF page is always white)",
            },
            "fit": { "type": "boolean", "default": false, "description": "Formats: png. A picture too large at its scale is drawn at the largest scale that fits instead of refused" },
        }),
        "file.print" => json!({
            "pages": pages("The pages, by number from 1 in the board's order: \"2\", or a range such as \"1-3,5\"; every page when absent"),
            "copies": { "type": "integer", "minimum": 1, "maximum": 99, "default": 1, "description": "How many times the pages are printed, 1 to 99" },
        }),
        "file.inspect" => json!({}),
        "file.properties" => json!({}),
        "file.render" => json!({
            "target": {
                "type": "object",
                "additionalProperties": false,
                "description": "The view to draw; without it the first page's document area. At most one of frame, objectId and area",
                "properties": {
                    "page": { "oneOf": [{ "type": "string" }, { "type": "integer", "minimum": 1 }], "description": "The page's id (or its number counted from 1, as diagnostics give it); the first page when absent" },
                    "frame": text("A frame's id: its box"),
                    "objectId": text("An element's id: its bounds with a margin of 16 units"),
                    "area": { "type": "array", "items": { "type": "number" }, "description": "[x0, y0, x1, y1] in board units on the page" },
                },
            },
            "scale": { "type": "number", "maximum": 4, "description": "Pixels per board unit, more than 0 and at most 4 (1 by default)" },
            "maxSize": { "type": "integer", "minimum": 16, "maximum": 8192, "description": "The longest side in pixels, 16 to 8192; the scale is brought down to fit" },
        }),
        "layout.mindmap" => json!({ "root": required(text("Any node of the mind map")) }),
        "mindmap.addChild" => json!({
            "node": required(text("The node to branch from")),
            "text": text("The new node's text"),
            "side": choice(&["left", "right"], "Which side of the root, for a map that grows both ways"),
        }),
        "mindmap.addSibling" => json!({ "node": required(text("A node other than the root")), "text": text("The new node's text") }),
        "mindmap.collapse" => json!({
            "node": required(text("A node with branches, not the root")),
            "collapsed": { "type": "boolean", "description": "Hide (true) or show (false) what is below; toggles when absent" },
        }),
        "mindmap.setDirection" => json!({
            "node": required(text("Any node of the mind map")),
            "direction": required(choice(MIND_MAP_DIRECTIONS, "Where the map grows")),
        }),
        "mindmap.move" => json!({
            "node": required(text("The node to move, with everything below it (not the root)")),
            "parent": required(text("Its new parent: a node of the same map, not the node or one below it")),
            "index": { "type": "integer", "minimum": 0, "description": "Its place among the new parent's other children, 0 first (last by default); at most their count" },
            "side": choice(&["left", "right"], "Which side of the root, when the new parent is the root of a map that grows both ways (the side its branch was on by default)"),
        }),
        "page.add" => {
            json!({
                "name": text("The name (Page N by default)"),
                "at": { "type": "integer", "minimum": 0, "description": "Position among the pages (last by default); at most the current page count" },
                "activate": { "type": "boolean", "description": "Make it the page being edited (false by default)" },
            })
        }
        "page.rename" => json!({ "page": required(text("The page")), "name": required(text("The new name")) }),
        "comment.list" => json!({
            "resolved": { "type": "boolean", "description": "Only resolved threads (true) or only open ones (false)" },
            "author": text("Only threads with a comment by this principal"),
            "page": text("Only threads shown on this page"),
        }),
        "comment.add" => json!({
            "anchor": required(comment_anchor()),
            "body": required(text("The comment's text")),
            "author": comment_author(),
            "name": text("The author's display name"),
            "created": text("When it was written, ISO 8601 UTC (now by default)"),
        }),
        "comment.reply" => json!({
            "id": thread_id(),
            "body": required(text("The reply's text")),
            "author": comment_author(),
            "name": text("The author's display name"),
            "created": text("When it was written, ISO 8601 UTC (now by default)"),
        }),
        "comment.edit" => json!({
            "id": thread_id(),
            "comment": required(text("The comment's id")),
            "body": required(text("The comment's new text")),
            "author": comment_author(),
        }),
        "comment.resolve" => json!({
            "id": thread_id(),
            "resolved": { "type": "boolean", "description": "false opens the thread again (true by default)" },
        }),
        "comment.move" => json!({ "id": thread_id(), "anchor": required(comment_anchor()) }),
        "comment.delete" => json!({ "id": thread_id(), "comment": text("The comment's id; the whole thread without it") }),
        "page.duplicate" => json!({ "page": required(text("The page")), "name": text("The copy's name") }),
        "page.delete" => json!({ "page": required(text("The page; the last page stays")) }),
        "page.move" => json!({
            "page": required(text("The page")),
            "to": { "type": "integer", "minimum": 0, "description": "The new position, less than the current page count" },
            "placement": choice(&["previous", "next"], "One step (instead of to)"),
        }),
        _ => return None,
    };
    Some(schema)
}

/// What each command does, for people and models choosing a command (the SDK's `check_commands`).
pub fn description(id: &str) -> &'static str {
    match id {
        "edit.undo" => {
            "Takes back the last step of one scope: the person's or the agent's (by default the caller's own), leaving the other scope's later steps in place."
        }
        "edit.redo" => {
            "Puts back the last undone step of one scope (by default the caller's own); a new edit in that scope clears what can be redone."
        }
        "element.duplicate" => {
            "Copies the elements (with what is inside frames and groups) on the same page, offset by 24 units unless offset says otherwise; answers the copies' ids."
        }
        "element.delete" => {
            "Removes the elements and everything inside frames and groups among them; connectors attached to them lose that end's binding."
        }
        "edit.copy" => {
            "Reads the elements into a board clipboard payload without changing the board; pass the payload to edit.paste to place copies on any page."
        }
        "edit.paste" => {
            "Places copies of a edit.copy payload on a page, at `at` or offset from the originals; answers the new elements' ids, and in `skipped` the pictures left out because this board does not store their bytes (copied on another board)."
        }
        "element.add" => {
            "Makes one or more elements (shapes, text, sticky notes, strokes, frames, connectors, cards) on a page in one step; use it to build content, element.set to change existing elements."
        }
        "element.set" => {
            "Sets fields of one existing element (position, size, rotation, parent, shape type and style, text placement, mind-map fields); null clears an optional field."
        }
        "element.move" => {
            "Moves the elements by delta or so the selection's top-left lands at `to`; with reparent each element joins the frame its centre lands in."
        }
        "element.resize" => "Gives one element, or several scaled together, a new frame { x, y, width, height } in board units.",
        "element.rotate" => "Rotates the elements by an angle in degrees clockwise, each about its own centre or all about the selection's centre.",
        "element.style" => {
            "Sets style fields (colours, fill, stroke, dash, font, size, alignment, opacity, roundness) on the elements; each element takes only the fields its kind uses."
        }
        "element.getStyle" => {
            "Reads the style fields the elements use, or a new element's defaults for a kind, without changing anything; null marks a field the elements differ on. Also answers the colour palette."
        }
        "shape.previews" => {
            "Answers the shape library without changing anything: the shapeKind values in their four groups (basic, flowchart, arrows, marks), each with a small SVG picture the engine draws of it."
        }
        "element.setText" => "Replaces the whole text of a shape, text element, connector label, card caption or frame title.",
        "text.mark" => "Applies or removes bold, italic or a link on a character range of one element's text.",
        "frame.add" => {
            "Makes a frame with a position, size and title and moves the named elements into it; answers its id; frames group content and export as one area."
        }
        "stroke.add" => "Draws a freehand stroke through at least two points, with optional ink colour, weight and opacity.",
        "connector.add" => {
            "Draws a connector between two ends, each attached to an element or at a free point, with route kind, arrowheads, label and bends; answers its id."
        }
        "template.insert" => {
            "Inserts a ready structure (mind map, flowchart, roadmap, kanban, retrospective, storyboard) centred at `at` or right of the content."
        }
        "card.add" => {
            "Places a card that links to a workspace file (note, table, board or any file) or a web address; the card shows the target's title and opens it."
        }
        "image.insert" => {
            "Places a picture the host keeps (PNG, JPEG, GIF, WebP, SVG) by its asset reference (kition-asset:<sha256>); the board stores the reference, never the bytes."
        }
        "connector.bind" => "Moves one end of an existing connector onto an element (at an anchor on its box) or to a free point.",
        "connector.setLabel" => "Sets or removes a connector's label and where along the route it sits (0 to 1).",
        "connector.setWaypoints" => "Replaces a connector's bend points; an empty list returns it to an automatic route.",
        "connector.getRoute" => {
            "Answers how connectors would be drawn, without changing the board: new ones between two ends, or stored ones with other ends, fields or elements moved; each with its route's corners, path, arrowheads, resolved ends, label place and the engine's SVG."
        }
        "card.setTarget" => "Points an existing card at another workspace file or web address, keeping its place and size.",
        "image.setAlt" => "Sets or removes a picture's alternative text, read by screen readers and exports.",
        "frame.fit" => "Resizes a frame to wrap its content with padding (32 units by default).",
        "arrange.group" => "Groups the elements so they move, resize and select together; answers the group's id.",
        "arrange.ungroup" => "Dissolves the groups, leaving their elements in place and in the same order.",
        "element.reorder" => "Moves the elements to the front, one step forward, one step backward or to the back of the stacking order.",
        "element.lock" => "Locks or unlocks the elements; locked elements cannot be selected, moved or edited by the person until unlocked.",
        "layout.align" => "Lines up the elements horizontally (left, center or right) and vertically (top, center or bottom).",
        "layout.distribute" => "Spaces three or more elements evenly between the outermost ones, horizontally or vertically.",
        "layout.stack" => "Places the elements one after another in a row or column with a fixed gap (24 by default).",
        "layout.apply" => {
            "Tidies a diagram: lays the boxes and the connectors among them out again in layers (no overlaps, connectors between facing sides, around boxes rather than through them), leaving locked, grouped, turned and mind-map elements where they are; answers what moved and what it left."
        }
        "diagram.add" => {
            "Makes a whole flow chart from nodes and edges without coordinates: sizes each box to its text, lays it out in layers and draws each connector between facing sides, in one step; answers each node key's element id."
        }
        "diagram.import" => {
            "Makes a whole diagram from text in one step: a Markdown outline (headings and nested list items) as one mind map, or a Mermaid flowchart (nodes, shapes, edges, labels, subgraphs as frames) laid out without coordinates; leaves out styling lines (classDef, style, linkStyle, class, ::: classes) and says how many; refuses what it does not understand with the line number, changing nothing."
        }
        "diagram.getPreview" => {
            "Answers what diagram.import would make of a text, without changing the board: the laid-out result drawn by the engine as SVG, its size and what it holds; a text the import refuses is refused with the same error."
        }
        "layout.mindmap" => "Re-lays out the whole mind map that a node belongs to, keeping the root in place.",
        "mindmap.addChild" => "Adds a branch node under a mind-map node (on a chosen side for two-way maps) and lays the map out again.",
        "mindmap.addSibling" => "Adds a node next to a non-root mind-map node, under the same parent.",
        "mindmap.collapse" => "Hides or shows the branches below a mind-map node (toggles when collapsed is absent).",
        "mindmap.setDirection" => "Sets which way the mind map grows (right, left, both ways, down) and lays it out again.",
        "mindmap.move" => {
            "Moves a mind-map node and everything below it under another node of the same map, or to another place among its siblings, and lays the map out again."
        }
        "page.add" => "Adds a new page with a name (Page N by default) at a position (last by default); answers its id.",
        "page.rename" => "Gives a page a new name; its id and elements stay the same.",
        "page.duplicate" => "Copies a page with all its elements, under a new name; answers the copy's id.",
        "page.delete" => "Deletes a page and its elements; the board's last page cannot be deleted.",
        "page.move" => "Moves a page to a new position among the pages, or one step earlier or later.",
        "page.activate" => "Shows a page in the editor; this is view state, not an undo step, and the document does not change.",
        "file.export" => {
            "Draws the shown page (or the pages `pages` names, or one frame) as PNG, SVG or PDF and answers the file as base64 without changing the board."
        }
        "file.print" => {
            "Draws the pages (every page by default) as one PDF to print, answered as file.export answers a file, without changing the board."
        }
        "file.inspect" => {
            "Reads the structure of the whole board: its title, its pages in order with their element counts and areas, and the element count."
        }
        "file.properties" => "Reads the board's facts (title, pages, elements, frames, connectors, pictures); a board has no metadata to change.",
        "file.render" => {
            "Draws one view of the board as a PNG (a page, a frame, an element or an area, by id) for looking at it, without changing the board or the page the editor shows; the same call answers the same picture."
        }
        "link.retarget" => "Re-points every card that links to a moved or renamed workspace file or folder at its new path.",
        "comment.list" => {
            "Lists the comment threads with their comments, resolved state, anchor and the page each shows on now; a thread whose elements or page are gone is `orphaned`. Use it to get the thread ids the other comment commands take."
        }
        "comment.add" => {
            "Starts a comment thread on elements (the pin follows the first one as it moves) or at a point on a page, and answers the thread's and the comment's ids. Comments sit beside the board's content."
        }
        "comment.reply" => "Adds a reply to the comment thread `id` and answers the new comment's id.",
        "comment.edit" => "Changes the text of the comment `comment` of the thread `id`; a comment is changed by its author only.",
        "comment.resolve" => "Marks the comment thread `id` resolved, or open again with `resolved: false`.",
        "comment.move" => "Anchors the comment thread `id` to other elements or another point on a page.",
        "comment.delete" => {
            "Deletes the comment `comment` of the thread `id` (deleting its last one removes the thread), or the whole thread without `comment`."
        }
        _ => "",
    }
}

/// What a reading command answers (KHP A1 `output.schema`), as a ValueSchemaSpec.
pub fn output(id: &str) -> Option<Value> {
    let schema = match id {
        "edit.copy" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "type": { "type": "string", "required": true, "description": "application/x-kition-board+json" },
            "version": { "type": "integer", "required": true },
            "elements": { "type": "array", "required": true, "items": { "type": "json" }, "description": "The copied elements, for edit.paste" },
        } }),
        "element.getStyle" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "fields": { "type": "array", "required": true, "items": { "type": "string" }, "description": "The style fields the elements use, in element.style order" },
            "style": { "type": "object", "required": true, "additionalProperties": true, "description": "Each field's value; null where the elements differ" },
            "palette": { "type": "array", "required": true, "items": { "type": "object", "additionalProperties": false, "properties": {
                "color": { "type": "json", "required": true, "description": "The named colour, as strokeColor and fillColor take it: { preset }" },
                "stroke": { "type": "json", "required": true, "description": "The RGB colour a line of it is drawn in on a light board: { rgb }" },
                "fill": { "type": "json", "required": true, "description": "The RGB colour a fill of it is drawn in on a light board: { rgb }" } } } },
        } }),
        "shape.previews" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "groups": { "type": "array", "required": true, "description": "The shape library's groups, in the order the editor shows them", "items": { "type": "object", "additionalProperties": false, "properties": {
                "id": { "type": "string", "required": true, "description": "basic, flowchart, arrows or marks" },
                "shapes": { "type": "array", "required": true, "items": { "type": "object", "additionalProperties": false, "properties": {
                    "shape": { "type": "string", "required": true, "description": "A shapeKind value" },
                    "svg": { "type": "string", "required": true, "description": "The shape's outline as an SVG document, stroked in currentColor and not filled" },
                    "outline": { "type": "json", "description": "What a bound connector end meets, absent for the box: \"ellipse\", the polygon's corners as [fx, fy] fractions of the box, or { \"slant\": [fx, fy] } for a parallelogram whose inset is min(w * fx, h * fy)" } } } },
            } } },
        } }),
        "page.activate" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "page": { "type": "string", "required": true, "description": "The page now shown" },
        } }),
        "comment.list" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "threads": { "type": "array", "required": true, "description": "The threads, oldest first", "items": { "type": "object", "additionalProperties": false, "properties": {
                "id": { "type": "string", "required": true, "description": "The thread's id: what the other comment commands take" },
                "anchor": { "type": "json", "required": true, "description": "Where it is: { ids?, page, point?, label? }" },
                "resolved": { "type": "boolean", "required": true },
                "page": { "type": "string", "description": "The page the thread shows on now; absent when orphaned" },
                "orphaned": { "type": "boolean", "description": "true when its elements or its page are gone" },
                "comments": { "type": "array", "required": true, "description": "Its comments in order; the first opened it", "items": { "type": "object", "additionalProperties": false, "properties": {
                    "id": { "type": "string", "required": true },
                    "author": { "type": "string", "required": true, "description": "The principal who wrote it" },
                    "name": { "type": "string", "description": "Their display name then" },
                    "body": { "type": "string", "required": true },
                    "created": { "type": "string", "description": "ISO 8601 UTC; absent when unknown" },
                } } },
            } } },
        } }),
        "connector.getRoute" => {
            let end = json!({ "type": "object", "additionalProperties": false, "properties": {
                "point": { "type": "array", "required": true, "items": { "type": "number" }, "description": "[x, y] where the end is drawn" },
                "binding": { "type": "object", "additionalProperties": false, "description": "The element the end is attached to and where on its box, absent for a free end", "properties": {
                    "target": { "type": "string", "required": true }, "anchor": { "type": "array", "required": true, "items": { "type": "number" } } } },
            } });
            json!({ "type": "object", "additionalProperties": false, "properties": {
                "connectors": { "type": "array", "required": true, "description": "One answer per entry, in the order given", "items": { "type": "object", "additionalProperties": false, "properties": {
                    "id": { "type": "string", "description": "The stored connector the entry named" },
                    "points": { "type": "array", "required": true, "items": { "type": "array", "items": { "type": "number" } }, "description": "The corners the route turns at, start and end included ([x, y] each)" },
                    "path": { "type": "string", "required": true, "description": "The SVG path data of the line through its route, arrowheads not trimmed off; empty when it has no length" },
                    "start": end.clone(),
                    "end": end,
                    "heads": { "type": "array", "required": true, "description": "The arrowheads drawn", "items": { "type": "object", "additionalProperties": false, "properties": {
                        "end": { "type": "string", "required": true, "enum": ["start", "end"] },
                        "kind": { "type": "string", "required": true },
                        "tip": { "type": "array", "required": true, "items": { "type": "number" } },
                        "direction": { "type": "array", "required": true, "items": { "type": "number" }, "description": "The unit direction the line arrives in, toward the tip" },
                        "length": { "type": "number", "required": true },
                        "halfWidth": { "type": "number", "required": true } } } },
                    "svg": { "type": "string", "required": true, "description": "The connector drawn as the board draws it, in world coordinates" },
                    "area": area_output("What the drawing covers"),
                    "text": { "type": "json", "description": "Where its label is laid out (elementSvg's text frame)" },
                } } },
            } })
        }
        "file.render" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "png": { "type": "string", "required": true, "description": "The picture, base64" },
            "mimeType": { "type": "string", "required": true },
            "width": { "type": "integer", "required": true },
            "height": { "type": "integer", "required": true },
            "scale": { "type": "number", "required": true, "description": "Pixels per board unit, after maxSize" },
            "page": { "type": "string", "required": true, "description": "The id of the page drawn" },
            "pageName": { "type": "string", "required": true },
            "area": { "type": "array", "required": true, "items": { "type": "number" }, "description": "[x0, y0, x1, y1]: what was drawn, in board units" },
            "frame": { "type": "string", "description": "The frame drawn, when the view named one" },
            "objectId": { "type": "string", "description": "The element drawn, when the view named one" },
        } }),
        "diagram.getPreview" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "format": { "type": "string", "required": true, "enum": crate::import::FORMATS },
            "svg": { "type": "string", "required": true, "description": "The result drawn as the board draws it, as an SVG document whose viewBox is area with a margin of 32; colours are the editor's (var(--kb-…, #light))" },
            "area": area_output("What the result covers, centred on the origin"),
            "width": { "type": "number", "required": true, "description": "The SVG's width in board units" },
            "height": { "type": "number", "required": true, "description": "The SVG's height in board units" },
            "nodes": { "type": "integer", "required": true, "description": "How many boxes (flow-chart or mind-map nodes) it makes" },
            "edges": { "type": "integer", "required": true, "description": "How many connectors (edges or branches) it makes" },
            "frames": { "type": "integer", "required": true, "description": "How many frames (subgraphs) it makes" },
            "ignored": { "type": "integer", "required": true, "description": "How many lines had styling the import leaves out (a flowchart's classDef, style, linkStyle, class and ::: classes; 0 for an outline)" },
        } }),
        "file.print" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "format": { "type": "string", "required": true, "enum": ["pdf"] },
            "mime": { "type": "string", "required": true },
            "extension": { "type": "string", "required": true },
            "base64": { "type": "string", "required": true, "description": "The PDF's bytes" },
            "width": { "type": "number", "required": true, "description": "The first page's width in board units" },
            "height": { "type": "number", "required": true, "description": "The first page's height in board units" },
        } }),
        "file.inspect" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "title": { "type": "string", "required": true },
            "pages": { "type": "array", "required": true, "description": "The pages in the board's order", "items": { "type": "object", "additionalProperties": false, "properties": {
                "id": { "type": "string", "required": true },
                "name": { "type": "string", "required": true },
                "elements": { "type": "integer", "required": true },
                "area": { "type": "json", "required": true, "description": "The page's document area" } } } },
            "elements": { "type": "integer", "required": true, "description": "Every element on every page" },
            "assets": { "type": "array", "required": true, "items": { "type": "string" }, "description": "The asset references (kition-asset:<sha256>) the board's pictures name, sorted; the host keeps their bytes" },
        } }),
        "file.properties" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "facts": { "type": "array", "required": true, "items": { "type": "object", "additionalProperties": false, "properties": {
                "label": { "type": "string", "required": true }, "value": { "type": "string", "required": true } } } },
            "metadata": { "type": "object", "required": true, "additionalProperties": true, "description": "What a person may change: nothing on a board" },
        } }),
        "file.export" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "format": { "type": "string", "required": true, "enum": ["png", "svg", "pdf"] },
            "mime": { "type": "string", "required": true },
            "extension": { "type": "string", "required": true },
            "base64": { "type": "string", "required": true, "description": "The file's bytes" },
            "width": { "type": "number", "required": true },
            "height": { "type": "number", "required": true },
        } }),
        _ => return None,
    };
    Some(schema)
}

/// The commands as the engine lists them; `can_undo`/`can_redo` enable Undo and Redo.
pub fn list(can_undo: bool, can_redo: bool) -> Vec<KitCommand> {
    COMMANDS
        .iter()
        .map(|spec| KitCommand {
            id: spec.id.into(),
            title: spec.title.into(),
            menu: spec.menu.map(|menu| menu.iter().map(|part| (*part).to_owned()).collect()),
            shortcut: spec.shortcut.map(str::to_owned),
            params: None,
            schema: if spec.agent { schema(spec.id) } else { None },
            output_schema: if spec.agent { output(spec.id) } else { None },
            description: description(spec.id).into(),
            keywords: Vec::new(),
            mutates: spec.mutates,
            enabled: match spec.id {
                "edit.undo" => can_undo,
                "edit.redo" => can_redo,
                _ => true,
            },
            reads: crate::acts::reads(spec.id),
            targets: if spec.agent { crate::acts::targets(spec.id) } else { None },
            objects: crate::acts::objects(spec.id),
            object_types: crate::acts::object_types(spec.id),
            places: match spec.id {
                "page.add" => &["at"],
                "page.move" => &["to", "placement"],
                "element.reorder" => &["placement"],
                "element.move" => &["reparent"],
                "link.retarget" => &["from"],
                _ => &[],
            },
            ..KitCommand::default()
        })
        .collect()
}

/// The commands that read workspace files through the host.
pub fn reading_files() -> Vec<&'static str> {
    COMMANDS.iter().filter(|spec| spec.reads_files).map(|spec| spec.id).collect()
}
