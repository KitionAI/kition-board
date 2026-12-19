//! What a board stores follows the stored-value rules (kition-sdk `KitModel` M28, M30): in the
//! `content.json` of a board holding every element kind (shapes, a text, a stroke, a connector
//! with bends and a label, a picture, cards, a frame, a group, a mind map, a comment thread), no
//! value at any depth is `null` (a member that is not set is left out), no member name is
//! snake_case, and a picture names its bytes by the shared asset reference
//! `{"asset":"kition-asset:<sha256>","mime",…}` with only the board's pixel size beside it.
//! Every word a field stores (M28 b) is lower camelCase: the model's word lists and the command
//! schemas' `enum`s, and a board storing every word of every list (every shape, shape style,
//! arrowhead and connector role among them). A shape, a connector and a mind-map branch are
//! written out as they are in the file. The schema describes every value the board stores, and a
//! board using every feature and every committed `.kboard` conform to it (`KitModel` M31).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kboard as kboard;
use kition_board_kdm::Kind;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::asset::is_asset_ref_value;
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn created(value: &Value) -> Vec<String> {
    value
        .get("id")
        .map(|id| vec![id.as_str().unwrap().to_owned()])
        .unwrap_or_else(|| value["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect())
}

/// A board with every element kind the schema has, and a comment thread.
fn every_kind() -> BoardDocument {
    let mut doc = BoardDocument::create("Every kind.kboard", 1920, 1080).unwrap();
    let made = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [
            { "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 80 }, "text": "Start", "shapeKind": "ellipse" },
            { "kind": "shape", "frame": { "x": 400, "y": 0, "width": 160, "height": 80 }, "text": "End" },
            { "kind": "text", "frame": { "x": 0, "y": 200 }, "text": "A note" },
        ] }),
    ));
    let (start, end) = (made[0].clone(), made[1].clone());
    run(&mut doc, "text.mark", json!({ "id": start, "range": { "start": 0, "end": 5 }, "mark": "bold" }));
    run(&mut doc, "text.mark", json!({ "id": made[2], "range": { "start": 0, "end": 1 }, "mark": "link", "value": { "href": "https://kition.ai" } }));
    run(&mut doc, "stroke.add", json!({ "points": [[0, 300], [40, 340], [80, 300]], "style": { "strokeColor": { "preset": "blue" } } }));
    let connector = created(&run(&mut doc, "connector.add", json!({ "start": { "element": start }, "end": { "element": end } }))).remove(0);
    run(&mut doc, "connector.setWaypoints", json!({ "id": connector, "waypoints": [[280, 120]] }));
    run(&mut doc, "connector.setLabel", json!({ "id": connector, "text": "next", "labelPosition": 0.25 }));
    let free = created(&run(&mut doc, "connector.add", json!({ "start": { "point": [0, 500] }, "end": { "point": [200, 500] } }))).remove(0);
    run(&mut doc, "element.lock", json!({ "ids": [free], "locked": true }));
    let image = json!({ "asset": format!("kition-asset:{}", "ab".repeat(32)), "mime": "image/png", "size": 70, "name": "chart.png", "pixelWidth": 4, "pixelHeight": 2 });
    run(&mut doc, "image.insert", json!({ "image": image, "frame": { "x": 600, "y": 0, "width": 320, "height": 240 }, "altText": "A chart" }));
    run(
        &mut doc,
        "image.insert",
        json!({ "image": { "asset": format!("kition-asset:{}", "cd".repeat(32)), "mime": "image/gif", "size": 14 }, "frame": { "x": 600, "y": 300, "width": 320, "height": 240 } }),
    );
    run(&mut doc, "card.add", json!({ "file": "notes/Plan.md", "frame": { "x": 900, "y": 0, "width": 320, "height": 200 }, "text": "The plan" }));
    run(&mut doc, "card.add", json!({ "url": "https://kition.ai", "title": "Kition", "frame": { "x": 900, "y": 300, "width": 320, "height": 200 } }));
    let grouped = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 700, "width": 80, "height": 80 } }, { "kind": "shape", "frame": { "x": 100, "y": 700, "width": 80, "height": 80 } }] }),
    ));
    run(&mut doc, "arrange.group", json!({ "ids": grouped }));
    run(&mut doc, "frame.add", json!({ "frame": { "x": -40, "y": -40, "width": 740, "height": 460 }, "text": "Flow" }));
    let root = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mindNode", "frame": { "x": 0, "y": 1000, "width": 160, "height": 60 }, "text": "Plan", "mindMapDirection": "right" }] }),
    ))
    .remove(0);
    let goals = run(&mut doc, "mindmap.addChild", json!({ "id": root, "text": "Goals" }))["id"].as_str().unwrap().to_owned();
    run(&mut doc, "mindmap.addChild", json!({ "id": goals, "text": "Q4" }));
    run(&mut doc, "mindmap.collapse", json!({ "id": goals, "collapsed": true }));
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [start], "point": { "x": 10, "y": 0 } }, "body": "Check this" }));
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
            members.keys().all(|key| matches!(key.as_str(), "asset" | "mime" | "name" | "size" | "pixelWidth" | "pixelHeight")),
            "only the reference and the pixel size: {picture}"
        );
    }
    let named = objects.values().find(|object| object["image"]["name"] == "chart.png").unwrap();
    assert_eq!(
        named["image"],
        json!({ "asset": format!("kition-asset:{}", "ab".repeat(32)), "mime": "image/png", "name": "chart.png", "size": 70, "pixelWidth": 4, "pixelHeight": 2 })
    );
}

