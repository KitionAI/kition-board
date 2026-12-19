//! `diagram.add` and `layout.apply` (design note
//! 5.1): a diagram from nodes and edges without coordinates, laid out in layers, and the same layout
//! for existing boxes ("Tidy up"). What the layout must give is checked by running
//! `board_check` on the result: none of `board.overlap`, `board.connector-crosses-node` and
//! `board.overlapping-label`. Cases `board.diagram/add`, `board.diagram/errors`,
//! `board.diagram/tidy`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::BTreeMap;

use kition_board_kdm::{Kind, Point, Rect};
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::ObjectId;
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

/// The codes a laid-out diagram must not leave.
const LAYOUT_CODES: [&str; 3] = ["board.overlap", "board.connector-crosses-node", "board.overlapping-label"];

fn board() -> BoardDocument {
    BoardDocument::create("Flow.kboard", 1920, 1080).unwrap()
}

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn state(doc: &BoardDocument) -> Value {
    doc.session().kdm_state().state_json().unwrap()
}

/// Refused with `code`, naming `naming`, and nothing changed.
fn refused(doc: &mut BoardDocument, command: &str, params: Value, naming: &str) {
    let before = state(doc);
    let error = doc.execute(command, params.clone()).err().unwrap_or_else(|| panic!("{command} {params} should fail"));
    assert!(error.starts_with("invalid-params") || error.starts_with("not-found"), "{params}: untyped {error}");
    assert!(error.contains(naming), "{params}: `{error}` does not name {naming}");
    assert_eq!(state(doc), before, "a refused command changes nothing: {params}");
}

fn codes(doc: &BoardDocument) -> Vec<String> {
    doc.check().into_iter().map(|found| found.code).collect()
}

fn layout_codes(doc: &BoardDocument) -> Vec<String> {
    doc.check()
        .into_iter()
        .filter(|found| LAYOUT_CODES.contains(&found.code.as_str()))
        .map(|found| format!("{} {}", found.code, found.message))
        .collect()
}

fn element(doc: &BoardDocument, id: &str) -> kition_board_kdm::Element {
    doc.model().element(&ObjectId::from_string(id)).cloned().unwrap_or_else(|| panic!("no element {id}"))
}

fn rect(doc: &BoardDocument, id: &str) -> Rect {
    doc.model().rect(&element(doc, id)).unwrap()
}

fn id_list(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect()
}

