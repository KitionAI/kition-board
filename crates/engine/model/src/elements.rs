//! Element commands (design note 5.1): create, update, delete, move, resize, rotate, style, text,
//! marks, duplicate, reorder, lock, group and ungroup, frames, strokes.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};

use kition_board_kdm::{BoardModel, ELEMENT, Element, End, Frame, Kind, PageView, Point, Rect, Size};
use kition_kit::kdm::{ObjectId, Tx};
use kition_kit::session::write_text;
use serde_json::{Map, Value, json};

use crate::Ctx;
use crate::edit::{self, check_key_free, check_parent, check_unlocked, created, id_list, roots, subtree};
use crate::fields::{self, STYLE_FIELDS, UPDATABLE};
use crate::params::{self, MAX_OBJECTS, Result, invalid, not_found};

/// The kinds `element.add` makes; the others have their own commands.
const CREATABLE: &[Kind] = &[Kind::Shape, Kind::Text, Kind::Frame, Kind::Stroke];

/// Checks one element description of `element.add` into its stored fields and its text.
fn describe(model: &BoardModel, page: &PageView, spec: &Value, keys: &mut BTreeSet<String>) -> Result<(Map<String, Value>, String)> {
    let spec = spec.as_object().ok_or_else(|| invalid("each element must be an object"))?;
    let kind_name = spec.get("kind").and_then(Value::as_str).ok_or_else(|| invalid("each element needs a `kind`"))?;
    let kind = Kind::parse(kind_name).ok_or_else(|| invalid(format!("unknown kind `{kind_name}`")))?;
    if !CREATABLE.contains(&kind) {
        let hint = match kind {
            Kind::Connector => "connector.add",
            Kind::Image => "image.insert",
            Kind::Card => "card.add",
            _ => "arrange.group",
        };
        return Err(invalid(format!("make a {kind_name} with {hint}")));
    }
    let mut fields = Map::new();
    fields.insert("kind".into(), json!(kind.as_str()));
    let mut text = String::new();
    for (name, value) in spec {
        match name.as_str() {
            "kind" => {}
            "text" => text = value.as_str().ok_or_else(|| invalid("`text` must be text"))?.to_owned(),
            "parent" => {
                let parent = value.as_str().ok_or_else(|| invalid("`parent` must be an element id"))?;
                check_parent(model, page, None, &ObjectId::from_string(parent))?;
                fields.insert(name.clone(), json!(parent));
            }
            "key" => {
                let key = fields::check(kind, "key", value)?;
                if let Some(key) = key.as_str() {
                    check_key_free(model, page, key, None)?;
                    if !keys.insert(key.to_owned()) {
                        return Err(invalid(format!("key `{key}` is given twice")));
                    }
                }
                fields.insert(name.clone(), key);
            }
            "locked" => {
                fields.insert(name.clone(), fields::check(kind, "locked", value)?);
            }
            other if fields::uses(kind, other) && other != "start" && other != "end" && other != "card" && other != "image" => {
                let checked = fields::check(kind, other, value)?;
                if !checked.is_null() {
                    fields.insert(name.clone(), checked);
                }
            }
            "position" | "size" | "rotation" if kind.boxed() => {
                return Err(invalid(format!("a {kind_name} has no `{name}`: its box is one `frame` {{ x, y, width, height, rotation? }}")));
            }
            other => return Err(invalid(format!("a {kind_name} element has no `{other}`"))),
        }
    }
    if kind.boxed() && !fields.contains_key("frame") {
        let form = if kind == Kind::Text { "{ x, y } (it sizes itself) or { x, y, width, height }" } else { "{ x, y, width, height }" };
        return Err(invalid(format!("a {kind_name} needs a `frame`: {form}")));
    }
    if kind == Kind::Shape && !fields.contains_key("shapeKind") {
        fields.insert("shapeKind".into(), json!("rectangle"));
    }
    if kind == Kind::Stroke && fields.get("points").and_then(Value::as_array).is_none_or(|points| points.len() < 2) {
        return Err(invalid("a stroke needs at least two `points`"));
    }
    Ok((fields, text))
}

/// Creates one element with `fields` and `text` at the front of the page `list` appends to.
pub fn create_one(tx: &mut Tx<'_>, list: &mut edit::Appender, fields: Map<String, Value>, text: &str) -> Result<ObjectId> {
    let id = kition_board_kdm::create(tx, ELEMENT, fields)?;
    if !text.is_empty() {
        tx.text_insert(&id, "text", 0, text)?;
    }
    list.push(tx, &id)?;
    Ok(id)
}

/// `element.add { page?, elements: [{ kind, position?, size?, text?, style fields…, key? }] }`.
pub fn create(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let specs = params.get("elements").and_then(Value::as_array).ok_or_else(|| invalid("`elements` must be a list"))?;
    if specs.is_empty() || specs.len() > MAX_OBJECTS {
        return Err(invalid(format!("`elements` must hold 1 to {MAX_OBJECTS} elements")));
    }
    let mut keys = BTreeSet::new();
    let described = specs.iter().map(|spec| describe(model, page, spec, &mut keys)).collect::<Result<Vec<_>>>()?;
    let mut ids = Vec::with_capacity(described.len());
    let mut list = edit::Appender::new(tx, &page.id)?;
    for (fields, text) in described {
        ids.push(create_one(tx, &mut list, fields, &text)?);
    }
    Ok(created(&ids))
}

