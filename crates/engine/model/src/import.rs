//! Diagrams from text (design note 5.1):
//! `diagram.import { format, text, at?, page? }` reads a Markdown outline (`outline`, see
//! [`crate::markdown`]) into one mind map, or a Mermaid flowchart (`mermaid`, see
//! [`crate::mermaid`]) into a laid-out flow chart, in one command and one undo step. The editor's
//! Insert › From text… and an agent use the same parser and the same writer; the editor's preview
//! (`diagram.getPreview`, in the binding) runs [`read`] and [`place`] on a scratch board, so what it
//! shows is what the import makes.
//!
//! **A flowchart's subgraphs are laid out as blocks.** Each subgraph is laid out on its own (its
//! nodes, its own subgraphs as blocks, the edges among them) with `diagram.add`'s layered layout,
//! then framed: a frame with the subgraph's title, 32 units of room around the layout and room for
//! the title above it. In the layout around it the subgraph is one box of the frame's size, so a
//! frame overlaps no other frame and no node outside it, and nested subgraphs are frames in frames.
//! An edge between two nodes of one layout is routed by that layout; an edge into or out of a
//! subgraph is placed by the layout around it (between the frames) and drawn as an automatic elbow
//! between the facing sides of its two nodes. A frame holds its nodes, and the connectors between
//! two of them (`parent`).
//!
//! **Limits:** the text at most [`MAX_SOURCE`] characters; `diagram.add`'s 500 nodes, 1000 edges,
//! keys of 200 and texts of 1000 characters; subgraphs at most 8 deep. A refusal names the line and
//! changes nothing; the same text gives the same board.

use kition_board_kdm::{BoardModel, Frame, PageView, Point, Rect, Size};
use kition_kit::kdm::{ObjectId, Tx};
use serde_json::{Map, Value, json};

use crate::Ctx;
use crate::diagram::{self, BESIDE, EMPTY_CORNER, connector_label, edge_fields, node_fields, node_size, shifted};
use crate::edit;
use crate::layered::{self, Direction, LayoutEdge, LayoutNode, Placement};
use crate::markdown::{self, Tree};
use crate::mermaid::{self, Flow};
use crate::params::{self, Result, invalid};

/// The formats `diagram.import` reads.
pub const FORMATS: &[&str] = &["outline", "mermaid"];
/// The longest text it reads, in characters.
pub const MAX_SOURCE: usize = 100_000;
/// The room a subgraph's frame keeps around its layout, and the room above it for its title.
const FRAME_PAD: f64 = 32.0;
const TITLE_ROOM: f64 = 28.0;
/// The content of a subgraph with no node.
const EMPTY_GROUP: Size = Size { w: 160.0, h: 80.0 };

/// A text read: an outline's tree or a flowchart.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    Outline(Tree),
    Mermaid(Flow),
}

/// Reads `format` and `text`. Typed errors: an unknown format, a text too long, and the parser's
/// (which name the line).
pub fn read(params: &Value) -> Result<Parsed> {
    let format = params.get("format").and_then(Value::as_str).ok_or_else(|| invalid(format!("`format` must be one of {}", FORMATS.join(", "))))?;
    let text = params::string(params, "text")?;
    if text.chars().count() > MAX_SOURCE {
        return Err(invalid(format!("`text` is longer than {MAX_SOURCE} characters")));
    }
    match format {
        "outline" => markdown::parse(text).map(Parsed::Outline),
        "mermaid" => mermaid::parse(text).map(Parsed::Mermaid),
        other => Err(invalid(format!("`format` must be one of {}, not {}", FORMATS.join(", "), markdown::snippet(other)))),
    }
}

/// `diagram.import { format, text, at?, page? }`: see the module's notes.
pub fn import(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let parsed = read(params)?;
    let at = params::opt_point(params, "at")?;
    place(model, tx, page, &parsed, at)
}

/// Makes what `parsed` describes on `page`, centred at `at` (else right of the page's content), and
/// answers the receipt: `format`, `created` (everything made, in the order made), `box`, `ignored`
/// (how many lines had styling that was left out: a flowchart's `classDef`, `style`, `linkStyle`,
/// `class` and `:::` classes; 0 for an outline), and for an outline `root`, `nodes` (in the
/// outline's order) and `branches`; for a flowchart `nodes` (each id's element), `edges` (in the
/// order written) and `frames` (each subgraph's frame).
pub fn place(model: &BoardModel, tx: &mut Tx<'_>, page: &PageView, parsed: &Parsed, at: Option<Point>) -> Result<Value> {
    match parsed {
        Parsed::Outline(tree) => {
            let items: Vec<(String, Option<usize>)> = tree.items.iter().map(|item| (item.text.clone(), item.parent)).collect();
            let made = crate::mindmap::add_tree(model, tx, page, &items, at)?;
            let mut created: Vec<ObjectId> = made.nodes.first().cloned().into_iter().collect();
            for (branch, node) in made.branches.iter().zip(made.nodes.iter().skip(1)) {
                created.push(branch.clone());
                created.push(node.clone());
            }
            Ok(json!({
                "format": "outline",
                "created": edit::id_list(&created),
                "root": made.nodes.first().map(ObjectId::as_str),
                "nodes": edit::id_list(&made.nodes),
                "branches": edit::id_list(&made.branches),
                "area": made.bounds.to_area(),
                "ignored": 0,
            }))
        }
        Parsed::Mermaid(flow) => place_flow(model, tx, page, flow, at),
    }
}

