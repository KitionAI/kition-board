//! The members a host uses to keep a board's KDM state (engine contract 2): open a board from a
//! KDM state the host stored, the KDM state's id, the blob exchange of the SDK's contract (`blobs`,
//! `blobsSince`, `addBlobs`), and the object model served over the change exchange
//! (`KdmStatePort`) for `kition-board`.
//!
//! A board's changes carry no bytes: a picture is a reference to an asset the host keeps
//! (`kition-asset:<sha256>`), and every KDM state reads the bytes by its hash from the host. So the
//! blob bundles are always empty: `blobs` and `blobsSince` answer an empty bundle, and `addBlobs`
//! and `openWithKdmState` take only an empty one.

use std::sync::Arc;

use kition_board_kdm::file;
use kition_board_kdm::{BoardModel, schema};
use kition_kit::kdm::{ActorId, KdmState, Origin, Schema};
use kition_kit::session::KitSessionDocument;
use kition_kit::{KitCommand, KitDocument};
use serde_json::Value;

use crate::{BoardDocument, check_name};

/// A board's changes carry no blobs: an empty bundle is fine, anything else is refused.
fn check_no_blobs(blobs: &[u8]) -> Result<(), String> {
    if blobs.is_empty() { Ok(()) } else { Err("a board's changes carry no blobs (pictures are the host's assets); the bundle must be empty".into()) }
}

impl BoardDocument {
    /// The KDM state's document id (stable across saves; never the file's path).
    pub fn doc_id(&self) -> String {
        self.session.kdm_state().doc_id().to_string()
    }

    /// Opens a board with the KDM state the host stored for it (`snapshot`: its state and version,
    /// the head of the host's history); `blobs` must be empty (a board has none). Empty `bytes` open
    /// the KDM state alone. When both are given and are the same document, the file (which holds the
    /// content and no history) is taken into the stored KDM state (`kition_kit::session::take_file`):
    /// nothing when both hold the same state, otherwise (the file was saved elsewhere, or changed
    /// outside) the file's state written over the KDM state's as one `system` transaction labelled
    /// `import`, keyed by object id. Either way the board goes on on the stored KDM state's line of
    /// changes, with its object ids. A file of another document, or a KDM state that does not open,
    /// leaves the file as [`KitDocument::open`] opens it. The file wins in the comments too:
    /// [`Self::open_with_kdm_state_keeping`] keeps the stored ones when the file is unchanged since.
    pub fn open_with_kdm_state(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, false)
    }

    /// [`Self::open_with_kdm_state`], with `file_unchanged` (the frame's `fileUnchanged`, the fifth
    /// argument of `openWithKdmState`): the file is as it was when the KDM state was stored, so the
    /// KDM state's comment threads and comments are the document's and stay
    /// (`kition_kit::session::take_file_keeping_comments`). A commenter's live there alone, since
    /// a read-only document's file is never written (Kit UI protocol UI-R7). A file changed since
    /// wins whole, its comments with it.
    pub fn open_with_kdm_state_keeping(name: &str, bytes: &[u8], snapshot: &[u8], blobs: &[u8], file_unchanged: bool) -> Result<Self, String> {
        check_name(name)?;
        check_no_blobs(blobs)?;
        let stored = KdmState::load(schema(), snapshot, ActorId::random());
        if bytes.is_empty() {
            let mut kdm_state = stored.map_err(|error| format!("the stored KDM state does not open: {error}"))?;
            let detached = file::dangling_ends(&kdm_state)?;
            file::repair_once(&mut kdm_state)?;
            kdm_state.take_changed();
            let mut document = Self::attach(kdm_state, None)?;
            document.detached = detached;
            return Ok(document);
        }
        let opened = file::open_file(bytes, ActorId::random())?;
        match stored {
            Ok(mut kdm_state) if kdm_state.doc_id() == opened.kdm_state.doc_id() => {
                if file_unchanged {
                    kition_kit::session::take_file_keeping_comments(&mut kdm_state, &opened.kdm_state)
                } else {
                    kition_kit::session::take_file(&mut kdm_state, &opened.kdm_state)
                }
                .map_err(|error| format!("damaged: {error}"))?;
                let detached = file::dangling_ends(&kdm_state)?;
                file::repair_once(&mut kdm_state)?;
                kdm_state.take_changed();
                let mut document = Self::attach(kdm_state, Some(opened.base))?;
                document.detached = detached;
                Ok(document)
            }
            _ => {
                let mut document = Self::attach(opened.kdm_state, Some(opened.base))?;
                document.detached = opened.detached;
                Ok(document)
            }
        }
    }

    /// The blobs the board references: none, an empty bundle.
    pub fn blobs_bundle(&self) -> Vec<u8> {
        Vec::new()
    }

    /// Takes a peer's blobs: a board has none, so only an empty bundle is accepted.
    pub fn add_blobs(&mut self, bundle: &[u8]) -> Result<bool, String> {
        check_no_blobs(bundle).map(|()| false)
    }
}

/// The object model (`KitObjectModel 1.0`) headless, over the document's change exchange: the
/// changes carry no blobs (the SDK's defaults for `model_add_blobs` and `model_blobs_since`).
impl kition_kit::session::model::KdmStatePort for BoardDocument {
    fn model_schema(&self) -> Arc<Schema> {
        <BoardModel as kition_kit::session::KitModel>::schema()
    }

    fn model_export(&mut self, since: &[u8]) -> Result<Vec<u8>, String> {
        kition_kit::session::__export_changes(self, since)
    }

    fn model_import(&mut self, bytes: &[u8]) -> Result<(), String> {
        KitSessionDocument::import_changes(self, bytes).map(|_| ())
    }

    fn model_command(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        self.execute_as(command, params, origin)
    }

    fn model_commands(&self) -> Vec<KitCommand> {
        self.commands()
    }

    /// A shared board with no file yet: the KDM state alone, failing rather than
    /// falling back to an empty board.
    fn model_open_kdm_state(name: &str, snapshot: &[u8], blobs: &[u8]) -> Result<Self, String> {
        Self::open_with_kdm_state(name, &[], snapshot, blobs)
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;
    use crate::BoardDocument;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    #[wasm_bindgen(js_class = "BoardDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// `fileUnchanged`: the file is as it was when the KDM state was stored, so the KDM state's
        /// comments (a commenter's among them) stay.
        #[wasm_bindgen(js_name = openWithKdmState)]
        pub fn open_with_kdm_state(
            name: &str,
            bytes: &[u8],
            snapshot: &[u8],
            blobs: &[u8],
            file_unchanged: Option<bool>,
        ) -> Result<WebDocument, JsError> {
            BoardDocument::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, file_unchanged == Some(true)).map(WebDocument).map_err(error)
        }

        #[wasm_bindgen(getter, js_name = hasKdmState)]
        pub fn has_kdm_state(&self) -> bool {
            true
        }

        #[wasm_bindgen(getter, js_name = docId)]
        pub fn doc_id(&self) -> String {
            self.0.doc_id()
        }

        pub fn blobs(&self) -> Vec<u8> {
            self.0.blobs_bundle()
        }

        #[wasm_bindgen(js_name = blobsSince)]
        pub fn blobs_since(&self, _since: &[u8]) -> Vec<u8> {
            self.0.blobs_bundle()
        }

        #[wasm_bindgen(js_name = addBlobs)]
        pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<bool, JsError> {
            self.0.add_blobs(bytes).map_err(error)
        }
    }
}
