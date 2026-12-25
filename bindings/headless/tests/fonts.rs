//! `kition-board` draws with the fonts the kit brings (KHP A39), wherever it runs: its previews and
//! exports lay text out with the faces its editor gives the engine, with no environment variable
//! naming a font folder. Before, the executable read them only from `KITION_RESOURCES_DIR`, so a kits
//! server that did not set it got previews with no text. They are files the kit's lock lists, beside
//! the executable or in the machine's folder for all kits, and the executable holds none of them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kition-board");

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    let answer = tools::call_as(kits, tool, &input, CallOptions::default(), "agent-fonts").await.unwrap_or_else(|| panic!("{tool} is no tool"));
    answer.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
}

/// The PNG `kition-board` exports of a board whose one node is labelled `text`; a kit's process is
/// started with an empty environment.
async fn exported(kits: &KitManager, dir: &Path, text: &str) -> Vec<u8> {
    let (board, picture) = (format!("{text}.kboard"), format!("{text}.png"));
    call(kits, "board_create", json!({ "path": board })).await;
    let page = call(kits, "board_inspect", json!({ "path": board })).await["details"]["pages"][0]["id"].clone();
    let node = json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 240, "height": 100 }, "text": text });
    call(kits, "board_run", json!({ "path": board, "steps": [{ "command": "element.add", "params": { "page": page, "elements": [node] } }] })).await;
    call(kits, "board_export", json!({ "path": board, "to": picture })).await;
    std::fs::read(dir.join(picture)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn issue_headless_shipped_fonts_the_executable_has_its_fonts_without_an_environment_variable() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(root.clone()), vec![(kit, Some(PathBuf::from(PROGRAM)))]);
    let (hello, plans) = (exported(&kits, &root, "Hello").await, exported(&kits, &root, "Plans").await);
    kits.shutdown().await;
    assert!(hello != plans, "two words draw alike: neither has glyphs");
}

#[test]
fn the_executable_holds_no_font() {
    let program = std::fs::read(PROGRAM).unwrap();
    let files = kition_resources::RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    for path in files.paths() {
        let font = files.read(path).unwrap();
        // A stretch from its middle, where outlines are: no other file has the same.
        let part = &font[font.len() / 2..font.len() / 2 + 64];
        assert!(!program.windows(part.len()).any(|window| window == part), "{path} is compiled in");
    }
}