/// One member of a layout: a node, or a subgraph laid out as a block.
enum Member {
    Node(usize),
    Group(usize, Box<Block>),
}

/// A laid-out subgraph (or the whole chart): its members, their placement, where the layout sits in
/// the block and the frame's box in it (none for the whole chart), the block's size, and the edges
/// that were routed in this layout (index into the chart's edges, and into the placement's routes).
struct Block {
    members: Vec<Member>,
    placed: Placement,
    origin: Point,
    frame: Option<Rect>,
    size: Size,
    routed: Vec<(usize, usize)>,
    direction: Direction,
}

/// The subgraphs `node` is in, innermost first.
fn groups_of(flow: &Flow, node: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = flow.member.get(node).copied().flatten();
    while let Some(group) = at {
        if out.contains(&group) || out.len() > mermaid::MAX_GROUP_DEPTH {
            break;
        }
        out.push(group);
        at = flow.groups.get(group).and_then(|found| found.parent);
    }
    out
}

/// Which member of the layout of `group` (`None`: the whole chart) holds `node`: the node itself
/// (`Ok(true)`, the index) or a subgraph (`Ok(false)`); `None` when the node is outside it.
fn locate(chains: &[Vec<usize>], group: Option<usize>, node: usize) -> Option<(bool, usize)> {
    let chain = chains.get(node)?;
    match group {
        None => Some(match chain.last() {
            Some(outer) => (false, *outer),
            None => (true, node),
        }),
        Some(group) => {
            let at = chain.iter().position(|found| *found == group)?;
            Some(match at.checked_sub(1).and_then(|inner| chain.get(inner)) {
                Some(inner) => (false, *inner),
                None => (true, node),
            })
        }
    }
}

/// Lays out `group` (`None`: the whole chart) growing `direction` unless it has its own.
fn lay(flow: &Flow, chains: &[Vec<usize>], group: Option<usize>, direction: Direction, depth: usize) -> Result<Block> {
    if depth > mermaid::MAX_GROUP_DEPTH {
        return Err(invalid("subgraphs nest too deep"));
    }
    let direction = group.and_then(|group| flow.groups.get(group)).and_then(|found| found.direction).unwrap_or(direction);
    // The members in the order they were first written: nodes, and subgraphs by their line.
    let mut order: Vec<(usize, bool, usize)> = Vec::new();
    for (node, member) in flow.member.iter().enumerate() {
        if *member == group {
            order.push((flow.node_lines.get(node).copied().unwrap_or(0), false, node));
        }
    }
    for (index, found) in flow.groups.iter().enumerate() {
        if found.parent == group {
            order.push((found.line, true, index));
        }
    }
    order.sort_unstable();
    let mut members = Vec::with_capacity(order.len());
    let mut nodes = Vec::with_capacity(order.len());
    for (_, is_group, index) in order {
        if is_group {
            let block = lay(flow, chains, Some(index), direction, depth + 1)?;
            nodes.push(LayoutNode { size: block.size, outline: None });
            members.push(Member::Group(index, Box::new(block)));
        } else {
            let node = flow.spec.nodes.get(index).ok_or_else(|| invalid("a node is missing"))?;
            nodes.push(LayoutNode { size: node_size(&node.text, &node.shape), outline: Some(node.shape.clone()) });
            members.push(Member::Node(index));
        }
    }
    let slot = |is_node: bool, index: usize| {
        members.iter().position(|member| match member {
            Member::Node(node) => is_node && *node == index,
            Member::Group(found, _) => !is_node && *found == index,
        })
    };
    let mut edges = Vec::new();
    let mut routed = Vec::new();
    for (index, edge) in flow.spec.edges.iter().enumerate() {
        let (Some(a), Some(b)) = (locate(chains, group, edge.from), locate(chains, group, edge.to)) else { continue };
        // An edge inside one subgraph is that subgraph's.
        if a == b && !a.0 {
            continue;
        }
        let (Some(from), Some(to)) = (slot(a.0, a.1), slot(b.0, b.1)) else { continue };
        if a.0 && b.0 {
            routed.push((index, edges.len()));
        }
        edges.push(LayoutEdge { from, to, label: (!edge.text.is_empty()).then(|| connector_label(&edge.text, None, None)) });
    }
    let placed = if nodes.is_empty() {
        Placement { boxes: Vec::new(), routes: Vec::new(), size: EMPTY_GROUP }
    } else {
        layered::arrange(&nodes, &edges, direction)?
    };
    let (origin, frame, size) = match group {
        None => (Point::new(0.0, 0.0), None, placed.size),
        Some(_) => {
            let w = placed.size.w + 2.0 * FRAME_PAD;
            let h = placed.size.h + 2.0 * FRAME_PAD;
            (Point::new(FRAME_PAD, TITLE_ROOM + FRAME_PAD), Some(Rect::new(0.0, TITLE_ROOM, w, TITLE_ROOM + h)), Size::new(w, TITLE_ROOM + h))
        }
    };
    Ok(Block { members, placed, origin, frame, size, routed, direction })
}

