//! A bound end on a shape is where the ray through its anchor leaves the shape's outline (design
//! note 1.4), so a command that reads such an end reads the shape's `shapeKind` as it reads its box
//! (`premises.rs` `outline`); a new `shapeKind` refreshes the bound ends' stored points as a new
//! position does, a consequence and not a premise.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

/// Page with shapes `A` (rectangle), `B` (diamond) and `C`, and a text `T`; `A`, `B`, `C` 100 × 100.
fn board(a_shape: &str) -> (BoardDocument, [Value; 4]) {
    let mut doc = BoardDocument::create("Outline.kboard", 1200, 800).unwrap();
    let made = doc
        .execute(
            "element.add",
            json!({"elements":[
                {"kind":"shape","shapeKind":a_shape,"frame":{"x":0,"y":0,"width":100,"height":100},"text":"A"},
                {"kind":"shape","shapeKind":"diamond","frame":{"x":300,"y":200,"width":100,"height":100},"text":"B"},
                {"kind":"shape","frame":{"x":700,"y":0,"width":100,"height":100},"text":"C"},
                {"kind":"text","frame":{"x":700,"y":400},"text":"T"}
            ]}),
        )
        .unwrap();
    let ids = made["ids"].as_array().unwrap();
    (doc, [ids[0].clone(), ids[1].clone(), ids[2].clone(), ids[3].clone()])
}

/// `value` with every element id as an agent names it (`shape:…`): what the guard asks the kit
/// about, and how the premises it answers name the elements.
fn typed(doc: &BoardDocument, value: &Value) -> Value {
    match value {
        Value::String(text) if doc.model().element(&kition_kit::kdm::ObjectId::from_string(text)).is_some() => json!(format!("shape:{text}")),
        Value::Array(items) => Value::Array(items.iter().map(|item| typed(doc, item)).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(key, value)| (key.clone(), typed(doc, value))).collect()),
        other => other.clone(),
    }
}

/// The premises the guard is told for an agent's `command` with `params`.
fn under(doc: &BoardDocument, command: &str, params: &Value) -> kition_kit::Under {
    doc.under(command, &typed(doc, params)).unwrap().expect("an explicit per-call premise")
}

fn held(doc: &BoardDocument, command: &str, params: &Value, id: &Value) -> Vec<String> {
    let under = under(doc, command, params);
    let id = typed(doc, id);
    let mut fields = under.premises.iter().find(|premise| premise.id == id).and_then(|premise| premise.fields.clone()).unwrap_or_default();
    fields.sort();
    fields
}

fn holds(fields: &[String], field: &str) -> bool {
    fields.iter().any(|held| held == field)
}

#[test]
fn a_connectors_route_holds_the_outline_of_the_shapes_it_ends_on() {
    let (mut doc, [a, b, c, t]) = board("rectangle");
    let k = doc.execute("connector.add", json!({"start":{"element":a},"end":{"element":b}})).unwrap()["id"].clone();
    let text = doc.execute("connector.add", json!({"start":{"element":c},"end":{"element":t}})).unwrap()["id"].clone();
    // Aligning the connectors moves them by their bounds, whose ends are on A's, B's and C's
    // outlines and on T's box.
    let params = json!({"ids":[k, text],"horizontal": "left"});
    for (id, name) in [(&a, "A"), (&b, "B"), (&c, "C")] {
        let fields = held(&doc, "arrange.align", &params, id);
        assert!(holds(&fields, "shapeKind") && holds(&fields, "~area"), "{name}: {fields:?}");
    }
    let fields = held(&doc, "arrange.align", &params, &t);
    assert!(!holds(&fields, "shapeKind") && holds(&fields, "~area"), "T ends on its box: {fields:?}");
    // Aligning the shapes themselves reads their boxes, not their outlines.
    let fields = held(&doc, "arrange.align", &json!({"ids":[a, c],"horizontal": "left"}), &a);
    assert!(!holds(&fields, "shapeKind"), "{fields:?}");
}

#[test]
fn an_anchored_end_aims_the_other_end_from_its_outline() {
    // The other end's anchor faces the anchored end's outline point: a diamond's corner anchor
    // is a different point from a rectangle's, so B's anchor follows A's shapeKind.
    let mut ends = Vec::new();
    for shape in ["rectangle", "diamond"] {
        let (mut doc, [a, b, _, _]) = board(shape);
        let params = json!({"start":{"element":a,"anchor":[1,0]},"end":{"element":b}});
        assert!(holds(&held(&doc, "connector.add", &params, &a), "shapeKind"), "{shape}: the anchored end's outline");
        assert!(!holds(&held(&doc, "connector.add", &params, &b), "shapeKind"), "{shape}: B's point is only a cache");
        let k = doc.execute("connector.add", params.clone()).unwrap()["id"].clone();
        // The point connector.add resolved for B's end, as it stored it.
        ends.push(
            doc.model().element(&kition_kit::kdm::ObjectId::from_string(k.as_str().unwrap())).unwrap().end.clone().unwrap().to_json()["point"]
                .clone(),
        );
    }
    assert_ne!(ends[0], ends[1], "B's end follows A's outline");
    // Without anchors each end aims at the other's centre; with both anchored nothing is aimed.
    let (doc, [a, b, _, _]) = board("diamond");
    for params in
        [json!({"start":{"element":a},"end":{"element":b}}), json!({"start":{"element":a,"anchor":[1,0]},"end":{"element":b,"anchor":[0,0.5]}})]
    {
        for id in [&a, &b] {
            assert!(!holds(&held(&doc, "connector.add", &params, id), "shapeKind"), "{params}");
        }
    }
}

#[test]
fn a_new_shape_kind_is_held_like_a_new_position() {
    let (mut doc, [a, b, _, _]) = board("rectangle");
    let k = doc.execute("connector.add", json!({"start":{"element":a},"end":{"element":b}})).unwrap()["id"].clone();
    // A new shapeKind (element.set) and a new position (element.transform's frame).
    for (command, params) in [
        ("element.set", json!({"id":a,"set":{"shapeKind":"ellipse"}})),
        ("element.transform", json!({"ids":[a],"frame":{"x":10,"y":10,"width":100,"height":100}})),
    ] {
        let under = under(&doc, command, &params);
        let k = typed(&doc, &k);
        // The connector's stored ends are refreshed in the same command (a cache, design note
        // 1.4): no premise on it.
        assert!(under.premises.iter().all(|premise| premise.id != k), "{params}: {:?}", under.premises);
    }
    assert_eq!(held(&doc, "element.set", &json!({"id":a,"set":{"shapeKind":"ellipse"}}), &a), ["kind", "locked", "shapeKind"]);
    let before = doc.model().element(&kition_kit::kdm::ObjectId::from_string(k.as_str().unwrap())).unwrap().start.clone().unwrap().point;
    doc.execute("element.set", json!({"id":a,"set":{"shapeKind":"diamond"}})).unwrap();
    let after = doc.model().element(&kition_kit::kdm::ObjectId::from_string(k.as_str().unwrap())).unwrap().start.clone().unwrap().point;
    assert_ne!(before, after, "the stored end moved onto the diamond's outline");
}
