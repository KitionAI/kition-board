//! Writes the expected preview of `conformance/basic.kboard`, `conformance/expected/basic.png`, that
//! `khp check` compares `board_inspect {preview: true}` with (KHP A39, khp
//! `spec/conformance.md`): drawn by the kit's own engine with the fonts the kit ships, through the
//! same `file.render` at scale 1 (`agent.render`) a kits server asks the headless kit for.
//!
//! `cargo run -p kition-board --example expected_preview` (with kition-resources beside the repository or
//! `KITION_RESOURCES_DIR` set, as for the executable). Review the picture before committing it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;

use base64::Engine as _;
use kition_board_kit::BoardDocument;
use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};

fn main() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    kition_board_kit::fonts_from_package();
    assert_eq!(kition_headless::give_resources::<BoardDocument>(&repo), Ok(3), "Inter, Droid Sans Fallback and Nanum Gothic");
    let root = std::env::temp_dir().join(format!("kition-board-expected-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::copy(repo.join("conformance/basic.kboard"), root.join("basic.kboard")).unwrap();
    let mut kit = Headless::<BoardDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_board_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let opened = kit.open(OpenRequest { file: &folder.file("basic.kboard").unwrap(), read_only: true, create: None }).unwrap();
    let scale = serde_json::Map::from_iter([("scale".to_owned(), 1.into())]);
    let answer = kit.execute(&opened.id, "file.render", scale, Origin::Agent).unwrap().result.unwrap();
    let png = base64::engine::general_purpose::STANDARD.decode(answer["png"].as_str().unwrap()).unwrap();
    let target = repo.join("conformance/expected/basic.png");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, &png).unwrap();
    println!("conformance/expected/basic.png: {} x {}", answer["width"], answer["height"]);
    let _ = std::fs::remove_dir_all(root);
}
