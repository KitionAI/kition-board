//! Per-call field and geometry premises, read against engine implementations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::json;

#[test]
fn property_and_delta_premises_hold_only_the_facts_the_command_uses() {
    let mut doc = BoardDocument::create("Premises.kboard", 800, 600).unwrap();
    let made =
        doc.execute("element.add", json!({"elements":[{"kind":"shape","frame":{"x":0,"y":0,"width":160,"height":100}}]})).unwrap()["ids"][0].clone();
    // As the guard asks the kit about an agent's step: the element named `shape:…`.
    let id = json!(format!("shape:{}", made.as_str().unwrap()));
    for (command, params, expected) in [
        ("element.style", json!({"ids":[id],"style":{"fillColor": { "preset": "blue" }}}), vec!["fillColor", "kind", "locked"]),
        ("element.setText", json!({"id":id,"text":"New"}), vec!["kind", "locked", "text"]),
        ("element.transform", json!({"ids":[id],"rotateBy":45}), vec!["kind", "locked", "rotation"]),
        ("element.transform", json!({"ids":[id],"dx":10,"dy":0}), vec!["kind", "locked", "position"]),
    ] {
        let under = doc.under(command, &params).unwrap().expect("an explicit per-call premise");
        let held = under.premises.iter().find(|premise| premise.id == id).unwrap();
        let mut fields = held.fields.clone().unwrap();
        fields.sort();
        assert_eq!(fields, expected, "{command} {params}");
        // A lone element's move does not read its container.
        let positions = if params.get("dx").is_some() { vec!["position".to_owned()] } else { vec![] };
        assert_eq!(held.positions, Some(positions), "{command} {params}: list index is not a dependency");
    }
}

#[test]
fn parent_moves_hold_children_and_connector_binding_holds_the_other_target() {
    let mut doc = BoardDocument::create("Dependencies.kboard", 800, 600).unwrap();
    let made = doc
        .execute(
            "element.add",
            json!({"elements":[
                {"kind":"shape","frame":{"x":10,"y":10,"width":160,"height":100}}, {"kind":"shape","frame":{"x":400,"y":10,"width":160,"height":100}}
            ]}),
        )
        .unwrap();
    let (a, b) = (made["ids"][0].clone(), made["ids"][1].clone());
    let frame = doc.execute("frame.add", json!({"frame": { "x": 0, "y": 0, "width": 300, "height": 300 },"children":[a]})).unwrap()["id"].clone();
    let connector = doc.execute("connector.add", json!({"start":{"element":a},"end":{"element":b}})).unwrap()["id"].clone();
    // As the guard asks the kit about an agent's step: the elements named `shape:…`.
    let shape = |id: &serde_json::Value| json!(format!("shape:{}", id.as_str().unwrap()));
    let (a, b, frame, connector) = (shape(&a), shape(&b), shape(&frame), shape(&connector));
    let under = doc.under("element.transform", &json!({"ids":[frame],"dx":20,"dy":0})).unwrap().unwrap();
    assert!(under.premises.iter().any(|premise| premise.id == a && premise.fields.as_ref().unwrap().iter().any(|field| field == "position")));
    let under = doc.under("connector.bind", &json!({"id":connector,"end":"start","to":{"element":a}})).unwrap().unwrap();
    assert!(under.premises.iter().any(|premise| premise.id == b && premise.fields.as_ref().unwrap().iter().any(|field| field == "~area")));
}
