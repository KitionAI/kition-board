//! The layered layout behind `diagram.add` and `layout.apply`: boxes and the connectors between them placed without coordinates from the caller, the way a
//! flow chart is drawn by hand. It reads nothing of the board; [`arrange`] answers where each box
//! goes and how each connector runs, the diagram's top-left corner at (0, 0).
//!
//! The steps (a Sugiyama layout; no code taken from another project):
//!
//! 1. Loops (an edge from a node to itself) are set aside; the other edges split the nodes into
//!    connected parts, each laid out on its own.
//! 2. Cycles are broken for the layering only: a depth-first walk in input order turns each edge
//!    that goes back to a node still on its path. Such an edge is drawn the other way round (it
//!    leaves its node's top and enters the other's bottom); every edge keeps its direction.
//! 3. Layers by longest path from the sources; a source moves down next to its nearest successor;
//!    empty layers are closed.
//! 4. An edge across several layers passes a point in each layer between (a dummy), so it runs
//!    through the gaps between boxes, never through one.
//! 5. Order in a layer: barycentre sweeps, down and up, [`SWEEPS`] in all, keeping the order with
//!    the fewest crossings (counted exactly).
//! 6. Across: each item at the mean of its neighbours in the layer before, as close to it as the
//!    gaps allow ([`NODE_GAP`] between boxes, [`DUMMY_GAP`] beside a dummy; pooling adjacent
//!    violators finds the closest arrangement), [`PASSES`] passes down and up, then one with both.
//!    A long edge's dummies then move to one line (its start's, its end's, or theirs) where every
//!    one of them fits there, so it runs straight.
//! 7. Ends: the connectors leaving a box's bottom (its side facing the next layer) and entering its
//!    top are spread along that side in the order of where they go, so they never cross at the box.
//! 8. Turns: where a connector crosses a gap sideways it turns twice. A connector between
//!    neighbouring layers turns halfway between its ends (an automatic elbow, no bends stored),
//!    unless its turn would share a line with another turn in that gap: then every turn there gets a
//!    track of its own, as a long connector's turns always do, ordered so that they do not cross;
//!    those connectors get their turns as bends. An automatic elbow is given its turns as bends too
//!    when the straight line between its ends (what `board_check` measures) would pass through a box.
//!    A loop leaves the box's far side and comes back to it.
//!    Along: a layer as deep as its deepest box, boxes centred in it. A gap is [`LAYER_GAP`], or more
//!    where a turn needs room: a halfway turn (with its label) stays [`TURN_MARGIN`] clear of both
//!    layers, tracks are [`TRACK`] apart, or a label's length apart where a track carries a label.
//! 9. Parts side by side, in input order, [`PART_GAP`] apart; single nodes in a grid after them.
//!
//! The layout is worked out growing down, then turned to the direction asked. The same input gives
//! the same placement: ties go by input order and no hash order reaches the result.

use std::collections::{BTreeMap, BTreeSet};

use kition_board_kdm::geometry::segment_crosses;
use kition_board_kdm::outline::outline_point;
use kition_board_kdm::{Point, Rect, Size};

use crate::params::{Result, invalid};

/// The most dummies (an edge's passage through a layer) one layout makes.
pub const MAX_DUMMIES: usize = 20_000;
/// Between two boxes of a layer.
pub const NODE_GAP: f64 = 40.0;
/// Between a dummy and its neighbour in a layer.
pub const DUMMY_GAP: f64 = 24.0;
/// The least gap between two layers.
pub const LAYER_GAP: f64 = 60.0;
/// Between two parts that share no edge.
pub const PART_GAP: f64 = 80.0;
/// How far a connector's turn (and its label) stays from the boxes of the layers it joins.
pub const TURN_MARGIN: f64 = 12.0;
/// The least distance between two tracks in a gap.
pub const TRACK: f64 = 14.0;
/// How far a loop reaches past its box, and the step between a box's loops.
pub const LOOP: f64 = 28.0;
pub const LOOP_STEP: f64 = 16.0;
/// Ordering sweeps and placing passes.
pub const SWEEPS: usize = 12;
pub const PASSES: usize = 8;

/// Where a diagram grows: its edges run down, right, up or left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Down,
    Right,
    Up,
    Left,
}

/// The directions' names, in the schema's order.
pub const DIRECTIONS: &[&str] = &["down", "right", "up", "left"];

impl Direction {
    pub fn parse(text: &str) -> Option<Direction> {
        match text {
            "down" => Some(Direction::Down),
            "right" => Some(Direction::Right),
            "up" => Some(Direction::Up),
            "left" => Some(Direction::Left),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Right => "right",
            Direction::Up => "up",
            Direction::Left => "left",
        }
    }

    /// Whether the layers run across the board (left or right), so a box's width is along them.
    fn across(self) -> bool {
        matches!(self, Direction::Right | Direction::Left)
    }
}

/// A box the layout places: its size on the board and the outline its connector ends meet (a
/// shape's `shapeKind`; `None` for a box).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutNode {
    pub size: Size,
    pub outline: Option<String>,
}

/// A connector the layout routes, from node `from` to node `to` (the same node: a loop), with its
/// label's box when it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutEdge {
    pub from: usize,
    pub to: usize,
    pub label: Option<Size>,
}

