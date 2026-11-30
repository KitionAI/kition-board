//! `mindmap.move` (design note 5.1): a node, with everything
//! below it, goes under another node of its map or to another place among its siblings, and the map
//! is laid out again, in one undo step; never a cycle, never across maps, typed errors for the rest
//! (case `board.mindmap/move`). The editor's drag of a node ends in this command.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kdm::mindmap::Topology;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::{ObjectId, Origin};
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

fn board() -> BoardDocument {
    BoardDocument::create("Map.kboard", 1920, 1080).unwrap()
}

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn fails(doc: &mut BoardDocument, params: Value, code: &str) -> String {
    let before = state(doc);
    let error = doc.execute("mindmap.move", params.clone()).err().unwrap_or_else(|| panic!("{params} should fail"));
    assert!(error.starts_with(code), "{params}: {error}");
    assert_eq!(state(doc), before, "a refused move changes nothing: {params}");
    error
}

fn state(doc: &BoardDocument) -> Value {
    doc.session().replica().state_json().unwrap()
}

fn topology(doc: &BoardDocument) -> Topology {
    let page = doc.model().pages()[0].clone();
    Topology::read(doc.model(), &page)
}

/// A node's children, in their order.
fn kids(doc: &BoardDocument, id: &str) -> Vec<String> {
    topology(doc).children.get(&ObjectId::from_string(id)).map(|kids| kids.iter().map(|kid| kid.as_str().to_owned()).collect()).unwrap_or_default()
}

fn parent(doc: &BoardDocument, id: &str) -> Option<String> {
    topology(doc).parent.get(&ObjectId::from_string(id)).map(|parent| parent.as_str().to_owned())
}

fn center(doc: &BoardDocument, id: &str) -> (f64, f64) {
    let element = doc.model().element(&ObjectId::from_string(id)).cloned().unwrap();
    let c = doc.model().rect(&element).unwrap().center();
    (c.x, c.y)
}

fn add(doc: &mut BoardDocument, node: &str, text: &str) -> String {
    run(doc, "mindmap.addChild", json!({ "node": node, "text": text }))["node"].as_str().unwrap().to_owned()
}

/// Root "Plan" growing right with A (A1, A2 below it), B and C.
fn map(doc: &mut BoardDocument, direction: &str) -> (String, String, String, String, String, String) {
    let made = run(
        doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mind-node", "position": [0, 0], "size": [160, 60], "text": "Plan", "mindMapDirection": direction }] }),
    );
    let root = made["created"][0].as_str().unwrap().to_owned();
    let a = add(doc, &root, "A");
    let b = add(doc, &root, "B");
    let c = add(doc, &root, "C");
    let a1 = add(doc, &a, "A1");
    let a2 = add(doc, &a, "A2");
    (root, a, b, c, a1, a2)
}

#[test]
fn a_node_and_its_subtree_go_under_another_node_in_one_step() {
    let mut doc = board();
    let (root, a, b, c, a1, a2) = map(&mut doc, "right");
    let before = state(&doc);
    let answer = run(&mut doc, "mindmap.move", json!({ "node": a, "parent": c }));
    assert_eq!(answer["root"], json!(root));
    assert_eq!(parent(&doc, &a).as_deref(), Some(c.as_str()), "re-parented");
    assert_eq!(kids(&doc, &a), [a1.clone(), a2.clone()], "its subtree came along, in order");
    assert_eq!(kids(&doc, &root), [b.clone(), c.clone()]);
    // Laid out again: A is a column further right than C, its children one more.
    let (cx, _) = center(&doc, &c);
    let (ax, _) = center(&doc, &a);
    let (a1x, _) = center(&doc, &a1);
    assert!((ax - cx - 250.0).abs() < 1e-6 && (a1x - ax - 250.0).abs() < 1e-6, "{cx} {ax} {a1x}");
    // The branch into A now starts on C (the same connector, re-attached).
    let edge = topology(&doc).edges.into_iter().find(|edge| edge.child.as_str() == a).unwrap();
    assert_eq!(edge.parent.as_str(), c);
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), before, "one undo step puts it all back");
}

