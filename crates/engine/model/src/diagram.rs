//! Diagrams without coordinates (design note 5.1):
//!
//! - `diagram.add { nodes, edges?, direction?, at?, page? }` makes a flow chart from nodes (a key,
//!   a text, a shape) and edges between their keys, sized from the measured text and laid out by
//!   [`crate::layered`], one command and one undo step; it answers each key's element id.
//! - `layout.apply { ids?, page?, direction? }` ("Tidy up") lays existing boxes and the connectors
//!   among them out with the same layout, and leaves everything else where it is.
//!
//! Output quality comes from laying the diagram out after it is described, not from the caller's
//! coordinates.
//!
//! **What tidy takes.** With `ids`: those elements (a selected frame: the elements directly in it).
//! Without: every box on the page joined to another by a connector. A box is a shape, a text, a
//! picture or a card; connectors between two of its boxes are re-routed with it. It leaves where they
//! are, and says why in `skipped`: a locked element, or one in a locked frame (`locked`); a mind-map
//! node, which has its own layout (`mind-map`); a group or an element in one, which moves as one
//! (`group`); a turned element (`rotated`); a frame, which holds a layout rather than taking part in
//! one (`frame`, only when it is not selected). Locked connectors and mind-map branches are not
//! re-routed; their ends follow the boxes they are bound to, as every other connector bound to a
//! moved box does. Elements in a frame are laid out with the other elements of that frame only, and
//! stay in it: each frame's (and the page's loose) elements are one layout, its top-left corner
//! where theirs was, and a frame grows to hold its layout with 32 units around it (it never
//! shrinks). The direction is the one most of the connectors go now, unless `direction` says.

use std::collections::{BTreeMap, BTreeSet};

use kition_board_kdm::mindmap::is_node;
use kition_board_kdm::outline::outline_point;
use kition_board_kdm::{Binding, BoardModel, Element, End, Frame, Kind, PageView, Point, Rect, Size};
use kition_board_text::{Family, LABEL_SIZE, SEMIBOLD, Style, layout};
use kition_kit::kdm::{ObjectId, Tx};
use serde_json::{Map, Value, json};

use crate::Ctx;
use crate::edit;
use crate::fields::SHAPE_KINDS;
use crate::layered::{self, DIRECTIONS, Direction, LayoutEdge, LayoutNode, Placement};
use crate::params::{self, MAX_COORDINATE, Result, invalid};

/// The most nodes and edges one `diagram.add` takes.
pub const MAX_NODES: usize = 500;
pub const MAX_EDGES: usize = 1_000;
/// The longest node text or edge label, and the longest key, in characters.
pub const MAX_TEXT: usize = 1_000;
pub const MAX_KEY: usize = 200;
/// Where a node's label wraps, and the room around it inside a box-shaped node.
const NODE_WRAP: f64 = 200.0;
const PAD: f64 = 12.0;
/// The least size of a node.
const MIN_W: f64 = 120.0;
const MIN_H: f64 = 56.0;
/// A connector label as the board draws it (scene `connector_drawn`): 14 units, weight 500,
/// wrapped at 200, in a box 6 wider and 3 taller on each side.
const CONNECTOR_LABEL_SIZE: f64 = 14.0;
const CONNECTOR_LABEL_WEIGHT: u16 = 500;
const CONNECTOR_LABEL_WRAP: f64 = 200.0;
/// How far right of the page's content a diagram goes when `at` is absent, and where on an empty
/// page (as `template.insert`).
pub(crate) const BESIDE: f64 = 80.0;
pub(crate) const EMPTY_CORNER: f64 = 40.0;
/// The room a frame keeps around a layout it holds.
const FRAME_PAD: f64 = 32.0;

/// The keys a node and an edge take.
const NODE_KEYS: &[&str] = &["key", "text", "shapeKind"];
const EDGE_KEYS: &[&str] = &["from", "to", "text"];
/// Shapes whose label uses only part of the box (scene `shapes::label_box`): sized with more room.
const PART_LABEL: &[&str] = &[
    "triangle",
    "rightTriangle",
    "callout",
    "cross",
    "chevron",
    "document",
    "multiDocument",
    "predefinedProcess",
    "cylinder",
    "manualInput",
    "offPage",
    "storedData",
    "internalStorage",
    "braceLeft",
    "braceRight",
    "actor",
];