/// The corners the board draws each connector through (`connector.getRoute`): an automatic
/// elbow's turns too, not only its stored bends.
fn drawn(doc: &mut BoardDocument, connector: &str) -> Vec<Point> {
    let answer = run(doc, "connector.getRoute", json!({ "connectors": [{ "id": connector }] }));
    answer["connectors"][0]["points"].as_array().unwrap().iter().map(|p| Point::new(p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
}

fn crosses(a: Point, b: Point, rect: &Rect) -> bool {
    kition_board_kdm::geometry::segment_crosses(a, b, &Rect::new(rect.x0 + 1.0, rect.y0 + 1.0, rect.x1 - 1.0, rect.y1 - 1.0))
}

/// No two of `ids` overlap, and no connector among `connectors` is drawn through a box it does not
/// join (its drawn corners, as the person sees it).
fn clean(doc: &mut BoardDocument, ids: &[String], connectors: &[String]) {
    let boxes: Vec<(String, Rect)> = ids.iter().map(|id| (id.clone(), rect(doc, id))).collect();
    for (i, (a, ra)) in boxes.iter().enumerate() {
        for (b, rb) in boxes.iter().skip(i + 1) {
            assert!(!ra.intersects(rb), "{a} {ra:?} overlaps {b} {rb:?}");
        }
    }
    for connector in connectors {
        let item = element(doc, connector);
        let ends: Vec<String> = [&item.start, &item.end]
            .into_iter()
            .flatten()
            .filter_map(|end| end.binding.as_ref())
            .map(|binding| binding.target.as_str().to_owned())
            .collect();
        let points = drawn(doc, connector);
        for pair in points.windows(2) {
            for (id, r) in boxes.iter().filter(|(id, _)| !ends.contains(id)) {
                assert!(!crosses(pair[0], pair[1], r), "connector {connector} is drawn through {id} ({r:?}) along {points:?}");
            }
        }
    }
}

/// A ten-node flow chart with two decisions, two loops back, and labels.
fn flowchart() -> Value {
    json!({
        "nodes": [
            { "key": "start", "text": "Start", "shapeKind": "pill" },
            { "key": "collect", "text": "Collect requirements" },
            { "key": "review", "text": "Review with the team" },
            { "key": "approved", "text": "Approved?", "shapeKind": "diamond" },
            { "key": "revise", "text": "Revise the plan" },
            { "key": "build", "text": "Build it" },
            { "key": "test", "text": "Test" },
            { "key": "pass", "text": "Do the tests pass?", "shapeKind": "diamond" },
            { "key": "fix", "text": "Fix the bugs" },
            { "key": "release", "text": "Release", "shapeKind": "pill" }
        ],
        "edges": [
            { "from": "start", "to": "collect" },
            { "from": "collect", "to": "review" },
            { "from": "review", "to": "approved" },
            { "from": "approved", "to": "build", "text": "yes" },
            { "from": "approved", "to": "revise", "text": "no" },
            { "from": "revise", "to": "review" },
            { "from": "build", "to": "test" },
            { "from": "test", "to": "pass" },
            { "from": "pass", "to": "release", "text": "yes" },
            { "from": "pass", "to": "fix", "text": "no" },
            { "from": "fix", "to": "test" }
        ]
    })
}

fn made(answer: &Value) -> (BTreeMap<String, String>, Vec<String>) {
    let nodes = answer["nodes"].as_object().unwrap().iter().map(|(key, id)| (key.clone(), id.as_str().unwrap().to_owned())).collect();
    (nodes, id_list(&answer["edges"]))
}

#[test]
fn a_ten_node_flow_chart_is_laid_out_clean_in_one_step() {
    let mut doc = board();
    let before = state(&doc);
    let answer = run(&mut doc, "diagram.add", flowchart());
    let (nodes, edges) = made(&answer);
    assert_eq!(nodes.len(), 10);
    assert_eq!(edges.len(), 11);
    assert_eq!(id_list(&answer["created"]).len(), 21, "nodes, then edges: {answer}");
    assert_eq!(codes(&doc), Vec::<String>::new(), "board_check finds nothing wrong with the flow chart");
    let ids: Vec<String> = nodes.values().cloned().collect();
    clean(&mut doc, &ids, &edges);
    // Each node is a flow-chart shape of its shape, holding its text; each edge an elbow bound to
    // its two nodes, the first one leaving `start` from its bottom and entering `collect` on top.
    let start = element(&doc, &nodes["start"]);
    assert_eq!(start.register("shapeKind"), Some(&json!("pill")));
    assert_eq!(start.register("shapeStyle"), Some(&json!("flowNode")));
    assert_eq!(start.text, "Start");
    let first = element(&doc, &edges[0]);
    assert_eq!(first.register("connectorKind"), Some(&json!("elbow")));
    let (from, to) = (first.start.unwrap().binding.unwrap(), first.end.unwrap().binding.unwrap());
    assert_eq!((from.target.as_str(), to.target.as_str()), (nodes["start"].as_str(), nodes["collect"].as_str()));
    assert_eq!((from.anchor[1], to.anchor[1]), (1.0, 0.0), "out of the bottom, into the top");
    assert!(rect(&doc, &nodes["collect"]).y0 > rect(&doc, &nodes["start"]).y1, "the diagram grows down");
    assert_eq!(element(&doc, &edges[3]).text, "yes");
    // The loop back (revise → review) enters review from below.
    let back = element(&doc, &edges[5]);
    assert_eq!(back.end.unwrap().binding.unwrap().anchor[1], 1.0, "a connector back up enters the bottom");
    // A box holds its text (no label overflow) and the receipt's box holds every node.
    let area = |key: &str| answer["area"][key].as_f64().unwrap();
    let whole = Rect::new(area("x"), area("y"), area("x") + area("width"), area("y") + area("height"));
    for id in &ids {
        let r = rect(&doc, id);
        assert!(whole.contains_rect(&Rect::new(r.x0 + 0.01, r.y0 + 0.01, r.x1 - 0.01, r.y1 - 0.01)), "{r:?} outside {whole:?}");
    }
    // One undo step.
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), before, "one Undo takes the whole diagram back");
}

