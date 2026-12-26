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
    Spec { shortcut: Some("Cmd+D"), ..spec("edit.duplicate", "Duplicate", EDIT) },
    Spec { shortcut: Some("Delete"), ..spec("edit.delete", "Delete", EDIT) },
    Spec { mutates: false, ..spec("edit.copy", "Copy", None) },
    spec("edit.paste", "Paste", None),
    spec("element.add", "Create elements", None),
    spec("element.set", "Update an element", None),
    spec("element.transform", "Transform", None),
    spec("element.reparent", "Move into", None),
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
    spec("diagram.addPreset", "Preset", None),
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
    spec("arrange.bringToFront", "Bring to front", ARRANGE),
    spec("arrange.bringForward", "Bring forward", ARRANGE),
    spec("arrange.sendBackward", "Send backward", ARRANGE),
    spec("arrange.sendToBack", "Send to back", ARRANGE),
    spec("element.lock", "Lock", ARRANGE),
    spec("arrange.align", "Align", ALIGN),
    spec("arrange.distribute", "Distribute", ALIGN),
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
    spec("file.properties", "Properties", None),
    Spec { mutates: false, ..spec("file.render", "Preview a view", None) },
    spec("link.retarget", "Retarget links", None),
    Spec { mutates: false, ..spec("comment.list", "List comment threads", None) },
    Spec { mutates: false, ..spec("comment.goto", "Go to Comment", None) },
    Spec { mutates: false, ..spec("comment.next", "Next Comment", None) },
    Spec { mutates: false, ..spec("comment.previous", "Previous Comment", None) },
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

/// An area `{ x, y, width, height }` in board units (`params::area`): a frame without a turn.
fn frame_value(description: &str) -> Value {
    let coordinate = || required(measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "In board units"));
    let side = || required(measure(0.0, crate::params::MAX_DIMENSION, "px", "In board units"));
    json!({ "type": "object", "additionalProperties": false, "description": description, "properties": {
        "x": coordinate(), "y": coordinate(), "width": side(), "height": side(),
    } })
}

/// An element's box, the one form it is stored, read and written in (`params::frame`, decision
/// D2): `{ x, y, width, height, rotation? }` in board units (px).
pub fn element_frame(description: &str) -> Value {
    let coordinate = |what: &str| required(measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", what));
    let side = |what: &str| measure(0.0, crate::params::MAX_DIMENSION, "px", what);
    json!({ "type": "object", "additionalProperties": false, "description": format!("{description}: {{ x, y, width, height, rotation? }} in board units (px), the top-left corner of the unturned box, its size and its turn in degrees clockwise about its centre. A text leaves out width and height to size itself to its letters; frames and cards do not turn"), "properties": {
        "x": coordinate("The left edge of the unturned box"),
        "y": coordinate("The top edge of the unturned box"),
        "width": side("The width (with height; a text without both sizes itself)"),
        "height": side("The height (with width)"),
        "rotation": measure(-3600.0, 3600.0, "deg", "Degrees clockwise about the box's centre; 0 when absent (shapes, texts and pictures)"),
    } })
}

/// A rectangle a read answers `{ x, y, width, height }`, in board units.
fn area_output(description: &str) -> Value {
    let member = || json!({ "type": "number", "unit": "px", "required": true });
    json!({ "type": "object", "required": true, "additionalProperties": false, "description": description, "properties": {
        "x": member(), "y": member(), "width": member(), "height": member(),
    } })
}

/// A point `[x, y]` in board units (`params::point`), the one form of a point (decision D12).
fn pair(description: &str) -> Value {
    let item = measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "One component");
    json!({ "type": "array", "items": item, "description": description })
}

fn points(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "array", "description": "A point [x, y]", "items": measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "x or y of a point [x, y]") }, "description": description })
}

fn page() -> Value {
    required(text("The page (`page:…`), as board_inspect lists it"))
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
        "description": format!("{description}: {{ element, anchor? }} to attach to an element (`shape:…`; anchor [0..1, 0..1] on its box, the nearest edge when absent), or {{ point: [x, y] }}"),
        "properties": {
            "element": text("The element to attach to (`shape:…`)"),
            "anchor": json!({ "type": "array", "items": number(0.0, 1.0, "One component"), "description": "[x, y] on the element's box, each 0 to 1" }),
            "point": pair("A free end at [x, y]"),
        },
    })
}