/// One node of a diagram: its key (unique in the diagram), its text, its `shapeKind` and its corner
/// radius (`roundness`; none: the shape's own corners).
#[derive(Clone, Debug, PartialEq)]
pub struct NodeSpec {
    pub key: String,
    pub text: String,
    pub shape: String,
    pub roundness: Option<f64>,
}

/// One edge, between two nodes by their index in [`Spec::nodes`] (the same one: a loop), with its
/// label (empty: none) and how its line is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeSpec {
    pub from: usize,
    pub to: usize,
    pub text: String,
    pub look: EdgeLook,
}

/// How an edge's line is drawn: its dashes (`None`: solid), whether it is heavy (`strokeSize` `large`)
/// and its arrowheads (`None`: none). `diagram.add` draws the default: solid, an arrow at the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeLook {
    pub dash: Option<&'static str>,
    pub heavy: bool,
    pub start: Option<&'static str>,
    pub end: Option<&'static str>,
}

impl Default for EdgeLook {
    fn default() -> Self {
        EdgeLook { dash: None, heavy: false, start: None, end: Some("arrow") }
    }
}

/// A diagram without coordinates: what `diagram.add` reads, and what a parser of a text format
/// builds to call [`add_spec`].
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub nodes: Vec<NodeSpec>,
    pub edges: Vec<EdgeSpec>,
    pub direction: Direction,
}

/// What [`add_spec`] made: the nodes' ids and boxes (in [`Spec::nodes`]'s order), the edges' ids
/// (in [`Spec::edges`]'s order) and the box of the whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub nodes: Vec<ObjectId>,
    pub boxes: Vec<Rect>,
    pub edges: Vec<ObjectId>,
    pub bounds: Rect,
}

impl Added {
    /// The command's answer: `created` (nodes, then edges), `nodes` (each key's id), `edges` (in
    /// order) and `area`.
    pub fn receipt(&self, spec: &Spec) -> Value {
        let keys: Map<String, Value> = spec.nodes.iter().zip(&self.nodes).map(|(node, id)| (node.key.clone(), json!(id.as_str()))).collect();
        let created: Vec<ObjectId> = self.nodes.iter().chain(&self.edges).cloned().collect();
        json!({ "created": edit::id_list(&created), "nodes": keys, "edges": edit::id_list(&self.edges), "area": self.bounds.to_area() })
    }
}

/// A key or text shortened for an error message.
fn quoted(text: &str) -> String {
    let short: String = text.chars().filter(|ch| !ch.is_control()).take(40).collect();
    if text.chars().count() > 40 { format!("`{short}…`") } else { format!("`{short}`") }
}

fn direction_of(params: &Value) -> Result<Option<Direction>> {
    match params::opt_string(params, "direction")? {
        None => Ok(None),
        Some(text) => Direction::parse(text).map(Some).ok_or_else(|| invalid(format!("`direction` must be one of {}", DIRECTIONS.join(", ")))),
    }
}

fn text_param(object: &Map<String, Value>, field: &str, owner: &str) -> Result<Option<String>> {
    match object.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.chars().count() <= MAX_TEXT => Ok(Some(text.clone())),
        Some(Value::String(_)) => Err(invalid(format!("{owner}: `{field}` is longer than {MAX_TEXT} characters"))),
        Some(_) => Err(invalid(format!("{owner}: `{field}` must be a string"))),
    }
}

