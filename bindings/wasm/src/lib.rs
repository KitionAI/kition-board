//! `kition-board-kit`: the Board kit's engine (`kit.board`) on the Kition SDK, engine contract 2.
//!
//! A board is a KDM state (`kition-board-kdm`); a `.kboard` file is a ZIP holding the
//! document's content (the KDM state's content snapshot: its state, no history). A picture is a
//! reference to an asset the host keeps (`kition-asset:<sha256>`); its bytes are never in the file
//! or in the changes. The editor hands the engine the bytes of the pictures it draws
//! ([`BoardDocument::add_picture`]), for what the engine draws itself. The history stays with the host (`snapshot`), never in the file. Commands are transactions of the KDM state (`kition_kit::session::KitSession`);
//! the same document runs in the page as WebAssembly under the kit's editor (`web/`) and headless as
//! `kition-board`.

use std::sync::{Arc, Mutex};

use kition_board_kdm::file::{self, FileBase};
use kition_board_kdm::pictures::PictureCache;
use kition_board_kdm::{BoardModel, DanglingEnd, PageView};
use kition_board_scene::{Raster, Revisions};
use kition_kit::kdm::{ActorId, KdmState, ObjectId, Origin, UndoScope, Version};
use kition_kit::session::{Damage, KitSession, KitSessionDocument, SavedState, history_scope};
use kition_kit::{KitCommand, KitDocument};
use serde_json::{Value, json};

/// What kit.json's `agent.editorOnly` says an agent uses instead of `command`, when `command` is
/// the editor's own (a person's, closed to agents); `None` for a command an agent may run.
fn editor_only(command: &str) -> Option<&'static str> {
    static ENTRIES: std::sync::OnceLock<Vec<(String, Option<String>)>> = std::sync::OnceLock::new();
    let entries = ENTRIES.get_or_init(|| {
        let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap_or(Value::Null);
        manifest
            .pointer("/agent/editorOnly")
            .and_then(Value::as_object)
            .map(|entries| entries.iter().map(|(key, instead)| (key.clone(), instead.as_str().map(str::to_owned))).collect())
            .unwrap_or_default()
    });
    kition_kit::schema::editor_only_text(entries.iter().map(|(key, instead)| (key.as_str(), instead.as_deref())), command)
}

mod collab;
mod context;
mod files;
mod fonts;
mod render;
mod scene;

pub use context::EDITOR_STATE;
pub use kition_board_text::package::fonts_from_package;
pub use scene::add_font;

/// The file extension a board opens and saves.
pub const EXTENSION: &str = "kboard";

/// Commands whose file parameters the engine reads through lent files (`kition-board`'s
/// SANDBOXED list), until typed `file` parameters land in `kition-headless`.
pub const SANDBOXED: &[&str] = &["card.add", "card.setTarget"];

/// The formats a board exports to (`kit.json` `exports`, KHP A41), as `file.export` writes them.
pub const EXPORTS: &[&str] = &["png", "svg", "pdf"];

/// The person a command from the in-page editor runs for when the host names none.
fn local_person() -> Origin {
    Origin::person("person:local")
}

/// One open board.
pub struct BoardDocument {
    session: KitSession<BoardModel>,
    /// The picture bytes the editor handed the engine (a clone is the session's blob store), for
    /// what the engine draws: never saved, never exchanged.
    blobs: PictureCache,
    /// Which of those pictures the raster can draw.
    tried: kition_board_scene::export::Tried,
    /// What the file holds: a save of its version writes the same bytes.
    base: Option<FileBase>,
    /// The connector ends the file had dangling, which opening detached (`board_check` reports
    /// them while they stay detached).
    detached: Vec<(ObjectId, DanglingEnd)>,
    /// What the file holds after the last `save`, taken as the base by `mark_saved` once the host
    /// has stored those bytes (edits made in between stay unsaved).
    saving: Mutex<Option<FileBase>>,
    /// The page the editor shows (view state, `inspect().page`). It keeps naming a page another
    /// writer, an undo or a delete removed (an agent's command there is refused, and a redo or an
    /// undo that brings the page back shows it again); meanwhile the editor shows `fallback`.
    active_page: Option<ObjectId>,
    /// The index among the pages of the page shown when the board last changed: where the
    /// neighbour of a page that goes is found.
    shown_at: usize,
    /// The page shown while `active_page` names a page that is gone: the page the person came
    /// from when they made it (`came_from`), else its neighbour (the page before it, or the one
    /// that took its place when it was first). Kept by id, so a later move of pages does not
    /// change what the person sees.
    fallback: Option<ObjectId>,
    /// The page the person showed when their `page.add { activate }` made the page they show
    /// now: an undo of that creation takes them back there. Cleared when they show another page.
    came_from: Option<ObjectId>,
    revision: u64,
    /// Whether the board has changes its file does not (engine contract E4).
    saved: SavedState,
    /// The appearance revisions `elementSvg` handed out.
    revisions: Mutex<Revisions>,
    /// The raster of the shown page, kept until the board, the page, the fonts or the picture bytes change.
    raster: Mutex<Option<(RasterKey, Arc<Raster>)>>,
    /// The editor's minimap in the host's dark scheme (`renderScheme`), kept like the raster; a
    /// view concern only: it is never saved, and every other picture is drawn light.
    dark_raster: Mutex<Option<(RasterKey, Arc<Raster>)>>,
    /// The document frame of the shown page, kept like the raster (`inspect`, `width` and `height`
    /// each ask for it after every command).
    area: Mutex<Option<(RasterKey, kition_board_scene::Area)>>,
    /// Whether the board's text was looked through for the package's fonts it needs (`fonts.rs`)
    /// since it opened or a change came from outside.
    fonts_looked: std::cell::Cell<bool>,
}

