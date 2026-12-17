//! Reading command parameters: every missing or malformed parameter is a typed `invalid-params`
//! error naming it, never a panic (requirement E3).

use kition_board_kdm::{BoardModel, Element, Frame, Kind, PageView, Point, Size};
use kition_kit::kdm::ObjectId;
use kition_kit::session::KitError;
use serde_json::Value;

/// The largest coordinate a command accepts (board units).
pub const MAX_COORDINATE: f64 = 1_000_000.0;
/// The largest width or height a command accepts.
pub const MAX_DIMENSION: f64 = 100_000.0;
/// The most elements one command creates or changes (design note 1.6, P3).
pub const MAX_OBJECTS: usize = 10_000;

pub fn invalid(message: impl Into<String>) -> KitError {
    KitError::new(format!("invalid-params: {}", message.into()))
}

pub fn not_found(message: impl Into<String>) -> KitError {
    KitError::new(format!("not-found: {}", message.into()))
}

pub fn locked(id: &ObjectId) -> KitError {
    KitError::new(format!("locked: element {} is locked; unlock it with element.lock", id.as_str()))
}

pub type Result<T> = std::result::Result<T, KitError>;

/// A required string parameter.
pub fn string<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    params.get(key).and_then(Value::as_str).ok_or_else(|| invalid(format!("`{key}` must be a string")))
}

/// An optional string parameter (absent or null is `None`).
pub fn opt_string<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(invalid(format!("`{key}` must be a string"))),
    }
}

/// A required id parameter.
pub fn id(params: &Value, key: &str) -> Result<ObjectId> {
    string(params, key).map(ObjectId::from_string)
}

/// A required non-empty list of ids, without duplicates, at most [`MAX_OBJECTS`].
pub fn ids(params: &Value, key: &str) -> Result<Vec<ObjectId>> {
    let list = params.get(key).and_then(Value::as_array).ok_or_else(|| invalid(format!("`{key}` must be a list of element ids")))?;
    if list.is_empty() {
        return Err(invalid(format!("`{key}` names no element")));
    }
    if list.len() > MAX_OBJECTS {
        return Err(invalid(format!("board.too-many-objects: `{key}` names more than {MAX_OBJECTS} elements")));
    }
    let mut out: Vec<ObjectId> = Vec::with_capacity(list.len());
    for item in list {
        let id = item.as_str().map(ObjectId::from_string).ok_or_else(|| invalid(format!("`{key}` must hold ids (strings)")))?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// A finite number.
pub fn number(value: &Value, what: &str) -> Result<f64> {
    value.as_f64().filter(|v| v.is_finite()).ok_or_else(|| invalid(format!("`{what}` must be a finite number")))
}

/// A required finite number parameter.
pub fn num(params: &Value, key: &str) -> Result<f64> {
    number(params.get(key).unwrap_or(&Value::Null), key)
}

/// An optional finite number parameter.
pub fn opt_num(params: &Value, key: &str) -> Result<Option<f64>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => number(value, key).map(Some),
    }
}

/// An optional boolean parameter.
pub fn opt_bool(params: &Value, key: &str) -> Result<Option<bool>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(*flag)),
        Some(_) => Err(invalid(format!("`{key}` must be true or false"))),
    }
}

fn coordinate(value: f64, what: &str) -> Result<f64> {
    if value.abs() <= MAX_COORDINATE { Ok(value) } else { Err(invalid(format!("`{what}` is outside ±{MAX_COORDINATE}"))) }
}

/// A point: `[x, y]`, the one form of a point (decision D12), within the board's range.
pub fn point(value: &Value, what: &str) -> Result<Point> {
    let parsed =
        Point::parse_pair(value).ok_or_else(|| invalid(format!("`{what}` is {value}: a point is [x, y], two finite numbers, as `[120, 80]`")))?;
    Ok(Point::new(coordinate(parsed.x, what)?, coordinate(parsed.y, what)?))
}

/// An anchor on an element's box: `[x, y]`, each from 0 (left, top) to 1 (right, bottom). Another
/// form, or a number off the box, is refused (never clamped).
pub fn anchor(value: &Value, what: &str) -> Result<[f64; 2]> {
    Point::parse_pair(value).map(|point| [point.x, point.y]).filter(|pair| pair.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))).ok_or_else(
        || {
            invalid(format!(
                "`{what}` is {value}: an anchor is [x, y] on the element's box, each 0 to 1, as `[1, 0.5]` (the middle of its right side)"
            ))
        },
    )
}

/// The first member of `object` that is not one of `known`, in key order (so a refusal does not
/// depend on how the map keeps its keys).
pub fn unknown_member<'a>(object: &'a serde_json::Map<String, Value>, known: &[&str]) -> Option<&'a String> {
    object.keys().filter(|key| !known.contains(&key.as_str())).min()
}

/// An optional point parameter.
pub fn opt_point(params: &Value, key: &str) -> Result<Option<Point>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => point(value, key).map(Some),
    }
}

/// A list of points (`[[x, y], ...]`), at most `max`.
pub fn points(value: &Value, what: &str, max: usize) -> Result<Vec<Point>> {
    let list = value.as_array().ok_or_else(|| invalid(format!("`{what}` must be a list of [x, y] points")))?;
    if list.len() > max {
        return Err(invalid(format!("`{what}` has more than {max} points")));
    }
    list.iter().map(|item| point(item, what)).collect()
}

