//! Comment threads on a board (KitModel M23, KitCommon CM-C): the shared `CommentThread` and
//! `Comment` objects of `kition_kit::kdm::comment`, beside the board's content (nothing in the
//! content points at a thread).
//!
//! A board anchor is KitCommon's anchor (CM-C3) with two forms:
//! - on elements: `{ ids: [element, ...], page, point?, label? }`; the elements are on one page
//!   (`page`, filled in from them), and `point` is relative to the first element's box (its
//!   top-left corner), so the thread follows the element when it moves. Without `point` the pin
//!   sits at the box's top-right corner.
//! - on a page: `{ page, point, label? }`, `point` in board units on that page.
//!
//! Every write is one transaction of the session: one undo step of whoever wrote it. A comment is
//! written as its caller ([`Caller`]); only its author changes its text.

use kition_board_kdm::BoardModel;
use kition_kit::kdm::comment::{self, AnchorPoint, CommentAnchor, NewComment};
use kition_kit::kdm::{ObjectId, Tx};
use serde_json::{Value, json};

use crate::params::{self, Result, invalid, not_found};

/// The longest comment, in characters.
pub const MAX_BODY: usize = 10_000;
/// The longest anchor label and display name, in characters.
pub const MAX_LABEL: usize = 200;
/// The most elements one anchor names.
pub const MAX_ANCHOR_IDS: usize = 100;

/// Who runs a comment command and when.
pub struct Caller<'a> {
    /// The caller's principal: a comment is written as them.
    pub principal: &'a str,
    /// The page's own person, whose principal the host knows and passes as `author`.
    pub local: bool,
    /// Now, ISO 8601 UTC, for a comment written without `created`.
    pub now: &'a str,
}

/// Runs comment command `id` (`comment.add`, `comment.reply`, `comment.edit`, `comment.resolve`,
/// `comment.move`, `comment.delete`) in the transaction.
pub fn write(model: &BoardModel, tx: &mut Tx<'_>, id: &str, params: &Value, caller: &Caller<'_>) -> Result<Value> {
    if !params.is_object() {
        return Err(invalid("params must be an object"));
    }
    match id {
        "comment.add" => {
            let anchor = anchor(model, params.get("anchor"))?;
            let comment = new_comment(params, caller)?;
            let (thread, first) = comment::add_thread(tx, &anchor, &comment).map_err(|error| invalid(error.to_string()))?;
            Ok(json!({ "thread": thread.as_str(), "comment": first.as_str() }))
        }
        "comment.reply" => {
            let thread = thread(tx, params)?;
            let comment = new_comment(params, caller)?;
            let id = comment::reply(tx, &thread, &comment).map_err(|error| invalid(error.to_string()))?;
            Ok(json!({ "thread": thread.as_str(), "comment": id.as_str() }))
        }
        "comment.edit" => {
            let thread = thread(tx, params)?;
            let comment = own_comment(tx, &thread, params)?;
            let body = body(params)?;
            let who = author(params, caller)?;
            let written = tx.get(&comment, "author").ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
            if written != who {
                return Err(invalid(format!("the comment is {written:?}'s; only its author changes it")));
            }
            let length = tx.text_len(&comment, "body")?;
            if length > 0 {
                tx.text_delete(&comment, "body", 0, length)?;
            }
            tx.text_insert(&comment, "body", 0, &body)?;
            Ok(json!({ "thread": thread.as_str(), "comment": comment.as_str() }))
        }
        "comment.resolve" => {
            let thread = thread(tx, params)?;
            let resolved = params::opt_bool(params, "resolved")?.unwrap_or(true);
            comment::set_resolved(tx, &thread, resolved).map_err(|error| invalid(error.to_string()))?;
            Ok(json!({ "thread": thread.as_str(), "resolved": resolved }))
        }
        "comment.move" => {
            let thread = thread(tx, params)?;
            let anchor = anchor(model, params.get("anchor"))?;
            tx.set(&thread, "anchor", serde_json::to_value(&anchor).map_err(|error| invalid(error.to_string()))?)?;
            Ok(json!({ "thread": thread.as_str() }))
        }
        "comment.delete" => {
            let thread = thread(tx, params)?;
            match params::opt_string(params, "comment")? {
                Some(_) => {
                    let comment = own_comment(tx, &thread, params)?;
                    comment::delete_comment(tx, &thread, &comment).map_err(|error| invalid(error.to_string()))?;
                }
                None => comment::delete_thread(tx, &thread).map_err(|error| invalid(error.to_string()))?,
            }
            Ok(json!({ "thread": thread.as_str() }))
        }
        other => Err(invalid(format!("{other} is not a comment command"))),
    }
}

/// The thread `id` names: a `CommentThread` of the board.
fn thread(tx: &Tx<'_>, params: &Value) -> Result<ObjectId> {
    let id = ObjectId::from_string(params.get("id").and_then(Value::as_str).ok_or_else(|| invalid("`id` must be a comment thread's id"))?);
    if !tx.exists(&id) || tx.object_type(&id).ok().as_deref() != Some(comment::COMMENT_THREAD_TYPE) {
        return Err(not_found(format!("no comment thread {}", id.as_str())));
    }
    Ok(id)
}