#[test]
fn every_direction_lays_out_clean() {
    for direction in ["down", "right", "up", "left"] {
        let mut doc = board();
        let mut params = flowchart();
        params["direction"] = json!(direction);
        let answer = run(&mut doc, "diagram.add", params);
        let (nodes, edges) = made(&answer);
        assert_eq!(layout_codes(&doc), Vec::<String>::new(), "{direction}");
        let ids: Vec<String> = nodes.values().cloned().collect();
        clean(&mut doc, &ids, &edges);
        let (a, b) = (rect(&doc, &nodes["start"]), rect(&doc, &nodes["collect"]));
        let grows = match direction {
            "down" => b.y0 > a.y1,
            "up" => b.y1 < a.y0,
            "right" => b.x0 > a.x1,
            _ => b.x1 < a.x0,
        };
        assert!(grows, "{direction}: start {a:?}, collect {b:?}");
    }
}

#[test]
fn cycles_loops_and_parts_never_hang_and_stay_clean() {
    let mut doc = board();
    let answer = run(
        &mut doc,
        "diagram.add",
        json!({
            "nodes": [{ "key": "a" }, { "key": "b" }, { "key": "c" }, { "key": "d" }, { "key": "e" }, { "key": "f" }, { "key": "g" }, { "key": "h" }],
            "edges": [
                { "from": "a", "to": "b" }, { "from": "b", "to": "c" }, { "from": "c", "to": "a" },
                { "from": "a", "to": "c" }, { "from": "c", "to": "b", "text": "back" },
                { "from": "b", "to": "b", "text": "again" }, { "from": "b", "to": "b" },
                { "from": "d", "to": "e" }, { "from": "e", "to": "d" },
                { "from": "d", "to": "e" }
            ]
        }),
    );
    let (nodes, edges) = made(&answer);
    assert_eq!(layout_codes(&doc), Vec::<String>::new());
    let ids: Vec<String> = nodes.values().cloned().collect();
    clean(&mut doc, &ids, &edges);
    // A loop is bound at both ends to its node, leaving and entering its far side.
    let looped = element(&doc, &edges[5]);
    let (s, e) = (looped.start.unwrap().binding.unwrap(), looped.end.unwrap().binding.unwrap());
    assert_eq!((s.target.as_str(), e.target.as_str()), (nodes["b"].as_str(), nodes["b"].as_str()));
    assert_eq!((s.anchor[0], e.anchor[0]), (1.0, 1.0));
    assert!(!looped.waypoints.is_empty());
    // Parts side by side: the second part right of the first, the single nodes right of both.
    let right_of = |doc: &BoardDocument, a: &str, b: &str| rect(doc, &nodes[b]).x0 > rect(doc, &nodes[a]).x1;
    assert!(right_of(&doc, "a", "d") && right_of(&doc, "c", "d"), "the second part beside the first");
    assert!(right_of(&doc, "e", "f") && right_of(&doc, "d", "g"), "single nodes after the parts");
}

#[test]
fn the_same_input_gives_the_same_layout() {
    let place = || {
        let mut doc = board();
        let answer = run(&mut doc, "diagram.add", flowchart());
        let (nodes, edges) = made(&answer);
        let boxes: Vec<String> = nodes.iter().map(|(key, id)| format!("{key} {:?}", rect(&doc, id))).collect();
        let routes: Vec<String> = edges.iter().map(|id| format!("{:?}", doc.model().route(&element(&doc, id)))).collect();
        (boxes, routes)
    };
    assert_eq!(place(), place());
}

#[test]
fn a_diagram_goes_right_of_the_content_or_where_it_is_asked() {
    let mut doc = board();
    run(&mut doc, "element.add", json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 300, "height": 200 } }] }));
    let beside = run(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "one" }], "direction": "right" }));
    assert!(beside["area"]["x"].as_f64().unwrap() >= 380.0 - 1e-9, "right of the content: {beside}");
    let at = run(
        &mut doc,
        "diagram.add",
        json!({ "nodes": [{ "key": "one" }, { "key": "two" }], "edges": [{ "from": "one", "to": "two" }], "at": [5000, 5000] }),
    );
    let area = |key: &str| at["area"][key].as_f64().unwrap();
    let centre = (area("x") + area("width") / 2.0, area("y") + area("height") / 2.0);
    assert!((centre.0 - 5000.0).abs() < 1e-6 && (centre.1 - 5000.0).abs() < 1e-6, "centred at `at`: {at}");
}

