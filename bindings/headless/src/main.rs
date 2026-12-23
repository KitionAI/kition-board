//! `kition-board`: the Board kit for Kition's agent. The same document the in-page editor runs
//! (`kition-board-kit`), served headless over the Kit Protocol by `kition-headless`, as the kit's
//! `kit.json` declares it, with the object model (`model.describe`, `model.batch`) and the KDM state
//! methods (`model.open`, `model.import`, `model.export`, `model.save`) over the document's change
//! exchange (engine contract 2), and the identity a file carries (`file.identity`,
//! `file.fork`: a `.kboard` embeds its KDM state, `kition_board::BoardFiles`).

use std::sync::Arc;

use kition_headless::{FileIdentity, Headless, KitInfo};

fn main() -> std::process::ExitCode {
    kition_board::add_shipped_fonts();
    kition_board::add_late_fonts();
    let kit = match KitInfo::from_manifest(include_str!("../../../kit.json"), kition_board_kit::SANDBOXED, kition_board_kit::EDITOR_STATE) {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    // `kition mcp` and `kition serve` keep the comments part (a mirror of the board's) in `.kition/data/<fileId>/`:
    // it is brought into the document opened from the file and written with each save.
    let backend = Headless::<kition_board_kit::BoardDocument>::with_kdm_state_port(kit.clone())
        .with_file_identity(FileIdentity::Embedded(Arc::new(kition_board::BoardFiles)))
        .with_document_data();
    kition_headless::serve_backend(&kit, backend)
}