/// What the writer made and learned: each node's id and box, each subgraph's frame, each edge's
/// route (with the offset of its layout) and the direction of the layout that joined its ends.
struct Written {
    created: Vec<ObjectId>,
    nodes: Vec<Option<(ObjectId, Rect)>>,
    frames: Vec<Option<ObjectId>>,
    routes: Vec<Option<(layered::Route, Point)>>,
    joined: Vec<Direction>,
}

/// Writes `block` with its layout's top-left corner at `offset`, inside `frame` (the subgraph's frame,
/// when it has one, is written first, so it is drawn behind what it holds).
#[allow(clippy::too_many_arguments)]
fn write_block(
    tx: &mut Tx<'_>,
    list: &mut edit::Appender,
    flow: &Flow,
    block: &Block,
    offset: Point,
    parent: Option<&ObjectId>,
    group: Option<usize>,
    out: &mut Written,
) -> Result<()> {
    let mut inner = parent.cloned();
    if let (Some(rect), Some(group)) = (block.frame, group) {
        let rect = shifted(rect, offset);
        let mut fields = Map::new();
        fields.insert("kind".into(), json!("frame"));
        fields.insert(
            "frame".into(),
            Frame { position: Point::new(rect.x0, rect.y0), size: Some(Size::new(rect.width(), rect.height())), rotation: 0.0 }.to_json(),
        );
        if let Some(parent) = parent {
            fields.insert("parent".into(), json!(parent.as_str()));
        }
        let title = flow.groups.get(group).map(|found| found.title.as_str()).unwrap_or_default();
        let frame = crate::elements::create_one(tx, list, fields, title)?;
        out.created.push(frame.clone());
        if let Some(slot) = out.frames.get_mut(group) {
            *slot = Some(frame.clone());
        }
        inner = Some(frame);
    }
    // The direction of the layout that joins an edge's ends: the deepest that holds both
    // (a subgraph inside this one writes its own after this).
    for (index, edge) in flow.spec.edges.iter().enumerate() {
        let holds = |node: usize| group.is_none_or(|group| groups_of(flow, node).contains(&group));
        if holds(edge.from)
            && holds(edge.to)
            && let Some(slot) = out.joined.get_mut(index)
        {
            *slot = block.direction;
        }
    }
    let corner = offset.offset(block.origin.x, block.origin.y);
    for (member, rect) in block.members.iter().zip(&block.placed.boxes) {
        let rect = shifted(*rect, corner);
        match member {
            Member::Node(index) => {
                let node = flow.spec.nodes.get(*index).ok_or_else(|| invalid("a node is missing"))?;
                let mut fields = node_fields(node, rect);
                if let Some(frame) = &inner {
                    fields.insert("parent".into(), json!(frame.as_str()));
                }
                let id = crate::elements::create_one(tx, list, fields, &node.text)?;
                out.created.push(id.clone());
                if let Some(slot) = out.nodes.get_mut(*index) {
                    *slot = Some((id, rect));
                }
            }
            Member::Group(index, child) => write_block(tx, list, flow, child, Point::new(rect.x0, rect.y0), inner.as_ref(), Some(*index), out)?,
        }
    }
    for (edge, route) in &block.routed {
        if let (Some(slot), Some(found)) = (out.routes.get_mut(*edge), block.placed.routes.get(*route)) {
            *slot = Some((found.clone(), corner));
        }
    }
    Ok(())
}