#[test]
fn a_large_diagram_is_laid_out_and_a_larger_one_refused() {
    let mut doc = board();
    // 500 nodes, 1000 edges: a chain with jumps back and forward (a fixed pseudo-random sequence).
    let nodes: Vec<Value> = (0..500).map(|n| json!({ "key": format!("n{n}") })).collect();
    let mut seed: u64 = 7;
    let mut next = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    let mut edges: Vec<Value> = (0..499).map(|n| json!({ "from": format!("n{n}"), "to": format!("n{}", n + 1) })).collect();
    while edges.len() < 1000 {
        let from = next() % 500;
        let to = (from + 1 + next() % 6).min(499);
        edges.push(json!({ "from": format!("n{from}"), "to": format!("n{to}") }));
    }
    let answer = run(&mut doc, "diagram.add", json!({ "nodes": nodes, "edges": edges }));
    assert_eq!(id_list(&answer["created"]).len(), 1500);
    let too_many: Vec<Value> = (0..501).map(|n| json!({ "key": format!("n{n}") })).collect();
    refused(&mut doc, "diagram.add", json!({ "nodes": too_many }), "board.too-many-objects");
    let many_edges: Vec<Value> = (0..1001).map(|_| json!({ "from": "a", "to": "b" })).collect();
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "a" }, { "key": "b" }], "edges": many_edges }), "board.too-many-objects");
}

#[test]
fn bad_and_hostile_diagrams_are_refused_with_typed_errors() {
    let mut doc = board();
    let two = || json!([{ "key": "a" }, { "key": "b" }]);
    refused(&mut doc, "diagram.add", json!({ "nodes": [] }), "names no node");
    refused(&mut doc, "diagram.add", json!({}), "`nodes`");
    refused(&mut doc, "diagram.add", json!({ "nodes": "a, b" }), "`nodes`");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "text": "no key" }] }), "node 0 needs a `key`");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "" }] }), "node 0 needs a `key`");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": 5 }] }), "node 0 needs a `key`");
    refused(&mut doc, "diagram.add", json!({ "nodes": [7] }), "node 0 must be an object");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "a" }, { "key": "a" }] }), "`a` is given twice");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "edges": [{ "from": "a", "to": "zz" }] }), "edge 0 goes to `zz`");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "edges": [{ "from": "q", "to": "a" }] }), "edge 0 comes from `q`");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "edges": [{ "from": "a" }] }), "edge 0 needs `to`");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "edges": [{ "from": "a", "to": "b", "weight": 3 }] }), "has no `weight`");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "a", "x": 1 }] }), "node `a` has no `x`");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "a", "shapeKind": "blob" }] }), "`shapeKind` must be one of");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "a", "text": 12 }] }), "`text` must be a string");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "edges": "a-b" }), "`edges`");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "direction": "sideways" }), "`direction`");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "at": [1e300, 0] }), "`at`");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "at": [999_999, 0] }), "outside");
    refused(&mut doc, "diagram.add", json!({ "nodes": two(), "page": "no-such-page" }), "no-such-page");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "k".repeat(201) }] }), "longer than 200");
    refused(&mut doc, "diagram.add", json!({ "nodes": [{ "key": "a", "text": "x".repeat(1001) }] }), "longer than 1000");
    // Hostile strings are text like any other.
    let odd = "\u{202e}<script>&\"'\n\t\u{0}\u{FEFF}末尾 \u{1F600}";
    let answer = run(
        &mut doc,
        "diagram.add",
        json!({ "nodes": [{ "key": odd, "text": odd }, { "key": "b" }], "edges": [{ "from": odd, "to": "b", "text": odd }] }),
    );
    assert_eq!(answer["nodes"][odd].as_str().map(|id| element(&doc, id).text), Some(odd.to_owned()));
}