/// How one connector runs: the anchors of its two ends on their boxes (`[0..1, 0..1]`), its bends
/// (empty: an automatic elbow) and where its label goes along it (`None`: the middle).
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub waypoints: Vec<Point>,
    pub label_position: Option<f64>,
}

/// What [`arrange`] answers: each node's box and each edge's route, in input order, and the size
/// of the whole, its top-left corner at (0, 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub boxes: Vec<Rect>,
    pub routes: Vec<Route>,
    pub size: Size,
}

fn at<T: Copy + Default>(list: &[T], index: usize) -> T {
    list.get(index).copied().unwrap_or_default()
}

fn put<T>(list: &mut [T], index: usize, value: T) {
    if let Some(slot) = list.get_mut(index) {
        *slot = value;
    }
}

/// Changes one slot by `change`.
fn update<T: Copy + Default>(list: &mut [T], index: usize, change: impl FnOnce(T) -> T) {
    if let Some(slot) = list.get_mut(index) {
        *slot = change(*slot);
    }
}

fn items(list: &[Vec<usize>], index: usize) -> &[usize] {
    list.get(index).map_or(&[], Vec::as_slice)
}

/// A box's extent across the layers and along them, in the layout's own frame (growing down).
fn extents(size: Size, direction: Direction) -> (f64, f64) {
    if direction.across() { (size.h, size.w) } else { (size.w, size.h) }
}

/// An anchor in the layout's frame (across, along) as the anchor on the board's box.
fn board_anchor(anchor: [f64; 2], direction: Direction) -> [f64; 2] {
    let [c, m] = anchor;
    match direction {
        Direction::Down => [c, m],
        Direction::Up => [c, 1.0 - m],
        Direction::Right => [m, c],
        Direction::Left => [1.0 - m, c],
    }
}

/// Where `anchor` (the layout's frame) puts a connector end on a box of `size` with `outline`,
/// relative to the box's corner, in the layout's frame: the board's own `outline_point`.
fn port(size: Size, outline: Option<&str>, anchor: [f64; 2], direction: Direction) -> Point {
    let local = outline_point(outline, Rect::new(0.0, 0.0, size.w, size.h), 0.0, board_anchor(anchor, direction));
    let (_, along) = extents(size, direction);
    match direction {
        Direction::Down => local,
        Direction::Up => Point::new(local.x, along - local.y),
        Direction::Right => Point::new(local.y, local.x),
        Direction::Left => Point::new(local.y, along - local.x),
    }
}

/// The label's extent along the layers' direction and across it.
fn label_along(label: Size, direction: Direction) -> f64 {
    if direction.across() { label.w } else { label.h }
}

fn label_across(label: Size, direction: Direction) -> f64 {
    if direction.across() { label.h } else { label.w }
}

/// How far a box's loop `index` reaches past its far side, its loops' labels `half` wide.
fn loop_reach(index: usize, half: f64) -> f64 {
    LOOP + LOOP_STEP * index as f64 + half
}

/// A route's points without repeats and without points a straight run passes through.
fn simplified(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for point in points {
        if out.last().is_some_and(|last| (last.x - point.x).abs() < 1e-9 && (last.y - point.y).abs() < 1e-9) {
            continue;
        }
        if out.len() >= 2
            && let (Some(a), Some(b)) = (out.get(out.len() - 2).copied(), out.last().copied())
            && (((a.x - b.x).abs() < 1e-9 && (b.x - point.x).abs() < 1e-9) || ((a.y - b.y).abs() < 1e-9 && (b.y - point.y).abs() < 1e-9))
        {
            out.pop();
        }
        out.push(point);
    }
    out
}

fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|pair| if let [a, b] = pair { (b.x - a.x).hypot(b.y - a.y) } else { 0.0 }).sum()
}

/// What the layout knows of every node and edge.
struct Graph<'a> {
    nodes: &'a [LayoutNode],
    edges: &'a [LayoutEdge],
    direction: Direction,
    /// Each node's extents (across, along).
    dims: Vec<(f64, f64)>,
    /// Each node's loops (edge indices) and how wide their widest label is.
    loops: Vec<Vec<usize>>,
    loop_half: Vec<f64>,
}

impl Graph<'_> {
    fn dim(&self, node: usize) -> (f64, f64) {
        self.dims.get(node).copied().unwrap_or_default()
    }

    /// The room a node's loops take past its far side.
    fn loop_room(&self, node: usize) -> f64 {
        let count = items(&self.loops, node).len();
        if count == 0 { 0.0 } else { loop_reach(count - 1, at(&self.loop_half, node)) + at(&self.loop_half, node) }
    }

    fn port(&self, node: usize, anchor: [f64; 2]) -> Point {
        let Some(item) = self.nodes.get(node) else { return Point::default() };
        port(item.size, item.outline.as_deref(), anchor, self.direction)
    }
}

/// One edge's route in a part: the edge, its start and end anchors (the layout's frame), every
/// point it passes (its ends included) and its label's place along it.
struct Run {
    edge: usize,
    start: [f64; 2],
    end: [f64; 2],
    points: Vec<Point>,
    label: Option<f64>,
}