/// Where a field `element.set` does not take is changed, in the one form that changes it.
fn kept_way(field: &str) -> &'static str {
    match field {
        "text" => "element.setText {id, text}",
        "frame" => "element.transform {ids: [id], frame}",
        "parent" => "element.reparent {ids, parent, before?}",
        "labelPosition" => "connector.setLabel {id, text, labelPosition}",
        "start" | "end" => "connector.bind {id, end, to}",
        "waypoints" => "connector.setWaypoints {id, waypoints}",
        "card" => "card.setTarget {id, file | url}",
        "image" => "image.insert {page, image}",
        "altText" => "image.setAlt {id, altText}",
        "locked" => "element.lock {ids, locked}",
        "mindMapCollapsed" => "mindmap.collapse {id, collapsed}",
        "mindMapDirection" => "mindmap.setDirection {id, direction}",
        "mindMapBranchSide" | "mindMapBranchAxis" | "connectorRole" => "mindmap.addChild, mindmap.move {id, parent, before?, side?}",
        field if STYLE_FIELDS.contains(&field) => "element.style {ids, style}",
        _ => "",
    }
}

/// `element.set { id, set: { field: value } }`: what an element is (its key, a stroke's points, a
/// shape's kind and role, its text format, its sources); `null` clears an optional one. Its box,
/// place, look, label and mind-map members each have their own command ([`kept_way`]).
pub fn update(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let id = params::id(params, "id")?;
    let element = params::element(model, &id)?;
    let page = model.page_of(&id).ok_or_else(|| not_found(format!("no element {}", id.as_str())))?;
    let set = params::object(params, "set")?.filter(|set| !set.is_empty()).ok_or_else(|| invalid("`set` must name at least one field"))?;
    if element.locked {
        return Err(params::locked(&id));
    }
    let mut geometry = false;
    for (field, value) in set {
        if !UPDATABLE.contains(&field.as_str()) {
            let way = kept_way(field);
            let takes = UPDATABLE.join(", ");
            return Err(invalid(if way.is_empty() {
                format!("element.set takes no `set.{field}`: it sets {takes}")
            } else {
                format!("element.set takes no `set.{field}`: it is changed with {way}")
            }));
        }
        let checked = fields::check(element.kind, field, value)?;
        if let ("key", Some(key)) = (field.as_str(), checked.as_str()) {
            check_key_free(model, page, key, Some(&id))?;
        }
        // A new shapeKind is a new outline: the ends bound to it move onto it (design note 1.4).
        geometry |= field == "shapeKind";
        tx.set(&id, field, checked)?;
    }
    if geometry {
        edit::refresh_bound_ends(model, tx, page, &BTreeSet::from([id.clone()]))?;
    } else if let Some(format) = set.get("textFormat") {
        // A format change can resize a text without changing any of its characters.
        refresh_measured(model, tx, element, || {
            edit::text_element(&id, element.text.clone(), element.runs.clone(), (!format.is_null()).then(|| format.clone()))
        })?;
    }
    Ok(json!({ "updated": [id.as_str()] }))
}

/// `edit.delete { ids }`: with everything inside frames and groups.
pub fn delete(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let (_, page) = params::elements_on_one_page(model, &ids)?;
    let deleted = edit::delete(model, tx, page, &ids)?;
    Ok(json!({ "deleted": edit::id_list(&deleted) }))
}

/// The smallest frame on `page` whose box holds `point`, not one of `excluding` (v1's
/// `getBoardFrameAtPoint`).
pub fn frame_at<'a>(model: &'a BoardModel, page: &'a PageView, point: Point, excluding: &HashSet<&ObjectId>) -> Option<&'a Element> {
    let frames = model
        .elements_of(page)
        .filter(|element| element.kind == Kind::Frame)
        .filter_map(|element| model.rect(element).map(|rect| (&element.id, rect)));
    smallest_frame(frames, point, excluding).and_then(|id| model.element(id))
}

/// The common destination query for execution and historical premise replay. Equal-area ties
/// keep page order, exactly as Iterator::min_by in the original implementation.
pub fn smallest_frame<'a>(frames: impl Iterator<Item = (&'a ObjectId, Rect)>, point: Point, excluding: &HashSet<&ObjectId>) -> Option<&'a ObjectId> {
    frames
        .filter(|(id, _)| !excluding.contains(id))
        .filter(|(_, rect)| point.x >= rect.x0 && point.x <= rect.x1 && point.y >= rect.y0 && point.y <= rect.y1)
        .min_by(|(_, a), (_, b)| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
        .map(|(id, _)| id)
}

/// After a move by (`dx`, `dy`), each root's frame (v1's translate end in
/// `useWhiteboardInteractionMachine.ts`): a root whose centre lands in a frame it is not moving
/// with becomes that frame's child, in front of it; one that leaves its frame for none leaves it;
/// a group's member stays in its group. Answers the roots whose parent changed, with the new one.
fn reparent(model: &BoardModel, tx: &mut Tx<'_>, page: &PageView, tops: &[ObjectId], moved: &[ObjectId], dx: f64, dy: f64) -> Result<Vec<Value>> {
    let moving: HashSet<&ObjectId> = moved.iter().collect();
    let mut out = Vec::new();
    for id in tops {
        let Some(element) = model.element(id) else { continue };
        let Some(bounds) = model.bounds(element) else { continue };
        let center = bounds.center();
        let frame = frame_at(model, page, Point::new(center.x + dx, center.y + dy), &moving);
        let current = element.parent.as_ref();
        let container = current.and_then(|parent| model.element(parent)).map(|parent| parent.kind);
        if container == Some(Kind::Group) {
            // A group's member stays in its group; the group itself is a root when it moves.
            continue;
        }
        let in_frame = container == Some(Kind::Frame);
        let next = match frame {
            Some(frame) => Some(&frame.id),
            None if in_frame => None,
            None => current,
        };
        if next == current {
            continue;
        }
        match next {
            Some(parent) => {
                check_parent(model, page, Some(id), parent)?;
                tx.set(id, "parent", json!(parent.as_str()))?;
                // A child is drawn in front of its frame.
                if !element.kind.can_contain() {
                    let items = tx.list_items(&page.id, "elements")?;
                    let (from, at) = (items.iter().position(|item| item == id), items.iter().position(|item| item == parent));
                    if let (Some(from), Some(at)) = (from, at)
                        && from < at
                    {
                        tx.list_move(&page.id, "elements", from, at)?;
                    }
                }
            }
            None => tx.set(id, "parent", Value::Null)?,
        }
        out.push(json!({ "id": id.as_str(), "parent": next.map(ObjectId::as_str) }));
    }
    Ok(out)
}

