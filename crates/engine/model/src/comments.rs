//! Comment threads on a board (KitModel M23, KitCommon CM-C): the shared comment commands of
//! `kition_kit::comments` (one contract for every kit: `thread:…` and `comment:…` ids, `{ id }`
//! answers, a comment written as its caller), on the shared `CommentThread` and `Comment` objects,
//! beside the board's content (nothing in the content points at a thread). The board gives only
//! its anchor ([`BoardAnchors`]), `kdm.CommentAnchor` with two forms:
//!
//! - on elements: `{ ids: [element, ...], page?, point?, quote?, label? }`; the elements are on one
//!   page (`page`, filled in from them), and `point` is relative to the first element's box (its
//!   top-left corner), so the thread follows the element when it moves. Without `point` the pin
//!   sits at the box's top-right corner. `quote` is the words of the first element's text that
//!   were selected when the thread was made: the thread is on the element, and carries them (a
//!   board does not anchor a thread to a range of an element's text).
//! - on a page: `{ page, point, label? }`, `point` in board units on that page.
//!
//! An agent names the elements `shape:…` and the page `page:…`, as everywhere (`crate::ids`); the
//! anchor stores their identities and reads back as it was written. `point` is `{ x, y }`, the
//! shared anchor type's form.

use kition_board_kdm::BoardModel;
use kition_kit::kdm::comment::{AnchorPoint, CommentAnchor};
use kition_kit::kdm::{ObjectId, Tx};
use serde_json::{Value, json};

use crate::params::{Result, invalid, not_found};

/// The longest anchor label, in characters.
pub const MAX_LABEL: usize = 200;
/// The most elements one anchor names.
pub const MAX_ANCHOR_IDS: usize = 100;
/// The longest quote, in characters.
pub const MAX_QUOTE: usize = 2000;

/// The board's comment anchor (the module's two forms).
pub struct BoardAnchors;

/// The page whose element list holds `id`, in the transaction.
fn page_holding(tx: &Tx<'_>, id: &ObjectId) -> Result<Option<ObjectId>> {
    for page in tx.list_items(&kition_board_kdm::root_id(), "pages")? {
        if tx.list_items(&page, "elements")?.contains(id) {
            return Ok(Some(page));
        }
    }
    Ok(None)
}

