//! A picture copied on one board and pasted on another (case `regressions/issue-picture-paste`).
//! The clipboard payload names a picture by its asset reference (`kition-asset:<sha256>`), never
//! its bytes, and the editor can paste a payload into another document (the system clipboard's
//! `kition-board:` text). The host keeps a workspace's assets once for every board, so the pasted
//! picture names the same asset and shows on the other board; a payload picture whose `image` is
//! not a reference is refused and nothing is pasted. Before, pictures were bytes stored in each
//! board, and a paste on a board without those bytes made a broken picture.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

/// A picture's asset reference, as the host's asset store answers it.
fn picture_value() -> Value {
    json!({ "asset": format!("kition-asset:{}", "5e".repeat(32)), "mime": "image/png", "size": 70, "pixelWidth": 1, "pixelHeight": 1 })
}

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn codes(doc: &BoardDocument) -> Vec<String> {
    doc.check().into_iter().map(|diagnostic| diagnostic.code).collect()
}

fn kinds(doc: &BoardDocument) -> Vec<String> {
    let model = doc.model();
    model.pages().iter().flat_map(|page| model.elements_of(page)).map(|element| element.kind.as_str().to_owned()).collect()
}

/// Board A with a picture and a shape; answers (A, picture id, shape id, the picture's reference).
fn source() -> (BoardDocument, String, String, String) {
    let mut doc = BoardDocument::create("A.kboard", 1920, 1080).unwrap();
    let inserted = run(&mut doc, "image.insert", json!({ "image": picture_value(), "frame": { "x": 0, "y": 0, "width": 40, "height": 40 } }));
    let picture = inserted["id"].as_str().unwrap().to_owned();
    let reference = doc.model().element(&kition_kit::kdm::ObjectId::from_string(&picture)).unwrap().image.as_ref().unwrap().to_json()["asset"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "frame": { "x": 100, "y": 0, "width": 80, "height": 60 }, "text": "Note" }] }),
    );
    (doc, picture, made["ids"][0].as_str().unwrap().to_owned(), reference)
}

#[test]
fn a_picture_pasted_on_another_board_names_the_same_asset() {
    let (mut a, picture, shape, reference) = source();
    let payload = run(&mut a, "edit.copy", json!({ "ids": [picture, shape] }));
    assert_eq!(payload["elements"][0]["image"], picture_value(), "the payload holds the reference, not the bytes: {payload}");
    let mut b = BoardDocument::create("B.kboard", 1920, 1080).unwrap();
    let answer = run(&mut b, "edit.paste", json!({ "payload": payload, "at": [300, 300] }));
    assert_eq!(answer["ids"].as_array().map(Vec::len), Some(2), "the picture and the shape: {answer}");
    assert!(answer.get("skipped").is_none(), "{answer}");
    assert_eq!(kinds(&b), vec!["image".to_owned(), "shape".to_owned()], "{answer}");
    assert_eq!(b.assets(), vec![reference]);
    assert!(!codes(&b).iter().any(|code| code == "board.image-no-asset"), "{:?}", codes(&b));
    // The copies keep their places: the payload's top-left (the picture's) is at `at`.
    let model = b.model();
    let pasted: Vec<_> = model.pages().iter().flat_map(|page| model.elements_of(page)).map(|element| element.position.map(|p| (p.x, p.y))).collect();
    assert_eq!(pasted, vec![Some((300.0, 300.0)), Some((400.0, 300.0))]);
}

#[test]
fn a_payload_picture_that_names_no_asset_is_refused() {
    let (mut a, picture, shape, _) = source();
    let mut payload = run(&mut a, "edit.copy", json!({ "ids": [picture, shape] }));
    // A value written as bytes' hash, not as a reference.
    payload["elements"][0]["image"] = json!({ "hash": "5e".repeat(32), "mime": "image/png", "size": 70 });
    let mut b = BoardDocument::create("B.kboard", 1920, 1080).unwrap();
    let refused = b.execute("edit.paste", json!({ "payload": payload }));
    assert!(refused.as_ref().is_err_and(|error| error.starts_with("invalid-params: a payload picture")), "{refused:?}");
    assert!(kinds(&b).is_empty(), "nothing is pasted");
}

#[test]
fn a_picture_pasted_on_its_own_board_is_pasted() {
    let (mut a, picture, _, reference) = source();
    let payload = run(&mut a, "edit.copy", json!({ "ids": [picture] }));
    let answer = run(&mut a, "edit.paste", json!({ "payload": payload }));
    assert_eq!(answer["ids"].as_array().map(Vec::len), Some(1), "{answer}");
    assert!(answer.get("skipped").is_none(), "{answer}");
    assert_eq!(kinds(&a), vec!["image".to_owned(), "shape".to_owned(), "image".to_owned()]);
    assert_eq!(a.assets(), vec![reference], "both pictures name the one asset");
    assert!(codes(&a).iter().all(|code| code != "board.image-no-asset"), "{:?}", codes(&a));
}