/// `element.move { ids, delta: [dx, dy] }` or `{ ids, to: [x, y] }` (the selection's top-left);
/// with `reparent: true`, each moved root takes the frame its centre lands in (a drag's drop).
pub fn move_elements(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let (elements, page) = params::elements_on_one_page(model, &ids)?;
    let (dx, dy) = match (params::opt_point(params, "delta")?, params::opt_point(params, "to")?) {
        (Some(delta), None) => (delta.x, delta.y),
        (None, Some(to)) => {
            let bounds =
                elements.iter().filter_map(|element| model.bounds(element)).reduce(Rect::union).ok_or_else(|| invalid("the elements have no box"))?;
            (to.x - bounds.x0, to.y - bounds.y0)
        }
        _ => return Err(invalid("give exactly one of `delta` and `to`")),
    };
    let moved = edit::move_by(model, tx, page, &ids, dx, dy)?;
    if params::opt_bool(params, "reparent")?.unwrap_or(false) {
        let reparented = reparent(model, tx, page, &roots(model, &ids), &moved, dx, dy)?;
        return Ok(json!({ "moved": id_list(&moved), "reparented": reparented }));
    }
    Ok(json!({ "moved": id_list(&moved) }))
}

/// Writes `element`'s geometry mapped into a new box: `map` takes old world points to new ones,
/// `scale` the size factors.
fn reshape(tx: &mut Tx<'_>, element: &Element, map: &dyn Fn(Point) -> Point, scale: (f64, f64)) -> Result<()> {
    match element.kind {
        Kind::Group => {}
        Kind::Stroke => tx.set(&element.id, "points", Point::list_json(&element.points.iter().map(|p| map(*p)).collect::<Vec<_>>()))?,
        Kind::Connector => {
            for (terminal, end) in [("start", &element.start), ("end", &element.end)] {
                if let Some(end) = end
                    && end.binding.is_none()
                {
                    tx.set(&element.id, terminal, End::free(map(end.point)).to_json())?;
                }
            }
            if !element.waypoints.is_empty() {
                tx.set(&element.id, "waypoints", Point::list_json(&element.waypoints.iter().map(|p| map(*p)).collect::<Vec<_>>()))?;
            }
        }
        _ => {
            if let Some(position) = element.position {
                edit::set_position(tx, &element.id, map(position))?;
            }
            if let Some(size) = element.size {
                edit::set_size(tx, &element.id, Size::new(size.w * scale.0.abs(), size.h * scale.1.abs()))?;
            }
        }
    }
    Ok(())
}

/// `element.resize { id, frame: { x, y, width, height } }`: a box gets the new frame (a rotated one keeps
/// its rotation about the new box's centre); a stroke, a group or a free connector is scaled into
/// it. `{ ids, frame }` scales a selection: `frame` is the new area of the elements' bounds.
pub fn resize(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    if params.get("ids").is_some_and(|ids| !ids.is_null()) {
        return resize_many(model, tx, params);
    }
    let id = params::id(params, "id")?;
    let element = params::element(model, &id)?;
    let (target, given) = params::area(params.get("frame").unwrap_or(&Value::Null), "frame")?;
    let page = model.page_of(&id).ok_or_else(|| not_found(format!("no element {}", id.as_str())))?;
    // A box takes the new box and what it holds stays where it is: only the box is written. A
    // stroke, a group or a free connector is scaled with everything inside it.
    let moved = if element.kind.boxed() { vec![id.clone()] } else { subtree(model, std::slice::from_ref(&id)) };
    check_unlocked(model, &moved)?;
    let old = model.bounds(element).ok_or_else(|| invalid(format!("a {} without geometry cannot be resized", element.kind.as_str())))?;
    if element.kind.boxed() {
        edit::set_position(tx, &id, Point::new(target.x0, target.y0))?;
        edit::set_size(tx, &id, given)?;
        // A frame's content stays where it is; only the frame changes.
    } else {
        let sx = if old.width() > 0.0 { target.width() / old.width() } else { 1.0 };
        let sy = if old.height() > 0.0 { target.height() / old.height() } else { 1.0 };
        let map = |point: Point| Point::new(target.x0 + (point.x - old.x0) * sx, target.y0 + (point.y - old.y0) * sy);
        for inner in &moved {
            if let Some(inner) = model.element(inner) {
                reshape(tx, inner, &map, (sx, sy))?;
            }
        }
    }
    edit::refresh_bound_ends(model, tx, page, &moved.iter().cloned().collect())?;
    Ok(json!({ "updated": id_list(&moved) }))
}

/// The smallest side a resized box keeps.
const MIN_SIDE: f64 = 1.0;