impl Spec {
    /// Reads `nodes`, `edges` and `direction`. Typed errors name the node or edge (its key, or its
    /// place in the list): a node without a key, a key given twice, an edge to a key no node has,
    /// an unknown field, a shape the board does not have, too many nodes or edges.
    pub fn read(params: &Value) -> Result<Spec> {
        let list = params.get("nodes").and_then(Value::as_array).ok_or_else(|| invalid("`nodes` must be a list of { key, text?, shape? }"))?;
        if list.is_empty() {
            return Err(invalid("`nodes` names no node"));
        }
        if list.len() > MAX_NODES {
            return Err(invalid(format!("board.too-many-objects: `nodes` holds {} nodes, more than {MAX_NODES}", list.len())));
        }
        let mut keys: BTreeMap<String, usize> = BTreeMap::new();
        let mut nodes = Vec::with_capacity(list.len());
        for (index, item) in list.iter().enumerate() {
            let object = item.as_object().ok_or_else(|| invalid(format!("node {index} must be an object {{ key, text?, shape? }}")))?;
            let key = object
                .get("key")
                .and_then(Value::as_str)
                .filter(|key| !key.trim().is_empty())
                .ok_or_else(|| invalid(format!("node {index} needs a `key` (a non-empty string)")))?;
            let owner = format!("node {}", quoted(key));
            if key.chars().count() > MAX_KEY {
                return Err(invalid(format!("{owner}: its key is longer than {MAX_KEY} characters")));
            }
            if let Some(other) = object.keys().find(|field| !NODE_KEYS.contains(&field.as_str())) {
                return Err(invalid(format!("{owner} has no `{}` (a node is {{ key, text?, shapeKind? }})", quoted(other).trim_matches('`'))));
            }
            let text = text_param(object, "text", &owner)?.unwrap_or_else(|| key.to_owned());
            let shape = match object.get("shapeKind") {
                None | Some(Value::Null) => "rectangle".to_owned(),
                Some(Value::String(shape)) if SHAPE_KINDS.contains(&shape.as_str()) => shape.clone(),
                Some(_) => return Err(invalid(format!("{owner}: `shapeKind` must be one of {}", SHAPE_KINDS.join(", ")))),
            };
            if keys.insert(key.to_owned(), index).is_some() {
                return Err(invalid(format!("node key {} is given twice", quoted(key))));
            }
            nodes.push(NodeSpec { key: key.to_owned(), text, shape, roundness: None });
        }
        let given = match params.get("edges") {
            None | Some(Value::Null) => &[][..],
            Some(Value::Array(list)) => list.as_slice(),
            Some(_) => return Err(invalid("`edges` must be a list of { from, to, text? }")),
        };
        if given.len() > MAX_EDGES {
            return Err(invalid(format!("board.too-many-objects: `edges` holds {} edges, more than {MAX_EDGES}", given.len())));
        }
        let mut edges = Vec::with_capacity(given.len());
        for (index, item) in given.iter().enumerate() {
            let owner = format!("edge {index}");
            let object = item.as_object().ok_or_else(|| invalid(format!("{owner} must be an object {{ from, to, text? }}")))?;
            if let Some(other) = object.keys().find(|field| !EDGE_KEYS.contains(&field.as_str())) {
                return Err(invalid(format!("{owner} has no `{}` (an edge is {{ from, to, text? }})", quoted(other).trim_matches('`'))));
            }
            let end = |field: &str| -> Result<usize> {
                let key = object.get(field).and_then(Value::as_str).ok_or_else(|| invalid(format!("{owner} needs `{field}` (a node's key)")))?;
                let verb = if field == "from" { "comes from" } else { "goes to" };
                keys.get(key).copied().ok_or_else(|| invalid(format!("{owner} {verb} {}, which no node has as its key", quoted(key))))
            };
            let (from, to) = (end("from")?, end("to")?);
            let text = text_param(object, "text", &owner)?.unwrap_or_default();
            edges.push(EdgeSpec { from, to, text, look: EdgeLook::default() });
        }
        let direction = direction_of(params)?.unwrap_or(Direction::Down);
        Ok(Spec { nodes, edges, direction })
    }
}