/// A pasted connector end: `binding.target` names an element (of the payload or of the board).
fn end_binding() -> Value {
    json!({ "type": "object", "additionalProperties": false, "description": "{ point: [x, y], binding?: { target, anchor? } } (a bound end may leave out point)", "properties": {
        "point": pair("Where the end is drawn, [x, y]"),
        "binding": { "type": "object", "additionalProperties": false, "properties": {
            "target": required(text("The element the end is bound to: a payload element's `ref`, or an element of the page")),
            "anchor": json!({ "type": "array", "items": number(0.0, 1.0, "One component"), "description": "[x, y] on the element's box, each 0 to 1; the middle when absent" }),
        } },
    } })
}

fn element_spec() -> Value {
    let mut properties = json!({
        "kind": required(choice(&["shape", "text", "frame", "stroke"], "What to make (connectors, pictures, cards and groups have their own commands)")),
        "frame": element_frame("A shape's, text's or frame's box"),
        "text": text("The label, text or frame title"),
        "points": points("A stroke's points, at least two"),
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
    let all = element_spec();
    let mut properties = serde_json::Map::new();
    for field in crate::fields::UPDATABLE {
        let schema = match *field {
            "sourceRefIds" => {
                json!({ "type": "array", "items": { "type": "string" }, "description": "Ids of the sources it was made from" })
            }
            _ => all.pointer(&format!("/properties/{field}")).cloned().unwrap_or_else(|| text(field)),
        };
        properties.insert((*field).to_owned(), json!({ "oneOf": [schema, { "type": "null" }] }));
    }
    Value::Object(properties)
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
            "id": required(text("The element (`shape:…`)")),
            "set": required(json!({ "type": "object", "additionalProperties": true, "properties": update_properties(), "description": "What the element is: key, a stroke's points, a shape's shapeKind and shapeStyle, textFormat, sourceRefIds; null clears an optional one. Its box is element.transform's, its place element.reparent's, its look element.style's, a connector's label connector.setLabel's, a mind map's members mindmap.*'s" })),
        }),
        "edit.delete" => json!({ "ids": required(ids("The elements (`shape:…`); what is inside frames and groups goes with them")) }),
        "element.transform" => json!({
            "ids": required(ids("The elements (`shape:…`); one element with `frame`")),
            "frame": element_frame("One element's whole new box, as board_query reads it"),
            "dx": measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "Move right by this much (with dy)"),
            "dy": measure(-crate::params::MAX_COORDINATE, crate::params::MAX_COORDINATE, "px", "Move down by this much (with dx)"),
            "rotateBy": measure(-3600.0, 3600.0, "deg", "Turn each element about its own centre, clockwise"),
            "scaleX": number(0.0, 1000.0, "Scale the box the elements cover together across, about its top-left corner (with scaleY; 1 by default)"),
            "scaleY": number(0.0, 1000.0, "Scale it down the page (with scaleX; 1 by default)"),
        }),
        "element.reparent" => json!({
            "ids": required(ids("The elements (`shape:…`), with what is inside them")),
            "parent": required(text("Where they go: a frame or a group (`shape:…`) on their page, or their page itself (`page:…`) to be in no frame")),
            "before": text("An element (`shape:…`) they go just behind in the stacking order; in front of everything when absent"),
        }),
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
            "range": required(json!({ "type": "object", "additionalProperties": false, "description": "{ start, end }: characters counted from 0, the end not included", "properties": {
                "start": required(json!({ "type": "integer", "minimum": 0 })),
                "end": required(json!({ "type": "integer", "minimum": 0 })),
            } })),
            "mark": required(choice(&["bold", "italic", "link"], "The mark")),
            "value": json!({ "oneOf": [
                { "type": "boolean" },
                { "type": "object", "additionalProperties": false, "properties": { "href": required(text("An http, https or mailto address")) } },
                { "type": "null" },
            ], "description": "true (bold, italic), { href } (link), or null to remove" }),
            "units": choice(&["scalar", "utf16"], "How range counts: characters (default) or UTF-16 code units"),
        }),
        "edit.duplicate" => json!({
            "ids": required(ids("The elements (`shape:…`), with what is inside frames and groups")),
            "page": text("The page the copies go on (`page:…`); the elements' own page when absent"),
            "offset": pair("[dx, dy] from the originals: [24, 24] on their own page, [0, 0] on another, by default"),
        }),
        "edit.paste" => json!({
            "page": page(),
            "payload": required(json!({ "type": "object", "additionalProperties": false, "description": "A edit.copy payload (application/x-kition-board+json)", "properties": {
                "mime": required(text("application/x-kition-board+json")),
                "version": required(json!({ "type": "integer", "minimum": 1, "maximum": 1, "description": "1" })),
                "elements": { "type": "array", "required": true, "description": "The copied elements", "items": { "type": "object", "additionalProperties": true, "properties": {
                    "ref": text("The copied element's id"),
                    "start": end_binding(),
                    "end": end_binding(),
                } } },
            } })),
            "at": pair("[x, y] for the copies' top-left corner"),
        }),
        "element.lock" => json!({ "ids": required(ids("The elements")), "locked": required(json!({ "type": "boolean" })) }),
        "arrange.group" => json!({ "ids": required(ids("The elements to group")) }),
        "arrange.ungroup" => json!({ "ids": required(ids("The groups (`shape:…`)")) }),
        "arrange.bringToFront" | "arrange.bringForward" | "arrange.sendBackward" | "arrange.sendToBack" => {
            json!({ "ids": required(ids("The elements (`shape:…`); a frame or a group moves with what is inside it")) })
        }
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
            "start": required(end("The start")),
            "end": required(end("The end")),
            "text": text("The label"),
            "waypoints": points("Bends in path order"),
            "key": text("An authoring id, unique on the page"),
            "style": connector_style(),
        }),
        "connector.bind" => json!({
            "id": required(text("The connector")),
            "end": required(choice(&["start", "end"], "Which end")),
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
            "connectors": required(json!({ "type": "array", "description": "The connectors to draw, at most 500: each a stored one (id) with what replaces its fields, or a new one between start and end", "items": { "type": "object", "additionalProperties": false, "properties": {
                "id": text("A connector to start from: its stored ends, fields and label, each replaced by what the entry gives (start or end alone moves that end, as connector.bind)"),
                "start": end("The start (required without id)"),
                "end": end("The end (required without id)"),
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
                    object.insert("frame".into(), element_frame("The card's box; 320 × 200 right of the content when absent"));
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
            "frame": element_frame("The picture's box; its pixel size (at most 800 wide) right of the content when absent"),
            "altText": text("Alternative text"),
        }),
        "image.setAlt" => json!({ "id": required(text("The picture")), "altText": required(text("Alternative text; empty removes it")) }),
        "arrange.align" => json!({
            "ids": required(ids("The elements (`shape:…`)")),
            "horizontal": choice(crate::layout::HORIZONTAL, "Line up their left edges, centres or right edges (across); with `vertical`, `horizontal` or both"),
            "vertical": choice(crate::layout::VERTICAL, "Line up their top edges, centres or bottom edges (down); with `horizontal`, `vertical` or both"),
        }),
        "arrange.distribute" => {
            json!({ "ids": required(ids("Three or more elements (`shape:…`)")), "axis": required(choice(&["horizontal", "vertical"], "Direction")) })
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
        "diagram.addPreset" => json!({
            "page": page(),
            "preset": required(choice(&["mindmap", "flowchart", "roadmap", "kanban", "retrospective", "storyboard"], "The starting structure")),
            "at": pair("[x, y] for the preset's centre; right of the content when absent"),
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
            "frame": text("One frame and what is in it, instead of the whole page, by the frame's id; it must be on the page exported"),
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
        "file.properties" => json!({
            "set": json!({ "type": "object", "additionalProperties": false, "description": "What to change: { title }; without it, the board's facts are read", "properties": {
                "title": required(text("The board's title")),
            } }),
        }),
        "file.render" => json!({
            "target": {
                "type": "object",
                "additionalProperties": false,
                "description": "The view to draw; without it the first page's document area. The page once (id, part or page); at most one of frame, objectId and area",
                "properties": {
                    "id": text("The page to draw by its id (`page:…`, as board_inspect lists it); the first page when neither id nor page is given"),
                    "part": text("The page by its id (`page:…`), as a board_check diagnostic's `target.part` gives it: the check's target `{objectId, part}` draws as it is. Instead of id or page"),
                    "page": { "oneOf": [{ "type": "string" }, { "type": "integer", "minimum": 1 }], "description": "The page by its number counted from 1, as diagnostics give it (the editor also names it by its id)" },
                    "frame": text("A frame's id: its box"),
                    "objectId": text("An element's id: its bounds with a margin of 16 units"),
                    "area": { "type": "array", "items": { "type": "number" }, "description": "[x0, y0, x1, y1] in board units on the page" },
                },
            },
            "scale": { "type": "number", "maximum": 4, "description": "Pixels per board unit, more than 0 and at most 4 (1 by default)" },
            "maxSize": { "type": "integer", "minimum": 16, "maximum": 8192, "description": "The longest side in pixels, 16 to 8192; the scale is brought down to fit" },
        }),
        "layout.mindmap" => json!({ "id": required(text("Any node of the mind map (`shape:…`)")) }),
        "mindmap.addChild" => json!({
            "id": required(text("The node to branch from (`shape:…`)")),
            "text": text("The new node's text"),
            "side": choice(&["left", "right"], "Which side of the root, for a map that grows both ways"),
        }),
        "mindmap.addSibling" => json!({ "id": required(text("A node other than the root (`shape:…`)")), "text": text("The new node's text") }),
        "mindmap.collapse" => json!({
            "id": required(text("A node with branches, not the root (`shape:…`)")),
            "collapsed": required(json!({ "type": "boolean", "description": "Hide (true) or show (false) what is below" })),
        }),
        "mindmap.setDirection" => json!({
            "id": required(text("Any node of the mind map (`shape:…`)")),
            "direction": required(choice(MIND_MAP_DIRECTIONS, "Where the map grows")),
        }),
        "mindmap.move" => json!({
            "id": required(text("The node to move, with everything below it (not the root; `shape:…`)")),
            "parent": required(text("Its new parent: a node of the same map, not the node or one below it (`shape:…`)")),
            "before": text("A child of the new parent it goes before (`shape:…`); last when absent"),
            "side": choice(&["left", "right"], "Which side of the root, when the new parent is the root of a map that grows both ways (the side its branch was on by default)"),
        }),
        "page.add" => {
            json!({
                "name": text("The name (Page N by default)"),
                "before": text("The page it goes before (`page:…`); last when absent"),
                "activate": { "type": "boolean", "description": "Make it the page being edited (false by default)" },
            })
        }
        "page.rename" => json!({ "page": required(text("The page")), "name": required(text("The new name")) }),
        "page.duplicate" => json!({ "page": required(text("The page")), "name": text("The copy's name") }),
        "page.delete" => json!({ "page": required(text("The page; the last page stays")) }),
        "page.move" => json!({
            "page": required(text("The page")),
            "before": text("The page it goes before (`page:…`); last when absent"),
            "placement": choice(&["previous", "next"], "One step (instead of before)"),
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
        "edit.duplicate" => {
            "Copies the elements (with what is inside frames and groups) on their page, offset by [24, 24], or onto the page `page` names in the same place; answers the copies' `{ids}` in the order given."
        }
        "edit.delete" => {
            "Removes the elements and everything inside frames and groups among them; connectors attached to them lose that end's binding."
        }
        "edit.copy" => {
            "Reads the elements into a board clipboard payload without changing the board; pass the payload to edit.paste to place copies on any page."
        }
        "edit.paste" => {
            "Places copies of a edit.copy payload on a page, at `at` or offset from the originals; answers the new elements' ids, and in `skipped` the pictures left out because this board does not store their bytes (copied on another board)."
        }
        "element.add" => {
            "Makes shapes (a sticky note is a shape with shapeStyle sticky), texts, frames and strokes on the page `page`, each with its `frame` (a stroke: its points), text and look, in one step; answers their `{ids}` in the order given. Connectors, pictures, cards and groups have their own commands (connector.add, image.insert, card.add, arrange.group)."
        }
        "element.set" => {
            "Sets what one element is: its key, a stroke's points, a shape's shapeKind and shapeStyle, its textFormat, its sourceRefIds; null clears an optional one. Its box is element.transform's, its place element.reparent's, its look element.style's, a connector's label connector.setLabel's, a mind map's members mindmap.*'s."
        }
        "element.transform" => {
            "Changes where elements are, one change per call: `frame` gives one element its whole box (as board_query reads it), `dx`/`dy` move elements, `rotateBy` turns each about its centre, `scaleX`/`scaleY` scale the box they cover about its top-left corner."
        }
        "element.reparent" => {
            "Puts elements (with what is inside them) into a frame or a group, or onto their page itself (`parent: \"page:…\"`), just behind the element `before` names in the stacking order or in front of everything."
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
        "element.setText" => {
            "Replaces the whole text of a shape, a text, a frame's title or a card's caption (a connector's label is connector.setLabel's)."
        }
        "text.mark" => "Applies or removes bold, italic or a link on a character range of one element's text.",
        "frame.add" => {
            "Makes a frame with a position, size and title and moves the named elements into it; answers its id; frames group content and export as one area."
        }
        "stroke.add" => "Draws a freehand stroke through at least two points, with optional ink colour, weight and opacity.",
        "connector.add" => {
            "Draws a connector between `start` and `end`, each attached to an element or at a free point, with its label, bends and look (`style`: route kind, arrowheads, line); answers its `{id}`."
        }
        "diagram.addPreset" => {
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
        "arrange.group" => "Groups the elements so they move, resize and select together; answers the group's `{id}`.",
        "arrange.ungroup" => "Dissolves the groups `ids`, leaving their members in place and in the same order; answers the members' `{ids}`.",
        "arrange.bringToFront" => "Moves the elements in front of every other element of their page (a frame or a group with what is inside it).",
        "arrange.bringForward" => "Moves each element one step forward in its page's stacking order.",
        "arrange.sendBackward" => "Moves each element one step backward in its page's stacking order.",
        "arrange.sendToBack" => "Moves the elements behind every other element of their page.",
        "element.lock" => "Locks or unlocks the elements; locked elements cannot be selected, moved or edited by the person until unlocked.",
        "arrange.align" => {
            "Lines up the elements' left edges, centres or right edges (across, `horizontal`) and/or their top edges, centres or bottom edges (down, `vertical`): one or both."
        }
        "arrange.distribute" => "Spaces three or more elements evenly between the outermost ones, horizontally or vertically.",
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
        "mindmap.addChild" => {
            "Adds a branch node under a mind-map node (on a chosen side for two-way maps) and lays the map out again; answers the new node's `{id}`."
        }
        "mindmap.addSibling" => "Adds a node next to a non-root mind-map node, under the same parent; answers the new node's `{id}`.",
        "mindmap.collapse" => "Hides (`collapsed: true`) or shows (`false`) the branches below a mind-map node.",
        "mindmap.setDirection" => "Sets which way the mind map grows (right, left, both ways, down) and lays it out again.",
        "mindmap.move" => {
            "Moves a mind-map node and everything below it under another node of the same map, or to another place among its siblings, and lays the map out again."
        }
        "page.add" => "Adds a new page with a name (Page N by default) before the page `before` names (last by default); answers its `{id}`.",
        "page.rename" => "Gives a page a new name; its id and elements stay the same.",
        "page.duplicate" => "Copies a page with all its elements, under a new name, right after it; answers the copy's `{id}`.",
        "page.delete" => "Deletes a page and its elements; the board's last page cannot be deleted.",
        "page.move" => "Moves a page before the page `before` names (last without it).",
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
        "file.properties" => {
            "Reads the board's facts (title, pages, elements, frames, connectors, pictures) and its title as metadata; with `set: { title }` gives the board a new title."
        }
        "file.render" => {
            "Draws one view of the board as a PNG (a page, a frame, an element or an area, by id) for looking at it, without changing the board or the page the editor shows; the same call answers the same picture."
        }
        "link.retarget" => "Re-points every card that links to a moved or renamed workspace file or folder at its new path.",
        _ => "",
    }
}

/// What `file.export`, `file.print` and `file.render` say of a picture they could not draw.
fn note_output() -> Value {
    json!({ "type": "string", "description": "Which pictures are drawn as empty boxes, because their data is not here or cannot be read; absent when every picture is drawn" })
}

/// What a reading command answers (KHP A1 `output.schema`), as a ValueSchemaSpec.
pub fn output(id: &str) -> Option<Value> {
    let schema = match id {
        "edit.copy" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "mime": { "type": "string", "required": true, "description": "application/x-kition-board+json" },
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
            "page": { "type": "string", "required": true, "description": "The id of the page drawn, as the tools answer it (page:…)" },
            "pageName": { "type": "string", "required": true },
            "area": { "type": "array", "required": true, "items": { "type": "number" }, "description": "[x0, y0, x1, y1]: what was drawn, in board units" },
            "frame": { "type": "string", "description": "The frame drawn, when the view named one, as the tools answer it (shape:…)" },
            "objectId": { "type": "string", "description": "The element drawn, when the view named one, as the tools answer it (shape:…)" },
            "note": note_output(),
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
            "note": note_output(),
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
            "metadata": { "type": "object", "required": true, "additionalProperties": false, "description": "What `set` changes", "properties": { "title": { "type": "string", "required": true } } },
        } }),
        "file.export" => json!({ "type": "object", "additionalProperties": false, "properties": {
            "format": { "type": "string", "required": true, "enum": ["png", "svg", "pdf"] },
            "mime": { "type": "string", "required": true },
            "extension": { "type": "string", "required": true },
            "base64": { "type": "string", "required": true, "description": "The file's bytes" },
            "width": { "type": "number", "required": true },
            "height": { "type": "number", "required": true },
            "note": note_output(),
        } }),
        _ => return None,
    };
    Some(schema)
}

/// The commands as the engine lists them; `can_undo`/`can_redo` enable Undo and Redo.
pub fn list(can_undo: bool, can_redo: bool) -> Vec<KitCommand> {
    let mut shared = kition_kit::comments::commands(&crate::comments::BoardAnchors);
    shared.extend(kition_kit::comments::navigation_commands());
    COMMANDS
        .iter()
        .map(|spec| match shared.iter().find(|command| command.id == spec.id) {
            // The comment commands are the SDK's, with the board's anchor.
            Some(command) => {
                let mut command =
                    KitCommand { objects: crate::acts::objects(spec.id), object_types: crate::acts::object_types(spec.id), ..command.clone() };
                // A thread shows on the page of its first element still on the board; one whose
                // elements or page are gone says so (KitCommon CM-C4).
                if spec.id == "comment.list"
                    && let Some(members) =
                        command.output_schema.as_mut().and_then(|schema| schema.pointer_mut("/properties/threads/items/properties")).and_then(Value::as_object_mut)
                {
                    members.insert(
                        "orphaned".into(),
                        json!({ "type": "boolean", "description": "True when the elements or the page it was anchored to are gone." }),
                    );
                    command.description.push_str(
                        " A thread's `anchor.page` is the page it shows on now (its first element's, as that element moves); one whose elements or page are gone is `orphaned`.",
                    );
                }
                command
            }
            None => own(spec, can_undo, can_redo),
        })
        .collect()
}

fn own(spec: &Spec, can_undo: bool, can_redo: bool) -> KitCommand {
    {
        KitCommand {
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
                "page.add" => &["before"],
                "page.move" => &["before", "placement"],
                "element.reparent" => &["parent", "before"],
                "mindmap.move" => &["parent", "before"],
                "element.move" => &["reparent"],
                "link.retarget" => &["from"],
                _ => &[],
            },
            ..KitCommand::default()
        }
    }
}

/// The commands that read workspace files through the host.
pub fn reading_files() -> Vec<&'static str> {
    COMMANDS.iter().filter(|spec| spec.reads_files).map(|spec| spec.id).collect()
}
