//! `kition-board-check`: `board_check` (design note 5.3), what is wrong with a board, so an
//! agent can check its own work and a host can show it (KHP 202612 A21, A38).
//!
//! Thirteen codes, errors first. The catalogue with a trigger fixture per code is
//! `agent/checks.json`; the fixtures are in `conformance/`.
//!
//! A fix is a step to run as it is. Where a person or the agent has to give a value (a node's label, what
//! a connector's end reaches, which file a card shows), or where the step would be refused because what
//! it changes is locked, there is none, and the message or `agent/guide.md` says what to do.
//!
//! | Code | Severity | Fix |
//! | --- | --- | --- |
//! | `board.card-target-missing` | error | — |
//! | `board.image-no-asset` | error | — |
//! | `board.dangling-binding` | error | — |
//! | `board.label-overflow` | warning | — |
//! | `board.missing-glyphs` | warning | — |
//! | `board.overlapping-label` | warning | `layout.stack` |
//! | `board.overlap` | warning | `layout.stack` |
//! | `board.disconnected-node` | warning | — |
//! | `board.missing-label` | warning | — |
//! | `board.outside-frame` | warning | `frame.fit` |
//! | `board.connector-crosses-node` | info | — |
//! | `board.empty-frame` | info | — |
//!
//! A card's target is checked only when the host lends files (headless, or a host that answers
//! `kitionHost.size`): a target the host says does not exist is missing; when the reader cannot
//! tell (no lent files, no right to read), nothing is reported (design note 3.3).
//! `board.image-no-asset` reports a picture whose `image` names no asset the host keeps (it is
//! missing or not a `kition-asset:<sha256>` reference): the bytes are the host's, so the engine
//! cannot tell whether the host has them, only whether the picture names them.
//! A card stores no document id of its target (KitLinks LR4, document-data A7: the path decides),
//! so there is nothing to compare a target with. `board.dangling-binding` reports the
//! current state and, through [`check_opened`], the ends a file had dangling that opening detached.
//!
//! The flow-chart rules are `missing-label`, `disconnected-node`, `outside-frame` and
//! `overlapping-label`.

use std::collections::{HashMap, HashSet};

use kition_board_kdm::geometry::segment_crosses;
use kition_board_kdm::{BoardModel, DanglingEnd, Element, Kind, PageView, Rect};
use kition_board_scene::fragment::{label_pad, missing_characters, shape_label};
use kition_board_scene::shapes::label_box;
use kition_kit::diagnostics::{Diagnostic, Fix, Severity, Target};
use kition_kit::kdm::ObjectId;
use serde_json::{Value, json};

/// A cell of the grid that finds overlapping boxes without comparing every pair.
const CELL: f64 = 512.0;
/// More cells than this and a box is compared with everything (a huge frame).
const MAX_CELLS: i64 = 256;

/// A page's id as an agent reads it and names it in a command's `page`: `page:<identity>`.
fn part_of(page: &PageView) -> String {
    format!("page:{}", page.id.as_str())
}

/// A diagnostic about the element `id` on the page `part` (`page:<identity>`, [`part_of`]).
fn diagnostic(code: &str, severity: Severity, message: String, part: &str, id: &str, fix: Option<(&str, Value)>) -> Diagnostic {
    let mut found =
        Diagnostic::new(code, severity, message).on(Target { object_id: Some(id.into()), part: Some(part.to_owned()), ..Target::default() });
    if let Some((command, params)) = fix {
        found.fix = Some(Fix { command: command.to_owned(), params: Some(params) });
    }
    found
}

fn text_of<'a>(element: &'a Element, field: &str) -> Option<&'a str> {
    element.register(field).and_then(Value::as_str)
}

fn is_flow_node(element: &Element) -> bool {
    element.kind == Kind::Shape && text_of(element, "shapeStyle") == Some("flowNode")
}

fn label(element: &Element) -> String {
    let text = element.text.trim();
    if text.is_empty() {
        format!("{} {}", element.kind.as_str(), element.id.as_str())
    } else {
        let short: String = text.chars().take(40).collect();
        format!("\"{short}\"")
    }
}