/// The size a node with `text` and `shape` needs: its label wrapped at 200 units (the flowNode
/// label: 16 units, semibold) with room around it, more for a diamond, an ellipse and the shapes
/// whose label takes part of the box, and at least 120 × 56.
pub fn node_size(text: &str, shape: &str) -> Size {
    let style = Style::new(LABEL_SIZE, SEMIBOLD, Family::Sans);
    let natural = layout(text, style, None).iter().map(|line| line.width).fold(0.0, f64::max);
    let lines = layout(text, style, Some(natural.min(NODE_WRAP).max(style.size)));
    let wide = lines.iter().map(|line| line.width).fold(0.0, f64::max).max(style.size);
    let tall = lines.len().max(1) as f64 * style.line_height();
    let (w, h) = match shape {
        // A diamond holds its label where its width and height fractions add to at most 1.
        "diamond" => ((1.6 * wide + 40.0).max(150.0), (2.4 * tall + 24.0).max(84.0)),
        "ellipse" | "summingJunction" | "orJunction" => ((1.42 * wide + 2.0 * PAD).max(MIN_W), (1.42 * tall + 2.0 * PAD).max(64.0)),
        "hexagon" | "octagon" | "parallelogram" | "trapezoid" | "pill" | "manualOperation" | "delay" | "display" => {
            ((wide + 2.0 * PAD + 48.0).max(MIN_W + 20.0), (tall + 2.0 * PAD).max(MIN_H))
        }
        _ if PART_LABEL.contains(&shape) => (((wide + 2.0 * PAD + 4.0) / 0.7).max(140.0), ((tall + 2.0 * PAD) / 0.55).max(72.0)),
        _ => ((wide + 2.0 * PAD + 4.0).max(MIN_W), (tall + 2.0 * PAD).max(MIN_H)),
    };
    Size::new(w.ceil(), h.ceil())
}

/// The box a connector's label is drawn in (scene `connector_drawn`), at `font_size` (14 by
/// default) in `family`.
pub fn connector_label(text: &str, font_size: Option<f64>, family: Option<&str>) -> Size {
    let style = Style::new(font_size.unwrap_or(CONNECTOR_LABEL_SIZE), CONNECTOR_LABEL_WEIGHT, Family::parse(family));
    let lines = layout(text, style, Some(CONNECTOR_LABEL_WRAP));
    let wide = lines.iter().map(|line| line.width).fold(0.0, f64::max);
    Size::new(wide + 12.0, lines.len().max(1) as f64 * style.line_height() + 6.0)
}

/// A node's colours by its shape, as the flowchart template colours them: a decision yellow on
/// orange, a start or end green, a step blue.
pub(crate) fn colors(shape: &str) -> (&'static str, &'static str) {
    match shape {
        "diamond" => ("yellow", "orange"),
        "pill" | "ellipse" => ("green", "green"),
        _ => ("blue", "blue"),
    }
}

/// A bound end on a box at `rect` (unturned) with `outline`, at `anchor`.
pub(crate) fn bound_end(target: &ObjectId, outline: Option<&str>, rect: Rect, anchor: [f64; 2]) -> End {
    End { point: outline_point(outline, rect, 0.0, anchor), binding: Some(Binding { target: target.clone(), anchor }) }
}

pub(crate) fn shifted(rect: Rect, by: Point) -> Rect {
    Rect::new(rect.x0 + by.x, rect.y0 + by.y, rect.x1 + by.x, rect.y1 + by.y)
}

pub(crate) fn inside_range(rect: &Rect) -> Result<()> {
    if [rect.x0, rect.y0, rect.x1, rect.y1].iter().all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE) {
        Ok(())
    } else {
        Err(invalid(format!("the diagram would reach outside ±{MAX_COORDINATE}; give `at` nearer the middle or fewer nodes")))
    }
}

/// A node's shape at `rect` (its fields; its text is written apart): a flow-chart node of its
/// shape, coloured by it.
pub(crate) fn node_fields(node: &NodeSpec, rect: Rect) -> Map<String, Value> {
    let (fill, stroke) = colors(&node.shape);
    let mut fields = Map::new();
    fields.insert("kind".into(), json!("shape"));
    fields.insert("shapeKind".into(), json!(node.shape));
    fields.insert("shapeStyle".into(), json!("flowNode"));
    fields.insert(
        "frame".into(),
        Frame { position: Point::new(rect.x0, rect.y0), size: Some(Size::new(rect.width(), rect.height())), rotation: 0.0 }.to_json(),
    );
    fields.insert("fillColor".into(), kition_board_kdm::color::color_json(fill));
    fields.insert("strokeColor".into(), kition_board_kdm::color::color_json(stroke));
    if let Some(radius) = node.roundness {
        fields.insert("roundness".into(), json!(radius));
    }
    fields
}

