//! What `kition-board` gives the engine before it serves: the fonts the kit ships.

include!(concat!(env!("OUT_DIR"), "/shipped_fonts.rs"));

/// Gives the engine the kit's fonts for Latin text and for Chinese and Japanese (Inter, then Droid
/// Sans Fallback), built into the executable
/// (`build.rs`), so text is laid out and drawn with real glyphs with no font folder to find;
/// answers how many faces it added.
pub fn add_shipped_fonts() -> usize {
    SHIPPED.iter().map(|bytes| kition_board_kit::add_font(bytes)).sum()
}

/// Gives the engine, after [`add_shipped_fonts`], the kit's font for Korean (Nanum Gothic), built in
/// too: a page has the same faces in the same order, so an export draws what the page draws.
/// Answers how many faces it added.
pub fn add_late_fonts() -> usize {
    LATE.iter().map(|bytes| kition_board_kit::add_font(bytes)).sum()
}

/// Where a `.kboard` file keeps the board's KDM state (`file.identity` and `file.fork`, Kit
/// Process Protocol section 5.6): `content.json`, the document's content (design note 2.1).
/// A fork's file holds the copy's content there, with `meta.json`'s copy of the docId the copy's
/// (`kition_board_kdm::file::replace_kdm_state`).
pub struct BoardFiles;

fn unsupported(error: impl std::fmt::Display) -> kition_kit_server::RpcError {
    kition_kit_server::RpcError::kit_detail(kition_kit_server::ErrorReason::UnsupportedFormat, error.to_string())
}

impl kition_headless::EmbeddedKdmState for BoardFiles {
    fn schema(&self) -> std::sync::Arc<kition_kit::kdm::Schema> {
        kition_board_kdm::schema()
    }

    fn kdm_state(&self, file: &[u8]) -> Result<Option<Vec<u8>>, kition_kit_server::RpcError> {
        kition_board_kdm::file::embedded_kdm_state(file).map_err(unsupported)
    }

    fn replace(&self, file: &[u8], snapshot: &[u8]) -> Result<Vec<u8>, kition_kit_server::RpcError> {
        kition_board_kdm::file::replace_kdm_state(file, snapshot).map_err(unsupported)
    }
}
