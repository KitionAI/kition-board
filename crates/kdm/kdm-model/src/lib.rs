//! The Board kit's document on the Kit Data Model: schema `kit.board` 1 (`model/schema.json`,
//! `docs/architecture.md` section 1).
//!
//! A board is one `Board` object (fixed id [`root_id`]) with an ordered list of `Page`s, each with
//! an ordered list of `Element`s (back to front). Coupled values live in one `json` register each
//! (`position`, `size`, `start`, `end`, `points`, `waypoints`, `card`); a picture's `image` is a
//! reference to an asset the host keeps (`kition-asset:<sha256>`, [`asset`]), never its bytes.
//!
//! - [`view`]: the materialised view ([`BoardModel`]), with bound connector ends derived from their
//!   targets (design note 1.4).
//! - [`validate`]: rules V1–V9, the deterministic repair after open, import, undo and redo (1.5).
//! - [`asset`]: a picture's reference to the host's asset and the properties stored with it.
//! - [`pictures`]: the picture bytes the editor hands the engine to draw with, in this session only.
//! - [`file`]: the `.kboard` file as the document's content (no history): open, save, and take a file into a KDM state that holds its history (2.3).
//! - [`outline`]: the polygon shapes' outlines, as fractions of the element's box.
//!
//! Ported from Kition's `packages/board-editor/src/kdm` and `packages/board-kit/src/engine`.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use kition_kit::kdm::{ActorId, DocId, KdmState, ObjectId, Origin, Schema, Tx};
use kition_kit::session::{BlobSink, BlobSource, Damage, KitModel, Result};
use serde_json::{Map, json};

pub mod asset;
pub mod color;
pub mod element;
pub mod file;
pub mod geometry;
pub mod mindmap;
pub mod outline;
pub mod pictures;
pub mod validate;
pub mod view;

pub use element::{Binding, Element, End, Kind};
pub use geometry::{Frame, Point, Rect, Size};
pub use view::{BoardModel, DanglingEnd, PageView};

/// The kit id the schema names.
pub const KIT: &str = "kit.board";
/// The type names of the schema.
pub const BOARD: &str = "Board";
pub const PAGE: &str = "Page";
pub const ELEMENT: &str = "Element";
/// The name of a new board's first page.
pub const FIRST_PAGE: &str = "Page 1";

const SCHEMA: &str = include_str!("../model/schema.json");

/// Creates a page or an element with `fields`. An element's `frame` among `fields` (the one form
/// an agent writes a box in, [`Frame`]) is stored as its registers ([`frame_fields`]).
pub fn create(tx: &mut Tx<'_>, ty: &str, mut fields: Map<String, serde_json::Value>) -> std::result::Result<ObjectId, kition_kit::kdm::KdmError> {
    if ty == ELEMENT
        && let Some(frame) = fields.remove(FRAME)
        && let Some(frame) = Frame::parse(&frame)
    {
        for (field, value) in frame_fields(frame) {
            if !value.is_null() {
                fields.insert(field.into(), value);
            }
        }
    }
    tx.create(ty, fields)
}

/// The name an element's box has where an agent writes and reads it: one `frame`
/// `{ x, y, width?, height?, rotation? }` (decision D2), composed of the stored registers
/// `position`, `size` and `rotation`, each its own value, so a concurrent move and resize both
/// apply and a turn is a change of the element, not a move.
pub const FRAME: &str = "frame";

/// The registers `frame` is stored in, each with the value it takes (`null`: cleared).
pub fn frame_fields(frame: Frame) -> [(&'static str, serde_json::Value); 3] {
    [
        ("position", frame.position.to_object()),
        ("size", frame.size.map_or(serde_json::Value::Null, Size::to_json)),
        ("rotation", if frame.rotation != 0.0 { json!(frame.rotation) } else { serde_json::Value::Null }),
    ]
}

fn compose(get: impl Fn(&str) -> serde_json::Value) -> serde_json::Value {
    let Some(position) = Point::parse_object(&get("position")) else { return json!({}) };
    let size = Size::parse(&get("size"));
    let rotation = get("rotation").as_f64().filter(|r| r.is_finite()).unwrap_or(0.0);
    Frame { position, size, rotation }.to_json()
}

/// `id`'s box as the transaction holds it, as one `frame` (`{}` when it has none).
pub fn frame_in(tx: &Tx<'_>, id: &ObjectId) -> std::result::Result<serde_json::Value, kition_kit::kdm::KdmError> {
    Ok(compose(|field| tx.get(id, field).unwrap_or(serde_json::Value::Null)))
}

/// `id`'s box as the KDM state holds it ([`frame_in`]).
pub fn frame_of(kdm_state: &KdmState, id: &ObjectId) -> std::result::Result<serde_json::Value, kition_kit::kdm::KdmError> {
    Ok(compose(|field| kdm_state.get(id, field).unwrap_or(serde_json::Value::Null)))
}

/// Makes `id`'s box `frame` by writing only the registers that differ from what it holds: a move
/// writes `position` and nothing else, so it merges with another writer's resize (`size`) or turn
/// (`rotation`).
pub fn write_frame(tx: &mut Tx<'_>, id: &ObjectId, frame: &serde_json::Value) -> std::result::Result<(), kition_kit::kdm::KdmError> {
    let Some(frame) = Frame::parse(frame) else { return Ok(()) };
    for (field, value) in frame_fields(frame) {
        let held = tx.get(id, field)?;
        let same = held == value
            || (held.is_object()
                && value.is_object()
                && ["x", "y", "width", "height"]
                    .iter()
                    .all(|key| held.get(key).and_then(serde_json::Value::as_f64) == value.get(key).and_then(serde_json::Value::as_f64)))
            || (held.as_f64().is_some() && held.as_f64() == value.as_f64());
        if !same {
            tx.set(id, field, value)?;
        }
    }
    Ok(())
}

/// The `Board` object's id: one per document, written by the KDM state that creates it, so every
/// reader finds it without an index.
pub fn root_id() -> ObjectId {
    ObjectId::from_string("board")
}

/// The kit's schema.
pub fn schema() -> Arc<Schema> {
    static PARSED: OnceLock<Arc<Schema>> = OnceLock::new();
    PARSED
        .get_or_init(|| {
            #[allow(clippy::expect_used)]
            Arc::new(Schema::parse(SCHEMA).expect("model/schema.json is a fixed, tested file"))
        })
        .clone()
}

/// The schema file's text, as the package ships it.
pub fn schema_json() -> &'static str {
    SCHEMA
}