/// What is wrong with the board, errors first.
pub fn check(model: &BoardModel) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for page in model.pages() {
        check_page(model, page, &part_of(page), &mut out);
    }
    out.sort_by_key(|found| found.severity);
    out
}

fn check_page(model: &BoardModel, page: &PageView, part: &str, out: &mut Vec<Diagnostic>) {
    let elements: Vec<&Element> = model.elements_of(page).collect();
    let on_page: HashSet<&str> = elements.iter().map(|element| element.id.as_str()).collect();
    let mut connected: HashSet<String> = HashSet::new();
    for element in &elements {
        if element.kind != Kind::Connector {
            continue;
        }
        for end in [&element.start, &element.end] {
            if let Some(binding) = end.as_ref().and_then(|end| end.binding.as_ref())
                && model.element(&binding.target).is_some_and(|target| target.kind.bindable() && on_page.contains(target.id.as_str()))
            {
                connected.insert(binding.target.as_str().to_owned());
            }
        }
    }
    for end in model.dangling_ends(page) {
        out.push(dangling(&end, part, "is attached to", ""));
    }
    let flow_nodes = elements.iter().filter(|element| is_flow_node(element)).count();
    for element in &elements {
        let id = element.id.as_str();
        match element.kind {
            Kind::Image => {
                if element.image.is_none() {
                    out.push(diagnostic(
                        "board.image-no-asset",
                        Severity::Error,
                        "The picture names no asset (its `image` is not a kition-asset: reference), so it shows as a placeholder: insert the picture again, or delete it.".to_owned(),
                        part,
                        id,
                        None,
                    ));
                }
            }
            Kind::Card => card_target(element, part, out),
            Kind::Frame if model.children(&element.id).is_empty() => {
                out.push(diagnostic("board.empty-frame", Severity::Info, format!("The frame {} holds no elements.", label(element)), part, id, None));
            }
            _ => {}
        }
        label_overflow(model, element, part, out);
        missing_glyphs(model, element, part, out);
        if element.kind == Kind::Shape && matches!(text_of(element, "shapeStyle"), Some("flowNode" | "mindNode")) && element.text.trim().is_empty() {
            out.push(diagnostic(
                "board.missing-label",
                Severity::Warning,
                "A flow-chart or mind-map node has no label: write one with element.setText {id, text}.".to_owned(),
                part,
                id,
                None,
            ));
        }
        if is_flow_node(element) && flow_nodes > 1 && !connected.contains(id) {
            out.push(diagnostic(
                "board.disconnected-node",
                Severity::Warning,
                format!("The flow-chart node {} has no connector.", label(element)),
                part,
                id,
                // Which node it leads to is the author's to say.
                None,
            ));
        }
        if let Some(parent) = element.parent.as_ref().and_then(|parent| model.element(parent)).filter(|parent| parent.kind == Kind::Frame)
            && let (Some(frame), Some(bounds)) = (model.rect(parent), model.bounds(element))
            && !frame.contains_rect(&bounds)
        {
            let (held, fix) = if parent.locked {
                (" The frame is locked, so it is not resized.", None)
            } else {
                ("", Some(("frame.fit", json!({ "id": parent.id.as_str() }))))
            };
            out.push(diagnostic(
                "board.outside-frame",
                Severity::Warning,
                format!("{} reaches outside its frame {}.{held}", label(element), label(parent)),
                part,
                id,
                fix,
            ));
        }
    }
    pairs(model, &elements, part, out);
    crossings(model, &elements, part, out);
}

/// `board.dangling-binding` for one connector end.
fn dangling(end: &DanglingEnd, part: &str, verb: &str, after: &str) -> Diagnostic {
    diagnostic(
        "board.dangling-binding",
        Severity::Error,
        format!(
            "The connector's {} {verb} {}, which is not an element on this page{after}: attach it to an element with connector.bind {{id, end: \"{}\", to}}.",
            end.terminal,
            end.target.as_str(),
            end.terminal
        ),
        part,
        end.connector.as_str(),
        // What it should reach is the author's to say.
        None,
    )
}

