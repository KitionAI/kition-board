//! Cards, pictures and links (design note 3, 5.1): `card.add`, `card.setTarget`,
//! `image.insert`, `image.setAlt`, `link.retarget`.
//!
//! A card points at a workspace file (`target.path`, relative to the board's folder or rooted with
//! `/`, plus the host's `fileId` of it when the host gives one; never the target's KDM `docId`) or a
//! web address. A picture names an asset the host
//! keeps (`kition-asset:<sha256>`, `kition_board_kdm::asset`): the editor puts the bytes in the
//! host's store (`asset.put`) and inserts the reference; the board never holds the bytes.
//! Files are read only through the host's lent files (`kition_kit::host`); a host that lends
//! nothing still gets its card, with the target state unknown (design note 3.3).

use std::collections::BTreeSet;

use kition_board_kdm::asset::ImageRef;
use kition_board_kdm::{BoardModel, ELEMENT, Frame, Kind, Point, Rect, Size};
use kition_kit::kdm::{ObjectId, Tx};
use serde_json::{Map, Value, json};

use crate::Ctx;
use crate::edit;
use crate::params::{self, Result, invalid};

/// The largest picture `image.insert` takes (its `image.size`).
pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;

/// A card's kind from its target's extension.
pub fn kind_for_path(path: &str) -> &'static str {
    let extension = path.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "md" | "markdown" => "note",
        "ktable" => "table",
        "kboard" => "board",
        _ => "file",
    }
}

/// A target path as stored: relative or rooted, never absolute on the host or a URI.
fn check_path(path: &str) -> Result<String> {
    let path = path.trim();
    if path.is_empty() || path.ends_with('/') {
        return Err(invalid("`file` must name a file"));
    }
    if path.contains('\\') || path.contains('\0') || path.contains("://") || path.as_bytes().get(1) == Some(&b':') {
        return Err(invalid("`file` must be a workspace path, not a host path or a URI"));
    }
    Ok(path.to_owned())
}

fn check_url(url: &str) -> Result<String> {
    if ["http://", "https://", "mailto:"].iter().any(|scheme| url.starts_with(scheme)) && url.len() > 8 && !url.chars().any(char::is_whitespace) {
        Ok(url.to_owned())
    } else {
        Err(invalid("`url` must be an http, https or mailto address"))
    }
}

/// `view` as stored: an object or absent.
fn view(params: &Value) -> Result<Option<Value>> {
    Ok(params::object(params, "view")?.map(|view| Value::Object(view.clone())))
}

/// The `card` value for `file` or `url` (exactly one), with `kind` checked against the target.
fn card_value(ctx: &Ctx<'_>, params: &Value, title: Option<&str>) -> Result<Value> {
    let kind = params::opt_string(params, "kind")?;
    let view = view(params)?;
    match (params::opt_string(params, "file")?, params::opt_string(params, "url")?) {
        (Some(file), None) => {
            let path = check_path(file)?;
            let inferred = kind_for_path(&path);
            let kind = match kind {
                None => inferred,
                Some(kind) if kind == inferred || (kind == "file" && inferred != "link") => kind_static(kind),
                Some(kind) => return Err(invalid(format!("a {kind} card cannot point at {path}"))),
            };
            let mut target = Map::new();
            target.insert("path".into(), json!(path));
            // A board card never shows the board it is on (the target's file names this board's KDM
            // state). The card stores no document id of its target (KitLinks LR4, document-data
            // A7): the path decides, and `fileId` is only the host's.
            if kind == "board" && board_doc_id(&path).is_some_and(|doc_id| doc_id == ctx.doc_id) {
                return Err(invalid("a board card cannot show the board it is on"));
            }
            let mut card = json!({ "kind": kind, "target": Value::Object(target) });
            if let Some(view) = view {
                insert(&mut card, "view", view);
            }
            Ok(card)
        }
        (None, Some(url)) => {
            if kind.is_some_and(|kind| kind != "link") {
                return Err(invalid("a web address makes a link card"));
            }
            let mut card = json!({ "kind": "link", "url": check_url(url)? });
            if let Some(title) = title {
                insert(&mut card, "title", json!(title));
            }
            Ok(card)
        }
        _ => Err(invalid("give exactly one of `file` and `url`")),
    }
}