/// What a cached raster was drawn from.
#[derive(Clone, Debug, PartialEq)]
struct RasterKey {
    revision: u64,
    page: Option<ObjectId>,
    fonts: u64,
    blobs: usize,
}

fn extension(name: &str) -> String {
    std::path::Path::new(name).extension().map(|ext| ext.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Where the page shown instead of a page at index `at` that went is found: the page before it,
/// or, for the first page, the page that took its place.
const fn neighbour(at: usize) -> usize {
    at.saturating_sub(1)
}

/// Bytes are opened as a board only under a `.kboard` name.
fn check_name(name: &str) -> Result<(), String> {
    if extension(name) == EXTENSION { Ok(()) } else { Err(format!("a board is a .kboard file, not {name:?}")) }
}

/// A new board's title: the file name without its folder and extension.
fn title_of(name: &str) -> String {
    let stem = std::path::Path::new(name).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    if stem.trim().is_empty() { "Board".to_owned() } else { stem }
}

impl BoardDocument {
    /// Each command's parameter schema, as the catalogue offers it to agents; read once, since a
    /// command's parameters do not change with the board.
    fn parameter_schemas(&self) -> &'static std::collections::HashMap<String, Value> {
        static SCHEMAS: std::sync::OnceLock<std::collections::HashMap<String, Value>> = std::sync::OnceLock::new();
        SCHEMAS.get_or_init(|| self.commands().into_iter().filter_map(|command| Some((command.id, command.schema?))).collect())
    }

    fn new(session: KitSession<BoardModel>, blobs: PictureCache, base: Option<FileBase>) -> Result<Self, String> {
        let saved = SavedState::opened(session.kdm_state());
        Ok(Self {
            session,
            blobs,
            tried: kition_board_scene::export::Tried::default(),
            base,
            detached: Vec::new(),
            saving: Mutex::new(None),
            active_page: None,
            shown_at: 0,
            fallback: None,
            came_from: None,
            revision: 0,
            saved,
            revisions: Mutex::new(Revisions::default()),
            raster: Mutex::new(None),
            dark_raster: Mutex::new(None),
            area: Mutex::new(None),
            fonts_looked: std::cell::Cell::new(false),
        })
    }

    /// A document over `kdm_state`, holding no picture bytes yet.
    fn attach(kdm_state: KdmState, base: Option<FileBase>) -> Result<Self, String> {
        let blobs = PictureCache::default();
        let session = KitSession::from_kdm_state(kdm_state, Box::new(blobs.clone()))?;
        Self::new(session, blobs, base)
    }

    /// The view.
    pub fn model(&self) -> &BoardModel {
        self.session.model()
    }

    /// `page.activate { page }`: the page the editor shows (view state, not an undo step).
    fn activate(&mut self, params: &Value) -> Result<Value, String> {
        let page = params.get("page").and_then(Value::as_str).ok_or("invalid-params: `page` must be a page id")?;
        let id = ObjectId::from_string(page);
        if self.session.model().page(&id).is_none() {
            return Err(format!("not-found: no page {page}"));
        }
        self.active_page = Some(id);
        self.came_from = None;
        self.settle();
        Ok(json!({ "page": page }))
    }

    /// The page the editor shows: the active page while it exists, else the page shown in its
    /// place ([`Self::settle`]), else the first.
    pub fn active_page(&self) -> Option<&PageView> {
        let model = self.session.model();
        self.active_page
            .as_ref()
            .and_then(|id| model.page(id))
            .or_else(|| self.fallback.as_ref().and_then(|id| model.page(id)))
            .or_else(|| model.pages().get(neighbour(self.shown_at)))
            .or_else(|| model.pages().first())
    }

    /// After the board or the shown page changed: notes where the shown page is, and when the
    /// active page is gone (deleted by the person, an undo, another writer or an agent), chooses
    /// the page shown instead. View state only: no edit, no revision.
    pub(crate) fn settle(&mut self) {
        let pages = self.session.model().pages();
        let index = |id: &ObjectId| pages.iter().position(|page| page.id == *id);
        if let Some(at) = self.active_page.as_ref().and_then(index) {
            self.shown_at = at;
            self.fallback = None;
            return;
        }
        if self.active_page.is_none() {
            self.shown_at = 0;
            self.fallback = None;
            return;
        }
        if let Some(at) = self.fallback.as_ref().and_then(index) {
            self.shown_at = at;
            return;
        }
        let back = self.came_from.as_ref().and_then(index);
        let at = back.unwrap_or_else(|| neighbour(self.shown_at).min(pages.len().saturating_sub(1)));
        self.fallback = pages.get(at).map(|page| page.id.clone());
        self.shown_at = at;
    }

    /// What the file holds (the base of the next save).
    pub fn file_base(&self) -> Option<&FileBase> {
        self.base.as_ref()
    }

    /// Records that the document changed (`damage` other than none).
    fn changed(&mut self, damage: &Damage) {
        if *damage != Damage::None {
            self.revision += 1;
            self.saved.changed();
        }
        self.settle();
    }

    /// [`Self::changed`] by an undo, a redo, a step taken back or what another person did.
    fn stepped(&mut self, damage: &Damage) {
        self.changed(damage);
        self.saved.stepped(self.session.kdm_state());
    }

    /// `file.inspect` → the structure of the whole board: its title, its pages in order (id, name,
    /// element count and document area), the element count and the asset references its pictures
    /// name. The page the editor shows is not part of the file, and not answered.
    pub(crate) fn file_inspect(&self, _params: &Value) -> Result<Value, String> {
        let model = self.session.model();
        Ok(json!({
            "title": model.title(),
            "pages": model
                .pages()
                .iter()
                .map(|page| json!({ "id": page.id.as_str(), "name": page.name, "elements": page.elements.len(), "area": kition_board_scene::area(model, Some(page)).to_json() }))
                .collect::<Vec<_>>(),
            "elements": model.element_count(),
            "assets": self.assets(),
        }))
    }

    /// `file.properties` → `{ facts, metadata }` (KitCommon 3.1): the board's facts (its title, how
    /// many pages, elements, frames, connectors and pictures) as `{ label, value }` rows, and its
    /// metadata a person may change, which a board has none of.
    pub(crate) fn file_properties(&self, _params: &Value) -> Result<Value, String> {
        use kition_board_kdm::Kind;
        let model = self.session.model();
        let count =
            |kind: Kind| model.pages().iter().map(|page| model.elements_of(page).filter(|element| element.kind == kind).count()).sum::<usize>();
        let fact = |label: &str, value: String| json!({ "label": label, "value": value });
        Ok(json!({
            "facts": [
                fact("Title", model.title().to_owned()),
                fact("Pages", model.pages().len().to_string()),
                fact("Elements", model.element_count().to_string()),
                fact("Frames", count(Kind::Frame).to_string()),
                fact("Connectors", count(Kind::Connector).to_string()),
                fact("Pictures", count(Kind::Image).to_string()),
            ],
            "metadata": { "title": model.title() },
        }))
    }

    /// `file.properties { set: { title } }`: the board's title, one step of the caller; answers the
    /// properties as a read does.
    fn set_properties(&mut self, params: &Value, origin: &Origin) -> Result<Value, String> {
        let set = params.get("set").and_then(Value::as_object).ok_or("invalid-params: `set` is { title }")?;
        if let Some(other) = set.keys().filter(|key| *key != "title").min() {
            return Err(format!("invalid-params: `set.{other}` is not a property of a board: `set` is {{ title }}"));
        }
        let title = set.get("title").and_then(Value::as_str).ok_or("invalid-params: `set.title` is the board's title, a string")?;
        if title.trim().is_empty() || title.chars().count() > 500 {
            return Err("invalid-params: `set.title` is 1 to 500 characters, not blank".into());
        }
        let title = title.to_owned();
        let (_, damage) = self.session.execute(origin, |_, tx| {
            tx.set(&kition_board_kdm::root_id(), "title", json!(title))?;
            Ok(json!({}))
        })?;
        self.changed(&damage);
        self.file_properties(params)
    }

    /// The asset references (`kition-asset:<sha256>`) the board's pictures name, sorted.
    pub fn assets(&self) -> Vec<String> {
        self.session.model().image_hashes().iter().map(|hash| kition_kit::kdm::asset::asset_ref(hash)).collect()
    }

    /// The asset references of the pictures the board shows whose bytes the engine was not given
    /// ([`Self::add_picture`]): what the editor reads from the host for the engine.
    pub fn wanted_pictures(&self) -> Vec<String> {
        let model = self.session.model();
        model.image_hashes().into_iter().filter(|hash| !self.blobs.contains(hash)).map(|hash| kition_kit::kdm::asset::asset_ref(&hash)).collect()
    }

    /// Gives the engine the bytes of the picture `reference` (`kition-asset:<sha256>`), read from
    /// the host's asset store, for what the engine draws (the minimap, thumbnails, exports). Not an
    /// edit: the board does not change, nothing is saved or sent to other KDM states. Answers whether
    /// the bytes were new; refuses bytes that do not hash to the reference.
    pub fn add_picture(&mut self, reference: &str, bytes: &[u8]) -> Result<bool, String> {
        let hash = kition_kit::kdm::asset::asset_hash_of(reference)
            .ok_or_else(|| format!("invalid-params: {reference:?} is not a kition-asset:<sha256> reference"))?;
        self.blobs.insert(hash, bytes)
    }

    /// `id` (a KDM state id) as an agent reads it when it names a page or an element, live or
    /// deleted: `page:…`, `shape:…` (the schema's tool ids); any other value as it is.
    fn typed(&self, id: &mut Value) {
        let Some(text) =
            id.as_str().filter(|text| !text.starts_with(kition_board_model::ids::SHAPE) && !text.starts_with(kition_board_model::ids::PAGE))
        else {
            return;
        };
        let object = ObjectId::from_string(text);
        let model = self.session.model();
        let ty = if model.page(&object).is_some() {
            Some(kition_board_kdm::PAGE.to_owned())
        } else if model.element(&object).is_some() {
            Some(kition_board_kdm::ELEMENT.to_owned())
        } else {
            self.session.kdm_state().object_type(&object).ok()
        };
        match ty.as_deref() {
            Some(kition_board_kdm::PAGE) => *id = json!(kition_board_model::ids::page(text)),
            Some(kition_board_kdm::ELEMENT) => *id = json!(kition_board_model::ids::shape(text)),
            _ => {}
        }
    }

    /// What `file.render` drew (`page`, `frame`, `objectId`) as an agent reads it.
    fn typed_view(&self, result: &mut Result<Value, String>) {
        if let Ok(Value::Object(answer)) = result {
            for key in ["page", "frame", "objectId"] {
                if let Some(id) = answer.get_mut(key) {
                    self.typed(id);
                }
            }
        }
    }

    /// The version the session is at, encoded (for tests and hosts).
    pub fn version(&self) -> Version {
        self.session.version()
    }
}

impl KitDocument for BoardDocument {
    /// An object-model batch (an agent's `board_batch`) leaves a repaired board, as every command
    /// does: the repair (rules V1 to V9, design note 1.5) runs at the end of each of the batch's
    /// transactions, so it is part of the batch's own undo step.
    fn batch_settler(&self) -> Option<kition_kit::BatchSettler> {
        Some(Box::new(|tx| kition_board_kdm::validate::repair(tx).map(|_| ()).map_err(|error| error.to_string())))
    }

    fn batch_applied(&mut self) {
        self.changed(&Damage::Full);
    }

    /// An `edit.undo` or `edit.redo` holds what the step it takes back (or puts back) wrote: the
    /// objects and fields of the next step of its scope (call-context.md, "Isolated Planning And
    /// Raw Batches"). The guard asks only for an agent's write, so a call that names no scope is
    /// in the agent's.
    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        if matches!(command, "edit.undo" | "edit.redo") {
            let scope = history_scope(params, &Origin::agent("agent")).map_err(|error| error.to_string())?;
            let kdm_state = self.session.kdm_state();
            let touches = if command == "edit.undo" { kdm_state.undo_touches_in(scope) } else { kdm_state.redo_touches_in(scope) };
            let premises = touches
                .into_iter()
                .map(|touch| kition_kit::Premise {
                    id: {
                        let mut id = Value::String(touch.id);
                        self.typed(&mut id);
                        id
                    },
                    fields: touch.fields.map(|fields| fields.into_iter().collect()),
                    ..Default::default()
                })
                .collect();
            return Ok(Some(kition_kit::Under { premises, ..Default::default() }));
        }
        // The guard asks for an agent's step: its objects named by their typed ids (`shape:…`,
        // `page:…`), as the answer names them too (the schema's tool ids).
        let given = params;
        let params = kition_board_model::ids::lenient(command, params);
        let under = kition_board_model::premises::under(self.model(), self.active_page().map(|page| &page.id), command, &params);
        // An object the step names is answered in the form the step named it, also one another
        // writer deleted (whose type the document no longer holds); the rest by their tool ids.
        let typed = |id: &mut Value| {
            if let Some(named) = id.as_str().and_then(|bare| as_named(given, bare)) {
                *id = Value::String(named);
            } else {
                self.typed(id);
            }
        };
        Ok(under.map(|mut under| {
            for premise in &mut under.premises {
                typed(&mut premise.id);
            }
            under.objects.iter_mut().for_each(typed);
            for within in &mut under.within {
                typed(&mut within.parent);
            }
            for order in &mut under.orders {
                typed(&mut order.parent);
                order.objects.iter_mut().for_each(typed);
            }
            for content in &mut under.content {
                typed(&mut content.id);
            }
            under
        }))
    }

    fn derived(&self, ids: &[Value], names: &[String]) -> Result<Vec<kition_kit::DerivedValues>, String> {
        let ids: Vec<Value> = ids.iter().map(|id| kition_board_model::ids::lenient("", id)).collect();
        let mut values = kition_board_model::premises::derived(self.model(), &ids, names);
        // Every id a derived value names is the typed id an agent reads (a receipt shows them):
        // the frames of `frameOrder` are elements, `shape:…`.
        for value in &mut values {
            self.typed(&mut value.id);
            if let Some(Value::Array(frames)) = value.values.get_mut("frameOrder").and_then(|order| order.get_mut("ids")) {
                for frame in frames.iter_mut() {
                    if let Some(bare) = frame.as_str().filter(|text| !text.starts_with(kition_board_model::ids::SHAPE)) {
                        *frame = json!(kition_board_model::ids::shape(bare));
                    }
                }
            }
        }
        Ok(values)
    }

    fn covered(&self, command: &str, params: &Value, objects: &[kition_kit::CoveredAsk]) -> Result<Option<kition_kit::CoveredAt>, String> {
        let params = kition_board_model::ids::lenient(command, params);
        // The guard asks by typed ids and hands back the derived values `derived` gave, typed too
        // (`~frameOrder`'s frames): the engine reads their identities.
        let asked: Vec<kition_kit::CoveredAsk> = objects
            .iter()
            .map(|ask| {
                let mut before = ask.before.clone();
                if let Some(order) = before.get_mut("~frameOrder") {
                    *order = kition_board_model::ids::lenient("", order);
                }
                kition_kit::CoveredAsk { id: kition_board_model::ids::lenient("", &ask.id), before, ..ask.clone() }
            })
            .collect();
        let covered = kition_board_model::premises::covered(self.model(), command, &params, &asked);
        Ok(covered.map(|mut covered| {
            // Each answer names its object as the guard asked about it: a deleted object has no
            // tool id in the document now, so its type is not looked up again.
            let as_asked = |id: &mut Value| {
                if let Some(ask) = asked.iter().position(|ask| ask.id == *id).and_then(|at| objects.get(at)) {
                    *id = ask.id.clone();
                } else {
                    self.typed(id);
                }
            };
            covered.under.iter_mut().for_each(as_asked);
            for item in &mut covered.covered {
                as_asked(&mut item.id);
            }
            covered
        }))
    }

    /// Opens a `.kboard` file. Refuses other names and files that are not boards
    /// (`not-a-board: …`), damaged ones (`damaged: …`) and newer ones (`newer-version: …`).
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        check_name(name)?;
        let opened = file::open_file(bytes, ActorId::random())?;
        let mut document = Self::attach(opened.kdm_state, Some(opened.base))?;
        document.detached = opened.detached;
        Ok(document)
    }

    /// A new board titled after `name` (its stem), with one empty page, `width` × `height` board
    /// units from the origin: the document renders and thumbnails show (content past an edge
    /// grows it on that side).
    fn create(name: &str, width: u32, height: u32) -> Result<Self, String> {
        let size = kition_board_kdm::Size::new(f64::from(width), f64::from(height));
        let kdm_state = kition_board_kdm::create_kdm_state(&title_of(name), Some(size), ActorId::random(), &Origin::system("create"))?;
        Self::attach(kdm_state, None)
    }

    /// A `.kboard` embeds the document's KDM state: a copy of it under a new internal id with no
    /// history (`KitTemplates 1.0` TI1), by the container functions `file.identity` uses
    /// (`kition_board::BoardFiles`), so the page and the headless executable fork alike.
    fn fork_file(bytes: &[u8], _format: &str) -> Result<Vec<u8>, String> {
        kition_kit::session::fork_embedded(bytes, kition_board_kdm::schema(), file::embedded_kdm_state, file::replace_kdm_state)
    }

    /// A board made from a template (`KitTemplates 1.0` TI4, TI5): the comment threads the template
    /// holds are left out unless `params.comments` keeps them. A `.kboard` keeps no times, revision or
    /// properties, and is no template format, so the rest is the bytes as they are.
    fn instantiate_format(
        bytes: &[u8],
        format: &str,
        params: &kition_kit::template::InstantiateFormatParams,
    ) -> Result<kition_kit::template::InstantiatedFormat, kition_kit::template::TemplateError> {
        kition_kit::session::instantiate_embedded(
            bytes,
            format,
            params,
            kition_board_kdm::schema(),
            file::embedded_kdm_state,
            file::replace_kdm_state,
        )
    }

    fn width(&self) -> u32 {
        self.area().width
    }

    fn height(&self) -> u32 {
        self.area().height
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn dirty(&self) -> bool {
        self.saved.unsaved()
    }

    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        self.raster()?.render(x, y, scale, width, height)
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        self.raster()?.render_area(x0, y0, x1, y1, width, height)
    }

    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.execute_as(command, params, &local_person())
    }

    fn undo_step(&self) -> Option<u64> {
        Some(self.session.undo_step(UndoScope::Person))
    }

    fn take_back_step(&mut self, step: u64) -> Result<bool, String> {
        let (taken, damage) = self.session.take_back_step(UndoScope::Person, step)?;
        self.stepped(&damage);
        Ok(taken)
    }

    fn inspect(&self) -> Result<Value, String> {
        let model = self.session.model();
        Ok(json!({
            "canUndo": self.session.can_undo(),
            "canRedo": self.session.can_redo(),
            "title": model.title(),
            "page": self.active_page().map(|page| page.id.as_str().to_owned()),
            "pages": model
                .pages()
                .iter()
                .map(|page| json!({ "id": page.id.as_str(), "name": page.name, "elements": page.elements.len(), "area": kition_board_scene::area(model, Some(page)).to_json() }))
                .collect::<Vec<_>>(),
            "elements": model.element_count(),
            "assets": self.assets(),
            "area": self.area().to_json(),
        }))
    }

    /// What is on the board: its pages and elements, `empty` with no element.
    fn summary(&self) -> String {
        let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        match self.session.model().element_count() {
            0 => "empty".to_owned(),
            elements => format!("{}, {}", count(self.session.model().pages().len(), "page"), count(elements, "element")),
        }
    }

    fn commands(&self) -> Vec<KitCommand> {
        let mut commands: Vec<kition_kit::KitCommand> = { kition_board_model::spec::list(self.can_step(true), self.can_step(false)) };
        kition_kit::files::declare(&mut commands, files::FILES);
        commands
    }

    /// The commands an agent is offered through the person's editor, as the headless kit offers
    /// them: every command but the editor's own (kit.json `agent.editorOnly`).
    fn agent_commands(&self) -> Vec<KitCommand> {
        self.commands().into_iter().filter(|command| editor_only(&command.id).is_none()).collect()
    }

    /// Asked after every change: answered without building the command table's schemas (only
    /// Undo and Redo are ever disabled).
    fn disabled_commands(&self) -> Vec<String> {
        [("edit.undo", self.can_step(true)), ("edit.redo", self.can_step(false))]
            .into_iter()
            .filter(|(_, enabled)| !enabled)
            .map(|(id, _)| id.to_owned())
            .collect()
    }

    /// The board as a `.kboard` file: the document's content (`content.json`, the state with no
    /// history, rule M16b), its pictures as asset references; the same bytes for the same state.
    /// `name`, when given, must be a `.kboard` name.
    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        if let Some(name) = name {
            check_name(name)?;
        }
        let saved = file::save_file(self.session.kdm_state(), self.base.as_ref())?;
        if let Ok(mut saving) = self.saving.lock() {
            *saving = Some(saved.base);
        }
        self.saved.gave(self.session.kdm_state());
        Ok(saved.bytes)
    }

    /// `board_check` (design note 5.3): broken references, pictures that name no asset, overflowing labels and
    /// flow-chart problems, errors first.
    fn check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        kition_board_check::check_opened(self.session.model(), &self.detached)
    }

    /// `board_check` as an agent reads it: an element a message names is named `shape:<id>`.
    fn agent_check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        kition_board_check::agent_check_opened(self.session.model(), &self.detached)
    }

    /// The shown page as `format`, one of [`EXPORTS`], as `file.export` draws it with `options`
    /// (its parameters but `format`); the board does not change.
    fn export(&self, format: &str, options: &Value) -> Result<Vec<u8>, String> {
        let mut params = match options {
            Value::Object(options) => options.clone(),
            _ => serde_json::Map::new(),
        };
        params.insert("format".into(), Value::String(format.to_owned()));
        self.export_bytes(&Value::Object(params)).map(|(_, exported)| exported.bytes)
    }

    fn package_resources(&self) -> Vec<String> {
        kition_kit::resources::paths(kition_kit::resources::FONTS, self.fonts_needed())
    }

    fn add_package_resource(path: &str, bytes: Vec<u8>) -> bool {
        kition_kit::resources::file_of(kition_kit::resources::FONTS, path).is_some_and(|file| kition_board_text::package::add(file, bytes) > 0)
    }

    /// Only fonts of the package, in a page: a command may store what it measured its text with.
    fn command_fonts(&self, _command: &str, params: &Value) -> Vec<kition_kit::fonts::FontUse> {
        self.want_command_fonts(params).into_iter().map(kition_kit::fonts::FontUse::family).collect()
    }

    fn exports() -> Vec<&'static str> {
        EXPORTS.to_vec()
    }

    /// The page the editor shows (opaque to hosts).
    fn editor_state(&self) -> Value {
        self.editor_snapshot()
    }

    /// Puts back what [`KitDocument::editor_state`] answered; no edit.
    fn restore_editor_state(&mut self, saved: &Value) -> Result<(), String> {
        self.put_back(saved)
    }

    /// Takes an outside save of the file this clean session read (`fresh`, the file read again)
    /// into the live KDM state instead of replacing it: nothing when both hold the same state,
    /// otherwise the file's state written by object id as one `system` transaction labelled
    /// `import`, outside both undo histories and repaired like any import. Object ids, the undo
    /// histories, the page the editor shows and the picture bytes the engine holds stay; the file read becomes the base of
    /// the next save. A file of another document is not reconciled (`false`, nothing changed).
    /// Refuses, changing nothing, when the file deleted the page the editor shows
    /// (`deleted active page`).
    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        if fresh.session.kdm_state().doc_id() != self.session.kdm_state().doc_id() {
            return Ok(false);
        }
        if self.active_page.as_ref().is_some_and(|page| fresh.model().page(page).is_none()) {
            return Err("deleted active page".into());
        }
        let before = kition_kit::session::state(self.session.kdm_state())?;
        let after = kition_kit::session::state(fresh.session.kdm_state())?;
        if before != after {
            let schema = kition_board_kdm::schema();
            let ((), damage) =
                self.session.execute(&Origin::system("import"), |_, tx| kition_kit::session::write_state(tx, &schema, &before, &after))?;
            self.fonts_looked.set(false);
            self.changed(&damage);
        }
        self.base.clone_from(&fresh.base);
        self.detached.clone_from(&fresh.detached);
        // A save taken before the reread is no longer what the file holds.
        if let Ok(mut saving) = self.saving.lock() {
            *saving = None;
        }
        self.saved.took_in(self.session.kdm_state(), true);
        Ok(true)
    }

    /// Shows the page a call acts in (`part`, by id) and checks `on`'s element ids; a board keeps
    /// no selection and no time ([`context`]). No edit.
    fn set_context(&mut self, context: &kition_kit::CallContext) -> Result<(), String> {
        self.set_call_context(context)
    }

    /// Records the last save as what the file holds (no edit: the state, the revision and the undo
    /// histories stay as they are).
    fn mark_saved(&mut self) {
        if let Some(base) = self.saving.get_mut().ok().and_then(Option::take) {
            self.base = Some(base);
        }
        self.saved.saved(self.session.kdm_state());
    }

    /// The bytes of the last save did not reach the file, which holds what it held before.
    fn save_dropped(&mut self) {
        if let Ok(saving) = self.saving.get_mut() {
            *saving = None;
        }
        self.saved.dropped();
    }
}

