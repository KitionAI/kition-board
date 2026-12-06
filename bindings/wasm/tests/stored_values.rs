//! What a board stores follows the stored-value rules (kition-sdk `KitModel` M28, M30): in the
//! `content.json` of a board holding every element kind (shapes, a text, a stroke, a connector
//! with bends and a label, a picture, cards, a frame, a group, a mind map, a comment thread), no
//! value at any depth is `null` (a member that is not set is left out), no member name is
//! snake_case, and a picture names its bytes by the shared asset reference
//! `{"asset":"kition-asset:<sha256>","mime",…}` with only the board's pixel size beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kboard as kboard;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::asset::is_asset_ref_value;
use serde_json::{Value, json};

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn created(value: &Value) -> Vec<String> {
    value["created"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect()
}

/// A board with every element kind the schema has, and a comment thread.
fn every_kind() -> BoardDocument {
    let mut doc = BoardDocument::create("Every kind.kboard", 1920, 1080).unwrap();
    let made = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [
            { "kind": "shape", "position": [0, 0], "size": [160, 80], "text": "Start", "shapeType": "ellipse" },
            { "kind": "shape", "position": [400, 0], "size": [160, 80], "text": "End" },
            { "kind": "text", "position": [0, 200], "text": "A note" },
        ] }),
    ));
    let (start, end) = (made[0].clone(), made[1].clone());
    run(&mut doc, "text.mark", json!({ "id": start, "range": [0, 5], "mark": "bold" }));
    run(&mut doc, "text.mark", json!({ "id": made[2], "range": [0, 1], "mark": "link", "value": { "href": "https://kition.ai" } }));
    run(&mut doc, "stroke.add", json!({ "points": [[0, 300], [40, 340], [80, 300]], "style": { "strokeColor": "blue" } }));
    let connector = created(&run(&mut doc, "connector.add", json!({ "from": { "element": start }, "to": { "element": end } }))).remove(0);
    run(&mut doc, "connector.setWaypoints", json!({ "id": connector, "waypoints": [[280, 120]] }));
    run(&mut doc, "connector.setLabel", json!({ "id": connector, "text": "next", "position": 0.25 }));
    let free = created(&run(&mut doc, "connector.add", json!({ "from": { "point": [0, 500] }, "to": { "point": [200, 500] } }))).remove(0);
    run(&mut doc, "element.lock", json!({ "ids": [free], "locked": true }));
    let image = json!({ "asset": format!("kition-asset:{}", "ab".repeat(32)), "mime": "image/png", "size": 70, "name": "chart.png", "width": 4, "height": 2 });
    run(&mut doc, "image.insert", json!({ "image": image, "position": [600, 0], "alt": "A chart" }));
    run(
        &mut doc,
        "image.insert",
        json!({ "image": { "asset": format!("kition-asset:{}", "cd".repeat(32)), "mime": "image/gif", "size": 14 }, "position": [600, 300] }),
    );
    run(&mut doc, "card.add", json!({ "file": "notes/Plan.md", "position": [900, 0], "caption": "The plan" }));
    run(&mut doc, "card.add", json!({ "url": "https://kition.ai", "title": "Kition", "position": [900, 300] }));
    let grouped = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "position": [0, 700], "size": [80, 80] }, { "kind": "shape", "position": [100, 700], "size": [80, 80] }] }),
    ));
    run(&mut doc, "arrange.group", json!({ "ids": grouped }));
    run(&mut doc, "frame.add", json!({ "box": [-40, -40, 700, 420], "title": "Flow" }));
    let root = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mind-node", "position": [0, 1000], "size": [160, 60], "text": "Plan", "mindMapDirection": "right" }] }),
    ))
    .remove(0);
    let goals = run(&mut doc, "mindmap.addChild", json!({ "node": root, "text": "Goals" }))["node"].as_str().unwrap().to_owned();
    run(&mut doc, "mindmap.addChild", json!({ "node": goals, "text": "Q4" }));
    run(&mut doc, "mindmap.collapse", json!({ "node": goals, "collapsed": true }));
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [start], "point": [10, 0] }, "body": "Check this" }));
    doc
}

/// Every place below `value` that breaks M28 (a `null`, a snake_case member name), by path.
fn breaks(value: &Value, path: &str, out: &mut Vec<String>) {
    match value {
        Value::Null => out.push(format!("{path}: null")),
        Value::Array(items) => items.iter().enumerate().for_each(|(index, item)| breaks(item, &format!("{path}[{index}]"), out)),
        Value::Object(members) => {
            for (key, member) in members {
                if key.contains('_') {
                    out.push(format!("{path}.{key}: a snake_case member name"));
                }
                breaks(member, &format!("{path}.{key}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn a_board_of_every_kind_stores_no_null_no_snake_case_and_shared_asset_references() {
    let doc = every_kind();
    let content = kboard::read(&doc.save(None).unwrap()).unwrap().content;
    let content: Value = serde_json::from_slice(&content).unwrap();
    let objects = content["objects"].as_object().unwrap();
    let mut kinds: Vec<&str> = objects.values().filter_map(|object| object["kind"].as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds, ["card", "connector", "frame", "group", "image", "shape", "stroke", "text"], "every element kind");
    assert!(objects.values().any(|object| object["$type"] == "CommentThread"), "a comment thread");
    assert!(objects.values().any(|object| object.get("mindMapCollapsed").is_some()), "a mind map");

    let mut found = Vec::new();
    breaks(&content, "content", &mut found);
    assert!(found.is_empty(), "{found:#?}");

    let pictures: Vec<&Value> = objects.values().filter(|object| object["kind"] == "image").map(|object| &object["image"]).collect();
    assert_eq!(pictures.len(), 2);
    for picture in pictures {
        assert!(is_asset_ref_value(picture), "a shared asset reference: {picture}");
        let members = picture.as_object().unwrap();
        assert!(
            members.keys().all(|key| matches!(key.as_str(), "asset" | "mime" | "name" | "size" | "width" | "height")),
            "only the reference and the pixel size: {picture}"
        );
    }
    let named = objects.values().find(|object| object["image"]["name"] == "chart.png").unwrap();
    assert_eq!(
        named["image"],
        json!({ "asset": format!("kition-asset:{}", "ab".repeat(32)), "mime": "image/png", "name": "chart.png", "size": 70, "width": 4, "height": 2 })
    );
}
