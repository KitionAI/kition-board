//! `kition-board` opens a board from its KDM state (`model.open`, which `kit.json` lists) with the
//! pictures it shows: what `model.export` answers for an open board, its changes, opens again as
//! the same board, with no file. A picture is a reference to an asset the host keeps
//! (`kition-asset:<sha256>`), so the changes carry it whole and no blobs travel with them: an
//! agent's headless draft (KHP A12) of a board with a picture shows the same picture. Before,
//! pictures were bytes beside the changes, and a draft that did not get them lost the picture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_board_kit::BoardDocument;
use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit::KitDocument;
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use serde_json::{Map, Value, json};

/// A 1x1 PNG's asset reference, as the host's asset store answers it.
fn picture() -> Value {
    json!({ "asset": format!("kition-asset:{}", "7a".repeat(32)), "mime": "image/png", "size": 70, "pixelWidth": 1, "pixelHeight": 1 })
}

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The board as an agent reads it, without what belongs to the editing session.
fn state(kit: &mut Headless<BoardDocument>, id: &str) -> Value {
    let described = kit.describe(id).unwrap();
    json!({ "elements": described.state["elements"], "pages": described.state["pages"].as_array().map(|pages| pages.iter().map(|page| page["elements"].clone()).collect::<Vec<_>>()), "assets": described.state["assets"] })
}

#[test]
fn issue_draft_kdm_state_blobs_a_board_opens_from_its_exported_kdm_state_with_its_pictures() {
    let root = std::env::temp_dir().join(format!("kition-board-kdm-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let mut board = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    board.execute("image.insert", json!({ "image": picture(), "frame": { "x": 0, "y": 0, "width": 320, "height": 240 } })).unwrap();
    std::fs::write(root.join("Plan.kboard"), board.save(None).unwrap()).unwrap();

    let mut kit = Headless::<BoardDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_board_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let file = kit.open(OpenRequest { file: &folder.file("Plan.kboard").unwrap(), read_only: false, create: None }).unwrap().id;
    // The page an agent's element.add names, as the agent reads it.
    let page = kit.describe(&file).unwrap().state["pages"][0]["id"].clone();
    kit.execute(
        &file,
        "element.add",
        params(
            json!({ "page": page, "elements": [{ "kind": "shape", "frame": { "x": 300, "y": 0, "width": 160, "height": 100 }, "text": "Idea" }] }),
        ),
        Origin::Agent,
    )
    .unwrap();
    let before = state(&mut kit, &file);
    assert_eq!(before["assets"], json!([picture()["asset"]]), "{before}");

    let exported = kit.model("model.export", json!({ "documentId": file })).unwrap();
    assert!(exported.get("blobs").is_none(), "the changes carry the picture's reference and no blobs: {exported}");
    let opened = kit
        .model("model.open", json!({ "name": "Plan.kboard", "snapshot": exported["changes"] }))
        .unwrap_or_else(|error| panic!("model.open: {}", error.message));
    let kdm_state = opened["documentId"].as_str().unwrap().to_owned();
    assert_ne!(kdm_state, file);
    assert_eq!(state(&mut kit, &kdm_state), before, "the KDM state is the board, with its picture");

    // A KDM state opened from the changes alone takes later changes through `model.import`, and no blobs.
    let bare = kit
        .model("model.open", json!({ "name": "Plan.kboard", "snapshot": exported["changes"] }))
        .unwrap_or_else(|error| panic!("model.open: {}", error.message));
    let bare = bare["documentId"].as_str().unwrap().to_owned();
    kit.model("model.import", json!({ "documentId": bare, "changes": exported["changes"] }))
        .unwrap_or_else(|error| panic!("model.import: {}", error.message));
    assert_eq!(state(&mut kit, &bare), before);
    let refused = kit.model("model.import", json!({ "documentId": bare, "changes": exported["changes"], "blobs": "Ynl0ZXM=" }));
    assert!(refused.is_err(), "a board's changes carry no blobs");

    // The KDM state takes edits of its own and leaves the file's board alone.
    kit.execute(
        &kdm_state,
        "element.add",
        params(json!({ "page": page, "elements": [{ "kind": "shape", "frame": { "x": 600, "y": 0, "width": 160, "height": 100 } }] })),
        Origin::Agent,
    )
    .unwrap();
    assert_eq!(state(&mut kit, &file), before);
    assert_ne!(state(&mut kit, &kdm_state), before);
    let saved = kit.model("model.save", json!({ "documentId": kdm_state })).unwrap();
    assert!(saved["data"].as_str().is_some_and(|data| !data.is_empty()), "{saved}");
    let _ = std::fs::remove_dir_all(root);
}