/// `board_check` of a document opened from a file, with the connector ends the file had dangling
/// (`file::OpenedFile::detached`): opening repairs them (rule V6 detaches the end), so the state
/// no longer shows them, but the connector lost its attachment and an agent should attach it
/// again. Each is reported while its connector is on the board and that end is still free.
pub fn check_opened(model: &BoardModel, detached: &[(ObjectId, DanglingEnd)]) -> Vec<Diagnostic> {
    let mut out = check(model);
    for (_, end) in detached {
        let Some(connector) = model.element(&end.connector).filter(|element| element.kind == Kind::Connector) else { continue };
        let free = if end.terminal == "start" { &connector.start } else { &connector.end };
        if free.as_ref().is_none_or(|free| free.binding.is_some()) {
            continue;
        }
        let Some(page) = model.page_of(&end.connector) else { continue };
        out.push(dangling(end, &part_of(page), "was attached to", " in the file; opening the board detached it"));
    }
    out.sort_by_key(|found| found.severity);
    out
}

/// [`check_opened`] as an agent reads it (`KitDocument::agent_check`): the same diagnostics, and an
/// element a message names by its id (`frame <id>`, `shape <id>`) is named by the id the agent reads
/// and writes, `shape:<id>`. Targets and fixes are the same: the host shows their ids as tool ids.
pub fn agent_check_opened(model: &BoardModel, detached: &[(ObjectId, DanglingEnd)]) -> Vec<Diagnostic> {
    let mut out = check_opened(model, detached);
    for found in &mut out {
        found.message = agent_words(model, &found.message);
    }
    out
}

/// `message` with each element it names by its bare id (after its kind's word, or alone) named
/// `shape:<id>`; an id that names no element (a dangling end's target) stays as it is.
fn agent_words(model: &BoardModel, message: &str) -> String {
    let words: Vec<&str> = message.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for word in words {
        let bare = word.trim_end_matches(['.', ',', ';', ':']);
        let Some(element) = model.element(&ObjectId::from_string(bare)) else {
            out.push(word.to_owned());
            continue;
        };
        if out.last().is_some_and(|before| before == element.kind.as_str()) {
            out.pop();
        }
        out.push(format!("shape:{word}"));
    }
    out.join(" ")
}

/// A card whose target the host says does not exist.
fn card_target(element: &Element, part: &str, out: &mut Vec<Diagnostic>) {
    let Some(card) = element.card.as_ref() else { return };
    if card.get("kind").and_then(Value::as_str) == Some("link") {
        return;
    }
    let Some(path) = card.get("target").and_then(|target| target.get("path")).and_then(Value::as_str) else { return };
    let Err(error) = kition_kit::host::size(path) else { return };
    let lower = error.to_ascii_lowercase();
    // Only "not found" means missing; no lent files or no right to read means unknown (3.3).
    if lower.contains("not found") || lower.contains("notfound") || lower.contains("no such file") {
        out.push(diagnostic(
            "board.card-target-missing",
            Severity::Error,
            format!("The card points at {path}, which does not exist: point it at another file, or delete it."),
            part,
            element.id.as_str(),
            None,
        ));
    }
}