#[test]
fn a_node_takes_the_place_among_its_siblings_that_index_gives() {
    let mut doc = board();
    let (root, a, b, c, _, _) = map(&mut doc, "right");
    run(&mut doc, "mindmap.move", json!({ "node": c, "parent": root, "index": 0 }));
    assert_eq!(kids(&doc, &root), [c.clone(), a.clone(), b.clone()]);
    assert!(center(&doc, &c).1 < center(&doc, &a).1 && center(&doc, &a).1 < center(&doc, &b).1, "laid out in the new order");
    run(&mut doc, "mindmap.move", json!({ "node": c, "parent": root, "index": 1 }));
    assert_eq!(kids(&doc, &root), [a.clone(), c.clone(), b.clone()]);
    // Without an index, last.
    run(&mut doc, "mindmap.move", json!({ "node": a, "parent": root }));
    assert_eq!(kids(&doc, &root), [c.clone(), b.clone(), a.clone()]);
    // Into another node at a place among its children.
    let a_kids = kids(&doc, &a);
    run(&mut doc, "mindmap.move", json!({ "node": b, "parent": a, "index": 1 }));
    assert_eq!(kids(&doc, &a), [a_kids[0].clone(), b.clone(), a_kids[1].clone()]);
}

#[test]
fn never_a_cycle_never_across_maps_and_typed_errors() {
    let mut doc = board();
    let (root, a, b, _, a1, _) = map(&mut doc, "right");
    fails(&mut doc, json!({ "node": a, "parent": a }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": a1 }), "invalid-params");
    fails(&mut doc, json!({ "node": root, "parent": b }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": b, "index": 1 }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": b, "index": -1 }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": b, "index": 0.5 }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": b, "index": "first" }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": b, "side": "up" }), "invalid-params");
    fails(&mut doc, json!({ "node": a }), "invalid-params");
    fails(&mut doc, json!({ "parent": a }), "invalid-params");
    fails(&mut doc, json!({ "node": a, "parent": "00000000-0000-0000-0000-000000000000" }), "not-found");
    let plain = run(&mut doc, "element.add", json!({ "elements": [{ "kind": "shape", "position": [900, 900], "size": [10, 10] }] }))["created"][0]
        .as_str()
        .unwrap()
        .to_owned();
    fails(&mut doc, json!({ "node": a, "parent": plain }), "invalid-params");
    fails(&mut doc, json!({ "node": plain, "parent": a }), "invalid-params");
    // Another map's node.
    let other = run(
        &mut doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "shapeStyle": "mind-node", "position": [0, 2000], "size": [160, 60], "text": "Other" }] }),
    )["created"][0]
        .as_str()
        .unwrap()
        .to_owned();
    fails(&mut doc, json!({ "node": a, "parent": other }), "invalid-params");
    fails(&mut doc, json!({ "node": other, "parent": a }), "invalid-params");
    // A locked node of the map refuses the layout.
    run(&mut doc, "element.lock", json!({ "ids": [b], "locked": true }));
    fails(&mut doc, json!({ "node": a1, "parent": root }), "locked");
}

#[test]
fn a_collapsed_parent_opens_and_sides_follow_in_a_two_way_map() {
    let mut doc = board();
    let (root, a, b, c, a1, _) = map(&mut doc, "both");
    run(&mut doc, "mindmap.collapse", json!({ "node": a, "collapsed": true }));
    run(&mut doc, "mindmap.move", json!({ "node": b, "parent": a }));
    let page = doc.model().pages()[0].clone();
    assert!(kition_board_kdm::mindmap::hidden(doc.model(), &page).is_empty(), "the parent opened to show what moved under it");
    let element = |doc: &BoardDocument, id: &str| doc.model().element(&ObjectId::from_string(id)).cloned().unwrap();
    assert_eq!(element(&doc, &b).register("mindMapBranchSide"), None, "a node below the first level has no side");
    // Under the root of a two-way map: the side asked for, else the side its branch was on.
    let side_of_a = element(&doc, &a).register("mindMapBranchSide").cloned().unwrap();
    run(&mut doc, "mindmap.move", json!({ "node": a1, "parent": root }));
    assert_eq!(element(&doc, &a1).register("mindMapBranchSide"), Some(&side_of_a));
    run(&mut doc, "mindmap.move", json!({ "node": a1, "parent": root, "side": "left" }));
    assert_eq!(element(&doc, &a1).register("mindMapBranchSide"), Some(&json!("left")));
    assert!(center(&doc, &a1).0 < center(&doc, &root).0, "drawn on the left");
    run(&mut doc, "mindmap.move", json!({ "node": c, "parent": root, "side": "right" }));
    assert!(center(&doc, &c).0 > center(&doc, &root).0, "drawn on the right");
}