/// An edge's connector without its ends, bends and label place: an elbow drawn as its look says.
pub(crate) fn edge_fields(edge: &EdgeSpec) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("kind".into(), json!("connector"));
    fields.insert("connectorKind".into(), json!("elbow"));
    fields.insert("endArrowhead".into(), json!(edge.look.end.unwrap_or("none")));
    if let Some(head) = edge.look.start {
        fields.insert("startArrowhead".into(), json!(head));
    }
    if let Some(dash) = edge.look.dash {
        fields.insert("dashStyle".into(), json!(dash));
    }
    if edge.look.heavy {
        fields.insert("strokeSize".into(), json!("large"));
    }
    fields
}

/// `diagram.add { page?, nodes, edges?, direction?, at? }`: see [`Spec::read`] and [`add_spec`].
pub fn add(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let spec = Spec::read(params)?;
    let at = params::opt_point(params, "at")?;
    let added = add_spec(model, tx, page, &spec, at)?;
    Ok(added.receipt(&spec))
}

/// Makes `spec` on `page`, centred at `at` (else right of the page's content, or near the corner
/// of an empty page), laid out: each node a flow-chart shape of the size its text needs, each edge
/// an elbow connector with an arrowhead bound to the facing sides of its nodes, in front of the
/// nodes. One transaction (the caller's command).
pub fn add_spec(model: &BoardModel, tx: &mut Tx<'_>, page: &PageView, spec: &Spec, at: Option<Point>) -> Result<Added> {
    let nodes: Vec<LayoutNode> =
        spec.nodes.iter().map(|node| LayoutNode { size: node_size(&node.text, &node.shape), outline: Some(node.shape.clone()) }).collect();
    let edges: Vec<LayoutEdge> = spec
        .edges
        .iter()
        .map(|edge| LayoutEdge { from: edge.from, to: edge.to, label: (!edge.text.is_empty()).then(|| connector_label(&edge.text, None, None)) })
        .collect();
    let placed = layered::arrange(&nodes, &edges, spec.direction)?;
    let corner = match at {
        Some(center) => Point::new(center.x - placed.size.w / 2.0, center.y - placed.size.h / 2.0),
        None => model.content_bounds(page).map_or(Point::new(EMPTY_CORNER, EMPTY_CORNER), |bounds| Point::new(bounds.x1 + BESIDE, bounds.y0)),
    };
    let bounds = shifted(Rect::new(0.0, 0.0, placed.size.w, placed.size.h), corner);
    inside_range(&bounds)?;
    let mut list = edit::Appender::new(tx, &page.id)?;
    let mut ids = Vec::with_capacity(spec.nodes.len());
    let mut boxes = Vec::with_capacity(spec.nodes.len());
    for (node, rect) in spec.nodes.iter().zip(&placed.boxes) {
        let rect = shifted(*rect, corner);
        ids.push(crate::elements::create_one(tx, &mut list, node_fields(node, rect), &node.text)?);
        boxes.push(rect);
    }
    let mut connectors = Vec::with_capacity(spec.edges.len());
    for (edge, route) in spec.edges.iter().zip(&placed.routes) {
        let end = |index: usize, anchor: [f64; 2]| -> Result<End> {
            let (Some(id), Some(rect), Some(node)) = (ids.get(index), boxes.get(index), spec.nodes.get(index)) else {
                return Err(invalid("an edge names a node the diagram does not have"));
            };
            Ok(bound_end(id, Some(node.shape.as_str()), *rect, anchor))
        };
        let mut fields = edge_fields(edge);
        fields.insert("start".into(), end(edge.from, route.start)?.to_json());
        fields.insert("end".into(), end(edge.to, route.end)?.to_json());
        if !route.waypoints.is_empty() {
            let points: Vec<Point> = route.waypoints.iter().map(|point| point.offset(corner.x, corner.y)).collect();
            fields.insert("waypoints".into(), Point::list_json(&points));
        }
        if let Some(position) = route.label_position {
            fields.insert("labelPosition".into(), json!(position));
        }
        connectors.push(crate::elements::create_one(tx, &mut list, fields, &edge.text)?);
    }
    Ok(Added { nodes: ids, boxes, edges: connectors, bounds })
}