/// `element.resize { ids, frame }`: every element of the selection (and what is inside them) mapped
/// from the selection's bounds into `frame`, as v1's `resizeWhiteboardElements`: a box keeps its
/// centre's place in the selection and scales its size (its rotation stays), a text's letters
/// scale with the area, strokes and free connector ends follow their points.
fn resize_many(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    if params.get("id").is_some_and(|id| !id.is_null()) {
        return Err(invalid("give `id` or `ids`, not both"));
    }
    let (target, _) = params::area(params.get("frame").unwrap_or(&Value::Null), "frame")?;
    let (_, page) = params::elements_on_one_page(model, &ids)?;
    let tops = roots(model, &ids);
    let moved = subtree(model, &tops);
    check_unlocked(model, &moved)?;
    let old = tops
        .iter()
        .filter_map(|id| model.element(id))
        .filter_map(|element| model.bounds(element))
        .reduce(Rect::union)
        .ok_or_else(|| invalid("the elements have no box"))?;
    let sx = if old.width() > 0.0 { target.width() / old.width() } else { 1.0 };
    let sy = if old.height() > 0.0 { target.height() / old.height() } else { 1.0 };
    let map = |point: Point| Point::new(target.x0 + (point.x - old.x0) * sx, target.y0 + (point.y - old.y0) * sy);
    for id in &moved {
        let Some(element) = model.element(id) else { continue };
        match element.kind {
            Kind::Group => {}
            Kind::Stroke | Kind::Connector => reshape(tx, element, &map, (sx, sy))?,
            Kind::Text => {
                if let Some(position) = element.position {
                    edit::set_position(tx, id, map(position))?;
                }
                if let Some(size) = element.size {
                    edit::set_size(tx, id, Size::new((size.w * sx).max(MIN_SIDE), (size.h * sy).max(MIN_SIDE)))?;
                }
                let letters = element.register("fontSize").and_then(Value::as_f64).unwrap_or(kition_board_kdm::geometry::DEFAULT_TEXT_SIZE);
                let scaled = (letters * (sx * sy).max(0.04).sqrt()).clamp(8.0, 1000.0);
                tx.set(id, "fontSize", json!((scaled * 100.0).round() / 100.0))?;
            }
            _ => {
                let Some(rect) = model.rect(element) else { continue };
                let center = map(rect.center());
                let (w, h) = ((rect.width() * sx).max(MIN_SIDE), (rect.height() * sy).max(MIN_SIDE));
                edit::set_position(tx, id, Point::new(center.x - w / 2.0, center.y - h / 2.0))?;
                edit::set_size(tx, id, Size::new(w, h))?;
            }
        }
    }
    edit::refresh_bound_ends(model, tx, page, &moved.iter().cloned().collect())?;
    Ok(json!({ "updated": id_list(&moved) }))
}

/// `element.rotate { ids, angle, about?: "each" | "selection" }`: `angle` in degrees, clockwise.
pub fn rotate(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let degrees = params::num(params, "angle")?;
    if degrees.abs() > 3600.0 {
        return Err(invalid("`angle` must be within ±3600 degrees"));
    }
    let about = params::opt_string(params, "about")?.unwrap_or("each");
    let (elements, page) = params::elements_on_one_page(model, &ids)?;
    let tops = roots(model, &ids);
    let moved = subtree(model, &tops);
    check_unlocked(model, &moved)?;
    let selection_center = match about {
        "each" => None,
        "selection" => elements.iter().filter_map(|element| model.bounds(element)).reduce(Rect::union).map(|bounds| bounds.center()),
        _ => return Err(invalid("`about` must be each or selection")),
    };
    // Each selected root turns about its own centre with everything inside it (a group as one),
    // or the whole selection about the selection's centre.
    for top in &tops {
        let Some(root) = model.element(top) else { continue };
        let center = selection_center.or_else(|| model.bounds(root).map(|bounds| bounds.center())).unwrap_or_default();
        for id in subtree(model, std::slice::from_ref(top)) {
            let Some(element) = model.element(&id) else { continue };
            match element.kind {
                Kind::Group => {}
                Kind::Stroke | Kind::Connector => reshape(tx, element, &|point: Point| point.rotate(center, degrees), (1.0, 1.0))?,
                _ => {
                    if let Some(rect) = model.rect(element) {
                        let moved_center = rect.center().rotate(center, degrees);
                        let (dx, dy) = (moved_center.x - rect.center().x, moved_center.y - rect.center().y);
                        if dx != 0.0 || dy != 0.0 {
                            edit::set_position(tx, &id, Point::new(rect.x0 + dx, rect.y0 + dy))?;
                        }
                    }
                    // A frame or a card has no rotation (`element.set` refuses it): it only moves.
                    if element.kind.turns() {
                        let rotation = (element.rotation + degrees).rem_euclid(360.0);
                        edit::set_rotation(tx, &id, rotation)?;
                    }
                }
            }
        }
    }
    edit::refresh_bound_ends(model, tx, page, &moved.iter().cloned().collect())?;
    Ok(json!({ "updated": id_list(&moved) }))
}

/// `element.style { ids, style: { strokeColor?, fillColor?, … } }`: each element takes the fields
/// its kind uses; a field no element uses is refused.
pub fn style(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let style = params::object(params, "style")?.filter(|style| !style.is_empty()).ok_or_else(|| invalid("`style` must name at least one field"))?;
    let (elements, page) = params::elements_on_one_page(model, &ids)?;
    for field in style.keys() {
        if !STYLE_FIELDS.contains(&field.as_str()) {
            return Err(invalid(format!("`{field}` is not a style field ({})", STYLE_FIELDS.join(", "))));
        }
        if !elements.iter().any(|element| fields::uses(element.kind, field)) {
            return Err(invalid(format!("none of the elements uses `{field}`")));
        }
    }
    let mut updated = Vec::new();
    for element in elements {
        if element.locked {
            return Err(params::locked(&element.id));
        }
        let mut touched = false;
        for (field, value) in style {
            if fields::uses(element.kind, field) {
                tx.set(&element.id, field, fields::check(element.kind, field, value)?)?;
                touched = true;
            }
        }
        if touched {
            updated.push(element.id.clone());
        }
    }
    // A text's box is measured from its letters (its height too when it has a fixed width): ends
    // bound to it follow.
    let measured: BTreeSet<ObjectId> = updated
        .iter()
        .filter(|id| model.element(id).is_some_and(|element| element.kind == Kind::Text))
        .filter(|_| style.keys().any(|field| field == "fontSize" || field == "fontFamily"))
        .cloned()
        .collect();
    if !measured.is_empty() {
        edit::refresh_bound_ends(model, tx, page, &measured)?;
    }
    Ok(json!({ "updated": id_list(&updated) }))
}

