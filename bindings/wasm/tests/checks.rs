//! `board_check` against its catalogue (`agent/checks.json`, KHP 202612 A38): every fixture in
//! `conformance/` makes the check report its code, every code the fixtures make is catalogued, and
//! the catalogue holds the thirteen codes of the design note (5.3) but board.card-target-changed,
//! removed when a card stopped storing its target's KDM docId (document-data-1218 item 7), and
//! board.invalid-value, which kition-sdk reports itself: the kit's own check does not, and the
//! headless tests (`bindings/headless/tests/agent_ready.rs`) see its fixture report it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::Path;

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::Value;

/// The lent root is process-wide: tests that lend files take turns.
static LENDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn repo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn every_fixture_reports_its_code() {
    // board.missing-glyphs is told by the characters the kit's fonts have.
    kition_board_kit::fonts_from_package();
    let catalogue: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(repo().join("agent/checks.json")).unwrap()).unwrap();
    assert_eq!(catalogue.len(), 13);
    assert_eq!(catalogue.iter().filter(|entry| entry["code"] == "board.invalid-value").count(), 1);
    let _lending = LENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let codes: Vec<&str> = catalogue.iter().map(|entry| entry["code"].as_str().unwrap()).collect();
    // A card's target is checked against the lent files: lend a folder holding only the fixtures.
    let lent = std::env::temp_dir().join(format!("kition-board-checks-{}", std::process::id()));
    std::fs::create_dir_all(&lent).unwrap();
    kition_kit::host::set_root(Some(lent.clone()));
    kition_kit::host::set_folder("");
    let mut failures = Vec::new();
    for entry in &catalogue {
        let code = entry["code"].as_str().unwrap();
        assert!(code.starts_with("board.") && ["error", "warning", "info"].contains(&entry["severity"].as_str().unwrap()));
        let Some(fixture) = entry["fixture"].as_str() else { continue };
        let bytes = std::fs::read(repo().join("conformance").join(fixture)).unwrap_or_else(|error| panic!("{fixture}: {error}"));
        // As a conformance run does, the fixture is in the workspace (a card may point at it).
        std::fs::write(lent.join(fixture), &bytes).unwrap();
        let doc = BoardDocument::open(fixture, &bytes).unwrap();
        let found = doc.check();
        if kition_kit::diagnostics::is_invalid_value(code) {
            if found.iter().any(|diagnostic| diagnostic.code == code) {
                failures.push(format!("the kit's own check reports {code}, which is kition-sdk's"));
            }
            continue;
        }
        if !found.iter().any(|diagnostic| diagnostic.code == code && serde_json::to_value(diagnostic.severity).unwrap() == entry["severity"]) {
            failures.push(format!("{fixture} does not report {code}: {found:?}"));
        }
        for diagnostic in &found {
            if !codes.contains(&diagnostic.code.as_str()) {
                failures.push(format!("{fixture} reports {} outside the catalogue", diagnostic.code));
            }
        }
    }
    kition_kit::host::set_root(None);
    let _ = std::fs::remove_dir_all(&lent);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// `basic.kboard`, the board the conformance suite edits, has nothing to report.
#[test]
fn the_conformance_basic_board_is_clean() {
    let bytes = std::fs::read(repo().join("conformance/basic.kboard")).unwrap();
    let doc = BoardDocument::open("basic.kboard", &bytes).unwrap();
    let found: Vec<String> = doc.check().into_iter().map(|diagnostic| diagnostic.code).collect();
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn the_sample_board_is_clean() {
    let bytes = std::fs::read(repo().join("web/public/sample/Sample.kboard")).unwrap();
    let doc = BoardDocument::open("Sample.kboard", &bytes).unwrap();
    let found: Vec<String> = doc.check().into_iter().map(|diagnostic| diagnostic.code).collect();
    assert_eq!(found, Vec::<String>::new());
}

/// What `board.dangling-binding` says to do clears it: attaching the detached end again with
/// `connector.bind` (or leaving the end free on purpose with `to: { point }`, which keeps it free).
#[test]
fn reattaching_a_detached_end_clears_the_dangling_binding() {
    let bytes = std::fs::read(repo().join("conformance/check-dangling-binding.kboard")).unwrap();
    let mut doc = BoardDocument::open("check-dangling-binding.kboard", &bytes).unwrap();
    let found = doc.check();
    let dangling = found.iter().find(|diagnostic| diagnostic.code == "board.dangling-binding").expect("reported after the repair");
    assert!(dangling.fix.is_none(), "what the end should reach is the author's to say");
    assert!(dangling.message.contains("connector.bind {id, end: \"end\", to}"), "{}", dangling.message);
    let connector = dangling.target.object_id.as_ref().unwrap().as_str().unwrap().to_owned();
    let model = doc.model();
    let start = model.element(&kition_kit::kdm::ObjectId::from_string(&connector)).unwrap().start.clone().unwrap().binding.unwrap().target;
    let target = doc.active_page().unwrap().elements.iter().find(|id| id.as_str() != connector && **id != start).unwrap().as_str().to_owned();
    doc.execute("connector.bind", serde_json::json!({ "id": connector, "end": "end", "to": { "element": target } })).unwrap();
    assert!(!doc.check().iter().any(|diagnostic| diagnostic.code == "board.dangling-binding"), "{:?}", doc.check());
}

/// A board card stores no document id of its target (KitLinks LR4, document-data A7: the path
/// decides), and a card on an existing board reports no card-target diagnostic.
#[test]
fn a_card_stores_its_targets_path_alone_and_reports_no_target_diagnostic() {
    let _lending = LENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let lent = std::env::temp_dir().join(format!("kition-board-changed-{}", std::process::id()));
    std::fs::create_dir_all(&lent).unwrap();
    let target = BoardDocument::create("Target.kboard", 1920, 1080).unwrap();
    std::fs::write(lent.join("Target.kboard"), target.save(None).unwrap()).unwrap();
    kition_kit::host::set_root(Some(lent.clone()));
    kition_kit::host::set_folder("");
    let mut doc = BoardDocument::create("Here.kboard", 1920, 1080).unwrap();
    let made =
        doc.execute("card.add", serde_json::json!({ "file": "Target.kboard", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } })).unwrap();
    let card = doc.model().element(&kition_kit::kdm::ObjectId::from_string(made["id"].as_str().unwrap())).unwrap().card.clone().unwrap();
    assert_eq!(card["target"], serde_json::json!({ "path": "Target.kboard" }), "no docId, no fileId from the engine");
    let codes: Vec<String> = doc.check().into_iter().map(|diagnostic| diagnostic.code).collect();
    kition_kit::host::set_root(None);
    let _ = std::fs::remove_dir_all(&lent);
    assert!(!codes.iter().any(|code| code.starts_with("board.card-target")), "{codes:?}");
}