impl BoardDocument {
    /// Undo (or Redo) is enabled while either scope has a step: the person's or the agent's (an
    /// agent's `edit.undo` takes back only its own, KitModel M12a).
    fn can_step(&self, undo: bool) -> bool {
        let kdm_state = self.session.kdm_state();
        [UndoScope::Person, UndoScope::Agent].into_iter().any(|scope| if undo { kdm_state.can_undo_in(scope) } else { kdm_state.can_redo_in(scope) })
    }
}

impl KitSessionDocument for BoardDocument {
    type Model = BoardModel;

    fn session(&self) -> &KitSession<BoardModel> {
        &self.session
    }

    fn session_mut(&mut self) -> &mut KitSession<BoardModel> {
        &mut self.session
    }

    /// Runs `command`. An agent's command, or a host's through the tools, leaves the page the editor
    /// shows as it was, also when it fails; only the commands whose work is moving the editor (`page.activate`, `page.add`
    /// with `activate`) keep their effect. A person's commands run as they always did.
    fn execute_as(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        // For an agent whether it comes through the agents' tools (the dispatch role, headless) or
        // as an agent's origin (the editor's `ai/run`, which sets no dispatch role).
        let agent = kition_kit::dispatch::role() == Some(kition_kit::dispatch::Role::Agent) || origin.kind == kition_kit::kdm::OriginKind::Agent;
        let instead = editor_only(command);
        // The editor's own commands are refused to an agent, as the headless kit's gate refuses them.
        if agent && let Some(instead) = instead {
            return Err(format!("not-allowed: `{command}` is the editor's, not an agent's command (agent.editorOnly): use {instead}"));
        }
        // A command `board_commands` lists, called by an agent or by a host through the tools: in
        // the form it is listed in. The editor's own commands have the editor's form alone.
        let listed = instead.is_none() && kition_kit::dispatch::takes_listed_form(origin.kind);
        // That form names elements `shape:…` and pages `page:…` (as the reads do); the engine reads
        // their identities. The headless kit runs an agent's export as the person, with the options
        // as the agent gave them (`kit.json` `agent.export`).
        let typed = listed || (command == "file.export" && kition_kit::dispatch::role().is_some());
        let params = if typed && params.is_object() {
            kition_board_model::ids::untyped(command, &params).map_err(|error| format!("invalid-params: {error}"))?
        } else {
            params
        };
        if !listed || context::moves_the_editor(command, &params) {
            let mut result = self.run_command(command, params, origin);
            // The headless kit draws an agent's preview as the person: what it drew is named as
            // the reads name it, too.
            if command == "file.render" && kition_kit::dispatch::role().is_some() {
                self.typed_view(&mut result);
            }
            return result;
        }
        let kept = self.active_page.clone();
        let mut result = self.run_command(command, params, origin);
        self.active_page = kept;
        self.settle();
        if command == "file.render" {
            self.typed_view(&mut result);
        }
        if command == "comment.list" {
            typed_anchors(&mut result);
        }
        // The answer names objects as the agent reads them (`shape:…`, `page:…`): what a create
        // made (`id`, `ids`), which a later step of the run takes by `as`, also in the guard's
        // premise plan, and what a delete removed (gone, so typed as the elements they were).
        if let Ok(Value::Object(answer)) = &mut result {
            for key in ["id", "ids"] {
                match answer.get_mut(key) {
                    Some(Value::Array(items)) => items.iter_mut().for_each(|id| self.typed(id)),
                    Some(id) => self.typed(id),
                    None => {}
                }
            }
            if let Some(Value::Array(deleted)) = answer.get_mut("deleted") {
                for id in deleted.iter_mut() {
                    if let Some(text) = id.as_str().filter(|text| !text.starts_with(kition_board_model::ids::SHAPE)) {
                        *id = json!(kition_board_model::ids::shape(text));
                    }
                }
            }
        }
        result
    }

    fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage, String> {
        let damage = self.session.import_changes(bytes)?;
        self.fonts_looked.set(false);
        // Another person's undo may bring the board back to what its file holds.
        self.stepped(&damage);
        Ok(damage)
    }

    /// A draft taken in (one undo step of the person, KitModel M12a): the views (revision,
    /// cached raster and frame, the page shown) follow it as they follow an import.
    fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage), String> {
        let (scope, damage) = self.session.merge_changes(bytes, origin)?;
        self.fonts_looked.set(false);
        self.changed(&damage);
        Ok((scope, damage))
    }

    /// An earlier state written over the board (one undo step of `origin`): the views follow it.
    fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage, String> {
        let damage = self.session.restore_state(snapshot, origin)?;
        self.fonts_looked.set(false);
        self.changed(&damage);
        Ok(damage)
    }

    /// The comments the host stored for the board, which a board opened a moment ago holds beside its
    /// file: they are no edit.
    fn reconcile_comments(&mut self, part: &kition_kit::kdm::comments_part::KitionComments) -> Result<Damage, String> {
        let same = !self.saved.unsaved();
        let damage = self.session.reconcile_comments(part)?;
        self.saved.took_in(self.session.kdm_state(), same);
        Ok(damage)
    }

    fn undo(&mut self) -> Result<(bool, Damage), String> {
        self.undo_in(UndoScope::Person)
    }

    fn redo(&mut self) -> Result<(bool, Damage), String> {
        self.redo_in(UndoScope::Person)
    }

    // The agent's scope keeps the board's views current too, as the person's does.
    fn undo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage), String> {
        let (done, damage) = self.session.undo_in(scope)?;
        self.stepped(&damage);
        Ok((done, damage))
    }

    fn redo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage), String> {
        let (done, damage) = self.session.redo_in(scope)?;
        self.stepped(&damage);
        Ok((done, damage))
    }
}