#[test]
fn a_map_growing_down_reorders_along_its_rows() {
    let mut doc = board();
    let (root, a, b, c, _, _) = map(&mut doc, "down");
    run(&mut doc, "mindmap.move", json!({ "node": c, "parent": root, "index": 0 }));
    assert_eq!(kids(&doc, &root), [c.clone(), a.clone(), b.clone()]);
    assert!(center(&doc, &c).0 < center(&doc, &a).0 && center(&doc, &a).0 < center(&doc, &b).0, "left to right in the new order");
}

/// A map built by an agent, as the hand tests build it, then moved by the person: root "Plan"
/// growing right with `siblings` children, the first of them with two children of its own.
fn agents_map(doc: &mut BoardDocument, siblings: usize) -> (String, Vec<String>) {
    let agent = Origin::agent("agent:test");
    let made = doc
        .execute_as(
            "element.add",
            json!({ "elements": [{ "kind": "shape", "shapeStyle": "mind-node", "mindMapDirection": "right", "position": [120, 300], "size": [160, 60], "text": "Plan" }] }),
            &agent,
        )
        .unwrap();
    let root = made["created"][0].as_str().unwrap().to_owned();
    let add = |doc: &mut BoardDocument, node: &str, text: String| {
        doc.execute_as("mindmap.addChild", json!({ "node": node, "text": text }), &agent).unwrap()["node"].as_str().unwrap().to_owned()
    };
    let mut nodes = Vec::new();
    for i in 0..siblings {
        nodes.push(add(doc, &root, format!("N{i}")));
    }
    let first = nodes[0].clone();
    for i in 0..2 {
        nodes.push(add(doc, &first, format!("N0.{i}")));
    }
    (root, nodes)
}

/// The hand check `mind-drag-parent`, which was flaky: after the person's `mindmap.move` and one
/// Undo, the whole state is the state before — parent, sibling order, every place and branch —
/// for maps of one to six siblings, every node moved under every other node it may go under (at
/// the end and first), and again after a Redo and a second Undo, many times on the same board.
#[test]
fn one_person_undo_of_a_move_gives_back_the_whole_state_before_whatever_the_siblings() {
    let person = Origin::person("person:test");
    for siblings in 1..=6 {
        let mut doc = board();
        let (root, nodes) = agents_map(&mut doc, siblings);
        let start = state(&doc);
        let mut everyone = vec![root.clone()];
        everyone.extend(nodes.iter().cloned());
        for node in &nodes {
            for target in &everyone {
                for index in [None, Some(0)] {
                    let mut params = json!({ "node": node, "parent": target });
                    if let Some(index) = index {
                        params["index"] = json!(index);
                    }
                    let before = state(&doc);
                    let kids_before: Vec<_> = everyone.iter().map(|id| kids(&doc, id)).collect();
                    let Ok(_) = doc.execute_as("mindmap.move", params.clone(), &person) else {
                        assert_eq!(state(&doc), before, "a refused move changes nothing: {params}");
                        continue;
                    };
                    let after = state(&doc);
                    if after == before {
                        // Where it already is: no step to take back (the editor sends none, `dropKeeps`).
                        continue;
                    }
                    for _ in 0..3 {
                        let undone = doc.execute_as("edit.undo", json!({}), &person).unwrap();
                        assert_eq!(undone["done"], json!(true), "{siblings} siblings, {params}");
                        assert_eq!(state(&doc), before, "{siblings} siblings: one Undo of {params} gives back the state before");
                        let kids_now: Vec<_> = everyone.iter().map(|id| kids(&doc, id)).collect();
                        assert_eq!(kids_now, kids_before, "{siblings} siblings: the same order after the Undo of {params}");
                        doc.execute_as("edit.redo", json!({}), &person).unwrap();
                        assert_eq!(state(&doc), after, "{siblings} siblings: Redo of {params} gives the moved state");
                    }
                    doc.execute_as("edit.undo", json!({}), &person).unwrap();
                    assert_eq!(state(&doc), before);
                    assert_eq!(parent(&doc, node), kids_before.iter().zip(&everyone).find(|(kids, _)| kids.contains(node)).map(|(_, id)| id.clone()));
                }
            }
        }
        assert_eq!(state(&doc), start, "{siblings} siblings: the board is as the agent made it");
    }
}