/// The anchors of an edge drawn between the facing sides of `from` and `to`, for a layout growing
/// `direction`: out of the side it grows toward and into the other's opposite side, or the other
/// way round when `to` lies back against the direction.
fn facing(from: Rect, to: Rect, direction: Direction) -> ([f64; 2], [f64; 2]) {
    let (a, b) = (from.center(), to.center());
    let forward = match direction {
        Direction::Down => b.y >= a.y,
        Direction::Up => b.y <= a.y,
        Direction::Right => b.x >= a.x,
        Direction::Left => b.x <= a.x,
    };
    let (out, into) = match direction {
        Direction::Down => ([0.5, 1.0], [0.5, 0.0]),
        Direction::Up => ([0.5, 0.0], [0.5, 1.0]),
        Direction::Right => ([1.0, 0.5], [0.0, 0.5]),
        Direction::Left => ([0.0, 0.5], [1.0, 0.5]),
    };
    if forward { (out, into) } else { (into, out) }
}

/// The deepest subgraph that holds both nodes.
fn common_group(flow: &Flow, a: usize, b: usize) -> Option<usize> {
    let outer = groups_of(flow, b);
    groups_of(flow, a).into_iter().find(|group| outer.contains(group))
}

fn place_flow(model: &BoardModel, tx: &mut Tx<'_>, page: &PageView, flow: &Flow, at: Option<Point>) -> Result<Value> {
    let chains: Vec<Vec<usize>> = (0..flow.spec.nodes.len()).map(|node| groups_of(flow, node)).collect();
    let block = lay(flow, &chains, None, flow.spec.direction, 0)?;
    let corner = match at {
        Some(center) => Point::new(center.x - block.size.w / 2.0, center.y - block.size.h / 2.0),
        None => model.content_bounds(page).map_or(Point::new(EMPTY_CORNER, EMPTY_CORNER), |bounds| Point::new(bounds.x1 + BESIDE, bounds.y0)),
    };
    let bounds = shifted(Rect::new(0.0, 0.0, block.size.w, block.size.h), corner);
    diagram::inside_range(&bounds)?;
    let mut list = edit::Appender::new(tx, &page.id)?;
    let mut out = Written {
        created: Vec::new(),
        nodes: vec![None; flow.spec.nodes.len()],
        frames: vec![None; flow.groups.len()],
        routes: vec![None; flow.spec.edges.len()],
        joined: vec![flow.spec.direction; flow.spec.edges.len()],
    };
    write_block(tx, &mut list, flow, &block, corner, None, None, &mut out)?;
    let mut edges = Vec::with_capacity(flow.spec.edges.len());
    for (index, edge) in flow.spec.edges.iter().enumerate() {
        let (Some(Some((from, from_rect))), Some(Some((to, to_rect))), Some(from_node), Some(to_node)) =
            (out.nodes.get(edge.from), out.nodes.get(edge.to), flow.spec.nodes.get(edge.from), flow.spec.nodes.get(edge.to))
        else {
            return Err(invalid("an edge names a node the chart does not have"));
        };
        let mut fields = edge_fields(edge);
        let route = out.routes.get(index).cloned().flatten();
        let (start, end) = match &route {
            Some((route, _)) => (route.start, route.end),
            None => facing(*from_rect, *to_rect, out.joined.get(index).copied().unwrap_or(flow.spec.direction)),
        };
        fields.insert("start".into(), diagram::bound_end(from, Some(from_node.shape.as_str()), *from_rect, start).to_json());
        fields.insert("end".into(), diagram::bound_end(to, Some(to_node.shape.as_str()), *to_rect, end).to_json());
        if let Some((route, at)) = &route {
            if !route.waypoints.is_empty() {
                let points: Vec<Point> = route.waypoints.iter().map(|point| point.offset(at.x, at.y)).collect();
                fields.insert("waypoints".into(), Point::list_json(&points));
            }
            if let Some(position) = route.label_position {
                fields.insert("labelPosition".into(), json!(position));
            }
        }
        if let Some(frame) = common_group(flow, edge.from, edge.to).and_then(|group| out.frames.get(group).cloned().flatten()) {
            fields.insert("parent".into(), json!(frame.as_str()));
        }
        let id = crate::elements::create_one(tx, &mut list, fields, &edge.text)?;
        out.created.push(id.clone());
        edges.push(id);
    }
    let nodes: Map<String, Value> = flow
        .spec
        .nodes
        .iter()
        .zip(&out.nodes)
        .filter_map(|(node, made)| made.as_ref().map(|(id, _)| (node.key.clone(), json!(id.as_str()))))
        .collect();
    let frames: Map<String, Value> =
        flow.groups.iter().zip(&out.frames).filter_map(|(group, made)| made.as_ref().map(|id| (group.key.clone(), json!(id.as_str())))).collect();
    Ok(json!({
        "format": "mermaid",
        "created": edit::id_list(&out.created),
        "nodes": nodes,
        "edges": edit::id_list(&edges),
        "frames": frames,
        "area": bounds.to_area(),
        "ignored": flow.ignored,
    }))
}