impl BoardDocument {
    fn run_command(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        if !kition_board_model::is_known(command) {
            return Err(format!("unknown command {command}"));
        }
        let params = if params.is_null() { json!({}) } else { params };
        if !params.is_object() {
            return Err("invalid-params: params must be an object".into());
        }
        // A key the command's schema does not name is refused, not ignored (platform rule E7a).
        if let Some(schema) = self.parameter_schemas().get(command) {
            kition_kit::schema::refuse_unknown(command, schema, &params).map_err(|error| format!("invalid-params: {error}"))?;
        }
        match command {
            // In the scope its `scope` parameter names, else the origin's (E14a, M12a).
            "edit.undo" => history_scope(&params, origin)
                .map_err(|error| error.to_string())
                .and_then(|scope| KitSessionDocument::undo_in(self, scope))
                .map(|(done, damage)| json!({ "done": done, "damage": damage })),
            "edit.redo" => history_scope(&params, origin)
                .map_err(|error| error.to_string())
                .and_then(|scope| KitSessionDocument::redo_in(self, scope))
                .map(|(done, damage)| json!({ "done": done, "damage": damage })),
            "page.activate" => self.activate(&params),
            "element.getStyle" => self.style_of(&params),
            "shape.previews" => self.shape_previews(&params),
            "connector.getRoute" => self.connector_route(&params),
            "diagram.getPreview" => self.diagram_preview(&params),
            "file.export" => self.export_file(&params, origin),
            "file.print" => self.print_file(&params, origin),
            "file.inspect" => self.file_inspect(&params),
            "file.properties" if params.get("set").is_some_and(|set| !set.is_null()) => self.set_properties(&params, origin),
            "file.properties" => self.file_properties(&params),
            "file.render" => self.render_view(&params, origin),
            "comment.goto" => self.comment_visit(command, &params),
            "comment.next" => self.comment_visit(command, &params),
            "comment.previous" => self.comment_visit(command, &params),
            "comment.list" => self.comment_list(&params),
            "comment.add" => self.comment_write(command, &params, origin),
            "comment.reply" => self.comment_write(command, &params, origin),
            "comment.edit" => self.comment_write(command, &params, origin),
            "comment.resolve" => self.comment_write(command, &params, origin),
            "comment.move" => self.comment_write(command, &params, origin),
            "comment.delete" => self.comment_write(command, &params, origin),
            _ if !kition_board_model::mutates(command) => Ok(kition_board_model::read(self.session.model(), command, &params)?),
            _ => {
                let doc_id = self.doc_id();
                // A caller of the tools names the page in the command's own `page` (decision D17): the
                // page the editor shows is the person's, never where an agent's or a host's command
                // works, whether it comes through the tools or as an agent's origin.
                let named = kition_kit::dispatch::takes_listed_form(origin.kind);
                let active = if named { None } else { self.active_page().map(|page| page.id.clone()) };
                let (value, damage) = self.session.execute(origin, |model, tx| {
                    let mut ctx = kition_board_model::Ctx { doc_id: &doc_id, active_page: active.as_ref() };
                    kition_board_model::run(model, tx, &mut ctx, command, &params)
                })?;
                self.changed(&damage);
                if command == "page.add" && params.get("activate").and_then(Value::as_bool) == Some(true) {
                    let shown = self.active_page().map(|page| page.id.clone());
                    self.active_page = value.get("id").and_then(Value::as_str).map(ObjectId::from_string);
                    // An agent's run keeps its own editor state; only the person goes back.
                    if origin.kind != kition_kit::kdm::OriginKind::Agent {
                        self.came_from = shown;
                    }
                    self.settle();
                }
                Ok(value)
            }
        }
    }
}

