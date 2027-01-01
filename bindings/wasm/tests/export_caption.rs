//! A page's export holds everything drawn on it (case `regressions/issue-export-caption`): a card's
//! caption stands below the card's box, and one of several lines goes past the margin around the
//! page's elements, as a shape's long label does. A frame's export stays the frame's box.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

/// A board with one 320 × 200 card over `caption`.
fn board(caption: &str) -> BoardDocument {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let frame = json!({ "x": 0, "y": 0, "width": 320, "height": 200 });
    run(&mut doc, "card.add", json!({ "url": "https://example.com/plan", "frame": frame, "text": caption }));
    doc
}

fn size(doc: &mut BoardDocument, params: Value) -> (f64, f64) {
    let answer = run(doc, "file.export", params);
    (answer["width"].as_f64().unwrap(), answer["height"].as_f64().unwrap())
}

/// A caption's line, in board units, and the gap above the first.
const LINE: f64 = 16.25;
const GAP: f64 = 6.0;

#[test]
fn a_page_is_exported_with_a_caption_of_several_lines() {
    let mut one = board("One line");
    assert_eq!(size(&mut one, json!({ "format": "svg" })), (400.0, 280.0), "one line fits in the margin");
    let mut doc = board("First\nSecond\nThird\nFourth");
    let bottom = 200.0 + GAP + 4.0 * LINE;
    for params in [json!({ "format": "svg" }), json!({ "format": "png", "scale": 1 }), json!({ "format": "pdf" })] {
        let (width, height) = size(&mut doc, params.clone());
        assert_eq!(width, 400.0, "{params}");
        assert!(height >= 40.0 + bottom, "{params}: {height} high, and the caption ends at {bottom}");
        assert!(height < 40.0 + bottom + 40.0, "{params}: {height} high");
    }
    let printed = run(&mut doc, "file.print", json!({}));
    assert!(printed["height"].as_f64().unwrap() >= 40.0 + bottom, "{}", printed["height"]);
}

/// A label too long for its shape goes past the shape's box, and turns with it.
#[test]
fn a_turned_shape_is_exported_with_its_label() {
    let label = ["Line"; 14].join("\n");
    let page = |rotation: f64| {
        let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
        let shape = json!({
            "kind": "shape",
            "frame": { "x": 0, "y": 0, "width": 100, "height": 40, "rotation": rotation },
            "text": label,
        });
        run(&mut doc, "element.add", json!({ "elements": [shape] }));
        size(&mut doc, json!({ "format": "svg" }))
    };
    let (width, height) = page(0.0);
    assert!(height > 120.0, "the label goes past the margin: {height}");
    let turned = page(90.0);
    assert!((turned.0 - height).abs() < 0.01 && (turned.1 - width).abs() < 0.01, "{turned:?} is ({height}, {width})");
}

#[test]
fn a_frame_is_exported_as_its_box() {
    let mut doc = board("First\nSecond\nThird\nFourth");
    let frame = run(&mut doc, "frame.add", json!({ "frame": { "x": -20, "y": -20, "width": 360, "height": 240 }, "text": "Plan" }));
    assert_eq!(size(&mut doc, json!({ "format": "svg", "frame": frame["id"] })), (360.0, 240.0));
}

/// A branch hidden by folding must not leave blank space or make an otherwise small PNG too large.
#[test]
fn a_folded_mind_map_exports_only_what_is_visible() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let made = run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mindNode", "frame": { "x": 0, "y": 0, "width": 160, "height": 60 }, "text": "Plan", "mindMapDirection": "right" }] }),
    );
    let child = run(&mut doc, "mindmap.addChild", json!({ "id": made["ids"][0], "text": "Goals" }))["id"].clone();
    let visible = size(&mut doc, json!({ "format": "svg" }));
    let leaf = run(&mut doc, "mindmap.addChild", json!({ "id": child, "text": "Q4" }))["id"].clone();
    run(&mut doc, "element.transform", json!({ "ids": [leaf], "dx": 10000 }));
    let expanded = size(&mut doc, json!({ "format": "svg" }));
    assert!(expanded.0 > 10000.0);
    run(&mut doc, "mindmap.collapse", json!({ "id": child, "collapsed": true }));
    let mut saved = BoardDocument::open("Plan.kboard", &doc.save(None).unwrap()).unwrap();
    for format in ["svg", "pdf"] {
        assert_eq!(size(&mut saved, json!({ "format": format })), visible, "{format}");
    }
    assert_eq!(size(&mut saved, json!({ "format": "png" })), (2.0 * visible.0, 2.0 * visible.1));
    let printed = run(&mut saved, "file.print", json!({}));
    assert_eq!(printed["width"].as_f64(), Some(visible.0));
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(size(&mut doc, json!({ "format": "svg" })), expanded);
}

/// A transparent element is still on the page. It is not a descendant hidden by a collapsed branch.
#[test]
fn a_transparent_shape_keeps_its_place_in_the_export() {
    let mut doc = BoardDocument::create("Shape.kboard", 1920, 1080).unwrap();
    let shape = json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 60 } });
    let ids = run(&mut doc, "element.add", json!({ "elements": [shape] }))["ids"].clone();
    let original = size(&mut doc, json!({ "format": "svg" }));
    run(&mut doc, "element.style", json!({ "ids": ids, "style": { "opacity": 0 } }));
    assert_eq!(size(&mut doc, json!({ "format": "svg" })), original);
}