/// One part laid out in the layout's frame, its left edge at 0 and its top at 0.
struct Laid {
    /// Each node's box corner (across, along).
    corners: Vec<(usize, Point)>,
    /// Each edge's route from its own start to its end.
    routes: Vec<Run>,
    width: f64,
    height: f64,
}

/// Places `nodes` and routes `edges` growing in `direction` (see the module's notes). Errors: an
/// edge naming no node, or more than [`MAX_DUMMIES`] layer passages in all (typed
/// `invalid-params`); nothing else fails.
pub fn arrange(nodes: &[LayoutNode], edges: &[LayoutEdge], direction: Direction) -> Result<Placement> {
    let count = nodes.len();
    if edges.iter().any(|edge| edge.from >= count || edge.to >= count) {
        return Err(invalid("an edge names a node the diagram does not have"));
    }
    let mut loops: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (index, edge) in edges.iter().enumerate().filter(|(_, edge)| edge.from == edge.to) {
        if let Some(list) = loops.get_mut(edge.from) {
            list.push(index);
        }
    }
    let loop_half = loops
        .iter()
        .map(|list| {
            list.iter()
                .filter_map(|index| edges.get(*index).and_then(|edge| edge.label))
                .map(|label| label_across(label, direction) / 2.0)
                .fold(0.0, f64::max)
        })
        .collect();
    let graph = Graph { nodes, edges, direction, dims: nodes.iter().map(|node| extents(node.size, direction)).collect(), loops, loop_half };
    // Parts: nodes joined by edges (union by the smaller index, so a part is named by its first).
    let mut leader: Vec<usize> = (0..count).collect();
    let find = |leader: &mut Vec<usize>, mut node: usize| {
        let mut steps = 0;
        while at(leader, node) != node && steps <= count {
            let up = at(leader, at(leader, node));
            put(leader, node, up);
            node = up;
            steps += 1;
        }
        node
    };
    for edge in edges.iter().filter(|edge| edge.from != edge.to) {
        let (a, b) = (find(&mut leader, edge.from), find(&mut leader, edge.to));
        put(&mut leader, a.max(b), a.min(b));
    }
    let mut parts: BTreeMap<usize, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for node in 0..count {
        let root = find(&mut leader, node);
        parts.entry(root).or_default().0.push(node);
    }
    for (index, edge) in edges.iter().enumerate().filter(|(_, edge)| edge.from != edge.to) {
        let root = find(&mut leader, edge.from);
        parts.entry(root).or_default().1.push(index);
    }
    let mut dummies = 0usize;
    let mut many = Vec::new();
    let mut single = Vec::new();
    for (members, links) in parts.values() {
        let laid = lay_part(&graph, members, links, &mut dummies)?;
        if members.len() == 1 && links.is_empty() {
            single.push(laid);
        } else {
            many.push(laid);
        }
    }
    // Parts side by side, then the single nodes in a grid of about as many columns as rows.
    let mut placed: Vec<(Laid, Point)> = Vec::new();
    let mut cursor = 0.0;
    for laid in many {
        let width = laid.width;
        placed.push((laid, Point::new(cursor, 0.0)));
        cursor += width + PART_GAP;
    }
    let mut columns = 1usize;
    while columns.saturating_mul(columns) < single.len() {
        columns += 1;
    }
    let mut row_top = 0.0;
    let mut row: Vec<Laid> = Vec::new();
    let flush = |row: &mut Vec<Laid>, row_top: &mut f64, placed: &mut Vec<(Laid, Point)>| {
        let tallest = row.iter().map(|laid| laid.height).fold(0.0, f64::max);
        let mut left = cursor;
        for laid in row.drain(..) {
            let width = laid.width;
            placed.push((laid, Point::new(left, *row_top)));
            left += width + NODE_GAP;
        }
        *row_top += tallest + LAYER_GAP;
    };
    for laid in single {
        row.push(laid);
        if row.len() == columns {
            flush(&mut row, &mut row_top, &mut placed);
        }
    }
    if !row.is_empty() {
        flush(&mut row, &mut row_top, &mut placed);
    }
    let across = placed.iter().map(|(laid, at)| at.x + laid.width).fold(0.0, f64::max);
    let along = placed.iter().map(|(laid, at)| at.y + laid.height).fold(0.0, f64::max);
    let to_board = |point: Point| match direction {
        Direction::Down => point,
        Direction::Up => Point::new(point.x, along - point.y),
        Direction::Right => Point::new(point.y, point.x),
        Direction::Left => Point::new(along - point.y, point.x),
    };
    let mut boxes = vec![Rect::default(); count];
    let mut routes = vec![Route { start: [0.5, 0.5], end: [0.5, 0.5], waypoints: Vec::new(), label_position: None }; edges.len()];
    for (laid, offset) in &placed {
        for (node, corner) in &laid.corners {
            let (w, h) = graph.dim(*node);
            let a = to_board(Point::new(offset.x + corner.x, offset.y + corner.y));
            let b = to_board(Point::new(offset.x + corner.x + w, offset.y + corner.y + h));
            put(&mut boxes, *node, Rect::new(a.x, a.y, b.x, b.y));
        }
        for run in &laid.routes {
            let inner = run.points.get(1..run.points.len().saturating_sub(1)).unwrap_or_default();
            let route = Route {
                start: board_anchor(run.start, direction),
                end: board_anchor(run.end, direction),
                waypoints: inner.iter().map(|point| to_board(Point::new(offset.x + point.x, offset.y + point.y))).collect(),
                label_position: run.label,
            };
            put(&mut routes, run.edge, route);
        }
    }
    let size = if direction.across() { Size::new(along, across) } else { Size::new(across, along) };
    Ok(Placement { boxes, routes, size })
}