/// A label taller or wider than the part of its shape a label may use. (A text's box always holds
/// its lines: a fixed-width text is as tall as they are.)
fn label_overflow(model: &BoardModel, element: &Element, part: &str, out: &mut Vec<Diagnostic>) {
    let Some(rect) = model.rect(element) else { return };
    let (w, h) = (rect.width(), rect.height());
    let overflow = match element.kind {
        Kind::Shape if !element.text.trim().is_empty() => {
            let shape = element.register("shapeKind").and_then(Value::as_str).unwrap_or("rectangle");
            let area = label_box(shape, w, h);
            let (lw, lh) = (area.width(), area.height());
            let (style, lines) = shape_label(element, lw);
            let height = lines.len() as f64 * style.line_height();
            let widest = lines.iter().map(|line| line.width).fold(0.0, f64::max);
            (height - lh).max(widest - (lw - 2.0 * label_pad(lw)).max(style.size))
        }
        _ => return,
    };
    if overflow > 0.5 {
        out.push(diagnostic(
            "board.label-overflow",
            Severity::Warning,
            format!("The text of {} does not fit its box by {:.0} units: shorten it, or make the box larger.", label(element), overflow),
            part,
            element.id.as_str(),
            None,
        ));
    }
}

/// The most characters `board.missing-glyphs` names; the rest are counted.
const NAMED: usize = 8;

/// Characters an element draws that no font of the kit has. The editor's page may find one on the
/// computer; what the engine draws (a preview, a thumbnail, an export) has an empty box for each. A title
/// or a card's line cut off with an ellipsis draws only what is before it.
fn missing_glyphs(model: &BoardModel, element: &Element, part: &str, out: &mut Vec<Diagnostic>) {
    let missing = missing_characters(model, element);
    if missing.is_empty() {
        return;
    }
    let mut named: Vec<String> = missing.iter().take(NAMED).map(|ch| format!("{ch} (U+{:04X})", u32::from(*ch))).collect();
    if missing.len() > NAMED {
        named.push(format!("{} more", missing.len() - NAMED));
    }
    out.push(diagnostic(
        "board.missing-glyphs",
        Severity::Warning,
        format!(
            "The text of {} has characters no font of the kit has, so a preview or an export shows an empty box for each: {}. Write it without them.",
            label(element),
            named.join(", ")
        ),
        part,
        element.id.as_str(),
        None,
    ));
}

/// The grid cells a box covers, or `None` when it covers too many.
fn cells(rect: &Rect) -> Option<Vec<(i64, i64)>> {
    let span = |a: f64, b: f64| ((a / CELL).floor() as i64, (b / CELL).floor() as i64);
    let (x0, x1) = span(rect.x0, rect.x1);
    let (y0, y1) = span(rect.y0, rect.y1);
    if (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > MAX_CELLS {
        return None;
    }
    Some((x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))).collect())
}

/// The pairs of boxes in `items` that overlap, each once, in the items' order.
fn overlapping<'a>(items: &[(&'a Element, Rect)]) -> Vec<(&'a Element, &'a Element)> {
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut wide = Vec::new();
    for (at, (_, rect)) in items.iter().enumerate() {
        match cells(rect) {
            Some(cells) => cells.into_iter().for_each(|cell| grid.entry(cell).or_default().push(at)),
            None => wide.push(at),
        }
    }
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut consider = |a: usize, b: usize| {
        let (a, b) = (a.min(b), a.max(b));
        if a == b || !seen.insert((a, b)) {
            return;
        }
        if let (Some((left, ra)), Some((right, rb))) = (items.get(a), items.get(b))
            && ra.intersects(rb)
        {
            found.push((*left, *right));
        }
    };
    for members in grid.values() {
        for (i, a) in members.iter().enumerate() {
            for b in members.iter().skip(i + 1) {
                consider(*a, *b);
            }
        }
    }
    for a in &wide {
        for b in 0..items.len() {
            consider(*a, b);
        }
    }
    found.sort_by_key(|(a, b)| (a.id.as_str().to_owned(), b.id.as_str().to_owned()));
    found
}

