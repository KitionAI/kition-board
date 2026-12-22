//! The `.kboard` file as a KDM state (design note 2.3): the file holds the document's **content**, not
//! its history (kition-sdk data model 7.3, rule M16b). [`save_file`] writes the KDM state's content
//! (`content.json`, the state and nothing else, data model 7.4; pictures are references to the
//! host's assets, never bytes); [`open_file`] loads it as the same document (same docId, same object ids) and
//! repairs once; it never writes. The history lives in the host's history store (`snapshot()` of
//! the live KDM state), never in the file.
//!
//! A file opens on top of the KDM state the host stored for its document through kition-sdk's
//! `kition_kit::session::take_file` (data model 7.3).
//!
//! Follows kition-layout's `crates/kdm/kdm-model/src/file.rs`, the same scheme for `.klayout`.

use kition_board_kboard::{self as kboard, Container, Meta};
use kition_kit::kdm::{ActorId, KDM_VERSION, KdmError, KdmState, ObjectId, Origin, Tx, Version};
use kition_kit::session::{KitError, Result};

use crate::{BoardModel, DanglingEnd, KIT, schema};

/// What a document's file holds besides its content.
#[derive(Clone, Debug)]
pub struct FileBase {
    /// The KDM state's version when the file was read or written in this session.
    version: Version,
    doc_id: String,
    /// Entries this build does not know, written back as they were.
    extra: Vec<(String, Vec<u8>)>,
}

impl FileBase {
    /// The KDM state version the file holds.
    pub fn version(&self) -> &Version {
        &self.version
    }
}

/// A `.kboard` file, opened.
pub struct OpenedFile {
    /// The KDM state, repaired once when the file needed it.
    pub kdm_state: KdmState,
    /// What the file holds.
    pub base: FileBase,
    /// The connector ends the file had bound to nothing they can be bound to, which the repair
    /// detached (rule V6), by page: `board_check` reports them while they stay detached.
    pub detached: Vec<(ObjectId, DanglingEnd)>,
}

/// A save: the file's bytes and what the file then holds.
pub struct SavedFile {
    pub bytes: Vec<u8>,
    pub base: FileBase,
}

/// The connector ends of `kdm_state` that rule V6 would detach, with their pages.
pub fn dangling_ends(kdm_state: &KdmState) -> Result<Vec<(ObjectId, DanglingEnd)>> {
    let model = BoardModel::read(kdm_state)?;
    Ok(model.pages().iter().flat_map(|page| model.dangling_ends(page).into_iter().map(|end| (page.id.clone(), end))).collect())
}

/// The `docId` a `.kboard` file's `meta.json` names (M7), without loading its KDM state.
pub fn doc_id_of(bytes: &[u8]) -> Option<String> {
    kboard::read(bytes).ok().map(|parts| parts.meta.doc_id).filter(|id| !id.is_empty())
}

fn damaged(error: impl std::fmt::Display) -> KitError {
    KitError::new(format!("damaged: {error}"))
}