/// Why tidy leaves an element where it is.
fn reason(model: &BoardModel, element: &Element) -> Option<&'static str> {
    if element.kind == Kind::Frame {
        return Some("frame");
    }
    if element.kind == Kind::Group {
        return Some("group");
    }
    if element.locked {
        return Some("locked");
    }
    if is_node(element) {
        return Some("mind-map");
    }
    if element.rotation.rem_euclid(360.0).abs() > 1e-9 {
        return Some("rotated");
    }
    let mut above = element.parent.clone();
    let mut depth = 0;
    while let Some(parent) = above.and_then(|parent| model.element(&parent)) {
        if parent.kind == Kind::Group {
            return Some("group");
        }
        if parent.locked {
            return Some("locked");
        }
        depth += 1;
        if depth > kition_board_kdm::view::MAX_DEPTH {
            break;
        }
        above = parent.parent.clone();
    }
    None
}

/// Whether tidy lays `element` out as a box (when nothing keeps it where it is).
fn boxed(element: &Element) -> bool {
    matches!(element.kind, Kind::Shape | Kind::Text | Kind::Image | Kind::Card)
}

/// The element a connector end is bound to.
fn target(end: Option<&End>) -> Option<&ObjectId> {
    end.and_then(|end| end.binding.as_ref()).map(|binding| &binding.target)
}

/// Which way most of `edges` run between the centres of `rects` (down on a tie).
fn infer(rects: &[Rect], edges: &[LayoutEdge]) -> Direction {
    let mut votes = [0usize; 4];
    for edge in edges.iter().filter(|edge| edge.from != edge.to) {
        let (Some(a), Some(b)) = (rects.get(edge.from), rects.get(edge.to)) else { continue };
        let (dx, dy) = (b.center().x - a.center().x, b.center().y - a.center().y);
        let slot = if dy.abs() >= dx.abs() {
            if dy > 0.0 {
                0
            } else if dy < 0.0 {
                2
            } else {
                continue;
            }
        } else if dx > 0.0 {
            1
        } else {
            3
        };
        if let Some(vote) = votes.get_mut(slot) {
            *vote += 1;
        }
    }
    let most = votes.iter().copied().max().unwrap_or(0);
    let pick = votes.iter().position(|vote| *vote == most).unwrap_or(0);
    [Direction::Down, Direction::Right, Direction::Up, Direction::Left].get(pick).copied().unwrap_or(Direction::Down)
}