/// A native text field can still be displaying its previous value when an ordered batch
/// reaches the engine (including during composition). Only apply the user's edits to that
/// displayed text. Concurrent insertions at a gap are already in the document and come first.
fn edited_label<'a>(base: Option<&str>, current: &str, typed: &'a str) -> Cow<'a, str> {
    let Some(base) = base.filter(|base| *base != current) else { return Cow::Borrowed(typed) };
    let remote = kition_kit::session::diff_text(base, current);
    let local = kition_kit::session::diff_text(base, typed);
    let mut remote = remote.iter().peekable();
    let mut local = local.iter().peekable();
    let mut resume = 0;
    let mut merged = String::new();
    for (index, original) in base.chars().map(Some).chain(std::iter::once(None)).enumerate() {
        for edits in [&mut remote, &mut local] {
            if let Some(edit) = edits.next_if(|edit| edit.index == index) {
                merged.push_str(&edit.insert);
                resume = resume.max(index + edit.delete);
            }
        }
        if index >= resume
            && let Some(ch) = original
        {
            merged.push(ch);
        }
    }
    Cow::Owned(merged)
}

/// `element.setText { id, text }`: the label, title or caption, written as the difference to
/// the current text so concurrent typing merges.
pub fn set_text(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let id = params::id(params, "id")?;
    let text = params::string(params, "text")?;
    let element = params::element(model, &id)?;
    if element.kind == Kind::Connector {
        return Err(invalid("a connector's label is set with connector.setLabel {id, text, labelPosition?}"));
    }
    if !fields::uses(element.kind, "text") {
        return Err(invalid(format!("a {} has no text", element.kind.as_str())));
    }
    if element.locked {
        return Err(params::locked(&id));
    }
    let base = params.get("baseText").map(|_| params::string(params, "baseText")).transpose()?;
    if base.is_some_and(|base| base.chars().count() > 100_000) || text.chars().count() > 100_000 {
        return Err(invalid("label input exceeds 100000 characters"));
    }
    let text = edited_label(base, &element.text, text);
    if text.chars().count() > 100_000 {
        return Err(invalid("`text` is longer than 100000 characters"));
    }
    write_text(tx, &id, "text", &element.text, &text)?;
    refresh_measured(model, tx, element, || edit::retexted(element, &text))?;
    Ok(json!({ "updated": [id.as_str()] }))
}

/// After a change of a text's characters or marks: the ends bound to a text follow its measured
/// box (its width without a stored size, its height with a fixed width), which `fresh` gives (the
/// transaction cannot read a text back).
fn refresh_measured(model: &BoardModel, tx: &mut Tx<'_>, element: &Element, fresh: impl FnOnce() -> Element) -> Result<()> {
    if element.kind != Kind::Text || model.connectors_bound_to(&element.id).is_empty() {
        return Ok(());
    }
    let Some(page) = model.page_of(&element.id) else { return Ok(()) };
    let fresh = edit::Fresh::from([(element.id.clone(), fresh())]);
    edit::refresh_bound_ends_in(model, tx, page, &BTreeSet::from([element.id.clone()]), &fresh)
}

/// UTF-16 offset `at` in `text` as a Unicode scalar offset.
fn scalar_offset(text: &str, at: usize) -> Result<usize> {
    let mut units = 0;
    for (index, ch) in text.chars().enumerate() {
        if units == at {
            return Ok(index);
        }
        units += ch.len_utf16();
        if units > at {
            return Err(invalid("a UTF-16 offset falls inside a character"));
        }
    }
    if units == at { Ok(text.chars().count()) } else { Err(invalid("the range is outside the text")) }
}