/// The container's parts with the KDM state its content loads as, checked against `meta.json`. A
/// file holds content, never a host's snapshot (data model 7.4, C10): one with a `version` is
/// `damaged`.
fn read(bytes: &[u8], actor: ActorId) -> Result<(Container, KdmState)> {
    let parts = kboard::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = KdmState::load_content(schema(), &parts.content, actor).map_err(refused)?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(damaged(format!("meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok((parts, kdm_state))
}

/// Opens a `.kboard` file as a KDM state of `actor`: the document the file holds, with its docId and
/// object ids, on a new line of changes. Answers `not-a-board: …`, `damaged: …` or
/// `newer-version: …` for files it does not open.
pub fn open_file(bytes: &[u8], actor: ActorId) -> Result<OpenedFile> {
    let (parts, mut kdm_state) = read(bytes, actor)?;
    let version = kdm_state.version();
    let doc_id = kdm_state.doc_id().to_string();
    let detached = dangling_ends(&kdm_state)?;
    repair_once(&mut kdm_state)?;
    kdm_state.take_changed();
    let base = FileBase { version, doc_id, extra: parts.extra };
    Ok(OpenedFile { kdm_state, base, detached })
}

/// The KDM state a `.kboard` file embeds (`file.identity`, KitModel M7a): its content,
/// or `None` for an empty file (one made for the kit before it saved a board there). Answers
/// `not-a-board: …`, `damaged: …` or `newer-version: …` for other bytes, as [`open_file`] does;
/// never repairs, never writes.
pub fn embedded_kdm_state(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if bytes.is_empty() {
        return Ok(None);
    }
    let (parts, _) = read(bytes, ActorId::random())?;
    Ok(Some(parts.content))
}

/// `bytes` (a `.kboard` file) holding the document `snapshot` instead of its own (`file.fork`,
/// KitModel M7a): `content.json` is the snapshot's content and `meta.json`'s docId the snapshot's, so no
/// earlier identity stays in the file. Entries this build does not know are kept.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    let mut parts = kboard::read(bytes).map_err(|error| KitError::new(error.to_string()))?;
    let kdm_state = KdmState::load(schema(), snapshot, ActorId::random()).map_err(refused)?;
    parts.meta.doc_id = kdm_state.doc_id().to_string();
    parts.content = kdm_state.content_snapshot()?;
    kboard::write(&parts).map_err(|error| KitError::new(error.to_string()))
}

/// Why a file's content or a board's snapshot does not load: `newer-version: …`,
/// `not-a-board: …` or `damaged: …`.
fn refused(error: KdmError) -> KitError {
    match error {
        KdmError::NewerSchema { .. } => KitError::new(format!("newer-version: {error}")),
        KdmError::Schema(_) => KitError::new(format!("not-a-board: {error}")),
        other => damaged(other),
    }
}

/// Runs `write` in one transaction of `kdm_state` with `origin`, keeping the kit's error.
fn transact(kdm_state: &mut KdmState, origin: &Origin, write: impl FnOnce(&mut Tx<'_>) -> Result<bool>) -> Result<bool> {
    let mut failed = None;
    let result = kdm_state.transact(origin, |tx| {
        write(tx).map_err(|error| {
            let message = error.to_string();
            failed = Some(error);
            KdmError::Engine(message)
        })
    });
    match (result, failed) {
        (_, Some(error)) => Err(error),
        (result, None) => Ok(result?),
    }
}

/// Runs the repair (V1–V9) in a `system` transaction labelled `repair`, written only when there is
/// something to repair. Answers whether it wrote.
pub fn repair_once(kdm_state: &mut KdmState) -> Result<bool> {
    transact(kdm_state, &Origin::system("repair"), crate::validate::repair)
}

/// The file `kdm_state` saves to, with `base` (what its file holds, when it is the same document, for
/// the entries this build does not know): the bytes and
/// what the file then holds. The content depends on the state alone, so an unchanged document
/// saves to the same bytes.
pub fn save_file(kdm_state: &KdmState, base: Option<&FileBase>) -> Result<SavedFile> {
    let doc_id = kdm_state.doc_id().to_string();
    let base = base.filter(|base| base.doc_id == doc_id);
    let version = kdm_state.version();
    let content = kdm_state.content_snapshot()?;
    let extra = base.map(|base| base.extra.clone()).unwrap_or_default();
    let parts = Container {
        meta: Meta {
            kit: KIT.to_owned(),
            kdm: KDM_VERSION,
            schema_version: kdm_state.schema().schema_version,
            doc_id: doc_id.clone(),
            ..Default::default()
        },
        content,
        extra: extra.clone(),
    };
    let bytes = kboard::write(&parts).map_err(|error| KitError::new(error.to_string()))?;
    Ok(SavedFile { bytes, base: FileBase { version, doc_id, extra } })
}