/// The places of the threads `comment.list` answers as an agent writes them, the elements and the page
/// by their typed ids (`shape:…`, `page:…`), those deleted since too.
fn typed_anchors(answer: &mut Result<Value, String>) {
    let threads = answer.as_mut().ok().and_then(|answer| answer.get_mut("threads")).and_then(Value::as_array_mut);
    for anchor in threads.into_iter().flatten().filter_map(|thread| thread.get_mut("anchor")) {
        for id in anchor.get_mut("ids").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(text) = id.as_str().filter(|text| !text.starts_with(kition_board_model::ids::SHAPE)) {
                *id = json!(kition_board_model::ids::shape(text));
            }
        }
        if let Some(page) = anchor.get_mut("page")
            && let Some(text) = page.as_str().filter(|text| !text.starts_with(kition_board_model::ids::PAGE))
        {
            *page = json!(kition_board_model::ids::page(text));
        }
    }
}

/// The typed id (`shape:<bare>`, `page:<bare>`) among the strings of an agent's parameters
/// `given` that names the object `bare`, if the step named it so.
fn as_named(given: &Value, bare: &str) -> Option<String> {
    match given {
        Value::String(text) => [kition_board_model::ids::SHAPE, kition_board_model::ids::PAGE]
            .iter()
            .any(|prefix| text.strip_prefix(prefix) == Some(bare))
            .then(|| text.clone()),
        Value::Array(items) => items.iter().find_map(|item| as_named(item, bare)),
        Value::Object(map) => map.values().find_map(|item| as_named(item, bare)),
        _ => None,
    }
}