/// Lays out one part: its `members` (node indices, ascending) and `links` (edge indices of the
/// edges between them, ascending, no loops).
fn lay_part(graph: &Graph<'_>, members: &[usize], links: &[usize], dummies: &mut usize) -> Result<Laid> {
    let count = members.len();
    let local: BTreeMap<usize, usize> = members.iter().enumerate().map(|(index, node)| (*node, index)).collect();
    // Each link as (edge, from, to) in the part's own indices.
    let ends: Vec<(usize, usize, usize)> = links
        .iter()
        .filter_map(|index| {
            let edge = graph.edges.get(*index)?;
            Some((*index, *local.get(&edge.from)?, *local.get(&edge.to)?))
        })
        .collect();
    // 2. Cycles: an edge back to a node on the walk's path is reversed for the layering.
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
    for (link, (_, from, to)) in ends.iter().enumerate() {
        if let Some(list) = out.get_mut(*from) {
            list.push((link, *to));
        }
    }
    let mut state = vec![0u8; count];
    let mut reversed = vec![false; ends.len()];
    for root in 0..count {
        if at(&state, root) != 0 {
            continue;
        }
        put(&mut state, root, 1);
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some((node, next)) = stack.last().copied() {
            match out.get(node).and_then(|list| list.get(next)).copied() {
                Some((link, to)) => {
                    if let Some(top) = stack.last_mut() {
                        top.1 += 1;
                    }
                    match at(&state, to) {
                        0 => {
                            put(&mut state, to, 1);
                            stack.push((to, 0));
                        }
                        1 => put(&mut reversed, link, true),
                        _ => {}
                    }
                }
                None => {
                    put(&mut state, node, 2);
                    stack.pop();
                }
            }
        }
    }
    // Each link from its upper node to its lower one.
    let dag: Vec<(usize, usize)> = ends.iter().zip(&reversed).map(|((_, from, to), back)| if *back { (*to, *from) } else { (*from, *to) }).collect();
    // 3. Layers: longest path, sources next to their successors, no empty layer.
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut indegree = vec![0usize; count];
    for (upper, lower) in &dag {
        if let Some(list) = succ.get_mut(*upper) {
            list.push(*lower);
        }
        update(&mut indegree, *lower, |value| value + 1);
    }
    let sources: Vec<bool> = indegree.iter().map(|n| *n == 0).collect();
    let mut layer = vec![0usize; count];
    let mut ready: BTreeSet<usize> = (0..count).filter(|node| at(&indegree, *node) == 0).collect();
    let mut seen = 0usize;
    while let Some(node) = ready.pop_first() {
        seen += 1;
        let next = at(&layer, node) + 1;
        for lower in items(&succ, node) {
            if at(&layer, *lower) < next {
                put(&mut layer, *lower, next);
            }
            let left = at(&indegree, *lower).saturating_sub(1);
            put(&mut indegree, *lower, left);
            if left == 0 {
                ready.insert(*lower);
            }
        }
    }
    if seen < count {
        // Not reached (the walk leaves no cycle); a node left over goes below the rest.
        let below = layer.iter().copied().max().unwrap_or(0) + 1;
        for (node, left) in indegree.iter().enumerate() {
            if *left > 0 {
                put(&mut layer, node, below);
            }
        }
    }
    for node in 0..count {
        let nearest = items(&succ, node).iter().map(|lower| at(&layer, *lower)).min();
        if at(&sources, node)
            && let Some(nearest) = nearest
            && nearest > 0
        {
            update(&mut layer, node, |value| value.max(nearest - 1));
        }
    }
    let used: BTreeMap<usize, usize> =
        layer.iter().copied().collect::<BTreeSet<_>>().into_iter().enumerate().map(|(rank, value)| (value, rank)).collect();
    for slot in &mut layer {
        *slot = used.get(&*slot).copied().unwrap_or(0);
    }
    let depth = used.len().max(1);
    // 4. Items: the nodes, then a dummy for each layer a link passes.
    let mut item_layer = layer.clone();
    let mut chains: Vec<Vec<usize>> = Vec::with_capacity(dag.len());
    for (upper, lower) in &dag {
        let (from, to) = (at(&layer, *upper), at(&layer, *lower));
        let mut chain = vec![*upper];
        for passed in from.saturating_add(1)..to {
            *dummies = dummies.saturating_add(1);
            if *dummies > MAX_DUMMIES {
                return Err(invalid(format!(
                    "board.too-many-objects: the diagram's edges pass more than {MAX_DUMMIES} layers in all; split it into smaller diagrams"
                )));
            }
            chain.push(item_layer.len());
            item_layer.push(passed);
        }
        chain.push(*lower);
        chains.push(chain);
    }
    let total = item_layer.len();
    let mut ups: Vec<Vec<usize>> = vec![Vec::new(); total];
    let mut downs: Vec<Vec<usize>> = vec![Vec::new(); total];
    for chain in &chains {
        for pair in chain.windows(2) {
            if let [a, b] = pair {
                if let Some(list) = downs.get_mut(*a) {
                    list.push(*b);
                }
                if let Some(list) = ups.get_mut(*b) {
                    list.push(*a);
                }
            }
        }
    }
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for (item, value) in item_layer.iter().enumerate() {
        if let Some(list) = layers.get_mut(*value) {
            list.push(item);
        }
    }
    // 5. Order: barycentre sweeps, the order with the fewest crossings kept.
    let mut pos = vec![0usize; total];
    let number = |layers: &[Vec<usize>], pos: &mut [usize]| {
        for list in layers {
            for (index, item) in list.iter().enumerate() {
                put(pos, *item, index);
            }
        }
    };
    number(&layers, &mut pos);
    sweep(&mut layers, &mut pos, &ups, 1..depth);
    let mut best = (crossings(&layers, &pos, &downs), layers.clone());
    for round in 0..SWEEPS {
        if round % 2 == 0 {
            sweep(&mut layers, &mut pos, &downs, (0..depth.saturating_sub(1)).rev());
        } else {
            sweep(&mut layers, &mut pos, &ups, 1..depth);
        }
        let now = crossings(&layers, &pos, &downs);
        if now < best.0 {
            best = (now, layers.clone());
        }
    }
    layers = best.1;
    number(&layers, &mut pos);
    // 6. Across.
    let node_of = |item: usize| if item < count { members.get(item).copied() } else { None };
    let left = |item: usize| node_of(item).map_or(0.0, |node| graph.dim(node).0 / 2.0);
    let right = |item: usize| node_of(item).map_or(0.0, |node| graph.dim(node).0 / 2.0 + graph.loop_room(node));
    let gap = |a: usize, b: usize| if node_of(a).is_some() && node_of(b).is_some() { NODE_GAP } else { DUMMY_GAP };
    let separation = |a: usize, b: usize| right(a) + left(b) + gap(a, b);
    let mut x = vec![0.0; total];
    for list in &layers {
        let mut cursor = 0.0;
        let mut previous: Option<usize> = None;
        for item in list {
            if let Some(previous) = previous {
                cursor += separation(previous, *item);
            }
            put(&mut x, *item, cursor);
            previous = Some(*item);
        }
        let shift = match (list.first(), list.last()) {
            (Some(first), Some(last)) => (at(&x, *first) - left(*first) + at(&x, *last) + right(*last)) / 2.0,
            _ => 0.0,
        };
        for item in list {
            update(&mut x, *item, |value| value - shift);
        }
    }
    let mean = |x: &[f64], neighbours: &[usize]| {
        if neighbours.is_empty() { None } else { Some(neighbours.iter().map(|item| at(x, *item)).sum::<f64>() / neighbours.len() as f64) }
    };
    for pass in 0..=PASSES * 2 {
        let both = pass == PASSES * 2;
        let order: Vec<usize> = if pass % 2 == 0 || both { (0..depth).collect() } else { (0..depth).rev().collect() };
        for index in order {
            let Some(list) = layers.get(index) else { continue };
            let want = |item: usize, x: &[f64]| {
                let wanted = if both {
                    let mut all = items(&ups, item).to_vec();
                    all.extend_from_slice(items(&downs, item));
                    mean(x, &all)
                } else if pass % 2 == 0 {
                    mean(x, items(&ups, item))
                } else {
                    mean(x, items(&downs, item))
                };
                wanted.unwrap_or_else(|| at(x, item))
            };
            place(list, &mut x, &want, &separation);
        }
    }
    // 7. The ends on each box's sides, in the order of where their links go.
    let mut out_anchor = vec![0.5; dag.len()];
    let mut in_anchor = vec![0.5; dag.len()];
    let mut leaving: Vec<Vec<(f64, usize)>> = vec![Vec::new(); count];
    let mut entering: Vec<Vec<(f64, usize)>> = vec![Vec::new(); count];
    for (link, chain) in chains.iter().enumerate() {
        let (Some(first), Some(second), Some(last), Some(before)) =
            (chain.first(), chain.get(1), chain.last(), chain.get(chain.len().saturating_sub(2)))
        else {
            continue;
        };
        if let Some(list) = leaving.get_mut(*first) {
            list.push((at(&x, *second), link));
        }
        if let Some(list) = entering.get_mut(*last) {
            list.push((at(&x, *before), link));
        }
    }
    for (sides, anchors) in [(&mut leaving, &mut out_anchor), (&mut entering, &mut in_anchor)] {
        for list in sides.iter_mut() {
            list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let many = list.len() as f64;
            for (index, (_, link)) in list.iter().enumerate() {
                put(anchors, *link, 0.25 + 0.5 * (index as f64 + 1.0) / (many + 1.0));
            }
        }
    }
    // A link's ends relative to their boxes' corners, in the layout's frame.
    let member = |item: usize| members.get(item).copied().unwrap_or(0);
    let start_of = |link: usize| -> Point {
        let (upper, _) = dag.get(link).copied().unwrap_or_default();
        graph.port(member(upper), [at(&out_anchor, link), 1.0])
    };
    let end_of = |link: usize| -> Point {
        let (_, lower) = dag.get(link).copied().unwrap_or_default();
        graph.port(member(lower), [at(&in_anchor, link), 0.0])
    };
    let passed = |chain: &[usize]| chain.iter().skip(1).take(chain.len().saturating_sub(2)).copied().collect::<Vec<usize>>();
    // Long links run straight where their layers leave room: a link's dummies all move to one place
    // across (its start's, its end's, their mean or one of their own), when each one fits there
    // between its neighbours (which keeps every layer's order, so the ends' order stays).
    for (link, chain) in chains.iter().enumerate() {
        let through = passed(chain);
        let (Some(first), Some(last)) = (chain.first().copied(), chain.last().copied()) else { continue };
        if through.is_empty() {
            continue;
        }
        let from = at(&x, first) - left(first) + start_of(link).x;
        let to = at(&x, last) - left(last) + end_of(link).x;
        let mut wanted = vec![from, to, through.iter().map(|item| at(&x, *item)).sum::<f64>() / through.len() as f64];
        wanted.extend(through.iter().map(|item| at(&x, *item)));
        let fits = |x: &[f64], value: f64| {
            through.iter().all(|item| {
                let Some(list) = layers.get(at(&item_layer, *item)) else { return false };
                let index = at(&pos, *item);
                let low = index
                    .checked_sub(1)
                    .and_then(|before| list.get(before))
                    .map_or(f64::NEG_INFINITY, |before| at(x, *before) + separation(*before, *item));
                let high = list.get(index + 1).map_or(f64::INFINITY, |after| at(x, *after) - separation(*item, *after));
                value >= low - 1e-9 && value <= high + 1e-9
            })
        };
        if let Some(value) = wanted.into_iter().find(|value| fits(&x, *value)) {
            for item in &through {
                put(&mut x, *item, value);
            }
        }
    }
    let leftmost = (0..total).map(|item| at(&x, item) - left(item)).fold(f64::INFINITY, f64::min);
    let leftmost = if leftmost.is_finite() { leftmost } else { 0.0 };
    for value in &mut x {
        *value -= leftmost;
    }
    let width = (0..total).map(|item| at(&x, item) + right(item)).fold(0.0, f64::max);
    // Each link's jogs: where it crosses a gap, from which point across to which.
    let jogs: Vec<Vec<(usize, f64, f64)>> = chains
        .iter()
        .enumerate()
        .map(|(link, chain)| {
            let (Some(first), Some(last)) = (chain.first().copied(), chain.last().copied()) else { return Vec::new() };
            let mut xs = vec![at(&x, first) - left(first) + start_of(link).x];
            xs.extend(passed(chain).iter().map(|item| at(&x, *item)));
            xs.push(at(&x, last) - left(last) + end_of(link).x);
            let gap_at = at(&item_layer, first);
            xs.windows(2).enumerate().filter_map(|(index, pair)| if let [a, b] = pair { Some((gap_at + index, *a, *b)) } else { None }).collect()
        })
        .collect();
    // A gap where two turns would share a line gives each turn there a track of its own; a long
    // link's turns always have one; a link between neighbouring layers otherwise turns halfway.
    let mut by_gap: Vec<Vec<(usize, usize, f64, f64)>> = vec![Vec::new(); depth];
    for (link, list) in jogs.iter().enumerate() {
        for (index, (gap, from, to)) in list.iter().enumerate() {
            if (from - to).abs() > 1e-9
                && let Some(gathered) = by_gap.get_mut(*gap)
            {
                gathered.push((link, index, *from, *to));
            }
        }
    }
    let span = |jog: &(usize, usize, f64, f64)| (jog.2.min(jog.3), jog.2.max(jog.3));
    let tracked: Vec<bool> = by_gap
        .iter()
        .map(|list| {
            list.iter().enumerate().any(|(index, a)| {
                list.iter().skip(index + 1).any(|b| {
                    let ((a0, a1), (b0, b1)) = (span(a), span(b));
                    a1.min(b1) - a0.max(b0) > 1e-6
                })
            })
        })
        .collect();
    let automatic = |link: usize| {
        chains.get(link).is_some_and(|chain| chain.len() == 2)
            && !jogs.get(link).and_then(|list| list.first()).is_some_and(|(gap, _, _)| at(&tracked, *gap))
    };
    // In a gap, the turns going across one way come first, the one starting furthest that way on
    // the first track (so they do not cross), then those going the other way, mirrored.
    let mut track_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut tracks = vec![0usize; depth];
    for (gap, list) in by_gap.iter().enumerate() {
        let mut taking: Vec<(usize, usize, f64, f64)> = list.iter().copied().filter(|jog| !automatic(jog.0)).collect();
        let forward = |jog: &(usize, usize, f64, f64)| jog.3 > jog.2;
        let key = |jog: &(usize, usize, f64, f64)| if forward(jog) { -jog.2 } else { jog.2 };
        taking.sort_by(|a, b| forward(b).cmp(&forward(a)).then(key(a).total_cmp(&key(b))).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
        for (number, (link, index, _, _)) in taking.iter().enumerate() {
            track_of.insert((*link, *index), number);
        }
        put(&mut tracks, gap, taking.len());
    }
    // 8 (along). The layers' depths, then the gaps.
    let mut deep = vec![0.0_f64; depth];
    for (item, value) in item_layer.iter().enumerate().take(count) {
        update(&mut deep, *value, |value| value.max(graph.dim(member(item)).1));
    }
    // A box's top in its layer, below the layer's top.
    let inset = |item: usize| at(&deep, at(&item_layer, item)) / 2.0 - graph.dim(member(item)).1 / 2.0;
    let mut need = vec![LAYER_GAP; depth];
    let mut track_room = vec![TRACK; depth];
    for (link, chain) in chains.iter().enumerate() {
        let label = ends.get(link).and_then(|(edge, _, _)| graph.edges.get(*edge)).and_then(|edge| edge.label);
        let along = label.map_or(0.0, |label| label_along(label, graph.direction));
        let (Some(first), Some(last)) = (chain.first().copied(), chain.last().copied()) else { continue };
        let gap_at = at(&item_layer, first);
        if automatic(link) {
            // Below the upper layer's bottom (0) the start is at `a` (0 or above), the end at the
            // gap plus `b`: the turn halfway is clear of both layers when the gap is this wide.
            let a = inset(first) + start_of(link).y - at(&deep, gap_at);
            let b = inset(last) + end_of(link).y;
            update(&mut need, gap_at, |value| value.max(along + 2.0 * TURN_MARGIN + (a + b).abs()));
        } else if label.is_some() {
            // A label on its first track, clear of the next track's label and of the layers; or
            // halfway down a straight link.
            update(&mut track_room, gap_at, |value| value.max(along + TURN_MARGIN));
            update(&mut need, gap_at, |value| value.max(along + 2.0 * TURN_MARGIN));
        }
    }
    let gaps: Vec<f64> = (0..depth).map(|gap| at(&need, gap).max((at(&tracks, gap) as f64 + 1.0) * at(&track_room, gap))).collect();
    let mut tops = vec![0.0; depth];
    for gap in 1..depth {
        let top = at(&tops, gap - 1) + at(&deep, gap - 1) + at(&gaps, gap - 1);
        put(&mut tops, gap, top);
    }
    let height = depth.checked_sub(1).map_or(0.0, |last| at(&tops, last) + at(&deep, last));
    let corner = |item: usize| Point::new(at(&x, item) - left(item), at(&tops, at(&item_layer, item)) + inset(item));
    let boxes: Vec<Rect> = (0..count)
        .map(|item| {
            let c = corner(item);
            let (w, h) = graph.dim(member(item));
            Rect::new(c.x, c.y, c.x + w, c.y + h)
        })
        .collect();
    // 8 (turns). Routes.
    let mut routes = Vec::with_capacity(chains.len() + members.len());
    for (link, chain) in chains.iter().enumerate() {
        let Some((edge, _, _)) = ends.get(link).copied() else { continue };
        let (Some(first), Some(last)) = (chain.first().copied(), chain.last().copied()) else { continue };
        let (c0, c1) = (corner(first), corner(last));
        let (s, e) = (start_of(link), end_of(link));
        let start = Point::new(c0.x + s.x, c0.y + s.y);
        let end = Point::new(c1.x + e.x, c1.y + e.y);
        let mut points = vec![start];
        let mut label_at = None;
        if automatic(link) {
            let through = boxes.iter().enumerate().any(|(item, rect)| item != first && item != last && segment_crosses(start, end, rect));
            if through {
                let middle = (start.y + end.y) / 2.0;
                points.push(Point::new(start.x, middle));
                points.push(Point::new(end.x, middle));
            }
        } else {
            let labelled = graph.edges.get(edge).is_some_and(|edge| edge.label.is_some());
            for (index, (gap, from, to)) in jogs.get(link).map(Vec::as_slice).unwrap_or_default().iter().enumerate() {
                let room = at(&gaps, *gap);
                let top = at(&tops, *gap) + at(&deep, *gap);
                let track = match track_of.get(&(link, index)) {
                    Some(number) => top + room * (*number as f64 + 1.0) / (at(&tracks, *gap) as f64 + 1.0),
                    None => top + room / 2.0,
                };
                points.push(Point::new(*from, track));
                if index == 0 && labelled {
                    let target = Point::new((from + to) / 2.0, track);
                    let mut before = points.clone();
                    before.push(target);
                    label_at = Some(length(&before));
                }
                points.push(Point::new(*to, track));
            }
        }
        points.push(end);
        let points = simplified(points);
        let total_length = length(&points);
        let label = label_at.filter(|_| total_length > 0.0).map(|along| (along / total_length).clamp(0.0, 1.0));
        let upper = [at(&out_anchor, link), 1.0];
        let lower = [at(&in_anchor, link), 0.0];
        if at(&reversed, link) {
            let mut back = points;
            back.reverse();
            routes.push(Run { edge, start: lower, end: upper, points: back, label: label.map(|value| 1.0 - value) });
        } else {
            routes.push(Run { edge, start: upper, end: lower, points, label });
        }
    }
    // Loops: out of the far side and back, each further out than the one before.
    for (item, node) in members.iter().enumerate() {
        let list = items(&graph.loops, *node);
        let many = list.len() as f64;
        let c = corner(item);
        let (w, _) = graph.dim(*node);
        for (index, edge) in list.iter().enumerate() {
            let spread = 0.15 + 0.3 * (index as f64 + 1.0) / (many + 1.0);
            let (from, to) = ([1.0, 0.5 - spread], [1.0, 0.5 + spread]);
            let (s, e) = (graph.port(*node, from), graph.port(*node, to));
            let reach = c.x + w + loop_reach(index, at(&graph.loop_half, *node));
            let points =
                vec![Point::new(c.x + s.x, c.y + s.y), Point::new(reach, c.y + s.y), Point::new(reach, c.y + e.y), Point::new(c.x + e.x, c.y + e.y)];
            routes.push(Run { edge: *edge, start: from, end: to, points, label: None });
        }
    }
    let corners = (0..count).map(|item| (member(item), corner(item))).collect();
    Ok(Laid { corners, routes, width, height })
}

/// One barycentre sweep over the layers in `order`: each item by the mean place of its
/// `neighbours` (its own place when it has none), ties by its place.
fn sweep(layers: &mut [Vec<usize>], pos: &mut [usize], neighbours: &[Vec<usize>], order: impl Iterator<Item = usize>) {
    for index in order {
        let Some(list) = layers.get_mut(index) else { continue };
        let mut keyed: Vec<(f64, usize, usize)> = list
            .iter()
            .map(|item| {
                let around = items(neighbours, *item);
                let key = if around.is_empty() {
                    at(pos, *item) as f64
                } else {
                    around.iter().map(|other| at(pos, *other) as f64).sum::<f64>() / around.len() as f64
                };
                (key, at(pos, *item), *item)
            })
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (place, (_, _, item)) in keyed.iter().enumerate() {
            put(pos, *item, place);
        }
        *list = keyed.into_iter().map(|(_, _, item)| item).collect();
    }
}

/// How many pairs of links cross between neighbouring layers (inversions, counted with a Fenwick
/// tree).
fn crossings(layers: &[Vec<usize>], pos: &[usize], downs: &[Vec<usize>]) -> u64 {
    let mut total: u64 = 0;
    for pair in layers.windows(2) {
        let [upper, lower] = pair else { continue };
        let mut links: Vec<(usize, usize)> =
            upper.iter().flat_map(|item| items(downs, *item).iter().map(move |other| (at(pos, *item), at(pos, *other)))).collect();
        links.sort_unstable();
        let mut tree = vec![0u64; lower.len() + 1];
        for (seen, (_, to)) in links.iter().enumerate() {
            // How many of the links before end at or left of this one's end.
            let mut index = to + 1;
            let mut not_after = 0u64;
            while index > 0 {
                not_after = not_after.saturating_add(at(&tree, index));
                index &= index - 1;
            }
            total = total.saturating_add((seen as u64).saturating_sub(not_after));
            let mut index = to + 1;
            while index < tree.len() {
                update(&mut tree, index, |value| value.saturating_add(1));
                index += index & index.wrapping_neg();
            }
        }
    }
    total
}

/// Places a layer's items at what `want` asks, in their order and `separation` apart, as close to
/// it as can be (least squares: adjacent violators pooled).
fn place(list: &[usize], x: &mut [f64], want: &dyn Fn(usize, &[f64]) -> f64, separation: &dyn Fn(usize, usize) -> f64) {
    let mut offsets = Vec::with_capacity(list.len());
    let mut offset = 0.0;
    for (index, item) in list.iter().enumerate() {
        if let Some(previous) = index.checked_sub(1).and_then(|before| list.get(before)) {
            offset += separation(*previous, *item);
        }
        offsets.push(offset);
    }
    let targets: Vec<f64> = list.iter().zip(&offsets).map(|(item, offset)| want(*item, x) - offset).collect();
    // Blocks of (sum, count): a block's place is its mean; a block placed after a later one merges.
    let mut blocks: Vec<(f64, usize)> = Vec::with_capacity(targets.len());
    for target in &targets {
        blocks.push((*target, 1));
        while blocks.len() >= 2 {
            let (Some(a), Some(b)) = (blocks.get(blocks.len() - 2).copied(), blocks.last().copied()) else { break };
            if a.0 / a.1 as f64 <= b.0 / b.1 as f64 {
                break;
            }
            blocks.truncate(blocks.len() - 2);
            blocks.push((a.0 + b.0, a.1 + b.1));
        }
    }
    let fitted = blocks.iter().flat_map(|(sum, many)| std::iter::repeat_n(sum / *many as f64, *many));
    for ((item, offset), value) in list.iter().zip(&offsets).zip(fitted) {
        put(x, *item, value + offset);
    }
}