/// The comment `comment` names, one of `thread`'s.
fn own_comment(tx: &Tx<'_>, thread: &ObjectId, params: &Value) -> Result<ObjectId> {
    let id = ObjectId::from_string(params.get("comment").and_then(Value::as_str).ok_or_else(|| invalid("`comment` must be a comment's id"))?);
    if !tx.exists(&id) || !tx.list_items(thread, "comments")?.contains(&id) {
        return Err(not_found(format!("no comment {} in thread {}", id.as_str(), thread.as_str())));
    }
    Ok(id)
}

/// A comment's text: not blank, at most [`MAX_BODY`] characters.
fn body(params: &Value) -> Result<String> {
    let body = params.get("body").and_then(Value::as_str).ok_or_else(|| invalid("`body` must be the comment's text"))?;
    if body.trim().is_empty() {
        return Err(invalid("`body` is empty"));
    }
    if body.chars().count() > MAX_BODY {
        return Err(invalid(format!("`body` is longer than {MAX_BODY} characters")));
    }
    Ok(body.to_owned())
}

/// Whom a comment is written as: the caller. The page's own person names themselves (`author`,
/// the principal the host knows them by); any other caller has a principal of its own and cannot
/// write as someone else.
fn author(params: &Value, caller: &Caller<'_>) -> Result<String> {
    match params::opt_string(params, "author")? {
        Some(author) if caller.local || author == caller.principal => Ok(author.to_owned()),
        Some(author) => Err(invalid(format!("author {author:?} is not the caller ({}); a comment is written as its caller", caller.principal))),
        None => Ok(caller.principal.to_owned()),
    }
}

fn new_comment(params: &Value, caller: &Caller<'_>) -> Result<NewComment> {
    let body = body(params)?;
    let author = author(params, caller)?;
    let name = match params::opt_string(params, "name")? {
        Some(name) if name.chars().count() > MAX_LABEL => return Err(invalid(format!("`name` is longer than {MAX_LABEL} characters"))),
        Some(name) if !name.trim().is_empty() => Some(name.to_owned()),
        _ => None,
    };
    let created = Some(params::opt_string(params, "created")?.unwrap_or(caller.now).to_owned());
    Ok(NewComment { author, name, body, created })
}

/// A board anchor (see the module): its elements on one page, or a page and a point.
pub fn anchor(model: &BoardModel, value: Option<&Value>) -> Result<CommentAnchor> {
    let Some(Value::Object(fields)) = value else {
        return Err(invalid("`anchor` must be { ids, page?, point?, label? } or { page, point, label? }"));
    };
    for key in fields.keys() {
        if !matches!(key.as_str(), "ids" | "page" | "point" | "label") {
            return Err(invalid(format!("`anchor.{key}` is not part of a board anchor (ids, page, point, label)")));
        }
    }
    let mut ids: Vec<ObjectId> = Vec::new();
    match fields.get("ids") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            if items.len() > MAX_ANCHOR_IDS {
                return Err(invalid(format!("`anchor.ids` names more than {MAX_ANCHOR_IDS} elements")));
            }
            for item in items {
                let id = item.as_str().map(ObjectId::from_string).ok_or_else(|| invalid("`anchor.ids` must hold element ids (strings)"))?;
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        Some(_) => return Err(invalid("`anchor.ids` must be a list of element ids")),
    }
    let named = match fields.get("page") {
        None | Some(Value::Null) => None,
        Some(Value::String(page)) => {
            let id = ObjectId::from_string(page);
            if model.page(&id).is_none() {
                return Err(not_found(format!("no page {page}")));
            }
            Some(id)
        }
        Some(_) => return Err(invalid("`anchor.page` must be a page id")),
    };
    let page = if ids.is_empty() {
        named.ok_or_else(|| invalid("`anchor` names no element and no page"))?
    } else {
        let (_, page) = params::elements_on_one_page(model, &ids)?;
        if named.as_ref().is_some_and(|named| *named != page.id) {
            return Err(invalid("`anchor.page` is not the page of `anchor.ids`"));
        }
        page.id.clone()
    };
    let point = match fields.get("point") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let point = params::point(value, "anchor.point")?;
            Some(AnchorPoint { x: point.x, y: point.y })
        }
    };
    let label = match fields.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(label)) if label.chars().count() > MAX_LABEL => {
            return Err(invalid(format!("`anchor.label` is longer than {MAX_LABEL} characters")));
        }
        Some(Value::String(label)) => Some(label.clone()).filter(|label| !label.trim().is_empty()),
        Some(_) => return Err(invalid("`anchor.label` must be a string")),
    };
    Ok(CommentAnchor {
        ids: ids.iter().map(|id| id.as_str().to_owned()).collect(),
        point,
        page: Some(page.as_str().to_owned()),
        label,
        ..CommentAnchor::default()
    })
}

/// Where a thread shows now: the page of its first element still on the board, else its page
/// when that is still there; `None` when its place is gone (the thread is orphaned).
pub fn shown_on(model: &BoardModel, anchor: &CommentAnchor) -> Option<ObjectId> {
    if !anchor.ids.is_empty() {
        return anchor.ids.iter().find_map(|id| model.page_of(&ObjectId::from_string(id)).map(|page| page.id.clone()));
    }
    anchor.page.as_ref().map(ObjectId::from_string).filter(|page| model.page(page).is_some())
}
