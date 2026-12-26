//! A copy holds no more than a paste takes (case `regressions/issue-cut-too-many`): a cut deletes
//! what it copied, so a frame with more elements inside it than one paste places is refused at the
//! copy, and the elements stay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

#[test]
fn a_frame_too_full_to_paste_is_not_copied() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let frame = run(&mut doc, "frame.add", json!({ "frame": { "x": 0, "y": 0, "width": 3000, "height": 3000 }, "text": "All" }))["id"].clone();
    let dots: Vec<Value> =
        (0..10_000).map(|n| json!({ "kind": "shape", "frame": { "x": n % 100 * 20, "y": n / 100 * 20, "width": 10, "height": 10 } })).collect();
    let made = run(&mut doc, "element.add", json!({ "elements": dots }))["ids"].clone();
    run(&mut doc, "element.reparent", json!({ "ids": made, "parent": frame }));
    let error = doc.execute("edit.copy", json!({ "ids": [frame] })).unwrap_err();
    assert!(error.contains("board.too-many-objects") && error.contains("10001 elements") && error.contains("at most 10000"), "{error}");
    // One element fewer is copied, and the paste takes what the copy holds.
    run(&mut doc, "edit.delete", json!({ "ids": [made[0]] }));
    let payload = run(&mut doc, "edit.copy", json!({ "ids": [frame] }));
    assert_eq!(payload["elements"].as_array().unwrap().len(), 10_000);
    let mut other = BoardDocument::create("Other.kboard", 1920, 1080).unwrap();
    run(&mut other, "edit.paste", json!({ "payload": payload }));
    assert_eq!(other.model().pages()[0].elements.len(), 10_000, "the frame and all that is inside it");
}