/// `layout.apply { ids?, page?, direction? }` ("Tidy up"): see the module's notes. Answers `moved`
/// (the boxes moved), `updated` (the connectors re-routed and the frames grown) and `skipped` (each
/// element left where it is, with why).
pub fn tidy(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let chosen = match params.get("ids") {
        None | Some(Value::Null) => None,
        Some(_) => Some(params::ids(params, "ids")?),
    };
    let page = match &chosen {
        Some(ids) => {
            if params.get("page").is_some_and(|page| !page.is_null()) {
                return Err(invalid("give `ids` or `page`, not both"));
            }
            params::elements_on_one_page(model, ids)?.1
        }
        None => params::page(model, params, ctx.active_page)?,
    };
    let asked = direction_of(params)?;
    let order: BTreeMap<&ObjectId, usize> = model.elements_of(page).enumerate().map(|(index, element)| (&element.id, index)).collect();
    // The candidates: the selection (a frame's elements for a frame), else every bound end.
    let mut candidates: BTreeSet<(usize, ObjectId)> = BTreeSet::new();
    let mut take = |id: &ObjectId| {
        if let Some(index) = order.get(id) {
            candidates.insert((*index, id.clone()));
        }
    };
    match &chosen {
        Some(ids) => {
            for id in ids {
                match model.element(id) {
                    Some(element) if element.kind == Kind::Frame => model.children(id).iter().for_each(|child| take(&child.id)),
                    Some(element) if element.kind != Kind::Connector && element.kind != Kind::Stroke => take(id),
                    _ => {}
                }
            }
        }
        None => {
            for connector in model.elements_of(page).filter(|element| element.kind == Kind::Connector) {
                let (Some(a), Some(b)) = (target(connector.start.as_ref()), target(connector.end.as_ref())) else { continue };
                if a != b {
                    take(a);
                    take(b);
                }
            }
        }
    }
    let mut skipped: Vec<Value> = Vec::new();
    let mut nodes: Vec<&Element> = Vec::new();
    for (_, id) in &candidates {
        let Some(element) = model.element(id) else { continue };
        match reason(model, element) {
            Some(why) => skipped.push(json!({ "id": id.as_str(), "reason": why })),
            None if boxed(element) => nodes.push(element),
            None => {}
        }
    }
    // Each container's boxes are one layout: the frame they are in, or the page.
    let container =
        |element: &Element| element.parent.clone().filter(|parent| model.element(parent).is_some_and(|parent| parent.kind == Kind::Frame));
    let mut sets: Vec<(Option<ObjectId>, Vec<&Element>)> = Vec::new();
    for element in nodes {
        let home = container(element);
        match sets.iter_mut().find(|(other, _)| *other == home) {
            Some((_, members)) => members.push(element),
            None => sets.push((home, vec![element])),
        }
    }
    let connectors: Vec<&Element> = model
        .elements_of(page)
        .filter(|element| {
            element.kind == Kind::Connector && !element.locked && element.register("connectorRole").and_then(Value::as_str) != Some("mindMapBranch")
        })
        .collect();
    let mut moved: BTreeSet<ObjectId> = BTreeSet::new();
    let mut updated: Vec<ObjectId> = Vec::new();
    for (home, members) in &sets {
        let index: BTreeMap<&ObjectId, usize> = members.iter().enumerate().map(|(at, element)| (&element.id, at)).collect();
        let mut links: Vec<(&Element, usize, usize)> = Vec::new();
        for connector in &connectors {
            let (Some(a), Some(b)) = (target(connector.start.as_ref()), target(connector.end.as_ref())) else { continue };
            if let (Some(from), Some(to)) = (index.get(a), index.get(b)) {
                links.push((*connector, *from, *to));
            }
        }
        // Without a selection, a box takes part only when it is joined to another box of its set.
        let members: Vec<&Element> = if chosen.is_none() {
            let joined: BTreeSet<usize> = links.iter().filter(|(_, from, to)| from != to).flat_map(|(_, from, to)| [*from, *to]).collect();
            members.iter().enumerate().filter(|(at, _)| joined.contains(at)).map(|(_, element)| *element).collect()
        } else {
            members.clone()
        };
        if members.is_empty() {
            continue;
        }
        let index: BTreeMap<&ObjectId, usize> = members.iter().enumerate().map(|(at, element)| (&element.id, at)).collect();
        let links: Vec<(&Element, usize, usize)> = links
            .iter()
            .filter_map(|(connector, _, _)| {
                let from = index.get(target(connector.start.as_ref())?)?;
                let to = index.get(target(connector.end.as_ref())?)?;
                Some((*connector, *from, *to))
            })
            .collect();
        let rects: Vec<Rect> = members.iter().map(|element| model.rect(element).unwrap_or_default()).collect();
        let layout_nodes: Vec<LayoutNode> = members
            .iter()
            .zip(&rects)
            .map(|(element, rect)| LayoutNode { size: Size::new(rect.width(), rect.height()), outline: element.outline_shape().map(str::to_owned) })
            .collect();
        let layout_edges: Vec<LayoutEdge> = links
            .iter()
            .map(|(connector, from, to)| {
                let font = connector.register("fontSize").and_then(Value::as_f64);
                let family = connector.register("fontFamily").and_then(Value::as_str);
                let label = (!connector.text.trim().is_empty()).then(|| connector_label(&connector.text, font, family));
                LayoutEdge { from: *from, to: *to, label }
            })
            .collect();
        let direction = asked.unwrap_or_else(|| infer(&rects, &layout_edges));
        let placed = layered::arrange(&layout_nodes, &layout_edges, direction)?;
        let before = rects.iter().copied().reduce(Rect::union).unwrap_or_default();
        let corner = Point::new(before.x0, before.y0);
        inside_range(&shifted(Rect::new(0.0, 0.0, placed.size.w, placed.size.h), corner))?;
        write_set(tx, &members, &links, &placed, corner, &mut moved, &mut updated)?;
        if let Some(frame) = home.as_ref().and_then(|frame| model.element(frame))
            && let Some(rect) = model.rect(frame)
        {
            let content = placed.boxes.iter().map(|rect| shifted(*rect, corner)).reduce(Rect::union).unwrap_or(rect);
            let needed = Rect::new(content.x0 - FRAME_PAD, content.y0 - FRAME_PAD, content.x1 + FRAME_PAD, content.y1 + FRAME_PAD);
            if !rect.contains_rect(&needed) {
                let grown = rect.union(needed);
                edit::set_position(tx, &frame.id, Point::new(grown.x0, grown.y0))?;
                edit::set_size(tx, &frame.id, Size::new(grown.width(), grown.height()))?;
                moved.insert(frame.id.clone());
                updated.push(frame.id.clone());
            }
        }
    }
    edit::refresh_bound_ends(model, tx, page, &moved)?;
    let boxes: Vec<ObjectId> = moved.iter().filter(|id| model.element(id).is_some_and(|element| element.kind != Kind::Frame)).cloned().collect();
    let boxes = sorted(&order, boxes);
    let updated = sorted(&order, updated);
    Ok(json!({ "moved": edit::id_list(&boxes), "updated": edit::id_list(&updated), "skipped": skipped }))
}