/// Shapes heaped on each other, joined by connectors, with a locked shape, a mind map and a group
/// beside them.
fn messy(doc: &mut BoardDocument) -> (Vec<String>, Vec<String>) {
    let shape = |x: f64, y: f64, text: &str| json!({ "kind": "shape", "shapeStyle": "flowNode", "frame": { "x": x, "y": y, "width": 140, "height": 70 }, "text": text });
    let made = run(
        doc,
        "element.add",
        json!({ "elements": [shape(100.0, 100.0, "One"), shape(150.0, 120.0, "Two"), shape(130.0, 160.0, "Three"), shape(90.0, 140.0, "Four"), shape(170.0, 90.0, "Five")] }),
    );
    let ids = id_list(&made["ids"]);
    let mut connectors = Vec::new();
    for (a, b, label) in [(0, 1, ""), (1, 2, "then"), (2, 3, ""), (0, 3, ""), (3, 4, "done"), (4, 0, "")] {
        let answer = run(
            doc,
            "connector.add",
            json!({ "start": { "element": ids[a] }, "end": { "element": ids[b] }, "text": label, "style": { "connectorKind": "elbow" } }),
        );
        connectors.push(answer["id"].as_str().unwrap().to_owned());
    }
    (ids, connectors)
}

#[test]
fn tidy_repairs_a_messy_diagram_in_one_step() {
    let mut doc = board();
    let (ids, connectors) = messy(&mut doc);
    assert!(!layout_codes(&doc).is_empty(), "the heap starts with overlaps");
    let before = state(&doc);
    let mut selection = ids.clone();
    selection.extend(connectors.iter().cloned());
    let answer = run(&mut doc, "layout.apply", json!({ "ids": selection }));
    assert_eq!(layout_codes(&doc), Vec::<String>::new(), "after tidy: {answer}");
    clean(&mut doc, &ids, &connectors);
    assert_eq!(id_list(&answer["moved"]).len(), 5, "{answer}");
    // Its top-left stays where the heap's was.
    let corner = ids.iter().map(|id| rect(&doc, id)).reduce(Rect::union).unwrap();
    assert!((corner.x0 - 90.0).abs() < 1e-6 && (corner.y0 - 90.0).abs() < 1e-6, "{corner:?}");
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), before, "one Undo puts the heap back");
    // Tidy again on a tidy diagram: nothing to move.
    run(&mut doc, "edit.redo", json!({}));
    let again = run(&mut doc, "layout.apply", json!({ "ids": ids }));
    assert_eq!(id_list(&again["moved"]), Vec::<String>::new(), "{again}");
}

#[test]
fn tidy_of_a_laid_out_diagram_changes_nothing() {
    let mut doc = board();
    let answer = run(&mut doc, "diagram.add", flowchart());
    let (nodes, _) = made(&answer);
    let before = state(&doc);
    let ids: Vec<String> = nodes.values().cloned().collect();
    let tidy = run(&mut doc, "layout.apply", json!({ "ids": ids }));
    assert_eq!((id_list(&tidy["moved"]), id_list(&tidy["updated"])), (vec![], vec![]), "{tidy}");
    assert_eq!(state(&doc), before);
    let page = run(&mut doc, "layout.apply", json!({}));
    assert_eq!(id_list(&page["moved"]), Vec::<String>::new(), "{page}");
}

