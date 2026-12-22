//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-board` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
//!
//! kit.json still claims `basic`: `khp check` also compares the preview with
//! `conformance/expected/basic.png`, which was taken at 1024 x 576, while the preview at scale 1 is
//! the board's own 1920 x 1080. Everything else of the tier is kept here, so the manifest is read as
//! if it claimed the tier.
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
    kition_board::add_shipped_fonts();
    let mut claimed: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    claimed["level"] = "agent-ready".into();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Err(failures) = kition_headless::agent_ready::check(&claimed.to_string(), repo, kit) {
        panic!("{failures:#?}");
    }
}