/// `text.mark { id, range: { start, end }, mark: bold | italic | link, value?, units? }`: `value`
/// `null` removes the mark; `link` takes `{ "href" }` (http, https or mailto).
pub fn mark(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let id = params::id(params, "id")?;
    let element = params::element(model, &id)?;
    if !fields::uses(element.kind, "text") {
        return Err(invalid(format!("a {} has no text", element.kind.as_str())));
    }
    if element.locked {
        return Err(params::locked(&id));
    }
    let form = "`range` is { start, end }, characters counted from 0 (the end not included), as `{\"start\": 0, \"end\": 5}`";
    let range = params.get("range").and_then(Value::as_object).ok_or_else(|| invalid(form))?;
    if let Some(other) = range.keys().filter(|key| !matches!(key.as_str(), "start" | "end")).min() {
        return Err(invalid(format!("`range.{other}` is not a member of a range: {form}")));
    }
    let bound = |key: &str| range.get(key).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok()).ok_or_else(|| invalid(form));
    let (mut start, mut end) = (bound("start")?, bound("end")?);
    match params::opt_string(params, "units")?.unwrap_or("scalar") {
        "scalar" => {}
        "utf16" => (start, end) = (scalar_offset(&element.text, start)?, scalar_offset(&element.text, end)?),
        _ => return Err(invalid("`units` must be scalar or utf16")),
    }
    if start >= end || end > element.text.chars().count() {
        return Err(invalid("`range` must be a non-empty range inside the text"));
    }
    let mark = params::string(params, "mark")?;
    let value = params.get("value").cloned();
    let value = match (mark, value) {
        ("bold" | "italic", None) => json!(true),
        ("bold" | "italic", Some(Value::Bool(true))) => json!(true),
        ("bold" | "italic" | "link", Some(Value::Null)) => Value::Null,
        ("link", Some(link)) => {
            let wrong = || invalid(format!("`value` is {link}: a link is {{ href }}, as `{{\"href\": \"https://kition.ai\"}}`"));
            let object = link.as_object().ok_or_else(wrong)?;
            if let Some(other) = params::unknown_member(object, &["href"]) {
                return Err(invalid(format!("`value.{other}` is not a member of a link: a link is {{ href }}")));
            }
            let href = object.get("href").and_then(Value::as_str).ok_or_else(wrong)?;
            if !["http://", "https://", "mailto:"].iter().any(|scheme| href.starts_with(scheme)) {
                return Err(invalid("a link must be http, https or mailto"));
            }
            json!({ "href": href })
        }
        ("bold" | "italic" | "link", _) => return Err(invalid("`value` must be true, a link { href }, or null to remove")),
        _ => return Err(invalid("`mark` must be bold, italic or link")),
    };
    if value.is_null() {
        tx.text_unmark(&id, "text", start, end, mark)?;
    } else {
        tx.text_mark(&id, "text", start, end, mark, value.clone())?;
    }
    refresh_measured(model, tx, element, || {
        let mut marks = edit::char_marks(element);
        for marks in marks.iter_mut().take(end).skip(start) {
            if value.is_null() {
                marks.remove(mark);
            } else {
                marks.insert(mark.to_owned(), value.clone());
            }
        }
        edit::text_element(&id, element.text.clone(), edit::runs_of(&element.text, &marks), element.register("textFormat").cloned())
    })?;
    Ok(json!({ "updated": [id.as_str()] }))
}

/// `arrange.bringToFront`, `arrange.bringForward`, `arrange.sendBackward`, `arrange.sendToBack`
/// `{ ids }`: the elements to the front, one step forward, one step backward or to the back of
/// their page's stacking order.
pub fn arrange(model: &BoardModel, tx: &mut Tx<'_>, command: &str, params: &Value) -> Result<Value> {
    let placement = match command {
        "arrange.bringToFront" => "front",
        "arrange.bringForward" => "forward",
        "arrange.sendBackward" => "backward",
        _ => "back",
    };
    reorder(model, tx, params, placement)
}

fn reorder(model: &BoardModel, tx: &mut Tx<'_>, params: &Value, placement: &str) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let (_, page) = params::elements_on_one_page(model, &ids)?;
    // A container moves with what it holds (v1's `reorderBoardElements`): a frame stays behind its
    // children, a group before its members.
    let moving = subtree(model, &ids);
    let selected: BTreeSet<&ObjectId> = moving.iter().collect();
    let mut order: Vec<ObjectId> = tx.list_items(&page.id, "elements")?;
    match placement {
        "front" => {
            let (picked, rest): (Vec<_>, Vec<_>) = order.into_iter().partition(|id| selected.contains(id));
            order = rest.into_iter().chain(picked).collect();
        }
        "back" => {
            let (picked, rest): (Vec<_>, Vec<_>) = order.into_iter().partition(|id| selected.contains(id));
            order = picked.into_iter().chain(rest).collect();
        }
        "forward" => {
            for index in (0..order.len().saturating_sub(1)).rev() {
                if order.get(index).is_some_and(|id| selected.contains(id)) && order.get(index + 1).is_some_and(|id| !selected.contains(id)) {
                    order.swap(index, index + 1);
                }
            }
        }
        "backward" => {
            for index in 1..order.len() {
                if order.get(index).is_some_and(|id| selected.contains(id)) && order.get(index - 1).is_some_and(|id| !selected.contains(id)) {
                    order.swap(index, index - 1);
                }
            }
        }
        _ => {}
    }
    // Moves into the new order one item at a time, so concurrent edits of the list merge.
    for (target, id) in order.iter().enumerate() {
        let current = tx.list_items(&page.id, "elements")?;
        if let Some(from) = current.iter().position(|item| item == id)
            && from != target
        {
            tx.list_move(&page.id, "elements", from, target)?;
        }
    }
    Ok(json!({}))
}

/// `element.lock { ids, locked }`.
pub fn lock(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let flag = params::opt_bool(params, "locked")?.ok_or_else(|| invalid("`locked` must be true or false"))?;
    params::elements_on_one_page(model, &ids)?;
    for id in &ids {
        tx.set(id, "locked", if flag { json!(true) } else { Value::Null })?;
    }
    Ok(json!({ "updated": id_list(&ids) }))
}

/// `arrange.group { ids }`: a new group holding the elements' roots, inside their common parent;
/// answers its `{ id }`.
pub fn group(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let (_, page) = params::elements_on_one_page(model, &ids)?;
    let members = roots(model, &ids);
    check_unlocked(model, &members)?;
    let parents: BTreeSet<Option<ObjectId>> = members.iter().map(|id| model.element(id).and_then(|element| element.parent.clone())).collect();
    let mut fields = Map::new();
    fields.insert("kind".into(), json!("group"));
    if let (1, Some(Some(parent))) = (parents.len(), parents.iter().next()) {
        fields.insert("parent".into(), json!(parent.as_str()));
    }
    let group = kition_board_kdm::create(tx, ELEMENT, fields)?;
    let first = tx.list_items(&page.id, "elements")?.iter().position(|id| members.contains(id)).unwrap_or(0);
    tx.list_insert(&page.id, "elements", first, &group)?;
    for id in &members {
        tx.set(id, "parent", json!(group.as_str()))?;
    }
    Ok(json!({ "id": group.as_str() }))
}

