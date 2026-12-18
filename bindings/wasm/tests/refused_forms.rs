//! A command never answers OK for something it did not do: a parameter in a form the command does
//! not read (a member it does not know, a value of another type, a number outside its range) is
//! refused before anything changes, and the refusal names the parameter's path, what it received
//! and the form to send (command model K12). An absent parameter still takes its default.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

/// Two shapes and a text, on the first page.
struct Board {
    doc: BoardDocument,
    a: String,
    b: String,
    text: String,
}

fn board() -> Board {
    let mut doc = BoardDocument::create("Forms.kboard", 1920, 1080).unwrap();
    let made = doc
        .execute(
            "element.add",
            json!({ "elements": [
                { "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 80 } },
                { "kind": "shape", "frame": { "x": 300, "y": 0, "width": 100, "height": 80 } },
                { "kind": "text", "text": "hello world", "frame": { "x": 0, "y": 200 } },
            ] }),
        )
        .unwrap();
    let id = |at: usize| made["ids"][at].as_str().unwrap().to_owned();
    Board { a: id(0), b: id(1), text: id(2), doc }
}

fn payload(elements: Value) -> Value {
    json!({ "mime": "application/x-kition-board+json", "version": 1, "elements": elements })
}

/// Each call is refused with `invalid-params`, its message holding every one of `says`, and the
/// board does not change.
fn refused(doc: &mut BoardDocument, calls: Vec<(&str, Value, Vec<&str>)>) {
    for (command, params, says) in calls {
        let before = (doc.revision(), doc.save(None).unwrap());
        let error = match doc.execute(command, params.clone()) {
            Ok(answer) => panic!("{command} {params} answered {answer}"),
            Err(error) => error,
        };
        assert!(error.starts_with("invalid-params"), "{command} {params}: {error}");
        for said in says {
            assert!(error.contains(said), "{command} {params}: `{said}` not in: {error}");
        }
        assert_eq!((doc.revision(), doc.save(None).unwrap()), before, "{command} {params}: a refused call changed the board");
    }
}

/// `text.mark`'s link `value` is `{ href }`: another member is refused, not dropped.
#[test]
fn a_link_value_takes_only_its_href() {
    let Board { mut doc, text, .. } = board();
    let range = json!({ "start": 0, "end": 5 });
    refused(
        &mut doc,
        vec![
            (
                "text.mark",
                json!({ "id": text, "range": range, "mark": "link", "value": { "href": "https://kition.ai", "title": "T" } }),
                vec!["`value.title`", "{ href }"],
            ),
            (
                "text.mark",
                json!({ "id": text, "range": range, "mark": "link", "value": "https://kition.ai" }),
                vec!["`value`", "\"https://kition.ai\"", "{ href }"],
            ),
        ],
    );
    doc.execute("text.mark", json!({ "id": text, "range": range, "mark": "link", "value": { "href": "https://kition.ai" } })).unwrap();
}

/// A pasted connector end is `{ point, binding?: { target, anchor? } }`; an anchor is `[x, y]` on
/// the box, each 0 to 1. Another form is refused naming the payload path, not read as no binding,
/// no end or a clamped anchor.
#[test]
fn a_pasted_end_in_another_form_is_refused() {
    let Board { mut doc, a, b, .. } = board();
    let connector =
        |start: Value, end: Value| json!({ "payload": payload(json!([{ "ref": "c1", "kind": "connector", "start": start, "end": end }])) });
    let free = json!({ "point": [300, 40] });
    refused(
        &mut doc,
        vec![
            (
                "edit.paste",
                connector(json!({ "point": [100, 40], "binding": { "target": a, "anchor": { "x": 1, "y": 0.5 } } }), free.clone()),
                vec!["`payload.elements[0].start.binding.anchor`", "{\"x\":1,\"y\":0.5}", "[x, y]"],
            ),
            (
                "edit.paste",
                connector(json!({ "point": [100, 40], "binding": { "target": a, "anchor": [5, -3] } }), free.clone()),
                vec!["`payload.elements[0].start.binding.anchor`", "[5,-3]", "0 to 1"],
            ),
            (
                "edit.paste",
                connector(json!({ "point": [100, 40], "binding": { "target": a, "side": "left" } }), free.clone()),
                vec!["`payload.elements[0].start.binding.side`"],
            ),
            ("edit.paste", connector(json!({ "point": [100, 40], "snap": true }), free.clone()), vec!["`payload.elements[0].start.snap`"]),
            ("edit.paste", connector(free.clone(), json!({ "point": { "x": 300, "y": 40 } })), vec!["`payload.elements[0].end.point`", "[x, y]"]),
            ("edit.paste", connector(free.clone(), json!({ "binding": { "target": 7 } })), vec!["`payload.elements[0].end.binding.target`", "7"]),
            ("edit.paste", connector(free.clone(), json!([300, 40])), vec!["`payload.elements[0].end`", "[300,40]"]),
        ],
    );
    // The form copy writes pastes.
    let made = doc
        .execute(
            "edit.paste",
            connector(
                json!({ "point": [100, 40], "binding": { "target": a, "anchor": [1, 0.5] } }),
                json!({ "point": [300, 40], "binding": { "target": b } }),
            ),
        )
        .unwrap();
    assert!(made.get("id").is_some() || made.get("ids").is_some(), "{made}");
}

/// A payload element's text, runs and other members: a form paste does not read is refused, not
/// dropped.
#[test]
fn a_pasted_element_in_another_form_is_refused() {
    let Board { mut doc, .. } = board();
    let text = |item: Value| json!({ "payload": payload(json!([item])) });
    let at = json!({ "x": 0, "y": 500 });
    refused(
        &mut doc,
        vec![
            (
                "edit.paste",
                text(
                    json!({ "ref": "t1", "kind": "text", "frame": at, "text": "abc", "runs": [{ "insert": "abc", "attributes": { "underline": true } }] }),
                ),
                vec!["`payload.elements[0].runs[0].attributes.underline`", "bold, italic, link"],
            ),
            (
                "edit.paste",
                text(json!({ "ref": "t1", "kind": "text", "frame": at, "text": "abc", "runs": [{ "text": "abc" }] })),
                vec!["`payload.elements[0].runs[0].text`"],
            ),
            (
                "edit.paste",
                text(json!({ "ref": "t1", "kind": "text", "frame": at, "text": "abc", "runs": "abc" })),
                vec!["`payload.elements[0].runs`"],
            ),
            ("edit.paste", text(json!({ "ref": "t1", "kind": "text", "frame": at, "text": 12 })), vec!["`payload.elements[0].text`", "12"]),
            ("edit.paste", text(json!({ "ref": "s1", "kind": "stroke", "points": [[0, 0], [10, 10]], "text": "abc" })), vec!["`text`"]),
            (
                "edit.paste",
                text(json!({ "ref": "s1", "kind": "shape", "frame": { "x": 0, "y": 0, "width": 10, "height": 10 }, "start": { "point": [0, 0] } })),
                vec!["`start`"],
            ),
            (
                "edit.paste",
                text(json!({ "ref": "s1", "kind": "shape", "frame": { "x": 0, "y": 0, "width": 10, "height": 10 }, "parent": 4 })),
                vec!["`payload.elements[0].parent`"],
            ),
            (
                "edit.paste",
                json!({ "payload": { "mime": "application/x-kition-board+json", "version": 1, "elements": [{ "ref": "s1", "kind": "shape", "frame": { "x": 0, "y": 0, "width": 10, "height": 10 } }], "source": "x" } }),
                vec!["`payload.source`"],
            ),
        ],
    );
}

/// A connector end a command takes is `{ element, anchor? }` or `{ point }`, the anchor each 0 to
/// 1: another member, or an anchor off the box, is refused (it was dropped or clamped).
#[test]
fn a_connector_end_in_another_form_is_refused() {
    let Board { mut doc, a, b, .. } = board();
    let added =
        doc.execute("connector.add", json!({ "start": { "element": a }, "end": { "element": b } })).unwrap()["id"].as_str().unwrap().to_owned();
    refused(
        &mut doc,
        vec![
            (
                "connector.add",
                json!({ "start": { "element": a, "anchor": [1.5, 0.5] }, "end": { "element": b } }),
                vec!["`start.anchor`", "[1.5,0.5]", "0 to 1"],
            ),
            ("connector.add", json!({ "start": { "element": a, "side": "east" }, "end": { "element": b } }), vec!["`start.side`"]),
            (
                "connector.add",
                json!({ "start": { "element": a, "anchor": { "x": 1, "y": 0.5 } }, "end": { "element": b } }),
                vec!["`start.anchor`", "[x, y]"],
            ),
            ("connector.bind", json!({ "id": added, "end": "end", "to": { "element": b, "anchor": [0, -1] } }), vec!["`to.anchor`", "0 to 1"]),
        ],
    );
    let route =
        doc.execute("connector.getRoute", json!({ "connectors": [{ "start": { "element": a, "anchor": [2, 0] }, "end": { "element": b } }] }));
    assert!(route.as_ref().is_err_and(|error| error.starts_with("invalid-params") && error.contains("`start.anchor`")), "{route:?}");
}

/// Reading commands: `file.export`'s `frame` and `element.getStyle`'s `shapeStyle` in another form
/// are refused, not read as absent.
#[test]
fn a_reading_parameter_in_another_form_is_refused() {
    let Board { mut doc, .. } = board();
    for (command, params, says) in [
        ("file.export", json!({ "format": "png", "frame": 5 }), "`frame` is 5"),
        ("element.getStyle", json!({ "kind": "shape", "shapeStyle": 3 }), "`shapeStyle` is 3"),
        ("element.getStyle", json!({ "kind": "shape", "shapeStyle": "postIt" }), "`shapeStyle` is \"postIt\""),
    ] {
        let error = doc.execute(command, params.clone()).unwrap_err();
        assert!(error.starts_with("invalid-params") && error.contains(says), "{command} {params}: {error}");
    }
    // Absent, they take their defaults.
    doc.execute("file.export", json!({ "format": "png" })).unwrap();
    doc.execute("element.getStyle", json!({ "kind": "shape" })).unwrap();
}
