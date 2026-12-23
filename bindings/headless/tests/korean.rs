//! `kition-board` draws Korean with real glyphs in what it exports (the executable carries the
//! faces the editor serves, Nanum Gothic among them), through the kits' MCP server's tools as an
//! agent calls them. A character no face has draws as the same box as any other, so two Korean
//! words of one length exported the same before.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    let answer = tools::call_as(kits, tool, &input, CallOptions::default(), "agent-korean").await.unwrap_or_else(|| panic!("{tool} is no tool"));
    answer.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
}

/// The PNG `kition-board` exports of a board whose one node is labelled `text`.
async fn exported(kits: &KitManager, dir: &Path, name: &str, text: &str) -> Vec<u8> {
    let (board, picture) = (format!("{name}.kboard"), format!("{name}.png"));
    call(kits, "board_create", json!({ "path": board })).await;
    let inspected = call(kits, "board_inspect", json!({ "path": board })).await;
    let page = &inspected["details"]["pages"][0]["id"];
    let node = json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 240, "height": 100 }, "text": text });
    call(kits, "board_run", json!({ "path": board, "steps": [{ "command": "element.add", "params": { "page": page, "elements": [node] } }] })).await;
    call(kits, "board_export", json!({ "path": board, "to": picture })).await;
    std::fs::read(dir.join(picture)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn korean_exports_with_real_glyphs() {
    let dir = std::env::temp_dir().join(format!("kition-board-korean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(dir).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(dir.clone()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-board"))))]);
    let hangul = exported(&kits, &dir, "Hangul", "한국어").await;
    let again = exported(&kits, &dir, "Again", "한국어").await;
    let other = exported(&kits, &dir, "Other", "나라말").await;
    kits.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
    assert!(hangul == again, "one board exports the same picture twice");
    assert!(hangul != other, "two Korean words draw alike: both are boxes");
}