#[test]
fn tidy_leaves_locked_grouped_turned_and_mind_map_elements_where_they_are() {
    let mut doc = board();
    let (ids, _) = messy(&mut doc);
    let shape = |x: f64, text: &str| json!({ "kind": "shape", "frame": { "x": x, "y": 400, "width": 100, "height": 60 }, "text": text });
    let extra = id_list(
        &run(
            &mut doc,
            "element.add",
            json!({ "elements": [shape(100.0, "Locked"), shape(250.0, "G1"), shape(260.0, "G2"), shape(420.0, "Turned"), shape(600.0, "Loose"),
                { "kind": "shape", "shapeStyle": "mindNode", "frame": { "x": 800, "y": 400, "width": 142, "height": 56 }, "text": "Root" }] }),
        )["ids"],
    );
    let (locked, g1, g2, turned, loose, root) = (&extra[0], &extra[1], &extra[2], &extra[3], &extra[4], &extra[5]);
    for other in [locked, g1, turned, root] {
        run(&mut doc, "connector.add", json!({ "start": { "element": ids[0] }, "end": { "element": other } }));
    }
    run(&mut doc, "connector.add", json!({ "start": { "element": g1 }, "end": { "element": g2 } }));
    run(&mut doc, "mindmap.addChild", json!({ "id": root, "text": "Child" }));
    run(&mut doc, "element.lock", json!({ "ids": [locked], "locked": true }));
    run(&mut doc, "arrange.group", json!({ "ids": [g1, g2] }));
    run(&mut doc, "element.rotate", json!({ "ids": [turned], "angle": 30 }));
    let kept: Vec<(String, Rect)> = [locked, g1, g2, turned, loose, root].iter().map(|id| ((*id).clone(), rect(&doc, id))).collect();
    // The whole page: the connected boxes, without a selection.
    let answer = run(&mut doc, "layout.apply", json!({}));
    for (id, was) in &kept {
        assert_eq!(rect(&doc, id), *was, "{id} stays where it was: {answer}");
    }
    let reasons: BTreeMap<String, String> = answer["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["id"].as_str().unwrap().to_owned(), item["reason"].as_str().unwrap().to_owned()))
        .collect();
    assert_eq!(reasons.get(locked).map(String::as_str), Some("locked"));
    assert_eq!(reasons.get(g1).map(String::as_str), Some("group"));
    assert_eq!(reasons.get(turned).map(String::as_str), Some("rotated"));
    assert_eq!(reasons.get(root).map(String::as_str), Some("mind-map"));
    assert!(!reasons.contains_key(loose), "a box joined to nothing is not a candidate: {answer}");
    let flow: Vec<Rect> = ids.iter().map(|id| rect(&doc, id)).collect();
    for (i, a) in flow.iter().enumerate() {
        for b in flow.iter().skip(i + 1) {
            assert!(!a.intersects(b), "{a:?} {b:?}");
        }
    }
}

#[test]
fn tidy_keeps_a_frame_s_elements_in_it_and_grows_the_frame() {
    let mut doc = board();
    let (ids, connectors) = messy(&mut doc);
    let frame =
        run(&mut doc, "frame.add", json!({ "frame": { "x": 60, "y": 60, "width": 340, "height": 240 }, "children": ids, "text": "Flow" }))["id"]
            .as_str()
            .unwrap()
            .to_owned();
    let answer = run(&mut doc, "layout.apply", json!({ "ids": [frame] }));
    assert_eq!(layout_codes(&doc), Vec::<String>::new(), "{answer}");
    clean(&mut doc, &ids, &connectors);
    let holder = rect(&doc, &frame);
    for id in &ids {
        assert_eq!(element(&doc, id).parent.as_ref().map(ObjectId::as_str), Some(frame.as_str()));
        assert!(holder.contains_rect(&rect(&doc, id)), "{id} stays inside the grown frame {holder:?}");
    }
    assert!(id_list(&answer["updated"]).contains(&frame), "the frame grew: {answer}");
    assert!(!codes(&doc).contains(&"board.outside-frame".to_owned()));
}

#[test]
fn tidy_refuses_bad_parameters_with_typed_errors() {
    let mut doc = board();
    let (ids, _) = messy(&mut doc);
    let page = doc.model().pages()[0].id.as_str().to_owned();
    refused(&mut doc, "layout.apply", json!({ "ids": [] }), "`ids`");
    refused(&mut doc, "layout.apply", json!({ "ids": "all" }), "`ids`");
    refused(&mut doc, "layout.apply", json!({ "ids": ["missing"] }), "missing");
    refused(&mut doc, "layout.apply", json!({ "ids": [ids[0]], "page": page }), "not both");
    refused(&mut doc, "layout.apply", json!({ "direction": "north" }), "`direction`");
    refused(&mut doc, "layout.apply", json!({ "page": "nowhere" }), "nowhere");
    // A box with nothing to lay out is not an error: nothing moves.
    let lone =
        id_list(&run(&mut doc, "element.add", json!({ "elements": [{ "kind": "text", "frame": { "x": 3000, "y": 3000 }, "text": "Note" }] }))["ids"]);
    let answer = run(&mut doc, "layout.apply", json!({ "ids": lone }));
    assert_eq!(id_list(&answer["moved"]), Vec::<String>::new(), "{answer}");
    assert!(doc.model().element(&ObjectId::from_string(&lone[0])).is_some_and(|item| item.kind == Kind::Text));
}