/// Each field whose value is one of a fixed set of words, with the words the model accepts for it
/// (the lists `fields::check` and the command schemas take them from).
fn word_fields() -> Vec<(&'static str, Vec<&'static str>)> {
    use kition_board_model::fields::{
        ARROWHEADS, BRANCH_AXES, BRANCH_SIDES, CONNECTOR_KINDS, CONNECTOR_ROLES, DASH_STYLES, FILL_STYLES, FONT_FAMILIES, MIND_MAP_DIRECTIONS,
        SHAPE_KINDS, SHAPE_STYLES, STROKE_SIZES, TEXT_ALIGNS, TEXT_FORMATS,
    };
    vec![
        ("kind", Kind::ALL.iter().map(|kind| kind.as_str()).collect()),
        ("shapeKind", SHAPE_KINDS.to_vec()),
        ("shapeStyle", SHAPE_STYLES.to_vec()),
        ("fillStyle", FILL_STYLES.to_vec()),
        ("dashStyle", DASH_STYLES.to_vec()),
        ("strokeSize", STROKE_SIZES.to_vec()),
        ("fontFamily", FONT_FAMILIES.to_vec()),
        ("align", TEXT_ALIGNS.to_vec()),
        ("textFormat", TEXT_FORMATS.to_vec()),
        ("connectorKind", CONNECTOR_KINDS.to_vec()),
        ("startArrowhead", ARROWHEADS.to_vec()),
        ("endArrowhead", ARROWHEADS.to_vec()),
        ("connectorRole", CONNECTOR_ROLES.to_vec()),
        ("mindMapBranchAxis", BRANCH_AXES.to_vec()),
        ("mindMapBranchSide", BRANCH_SIDES.to_vec()),
        ("mindMapDirection", MIND_MAP_DIRECTIONS.to_vec()),
    ]
}

