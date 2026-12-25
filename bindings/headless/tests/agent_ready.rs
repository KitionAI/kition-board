//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-board` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use kition_board_kit::BoardDocument;
use kition_headless::{FileIdentity, Headless, KitInfo};

const MANIFEST: &str = include_str!("../../../kit.json");

fn kit() -> Headless<BoardDocument> {
    let info = KitInfo::from_manifest(MANIFEST, kition_board_kit::SANDBOXED, kition_board_kit::EDITOR_STATE).unwrap();
    Headless::<BoardDocument>::with_kdm_state_port(info).with_file_identity(FileIdentity::Embedded(Arc::new(kition_board::BoardFiles)))
}

#[test]
fn passes_the_shared_agent_ready_check() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    kition_board_kit::fonts_from_package();
    kition_headless::give_resources::<BoardDocument>(repo).unwrap();
    if let Err(failures) = kition_headless::agent_ready::check(MANIFEST, repo, kit) {
        panic!("{failures:#?}");
    }
}