/// Sets `key` on a JSON object (no-op on anything else).
fn insert(object: &mut Value, key: &str, value: Value) {
    if let Some(object) = object.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
}

fn kind_static(kind: &str) -> &'static str {
    ["note", "table", "board", "file", "link"].into_iter().find(|known| *known == kind).unwrap_or("file")
}

/// The `docId` a `.kboard` file's KDM state has, when the host lends the file: only to tell a card
/// pointing at the board it is on, never stored.
pub fn board_doc_id(path: &str) -> Option<String> {
    let size = kition_kit::host::size(path).ok()?;
    if size > 512 * 1024 * 1024 {
        return None;
    }
    let bytes = kition_kit::host::read(path).ok()?;
    kition_board_kdm::file::doc_id_of(&bytes)
}

/// Where a new card or picture goes without a `position`: right of the page's content.
fn default_position(model: &BoardModel, page: &kition_board_kdm::PageView) -> Point {
    model.content_bounds(page).map_or(Point::new(40.0, 40.0), |bounds: Rect| Point::new(bounds.x1 + 40.0, bounds.y0))
}

/// `card.add { page, file? | url?, kind?, view?, frame?, text?, title? }`.
pub fn create(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let title = params::opt_string(params, "title")?;
    let card = card_value(ctx, params, title)?;
    let frame = match params.get("frame").filter(|value| !value.is_null()) {
        Some(frame) => params::frame(frame, "frame", Kind::Card)?,
        None => Frame { position: default_position(model, page), size: Some(Size::new(320.0, 200.0)), rotation: 0.0 },
    };
    let mut fields = Map::new();
    fields.insert("kind".into(), json!(Kind::Card.as_str()));
    fields.insert("frame".into(), frame.to_json());
    fields.insert("card".into(), card.clone());
    let id = kition_board_kdm::create(tx, ELEMENT, fields)?;
    if let Some(caption) = params::opt_string(params, "text")?.filter(|caption| !caption.is_empty()) {
        tx.text_insert(&id, "text", 0, caption)?;
    }
    edit::append(tx, &page.id, &id)?;
    Ok(json!({ "id": id.as_str() }))
}

/// `card.setTarget { id, file? | url?, kind?, view?, title? }`: the caption stays.
pub fn set_target(model: &BoardModel, tx: &mut Tx<'_>, ctx: &Ctx<'_>, params: &Value) -> Result<Value> {
    let id = params::id(params, "id")?;
    let element = params::element(model, &id)?;
    if element.kind != Kind::Card {
        return Err(invalid(format!("{} is not a card", id.as_str())));
    }
    if element.locked {
        return Err(params::locked(&id));
    }
    let card = card_value(ctx, params, params::opt_string(params, "title")?)?;
    tx.set(&id, "card", card.clone())?;
    Ok(json!({ "updated": [id.as_str()], "card": card }))
}