/// A lower camelCase word (M28 b): no `-`, no `_`, no capital first letter.
fn lower_camel(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// A board holding every word of every word field: a shape for each word a shape takes, a free
/// connector for each word a connector takes, a mind map (its branch is `mindMapBranch`) and a card
/// of each kind.
fn every_word() -> BoardDocument {
    let mut doc = BoardDocument::create("Every word.kboard", 1920, 1080).unwrap();
    let mut y = 0;
    for (field, words) in word_fields() {
        if field == "kind" {
            continue;
        }
        for (index, word) in words.into_iter().enumerate() {
            let x = i64::try_from(index).unwrap() * 200;
            if kition_board_model::fields::uses(Kind::Shape, field) {
                run(
                    &mut doc,
                    "element.add",
                    json!({ "elements": [{ "kind": "shape", "frame": { "x": x, "y": y, "width": 160, "height": 80 }, field: word }] }),
                );
            } else {
                let connector =
                    created(&run(&mut doc, "connector.add", json!({ "start": { "point": [x, y] }, "end": { "point": [x + 160, y + 80] } })))
                        .remove(0);
                if kition_board_model::fields::STYLE_FIELDS.contains(&field) {
                    run(&mut doc, "element.style", json!({ "ids": [connector], "style": { field: word } }));
                } else {
                    // A mind map's branch members, which only mindmap.* write: stored as they are.
                    let id = kition_kit::kdm::ObjectId::from_string(&connector);
                    doc.session_mut().record(&kition_kit::kdm::Origin::system("fixture"), |tx| Ok(tx.set(&id, field, json!(word))?)).unwrap();
                }
            }
        }
        y += 200;
    }
    let root = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mindNode", "frame": { "x": 0, "y": y, "width": 160, "height": 60 }, "text": "Plan", "mindMapDirection": "both" }] }),
    ))
    .remove(0);
    run(&mut doc, "mindmap.addChild", json!({ "id": root, "text": "Goals" }));
    run(&mut doc, "mindmap.addChild", json!({ "id": root, "text": "Risks" }));
    for (index, file) in ["notes/Plan.md", "Budget.ktable", "Flow.kboard", "Report.pdf"].into_iter().enumerate() {
        let x = i64::try_from(index).unwrap() * 400;
        run(&mut doc, "card.add", json!({ "file": file, "frame": { "x": x, "y": y + 400, "width": 320, "height": 200 } }));
    }
    run(
        &mut doc,
        "card.add",
        json!({ "url": "https://kition.ai", "title": "Kition", "frame": { "x": 1600, "y": y + 400, "width": 320, "height": 200 } }),
    );
    doc
}