/// A new board titled `title` with one empty page, written in the creating commit (not an undo
/// step). `size` is the document's size in board units from the origin (the area renders and
/// thumbnails show, [`BoardModel::size`]); none (or an empty or non-finite size) leaves the board
/// sized by its content.
pub fn create_kdm_state(title: &str, size: Option<Size>, actor: ActorId, origin: &Origin) -> Result<KdmState> {
    let size = size.filter(|size| size.w.is_finite() && size.h.is_finite() && size.w > 0.0 && size.h > 0.0);
    let (kdm_state, ()) = KdmState::create_with(schema(), DocId::new(), actor, origin, |tx| {
        let mut fields = Map::new();
        fields.insert("title".into(), json!(title));
        if let Some(size) = size {
            fields.insert("size".into(), size.to_json());
        }
        tx.create_with_id(BOARD, &root_id(), fields)?;
        let mut page = Map::new();
        page.insert("name".into(), json!(FIRST_PAGE));
        let page = tx.create(PAGE, page)?;
        tx.list_insert(&root_id(), "pages", 0, &page)?;
        Ok(())
    })?;
    Ok(kdm_state)
}

impl KitModel for BoardModel {
    fn schema() -> Arc<Schema> {
        schema()
    }

    fn load(kdm_state: &KdmState, _blobs: &dyn BlobSource) -> Result<Self> {
        Self::read(kdm_state)
    }

    fn apply(&mut self, kdm_state: &KdmState, changed: &BTreeSet<ObjectId>, _blobs: &dyn BlobSource) -> Result<Damage> {
        self.refresh(kdm_state, changed)?;
        Ok(Damage::Full)
    }

    fn validate(tx: &mut Tx<'_>, _changed: &BTreeSet<ObjectId>) -> Result<bool> {
        validate::repair(tx)
    }

    /// Opens a `.kboard` file: the KDM state, repaired once. The file holds no picture bytes.
    fn import(_name: &str, bytes: &[u8], _blobs: &mut dyn BlobSink, actor: ActorId) -> Result<KdmState> {
        Ok(file::open_file(bytes, actor)?.kdm_state)
    }

    /// The board as a `.kboard` file: its content (`content.json`, no history), pictures as
    /// references.
    fn export(&self, kdm_state: &KdmState, _name: &str, _blobs: &dyn BlobSource) -> Result<Vec<u8>> {
        file::save_file(kdm_state, None).map(|saved| saved.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_file_parses_and_names_the_kit() {
        let schema = schema();
        assert_eq!(schema.kit, KIT);
        assert_eq!(schema.schema_version, 1);
        assert_eq!(schema.root, BOARD);
        assert_eq!(schema_json(), SCHEMA);
    }

    /// Rule K12: the manifest names this schema, its kit and its version.
    #[test]
    fn the_manifest_names_this_schema() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../../kit.json")).unwrap();
        assert_eq!(manifest["id"], KIT);
        assert_eq!(manifest["model"]["schemaVersion"], schema().schema_version);
        assert_eq!(manifest["model"]["schema"], "crates/kdm/kdm-model/model/schema.json");
        assert_eq!(manifest["formats"][0]["mime"], kition_board_kboard::MIME);
    }

    #[test]
    fn a_new_board_has_one_empty_page() {
        let kdm_state = create_kdm_state("Plan", None, ActorId::random(), &Origin::system("create")).unwrap();
        let model = BoardModel::read(&kdm_state).unwrap();
        assert_eq!(model.title(), "Plan");
        assert_eq!(model.pages().len(), 1);
        assert_eq!(model.pages()[0].name, FIRST_PAGE);
        assert_eq!(model.element_count(), 0);
    }
}
