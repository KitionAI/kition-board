//! `element.add`'s schema states what the engine reads (KHP A5): an element's box is one `frame`
//! `{ x, y, width, height, rotation? }` and a point is `[x, y]`, the one form of each (decisions D2
//! and D12). The one form is accepted by the SDK's parameter check and by the engine; the other
//! spellings are refused, and the engine's refusal names the one form.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::schema::check_params;
use serde_json::{Value, json};

fn create_schema() -> Value {
    let doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    doc.commands().into_iter().find(|command| command.id == "element.add").and_then(|command| command.schema).unwrap()
}

#[test]
fn a_box_is_one_frame_and_a_point_is_a_pair() {
    let schema = create_schema();
    // As an agent writes it: with the page it works in (`page`, which an agent always gives).
    let check = |mut params: Value| {
        params["page"] = json!("page:p");
        check_params(&schema, params.as_object().unwrap())
    };
    let element = json!({ "kind": "shape", "frame": { "x": 300, "y": 200, "width": 240, "height": 120 } });
    check(json!({ "elements": [element.clone()] })).unwrap_or_else(|error| panic!("{element}: {error}"));
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    doc.execute("element.add", json!({ "elements": [element] })).unwrap();

    // The other spellings of a box: refused by the schema and by the engine, naming `frame`.
    for other in [
        json!({ "kind": "shape", "position": [300, 200], "size": [240, 120] }),
        json!({ "kind": "shape", "position": { "x": 300, "y": 200 }, "size": { "width": 240, "height": 120 } }),
    ] {
        assert!(check(json!({ "elements": [other.clone()] })).is_err(), "{other}");
        let error = doc.execute("element.add", json!({ "elements": [other.clone()] })).unwrap_err();
        assert!(error.contains("frame"), "{other}: {error}");
    }
    assert!(check(json!({ "elements": [{ "kind": "shape", "frame": "300,200,240,120" }] })).is_err());
    assert!(check(json!({ "elements": [{ "kind": "shape", "frame": { "x": 300 } }] })).is_err());

    // A point is [x, y]; { x, y } is refused naming [x, y].
    let made: Value = doc.execute("element.add", json!({ "elements": [{ "kind": "stroke", "points": [[0, 0], [10, 10]] }] })).unwrap();
    assert!(made["ids"][0].as_str().is_some_and(kition_kit::kdm::ObjectId::is_minted_form), "{made}");
    let error = doc.execute("element.add", json!({ "elements": [{ "kind": "stroke", "points": [{ "x": 0, "y": 0 }, [10, 10]] }] })).unwrap_err();
    assert!(error.contains("[x, y]"), "{error}");
}