#[test]
fn every_word_the_model_takes_is_lower_camel_case() {
    for (field, words) in word_fields() {
        for word in words {
            assert!(lower_camel(word), "`{field}` takes `{word}`, which is not lower camelCase");
        }
    }
    // The command schemas (parameters and answers) name the same words; a picture's `mime` is a
    // media type, not a word.
    fn enums(value: &Value, path: &str, out: &mut Vec<String>) {
        match value {
            Value::Object(members) => {
                for (key, member) in members {
                    if key == "enum" && !path.ends_with(".mime") {
                        for word in member.as_array().unwrap() {
                            let word = word.as_str().unwrap();
                            if !lower_camel(word) {
                                out.push(format!("{path}: `{word}`"));
                            }
                        }
                    } else {
                        enums(member, &format!("{path}.{key}"), out);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|item| enums(item, path, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for spec in kition_board_model::spec::COMMANDS {
        for (side, schema) in [("params", kition_board_model::spec::schema(spec.id)), ("answer", kition_board_model::spec::output(spec.id))] {
            if let Some(schema) = schema {
                enums(&schema, &format!("{} {side}", spec.id), &mut found);
            }
        }
    }
    assert!(found.is_empty(), "words in command schemas that are not lower camelCase: {found:#?}");
}

/// The words of `content`'s elements, by field, and every place a word field holds anything but a
/// lower camelCase word its list has (`card.kind` included).
fn stored_words(content: &Value) -> (Vec<(&'static str, Vec<String>)>, Vec<String>) {
    let elements: Vec<&Value> = content["objects"].as_object().unwrap().values().filter(|object| object["$type"] == "Element").collect();
    let mut found = Vec::new();
    let mut stored = Vec::new();
    for (field, words) in word_fields() {
        let mut held = Vec::new();
        for element in &elements {
            let Some(value) = element.get(field) else { continue };
            match value.as_str() {
                Some(word) if lower_camel(word) && words.contains(&word) => held.push(word.to_owned()),
                _ => found.push(format!("`{field}` stores {value}")),
            }
        }
        stored.push((field, held));
    }
    let mut card_kinds = Vec::new();
    for element in &elements {
        let Some(kind) = element.get("card").map(|card| &card["kind"]) else { continue };
        match kind.as_str() {
            Some(word) if lower_camel(word) => card_kinds.push(word.to_owned()),
            _ => found.push(format!("`card.kind` stores {kind}")),
        }
    }
    stored.push(("card.kind", card_kinds));
    (stored, found)
}

#[test]
fn a_board_of_every_word_stores_each_as_lower_camel_case() {
    let content = kboard::read(&every_word().save(None).unwrap()).unwrap().content;
    let content: Value = serde_json::from_slice(&content).unwrap();
    let (stored, found) = stored_words(&content);
    assert!(found.is_empty(), "{found:#?}");
    // Every word of every list but `kind`'s, whose every value the board of every kind holds.
    for (field, words) in word_fields().into_iter().filter(|(field, _)| *field != "kind") {
        let held = &stored.iter().find(|(name, _)| *name == field).unwrap().1;
        for word in words {
            assert!(held.iter().any(|held| held == word), "the board stores `{field}: {word}`");
        }
    }
    let mut card_kinds = stored.iter().find(|(name, _)| *name == "card.kind").unwrap().1.clone();
    card_kinds.sort_unstable();
    assert_eq!(card_kinds, ["board", "file", "link", "note", "table"], "a card of each kind");

    let content = kboard::read(&every_kind().save(None).unwrap()).unwrap().content;
    let (_, found) = stored_words(&serde_json::from_slice(&content).unwrap());
    assert!(found.is_empty(), "the board of every kind: {found:#?}");
}

/// The stored object of `id` in `content`.
fn object<'a>(content: &'a Value, id: &str) -> &'a Value {
    &content["objects"][id]
}

#[test]
fn a_shape_a_connector_and_a_mind_map_branch_as_they_are_in_the_file() {
    let mut doc = BoardDocument::create("Three.kboard", 1920, 1080).unwrap();
    let shape = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 200, "width": 160, "height": 80 }, "text": "Store", "shapeKind": "storedData", "shapeStyle": "flowNode" }] }),
    ))
    .remove(0);
    let connector = created(&run(
        &mut doc,
        "connector.add",
        json!({ "start": { "point": [0, 400] }, "end": { "point": [200, 400] }, "style": { "connectorKind": "elbow", "startArrowhead": "diamondOpen", "endArrowhead": "triangleOpen" } }),
    ))
    .remove(0);
    let root = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mindNode", "frame": { "x": 0, "y": 0, "width": 160, "height": 60 }, "text": "Plan", "mindMapDirection": "right" }] }),
    ))
    .remove(0);
    let added = run(&mut doc, "mindmap.addChild", json!({ "id": root, "text": "Goals" }));
    // The answer is the new node; its branch is the connector bound to it.
    let node = added["id"].as_str().unwrap().to_owned();
    let branch = doc
        .model()
        .elements_of(&doc.model().pages()[0])
        .find(|element| element.end.as_ref().and_then(|end| end.binding.as_ref()).is_some_and(|binding| binding.target.as_str() == node))
        .unwrap()
        .id
        .as_str()
        .to_owned();

    let content = kboard::read(&doc.save(None).unwrap()).unwrap().content;
    let content: Value = serde_json::from_slice(&content).unwrap();
    assert_eq!(
        *object(&content, &shape),
        json!({
            "$type": "Element", "kind": "shape", "position": { "x": 0, "y": 200 }, "size": { "width": 160, "height": 80 },
            "shapeStyle": "flowNode", "shapeKind": "storedData", "text": "Store",
        })
    );
    assert_eq!(
        *object(&content, &connector),
        json!({
            "$type": "Element", "kind": "connector", "start": { "point": [0, 400] }, "end": { "point": [200, 400] },
            "connectorKind": "elbow", "startArrowhead": "diamondOpen", "endArrowhead": "triangleOpen",
        })
    );
    // The map grows right: the child's centre is 250 units right of the root's, at its height.
    assert_eq!(
        *object(&content, &node),
        json!({
            "$type": "Element", "kind": "shape", "shapeStyle": "mindNode", "shapeKind": "rectangle",
            "position": { "x": 259, "y": 2 }, "size": { "width": 142, "height": 56 }, "text": "Goals",
            "dashStyle": "solid", "fillColor": { "preset": "white" }, "fillStyle": "solid", "strokeColor": { "preset": "purple" }, "strokeSize": "small",
        })
    );
    assert_eq!(
        *object(&content, &branch),
        json!({
            "$type": "Element", "kind": "connector",
            "start": { "point": [160, 30], "binding": { "target": root, "anchor": [1, 0.5] } },
            "end": { "point": [259, 30], "binding": { "target": node, "anchor": [0, 0.5] } },
            "connectorRole": "mindMapBranch", "connectorKind": "curved", "mindMapBranchAxis": "horizontal", "endArrowhead": "none",
            "strokeColor": { "preset": "purple" }, "strokeSize": "small",
        })
    );
}