/// `arrange.ungroup { ids }`: the members move to the group's parent; the groups go. Answers the
/// members' `{ ids }`.
pub fn ungroup(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let (groups, page) = params::elements_on_one_page(model, &ids)?;
    let going: HashSet<&ObjectId> = ids.iter().collect();
    let mut freed = Vec::new();
    for group in groups {
        if group.kind != Kind::Group {
            return Err(invalid(format!("{} is a {}, not a group", group.id.as_str(), group.kind.as_str())));
        }
        if group.locked {
            return Err(params::locked(&group.id));
        }
        // The members go to the nearest container above that stays: a group inside another one
        // ungrouped with it goes too.
        let mut above = group.parent.clone();
        let mut depth = 0;
        while let Some(parent) = above.as_ref().filter(|parent| going.contains(parent)) {
            if depth > kition_board_kdm::view::MAX_DEPTH {
                above = None;
                break;
            }
            depth += 1;
            above = model.element(parent).and_then(|element| element.parent.clone());
        }
        let parent = above.as_ref().map_or(Value::Null, |parent| json!(parent.as_str()));
        for child in model.children(&group.id) {
            if going.contains(&child.id) {
                continue;
            }
            if child.locked {
                return Err(params::locked(&child.id));
            }
            tx.set(&child.id, "parent", parent.clone())?;
            freed.push(child.id.clone());
        }
        edit::unlist(tx, &page.id, &group.id)?;
        tx.delete(&group.id)?;
    }
    Ok(json!({ "ids": id_list(&freed) }))
}

/// `frame.add { page?, frame, text?, children? }`: a frame behind its children; answers its `id`.
pub fn frame_create(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let (rect, size) = params::area(params.get("frame").unwrap_or(&Value::Null), "frame")?;
    let title = params::opt_string(params, "text")?.unwrap_or_default();
    let children = match params.get("children") {
        None | Some(Value::Null) => Vec::new(),
        Some(_) => params::ids(params, "children")?,
    };
    for child in &children {
        params::element(model, child)?;
        if model.page_of(child).map(|found| &found.id) != Some(&page.id) {
            return Err(invalid("the children must be on the frame's page"));
        }
    }
    let members = roots(model, &children);
    check_unlocked(model, &members)?;
    let mut fields = Map::new();
    fields.insert("kind".into(), json!("frame"));
    fields.insert("frame".into(), Frame { position: Point::new(rect.x0, rect.y0), size: Some(size), rotation: 0.0 }.to_json());
    let frame = kition_board_kdm::create(tx, ELEMENT, fields)?;
    if !title.is_empty() {
        tx.text_insert(&frame, "text", 0, title)?;
    }
    let at = tx.list_items(&page.id, "elements")?.iter().position(|id| members.contains(id));
    match at {
        Some(at) => tx.list_insert(&page.id, "elements", at, &frame)?,
        None => edit::append(tx, &page.id, &frame)?,
    }
    for id in &members {
        tx.set(id, "parent", json!(frame.as_str()))?;
    }
    Ok(json!({ "id": frame.as_str() }))
}

/// `frame.fit { id, padding? }`: the frame's box around its children.
pub fn frame_fit(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let id = params::id(params, "id")?;
    let frame = params::element(model, &id)?;
    if frame.kind != Kind::Frame {
        return Err(invalid(format!("{} is not a frame", id.as_str())));
    }
    if frame.locked {
        return Err(params::locked(&id));
    }
    let padding = params::opt_num(params, "padding")?.unwrap_or(32.0);
    if !(0.0..=10_000.0).contains(&padding) {
        return Err(invalid("`padding` must be between 0 and 10000"));
    }
    let bounds = model
        .children(&id)
        .into_iter()
        .filter_map(|child| model.bounds(child))
        .reduce(Rect::union)
        .ok_or_else(|| invalid("the frame has no children to fit"))?;
    edit::set_position(tx, &id, Point::new(bounds.x0 - padding, bounds.y0 - padding))?;
    edit::set_size(tx, &id, Size::new(bounds.width() + 2.0 * padding, bounds.height() + 2.0 * padding))?;
    if let Some(page) = model.page_of(&id) {
        edit::refresh_bound_ends(model, tx, page, &BTreeSet::from([id.clone()]))?;
    }
    Ok(json!({ "updated": [id.as_str()] }))
}

/// `stroke.add { page?, points, style? }`.
pub fn stroke_create(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let points = params::points(params.get("points").unwrap_or(&Value::Null), "points", 100_000)?;
    if points.len() < 2 {
        return Err(invalid("a stroke needs at least two `points`"));
    }
    let mut fields = Map::new();
    fields.insert("kind".into(), json!("stroke"));
    fields.insert("points".into(), Point::list_json(&points));
    if let Some(style) = params::object(params, "style")? {
        for (field, value) in style {
            if !["strokeColor", "strokeSize", "dashStyle", "opacity"].contains(&field.as_str()) {
                return Err(invalid(format!("a stroke has no `{field}`")));
            }
            fields.insert(field.clone(), fields::check(Kind::Stroke, field, value)?);
        }
    }
    let mut list = edit::Appender::new(tx, &page.id)?;
    let id = create_one(tx, &mut list, fields, "")?;
    Ok(json!({ "id": id.as_str() }))
}