/// The one form of an element's box (decision D2): `{ x, y, width, height, rotation? }` in board
/// units, the top-left corner of the unturned box, its size and its turn in degrees clockwise about
/// its centre. A text may leave out `width` and `height` together to size itself to its letters;
/// only the kinds that turn (shapes, texts, pictures) take `rotation`.
pub fn frame(value: &Value, what: &str, kind: Kind) -> Result<Frame> {
    let form = "{ x, y, width, height, rotation? }";
    let shape =
        || invalid(format!("`{what}` is {value}: a frame is {form} in board units, as `{{\"x\": 0, \"y\": 0, \"width\": 160, \"height\": 100}}`"));
    let object = value.as_object().ok_or_else(shape)?;
    // The first unknown member in key order, so the refusal does not depend on how the map keeps keys.
    if let Some(unknown) = object.keys().filter(|key| !matches!(key.as_str(), "x" | "y" | "width" | "height" | "rotation")).min() {
        return Err(invalid(format!("`{what}.{unknown}` is not a member of a frame; write {form}")));
    }
    let member = |key: &str| -> Result<Option<f64>> { object.get(key).map(|value| number(value, &format!("{what}.{key}"))).transpose() };
    let (Some(x), Some(y)) = (member("x")?, member("y")?) else { return Err(shape()) };
    let size = match (member("width")?, member("height")?) {
        (Some(width), Some(height)) => {
            if !(0.0..=MAX_DIMENSION).contains(&width) || !(0.0..=MAX_DIMENSION).contains(&height) {
                return Err(invalid(format!("`{what}.width` and `{what}.height` must be between 0 and {MAX_DIMENSION}")));
            }
            coordinate(x + width, what)?;
            coordinate(y + height, what)?;
            Some(Size::new(width, height))
        }
        (None, None) if kind == Kind::Text => None,
        (None, None) => return Err(invalid(format!("`{what}` needs `width` and `height`: a frame is {form}"))),
        _ => return Err(invalid(format!("`{what}` gives `width` and `height` together: a frame is {form}"))),
    };
    // `board_query` reads an unturned box's `frame.rotation` as null (absent), and it is written
    // back as read.
    let rotation = match object.get("rotation") {
        None | Some(Value::Null) => 0.0,
        Some(value) => number(value, &format!("{what}.rotation"))?,
    };
    if rotation != 0.0 && !kind.turns() {
        return Err(invalid(format!("a {} does not turn: leave `{what}.rotation` out", kind.as_str())));
    }
    if rotation.abs() > 3600.0 {
        return Err(invalid(format!("`{what}.rotation` must be within ±3600 degrees")));
    }
    Ok(Frame { position: Point::new(coordinate(x, what)?, coordinate(y, what)?), size, rotation })
}

/// An area `{ x, y, width, height }` (a frame without `rotation`): the box it spans and its size.
pub fn area(value: &Value, what: &str) -> Result<(kition_board_kdm::Rect, Size)> {
    if value.get("rotation").is_some() {
        return Err(invalid(format!("`{what}` is an area {{ x, y, width, height }}: leave `rotation` out")));
    }
    let frame = frame(value, what, Kind::Card)?;
    let size = frame.size.unwrap_or_default();
    let at = frame.position;
    Ok((kition_board_kdm::Rect::new(at.x, at.y, at.x + size.w, at.y + size.h), size))
}

/// The page a command works on: `page` when given, else the page the editor shows (a person's
/// command; an agent's has none and must name its page).
pub fn page<'a>(model: &'a BoardModel, params: &Value, active: Option<&ObjectId>) -> Result<&'a PageView> {
    match opt_string(params, "page")? {
        Some(page) => model.page(&ObjectId::from_string(page)).ok_or_else(|| not_found(format!("no page {page}"))),
        // The page the editor shows (a person's command); an agent names its page.
        None => match active {
            Some(id) => {
                model.page(id).ok_or_else(|| not_found(format!("the page {} the editor showed is gone; name the `page` to work in", id.as_str())))
            }
            None => Err(invalid("`page` is required: the page to work in, `page:…` as board_inspect lists it")),
        },
    }
}

/// A shown element.
pub fn element<'a>(model: &'a BoardModel, id: &ObjectId) -> Result<&'a Element> {
    model.element(id).ok_or_else(|| not_found(format!("no element {}", id.as_str())))
}

/// Shown elements, all on one page; answers the page too.
pub fn elements_on_one_page<'a>(model: &'a BoardModel, ids: &[ObjectId]) -> Result<(Vec<&'a Element>, &'a PageView)> {
    let mut out = Vec::with_capacity(ids.len());
    let mut page: Option<&PageView> = None;
    for id in ids {
        out.push(element(model, id)?);
        let here = model.page_of(id).ok_or_else(|| not_found(format!("no element {}", id.as_str())))?;
        match page {
            Some(page) if page.id != here.id => return Err(invalid("the elements must be on one page")),
            _ => page = Some(here),
        }
    }
    let page = page.ok_or_else(|| invalid("no elements given"))?;
    Ok((out, page))
}

/// A parameter object: `params[key]` must be an object when present.
pub fn object<'a>(params: &'a Value, key: &str) -> Result<Option<&'a serde_json::Map<String, Value>>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(invalid(format!("`{key}` must be an object"))),
    }
}