/// The values the schema leaves undescribed: a comment thread's `anchor`, which keeps the reserved
/// definition `kition_kdm::comment::COMMENT_THREAD_TYPE_JSON` gives it (`{"kind": "json"}`), not
/// yet `kdm.CommentAnchor`.
const UNDESCRIBED: &[&str] = &["CommentThread.anchor"];

/// What the conformance check reports of `kdm_state` (`KitModel` M31), and whether it is clean: the
/// schema describes every value but [`UNDESCRIBED`], every type it names resolves, and the content
/// holds what it describes.
fn conforms(kdm_state: &kition_kit::kdm::KdmState) -> (bool, kition_kit::kdm::conformance::Conformance) {
    let report = kition_kit::kdm::testing::conformance(kdm_state).unwrap_or_else(|error| panic!("conformance: {error}"));
    let clean = report.undescribed == UNDESCRIBED && report.unresolved.is_empty() && report.violations.is_empty();
    (clean, report)
}

/// The KDM state a `.kboard`'s bytes open as.
fn opened(bytes: &[u8]) -> kition_kit::kdm::KdmState {
    kition_board_kdm::file::open_file(bytes, kition_kit::kdm::ActorId::random()).unwrap_or_else(|error| panic!("open: {error}")).kdm_state
}

/// [`every_kind`] with the values it leaves out: an italic mark, a card that names a place in its
/// target, a turned shape with an authoring key and sources, a reply and a resolved thread.
fn every_feature() -> BoardDocument {
    let mut doc = every_kind();
    let made = created(&run(
        &mut doc,
        "element.add",
        json!({ "elements": [{
            "kind": "shape", "frame": { "x": 0, "y": 1400, "width": 160, "height": 80, "rotation": 30 }, "text": "Turned", "key": "turned",
            "sourceRefIds": ["source-1", "source-2"], "roundness": 12, "opacity": 0.5, "fontSize": 24, "fontFamily": "serif",
        }] }),
    ));
    run(&mut doc, "text.mark", json!({ "id": made[0], "range": { "start": 0, "end": 4 }, "mark": "italic" }));
    run(
        &mut doc,
        "card.add",
        json!({ "file": "notes/Plan.md", "view": { "heading": ["Plan", "Risks"] }, "frame": { "x": 900, "y": 600, "width": 320, "height": 200 } }),
    );
    let thread = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [made[0]] }, "body": "Why turned?" }))["id"].as_str().unwrap().to_owned();
    run(&mut doc, "comment.reply", json!({ "id": thread, "body": "To show it.", "author": "person:bob" }));
    run(&mut doc, "comment.resolve", json!({ "id": thread }));
    doc
}

/// The schema describes every value a board stores (`KitModel` M31) but a comment thread's anchor,
/// and a board using every feature conforms to it: each field holds its kind's value and each
/// described value has the described shape (points, connector ends, cards, pictures as
/// `kdm.AssetRef` with the pixel size beside it, the text's marks). The same board as a `.kboard`
/// read back, and the board holding every word of every word field, conform too.
#[test]
fn a_board_using_every_feature_conforms_to_the_schema() {
    let doc = every_feature();
    let (clean, report) = conforms(doc.session().kdm_state());
    assert!(clean, "{report}");
    let content: Value = serde_json::from_slice(&kboard::read(&doc.save(None).unwrap()).unwrap().content).unwrap();
    let elements: Vec<&Value> = content["objects"].as_object().unwrap().values().filter(|object| object["$type"] == "Element").collect();
    for field in ["position", "size", "points", "start", "end", "waypoints", "image", "card", "sourceRefIds", "rotation", "key"] {
        assert!(elements.iter().any(|element| element.get(field).is_some()), "an element with `{field}`");
    }
    assert!(elements.iter().any(|element| element["start"].get("binding").is_some()), "a bound end");
    assert!(elements.iter().any(|element| element["card"].get("view").is_some()), "a card with a view");
    assert!(
        content["objects"].as_object().unwrap().values().any(|object| object["$type"] == "Board" && object.get("size").is_some()),
        "a board size"
    );
    let marks: Vec<&str> = elements
        .iter()
        .filter_map(|element| element["text"].as_array())
        .flatten()
        .filter_map(|run| run["attributes"].as_object())
        .flat_map(|attributes| attributes.keys().map(String::as_str))
        .collect();
    for mark in ["bold", "italic", "link"] {
        assert!(marks.contains(&mark), "a run marked `{mark}`: {marks:?}");
    }

    let (clean, report) = conforms(&opened(&doc.save(None).unwrap()));
    assert!(clean, "read back from its .kboard:\n{report}");
    let (clean, report) = conforms(every_word().session().kdm_state());
    assert!(clean, "the board of every word:\n{report}");
}