impl kition_kit::comments::Anchors for BoardAnchors {
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "x-khp-type": "kdm.CommentAnchor",
            "description": "Where the thread is: { ids, point?, quote?, label? } on elements of one page (the pin follows the first one when it moves), or { page, point, label? } at a point of a page",
            "properties": {
                "ids": { "type": "array", "items": { "type": "string" }, "description": "The elements (`shape:…`), all on one page" },
                "page": { "type": "string", "description": "The page (`page:…`): the elements' page when ids are given, else the page the point is on" },
                "point": { "type": "object", "additionalProperties": false, "description": "{ x, y } in board units: from the first element's top-left corner, else on the page; the element's top-right corner when absent", "properties": {
                    "x": { "type": "number", "unit": "px", "required": true },
                    "y": { "type": "number", "unit": "px", "required": true },
                } },
                "quote": { "type": "string", "description": "The words of the first element's text the thread is about, as they were when it was made (with `ids` only)" },
                "label": { "type": "string", "description": "A short name of the place, shown with the thread" },
            },
        })
    }

    fn notation(&self) -> String {
        "{ ids: string[], point?: { x, y }, quote?: string, label?: string } | { page: string, point: { x, y }, label?: string }".to_owned()
    }

    fn check(&self, tx: &Tx<'_>, value: &Value) -> Result<CommentAnchor> {
        let form = "`anchor` is { ids: [\"shape:…\"], point?: { x, y } } on elements, or { page: \"page:…\", point: { x, y } } on a page";
        let Value::Object(fields) = value else { return Err(invalid(form)) };
        if let Some(key) = fields.keys().filter(|key| !matches!(key.as_str(), "ids" | "page" | "point" | "quote" | "label")).min() {
            return Err(invalid(format!("`anchor.{key}` is not a member of a board anchor: {form}")));
        }
        let mut ids: Vec<ObjectId> = Vec::new();
        match fields.get("ids") {
            None | Some(Value::Null) => {}
            Some(Value::Array(items)) => {
                if items.len() > MAX_ANCHOR_IDS {
                    return Err(invalid(format!("`anchor.ids` names more than {MAX_ANCHOR_IDS} elements")));
                }
                for item in items {
                    let id = item.as_str().map(ObjectId::from_string).ok_or_else(|| invalid("`anchor.ids` holds element ids (strings)"))?;
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            Some(_) => return Err(invalid(form)),
        }
        let named = match fields.get("page") {
            None | Some(Value::Null) => None,
            Some(Value::String(page)) => {
                let id = ObjectId::from_string(page);
                if !tx.exists(&id) || tx.object_type(&id).ok().as_deref() != Some(kition_board_kdm::PAGE) {
                    return Err(not_found(format!("no page {page}")));
                }
                Some(id)
            }
            Some(_) => return Err(invalid(form)),
        };
        let page = if ids.is_empty() {
            named.ok_or_else(|| invalid(form))?
        } else {
            let mut page: Option<ObjectId> = None;
            for id in &ids {
                let here = page_holding(tx, id)?.ok_or_else(|| not_found(format!("no element {}", id.as_str())))?;
                if page.as_ref().is_some_and(|page| *page != here) {
                    return Err(invalid("`anchor.ids` are on one page"));
                }
                page = Some(here);
            }
            let page = page.ok_or_else(|| invalid(form))?;
            if named.as_ref().is_some_and(|named| *named != page) {
                return Err(invalid("`anchor.page` is not the page of `anchor.ids`"));
            }
            page
        };
        let point = match fields.get("point") {
            None | Some(Value::Null) => None,
            Some(Value::Object(point)) if point.keys().all(|key| key == "x" || key == "y") => {
                let member = |key: &str| {
                    point.get(key).and_then(Value::as_f64).filter(|value| value.is_finite() && value.abs() <= crate::params::MAX_COORDINATE)
                };
                let (Some(x), Some(y)) = (member("x"), member("y")) else { return Err(invalid("`anchor.point` is { x, y } in board units")) };
                Some(AnchorPoint { x, y })
            }
            Some(_) => return Err(invalid("`anchor.point` is { x, y } in board units")),
        };
        let label = match fields.get("label") {
            None | Some(Value::Null) => None,
            Some(Value::String(label)) if label.chars().count() > MAX_LABEL => {
                return Err(invalid(format!("`anchor.label` is longer than {MAX_LABEL} characters")));
            }
            Some(Value::String(label)) => Some(label.clone()).filter(|label| !label.trim().is_empty()),
            Some(_) => return Err(invalid("`anchor.label` is a string")),
        };
        let quote = match fields.get("quote") {
            None | Some(Value::Null) => None,
            Some(Value::String(_)) if ids.is_empty() => {
                return Err(invalid("`anchor.quote` is the words of an element's text: it needs `anchor.ids`"));
            }
            Some(Value::String(quote)) if quote.chars().count() > MAX_QUOTE => {
                return Err(invalid(format!("`anchor.quote` is longer than {MAX_QUOTE} characters")));
            }
            Some(Value::String(quote)) => Some(quote.clone()).filter(|quote| !quote.trim().is_empty()),
            Some(_) => return Err(invalid("`anchor.quote` is a string")),
        };
        Ok(CommentAnchor {
            ids: ids.iter().map(|id| id.as_str().to_owned()).collect(),
            point,
            page: Some(page.as_str().to_owned()),
            quote,
            label,
            ..CommentAnchor::default()
        })
    }
}

/// Where a thread shows now: the page of its first element still on the board, else its page
/// when that is still there; `None` when its place is gone (the thread is orphaned).
pub fn shown_on(model: &BoardModel, anchor: &CommentAnchor) -> Option<ObjectId> {
    if !anchor.ids.is_empty() {
        return anchor.ids.iter().find_map(|id| model.page_of(&ObjectId::from_string(id)).map(|page| page.id.clone()));
    }
    anchor.page.as_ref().map(ObjectId::from_string).filter(|page| model.page(page).is_some())
}