/// `layout.stack` for two elements that overlap, as a fix. It leaves the one that starts first on `axis`
/// where it is and moves the other after it; where that one, or something in it, is locked the command is
/// refused, so there is no fix and the message ends with why.
fn stacked(model: &BoardModel, a: &Element, b: &Element, axis: &str) -> (String, Option<(&'static str, Value)>) {
    let start = |element: &Element| model.bounds(element).map_or(0.0, |rect| if axis == "horizontal" { rect.x0 } else { rect.y0 });
    let second = if start(a).total_cmp(&start(b)).then_with(|| a.id.cmp(&b.id)).is_gt() { a } else { b };
    if model.with_descendants(&second.id).iter().any(|id| model.element(id).is_some_and(|element| element.locked)) {
        return (format!(" {} is locked, so it is not moved out of the way.", label(second)), None);
    }
    (String::new(), Some(("layout.stack", json!({ "ids": [a.id.as_str(), b.id.as_str()], "axis": axis }))))
}

/// Overlapping text labels and overlapping flow-chart nodes.
fn pairs(model: &BoardModel, elements: &[&Element], part: &str, out: &mut Vec<Diagnostic>) {
    let boxes = |keep: &dyn Fn(&Element) -> bool| -> Vec<(&Element, Rect)> {
        elements.iter().filter(|element| keep(element)).filter_map(|element| model.bounds(element).map(|rect| (*element, rect))).collect()
    };
    let labels = boxes(&|element| element.kind == Kind::Text && !element.text.trim().is_empty());
    for (a, b) in overlapping(&labels) {
        let (held, fix) = stacked(model, a, b, "vertical");
        out.push(diagnostic(
            "board.overlapping-label",
            Severity::Warning,
            format!("The texts {} and {} overlap.{held}", label(a), label(b)),
            part,
            a.id.as_str(),
            fix,
        ));
    }
    let nodes = boxes(&|element| is_flow_node(element));
    for (a, b) in overlapping(&nodes) {
        let (held, fix) = stacked(model, a, b, "horizontal");
        out.push(diagnostic(
            "board.overlap",
            Severity::Warning,
            format!("The flow-chart nodes {} and {} overlap.{held}", label(a), label(b)),
            part,
            a.id.as_str(),
            fix,
        ));
    }
}

/// Connectors whose route runs through a shape that is neither of their ends.
fn crossings(model: &BoardModel, elements: &[&Element], part: &str, out: &mut Vec<Diagnostic>) {
    let shapes: Vec<(&Element, Rect)> = elements
        .iter()
        .filter(|element| element.kind == Kind::Shape)
        .filter_map(|element| model.bounds(element).map(|rect| (*element, Rect::new(rect.x0 + 2.0, rect.y0 + 2.0, rect.x1 - 2.0, rect.y1 - 2.0))))
        .filter(|(_, rect)| rect.width() > 0.0 && rect.height() > 0.0)
        .collect();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (at, (_, rect)) in shapes.iter().enumerate() {
        for cell in cells(rect).unwrap_or_default() {
            grid.entry(cell).or_default().push(at);
        }
    }
    for connector in elements.iter().filter(|element| element.kind == Kind::Connector) {
        let ends: HashSet<&str> = [&connector.start, &connector.end]
            .into_iter()
            .filter_map(|end| end.as_ref().and_then(|end| end.binding.as_ref()).map(|binding| binding.target.as_str()))
            .collect();
        let route = model.route(connector);
        let mut hit: Option<&Element> = None;
        'segments: for pair in route.windows(2) {
            let [a, b] = pair else { continue };
            let Some(cells) = cells(&Rect::new(a.x, a.y, b.x, b.y)) else { continue };
            for cell in cells {
                for at in grid.get(&cell).into_iter().flatten() {
                    let Some((shape, rect)) = shapes.get(*at) else { continue };
                    if ends.contains(shape.id.as_str()) || connector.parent.as_ref() == Some(&shape.id) {
                        continue;
                    }
                    if segment_crosses(*a, *b, rect) {
                        hit = Some(shape);
                        break 'segments;
                    }
                }
            }
        }
        if let Some(shape) = hit {
            out.push(diagnostic(
                "board.connector-crosses-node",
                Severity::Info,
                format!(
                    "A connector runs through {}, which it does not connect: move the shape, or give the connector waypoints around it.",
                    label(shape)
                ),
                part,
                connector.id.as_str(),
                None,
            ));
        }
    }
}

#[cfg(test)]
mod tests;