/// No bends is the automatic route, stored as no `waypoints` (M28 d): a connector added with an
/// empty list, or pasted from a payload holding one, has none.
#[test]
fn an_automatic_route_stores_no_waypoints() {
    let mut doc = BoardDocument::create("Route.kboard", 1920, 1080).unwrap();
    let connector =
        created(&run(&mut doc, "connector.add", json!({ "start": { "point": [0, 0] }, "end": { "point": [200, 0] }, "waypoints": [] }))).remove(0);
    let payload = json!({ "mime": "application/x-kition-board+json", "version": 1, "elements": [
        { "ref": "a", "kind": "connector", "start": { "point": [0, 100] }, "end": { "point": [200, 100] }, "waypoints": [] },
    ] });
    let pasted = created(&run(&mut doc, "edit.paste", json!({ "payload": payload }))).remove(0);
    let content: Value = serde_json::from_slice(&kboard::read(&doc.save(None).unwrap()).unwrap().content).unwrap();
    for id in [connector, pasted] {
        assert!(object(&content, &id).get("waypoints").is_none(), "{}", object(&content, &id));
    }
}

/// Every committed `.kboard` (the conformance fixtures, the case inputs and the editor's sample)
/// conforms to the schema, but for the one value `check-image-no-asset` holds on purpose: a picture
/// named by a path, which `board.image-no-asset` reports.
#[test]
fn every_committed_board_conforms_to_the_schema() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut stack: Vec<std::path::PathBuf> = ["conformance", "cases", "web/public/sample"].iter().map(|dir| repo.join(dir)).collect();
    let mut seen = 0;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "kboard") {
                continue;
            }
            seen += 1;
            let (clean, report) = conforms(&opened(&std::fs::read(&path).unwrap()));
            if path.ends_with("conformance/check-image-no-asset.kboard") {
                let found: Vec<String> = report.violations.iter().map(|violation| format!("{} {}", violation.field, violation.path)).collect();
                assert_eq!(found, ["image asset"], "{}: only the picture named by a path\n{report}", path.display());
                continue;
            }
            assert!(clean, "{}:\n{report}", path.display());
        }
    }
    assert!(seen >= 19, "the committed boards: {seen}");
}

/// The minimal file `docs/format.md` shows opens as a board and conforms to the schema.
#[test]
fn the_format_pages_minimal_file_conforms() {
    let page = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format.md")).unwrap();
    let section = &page[page.find("## A minimal file").unwrap()..];
    let start = section.find("```json\n").unwrap() + "```json\n".len();
    let text = &section[start..start + section[start..].find("```").unwrap()];
    let content: Value = serde_json::from_str(text).unwrap();
    let meta = kboard::Meta { kdm: 1, schema_version: 1, doc_id: content["docId"].as_str().unwrap().to_owned(), ..kboard::Meta::default() };
    let bytes = kboard::write(&kboard::Container { meta, content: text.as_bytes().to_vec(), extra: Vec::new() }).unwrap();
    let kdm_state = opened(&bytes);
    let (clean, report) = conforms(&kdm_state);
    assert!(clean, "{report}");
    let model = kition_board_kdm::BoardModel::read(&kdm_state).unwrap();
    assert_eq!((model.title(), model.pages().len(), model.element_count()), ("Plan", 1, 4));
}