/// `ids` in page order.
fn sorted(order: &BTreeMap<&ObjectId, usize>, ids: Vec<ObjectId>) -> Vec<ObjectId> {
    let mut keyed: Vec<(usize, ObjectId)> = ids.into_iter().map(|id| (order.get(&id).copied().unwrap_or(usize::MAX), id)).collect();
    keyed.sort();
    keyed.dedup();
    keyed.into_iter().map(|(_, id)| id).collect()
}

/// Writes one set's layout: each box's place, each connector's ends, bends and label place, only
/// what changes.
fn write_set(
    tx: &mut Tx<'_>,
    members: &[&Element],
    links: &[(&Element, usize, usize)],
    placed: &Placement,
    corner: Point,
    moved: &mut BTreeSet<ObjectId>,
    updated: &mut Vec<ObjectId>,
) -> Result<()> {
    let boxes: Vec<Rect> = placed.boxes.iter().map(|rect| shifted(*rect, corner)).collect();
    for (element, rect) in members.iter().zip(&boxes) {
        let to = Point::new(rect.x0, rect.y0);
        if element.position.is_none_or(|now| (now.x - to.x).abs() > 1e-9 || (now.y - to.y).abs() > 1e-9) {
            edit::set_position(tx, &element.id, to)?;
            moved.insert(element.id.clone());
        }
    }
    for ((connector, from, to), route) in links.iter().zip(&placed.routes) {
        let mut changed = false;
        for (terminal, current, node, anchor) in [("start", &connector.start, *from, route.start), ("end", &connector.end, *to, route.end)] {
            let (Some(element), Some(rect)) = (members.get(node), boxes.get(node)) else { continue };
            let same = current.as_ref().and_then(|end| end.binding.as_ref()).is_some_and(|binding| binding.anchor == anchor);
            if !same {
                tx.set(&connector.id, terminal, bound_end(&element.id, element.outline_shape(), *rect, anchor).to_json())?;
                changed = true;
            }
        }
        let waypoints: Vec<Point> = route.waypoints.iter().map(|point| point.offset(corner.x, corner.y)).collect();
        if connector.waypoints != waypoints {
            tx.set(&connector.id, "waypoints", if waypoints.is_empty() { Value::Null } else { Point::list_json(&waypoints) })?;
            changed = true;
        }
        let label = route.label_position.map(|position| json!(position));
        if connector.register("labelPosition").filter(|value| !value.is_null()) != label.as_ref() {
            tx.set(&connector.id, "labelPosition", label.unwrap_or(Value::Null))?;
            changed = true;
        }
        if changed {
            updated.push(connector.id.clone());
        }
    }
    Ok(())
}