impl BoardDocument {
    /// A comment command (`kition_kit::comments`, the board's anchor): one transaction of the
    /// caller, written as them, now, with the session's comment role (KitCommon CM-C12, which the
    /// editor sets with `setCommentRole`).
    fn comment_write(&mut self, command: &str, params: &Value, origin: &Origin) -> Result<Value, String> {
        let caller = self.session.comment_caller(origin);
        let anchors = kition_board_model::comments::BoardAnchors;
        let (value, damage) = self.session.execute(origin, |_, tx| kition_kit::comments::write(tx, command, params, &caller, &anchors))?;
        self.changed(&damage);
        Ok(value)
    }

    fn comment_visit(&self, command: &str, params: &Value) -> Result<Value, String> {
        let listed = self.comment_list(&json!({}))?;
        kition_kit::comments::navigate(command, params, &listed).map_err(|error| error.to_string())
    }

    /// `comment.list { resolved?, author? }` → `{ threads }`: kition-sdk's list
    /// (`kition_kit::comments::list`), each thread's `anchor.page` the page it shows on now (that
    /// of its first element still on the board), and `orphaned: true` on a thread whose elements
    /// or page are gone (KitCommon CM-C4).
    fn comment_list(&self, params: &Value) -> Result<Value, String> {
        let mut listed = kition_kit::comments::list(self.session.kdm_state(), params)?;
        let model = self.session.model();
        for thread in listed.get_mut("threads").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(anchor) =
                thread.get("anchor").cloned().and_then(|anchor| serde_json::from_value::<kition_kit::kdm::comment::CommentAnchor>(anchor).ok())
            else {
                continue;
            };
            match (kition_board_model::comments::shown_on(model, &anchor), thread.as_object_mut()) {
                (Some(page), Some(fields)) => {
                    if let Some(anchor) = fields.get_mut("anchor").and_then(Value::as_object_mut) {
                        anchor.insert("page".into(), json!(page.as_str()));
                    }
                }
                (None, Some(fields)) => {
                    fields.insert("orphaned".into(), json!(true));
                }
                _ => {}
            }
        }
        Ok(listed)
    }
}

kition_kit::export_kit_document!(BoardDocument as "BoardDocument");
kition_kit::export_kit_session!(BoardDocument as "BoardDocument");