/// `element.transform { ids, frame }` (one element) or `{ ids, dx?, dy? }`, `{ ids, rotateBy }`,
/// `{ ids, scaleX?, scaleY? }`: one change per call (decision D3 of the canvas kits).
///
/// - `frame` gives one boxed element its whole box, as board_query reads it;
/// - `dx`, `dy` move the elements (and what is inside them) by that much;
/// - `rotateBy` turns each element about its own centre, clockwise in degrees;
/// - `scaleX`, `scaleY` scale the box the elements cover together about its top-left corner.
///
/// Answers what changed, as the editor's move, resize and rotate do: `{ moved }` or `{ updated }`.
pub fn transform(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let given = |key: &str| params.get(key).is_some_and(|value| !value.is_null());
    let changes = [given("frame"), given("dx") || given("dy"), given("rotateBy"), given("scaleX") || given("scaleY")];
    let one_rule = "element.transform makes one change per call: `frame` (one element), `dx`/`dy`, `rotateBy`, or `scaleX`/`scaleY`";
    match changes.iter().filter(|change| **change).count() {
        0 => return Err(invalid(format!("{one_rule}; it was given none"))),
        1 => {}
        _ => return Err(invalid(format!("{one_rule}; give the others in a step of their own"))),
    }
    let (elements, page) = params::elements_on_one_page(model, &ids)?;
    if given("frame") {
        let [element] = elements.as_slice() else {
            return Err(invalid(format!("`frame` gives one element its box: `ids` names {} elements; give one, or one step each", ids.len())));
        };
        if !element.kind.boxed() {
            return Err(invalid(format!(
                "a {} has no frame of its own: move it with `dx`/`dy`, turn it with `rotateBy`, scale it with `scaleX`/`scaleY`",
                element.kind.as_str()
            )));
        }
        if element.locked {
            return Err(params::locked(&element.id));
        }
        let frame = params::frame(params.get("frame").unwrap_or(&Value::Null), "frame", element.kind)?;
        kition_board_kdm::write_frame(tx, &element.id, &frame.to_json())?;
        edit::refresh_bound_ends(model, tx, page, &BTreeSet::from([element.id.clone()]))?;
        return Ok(json!({ "updated": [element.id.as_str()] }));
    }
    if changes[1] {
        let dx = params::opt_num(params, "dx")?.unwrap_or(0.0);
        let dy = params::opt_num(params, "dy")?.unwrap_or(0.0);
        if dx.abs() > params::MAX_COORDINATE || dy.abs() > params::MAX_COORDINATE {
            return Err(invalid(format!("`dx` and `dy` must be within ±{}", params::MAX_COORDINATE)));
        }
        let moved = edit::move_by(model, tx, page, &ids, dx, dy)?;
        return Ok(json!({ "moved": id_list(&moved) }));
    }
    if changes[2] {
        let angle = params::num(params, "rotateBy")?;
        return rotate(model, tx, &json!({ "ids": id_list(&ids), "angle": angle, "about": "each" }))
            .map_err(|error| renamed(error, "`angle`", "`rotateBy`"));
    }
    let scale = |key: &str| -> Result<f64> {
        let factor = params::opt_num(params, key)?.unwrap_or(1.0);
        if factor > 0.0 && factor <= 1000.0 { Ok(factor) } else { Err(invalid(format!("`{key}` is {factor}: a factor above 0 and at most 1000"))) }
    };
    let (sx, sy) = (scale("scaleX")?, scale("scaleY")?);
    let old = roots(model, &ids)
        .iter()
        .filter_map(|id| model.element(id))
        .filter_map(|element| model.bounds(element))
        .reduce(Rect::union)
        .ok_or_else(|| invalid("the elements have no box"))?;
    let frame = json!({ "x": old.x0, "y": old.y0, "width": old.width() * sx, "height": old.height() * sy });
    resize_many(model, tx, &json!({ "ids": id_list(&ids), "frame": frame }))
}

/// A refusal of the command a transform runs, in the words of `element.transform`.
fn renamed(error: kition_kit::session::KitError, from: &str, to: &str) -> kition_kit::session::KitError {
    kition_kit::session::KitError::new(error.to_string().replace(from, to))
}

/// `element.reparent { ids, parent, before? }`: the elements (with what is inside them) go into
/// `parent`, a frame or a group on their page, or the page itself (`page:…`) for none; in the
/// stacking order just behind the element `before` names, else in front of everything.
pub fn reparent_into(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let ids = params::ids(params, "ids")?;
    let (_, page) = params::elements_on_one_page(model, &ids)?;
    let parent = params::string(params, "parent")?;
    let parent = if parent == page.id.as_str() {
        None
    } else {
        let parent = ObjectId::from_string(parent);
        for id in &ids {
            check_parent(model, page, Some(id), &parent)?;
        }
        Some(parent)
    };
    let moving = subtree(model, &ids);
    check_unlocked(model, &moving)?;
    let before = match params::opt_string(params, "before")? {
        None => None,
        Some(before) => {
            let before = ObjectId::from_string(before);
            if model.page_of(&before).map(|found| &found.id) != Some(&page.id) {
                return Err(not_found(format!("`before` names no element of the elements' page: {}", before.as_str())));
            }
            if moving.contains(&before) {
                return Err(invalid("`before` names an element being moved: name one they go behind"));
            }
            Some(before)
        }
    };
    // Paste returns the container and its members. Only the selected roots change parent.
    for id in roots(model, &ids) {
        tx.set(&id, "parent", parent.as_ref().map_or(Value::Null, |parent| json!(parent.as_str())))?;
    }
    let order: Vec<ObjectId> = tx.list_items(&page.id, "elements")?;
    let picked: Vec<ObjectId> = order.iter().filter(|id| moving.contains(id)).cloned().collect();
    let mut rest: Vec<ObjectId> = order.into_iter().filter(|id| !moving.contains(id)).collect();
    let at = before.and_then(|before| rest.iter().position(|id| *id == before)).unwrap_or(rest.len());
    rest.splice(at..at, picked);
    for (target, id) in rest.iter().enumerate() {
        let current = tx.list_items(&page.id, "elements")?;
        if let Some(from) = current.iter().position(|item| item == id)
            && from != target
        {
            tx.list_move(&page.id, "elements", from, target)?;
        }
    }
    Ok(json!({}))
}