/// `image.insert { page, image, frame?, altText? }`: `image` is the picture's asset reference
/// with its properties, `{ asset: "kition-asset:<sha256>", mime, size, name?, width?, height? }`, as
/// the host's asset store answered it. The board stores the reference, never the bytes; without
/// `frame` the picture takes its pixel size (at most 800 wide), else 320 × 240.
pub fn image_insert(model: &BoardModel, tx: &mut Tx<'_>, ctx: &mut Ctx<'_>, params: &Value) -> Result<Value> {
    let page = params::page(model, params, ctx.active_page)?;
    let image = params.get("image").filter(|value| !value.is_null()).ok_or_else(|| {
        invalid("`image` is required: the picture's asset reference { asset: \"kition-asset:<sha256>\", mime, size, name?, width?, height? } from the host's asset store")
    })?;
    let image = ImageRef::parse(image).map_err(invalid)?;
    if image.size > MAX_IMAGE_BYTES as u64 {
        return Err(invalid(format!("the picture is larger than {MAX_IMAGE_BYTES} bytes")));
    }
    let frame = match params.get("frame").filter(|value| !value.is_null()) {
        Some(frame) => params::frame(frame, "frame", Kind::Image)?,
        None => {
            let size = match image.pixels {
                Some((w, h)) => {
                    let scale = (800.0 / f64::from(w)).min(1.0);
                    Size::new(f64::from(w) * scale, f64::from(h) * scale)
                }
                None => Size::new(320.0, 240.0),
            };
            Frame { position: default_position(model, page), size: Some(size), rotation: 0.0 }
        }
    };
    let alt = params::opt_string(params, "altText")?;
    let mut fields = Map::new();
    fields.insert("kind".into(), json!(Kind::Image.as_str()));
    fields.insert("frame".into(), frame.to_json());
    fields.insert("image".into(), image.to_json());
    if let Some(alt) = alt {
        fields.insert("altText".into(), json!(alt));
    }
    let id = kition_board_kdm::create(tx, ELEMENT, fields)?;
    edit::append(tx, &page.id, &id)?;
    Ok(json!({ "id": id.as_str() }))
}

/// `image.setAlt { id, altText }`.
pub fn image_set_alt(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let id = params::id(params, "id")?;
    let element = params::element(model, &id)?;
    if element.kind != Kind::Image {
        return Err(invalid(format!("{} is not a picture", id.as_str())));
    }
    if element.locked {
        return Err(params::locked(&id));
    }
    let alt = params::string(params, "altText")?;
    tx.set(&id, "altText", if alt.is_empty() { Value::Null } else { json!(alt) })?;
    Ok(json!({ "updated": [id.as_str()] }))
}

/// `link.retarget { from, to }` (KitLinks LK2): cards whose target is `from`, or inside the
/// folder `from`, point at `to` instead; `fileId`, `view` and the caption stay. Idempotent.
pub fn retarget(model: &BoardModel, tx: &mut Tx<'_>, params: &Value) -> Result<Value> {
    let from = check_path(params::string(params, "from")?)?;
    let to = check_path(params::string(params, "to")?)?;
    let mut changed = BTreeSet::new();
    for page in model.pages() {
        for element in model.elements_of(page).filter(|element| element.kind == Kind::Card) {
            let Some(mut card) = element.card.clone() else { continue };
            let Some(path) = card.pointer("/target/path").and_then(Value::as_str).map(str::to_owned) else { continue };
            let next = if path == from {
                to.clone()
            } else if let Some(rest) = path.strip_prefix(&format!("{from}/")) {
                format!("{to}/{rest}")
            } else {
                continue;
            };
            if let Some(target) = card.pointer_mut("/target") {
                insert(target, "path", json!(next));
            }
            tx.set(&element.id, "card", card)?;
            changed.insert(element.id.clone());
        }
    }
    let ids: Vec<ObjectId> = changed.into_iter().collect();
    Ok(json!({ "retargeted": edit::id_list(&ids) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_kinds_follow_the_extension() {
        assert_eq!(kind_for_path("notes/Plan.md"), "note");
        assert_eq!(kind_for_path("Budget.KTABLE"), "table");
        assert_eq!(kind_for_path("Map.kboard"), "board");
        assert_eq!(kind_for_path("photo.png"), "file");
        assert_eq!(kind_for_path("README"), "file");
    }

    #[test]
    fn paths_are_workspace_paths() {
        assert!(check_path("../plans/Roadmap.md").is_ok(), "relative to the board's folder");
        assert!(check_path("/plans/Roadmap.md").is_ok());
        assert!(check_path("C:/x.md").is_err());
        assert!(check_path("file:///x.md").is_err());
        assert!(check_path("a\\b.md").is_err());
        assert!(check_path("").is_err());
    }
}
