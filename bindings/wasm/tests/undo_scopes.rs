//! Undo scopes (KitModel 1.1 M12a, engine rule E14a): the person's Undo takes back only the person's
//! steps and an agent's only the agent's, whichever is on top; `edit.undo` and `edit.redo` work in
//! the scope their `scope` parameter names, else the runner's. An undo back to what the file holds
//! leaves nothing unsaved (E4), and one step alone can be taken back (E14b).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::{ObjectId, Origin};
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

fn board() -> BoardDocument {
    BoardDocument::create("Plan.kboard", 1920, 1080).unwrap()
}

fn agent() -> Origin {
    Origin::agent("agent:test")
}

/// Creates one shape as `origin` and returns its id.
fn shape(doc: &mut BoardDocument, x: f64, origin: Option<&Origin>) -> String {
    // An agent's command names its page (decision D17); the person's may too.
    let page = doc.model().pages()[0].id.as_str().to_owned();
    let params =
        |page: String| json!({ "page": page, "elements": [{ "kind": "shape", "frame": { "x": x, "y": 10.0, "width": 40.0, "height": 30.0 } }] });
    // An agent names the page `page:…` and reads the new element as `shape:…`, as it reads them.
    let created = match origin {
        Some(origin) => doc.execute_as("element.add", params(format!("page:{page}")), origin).unwrap(),
        None => doc.execute("element.add", params(page)).unwrap(),
    };
    let id = created["ids"][0].as_str().unwrap();
    id.strip_prefix("shape:").unwrap_or(id).to_owned()
}

fn has(doc: &BoardDocument, id: &str) -> bool {
    doc.model().element(&ObjectId::from_string(id)).is_some()
}

fn done(answer: Value) -> bool {
    answer["done"].as_bool().unwrap()
}

#[test]
fn the_persons_undo_keeps_the_agents_edit() {
    let mut doc = board();
    let mine = shape(&mut doc, 10.0, None);
    let theirs = shape(&mut doc, 100.0, Some(&agent()));
    assert!(done(doc.execute("edit.undo", json!({})).unwrap()));
    assert!(!has(&doc, &mine), "the person's Undo takes back the person's step");
    assert!(has(&doc, &theirs), "and keeps the agent's step on top of it");
    assert!(!done(doc.execute("edit.undo", json!({})).unwrap()), "the person has no other step");
    assert!(has(&doc, &theirs));
}

#[test]
fn an_agent_scope_undo_takes_back_the_agents_edit() {
    let mut doc = board();
    let theirs = shape(&mut doc, 100.0, Some(&agent()));
    assert!(!doc.disabled_commands().contains(&"edit.undo".to_owned()), "Undo is offered while only the agent has a step");
    assert!(done(doc.execute("edit.undo", json!({ "scope": "agent" })).unwrap()));
    assert!(!has(&doc, &theirs));
    assert!(done(doc.execute("edit.redo", json!({ "scope": "agent" })).unwrap()));
    assert!(has(&doc, &theirs));
    // Run as the agent with no scope: the agent's own step.
    assert!(done(doc.execute_as("edit.undo", json!({}), &agent()).unwrap()));
    assert!(!has(&doc, &theirs));
}

#[test]
fn an_agent_undo_under_the_persons_later_step_keeps_the_persons_edit() {
    let mut doc = board();
    let theirs = shape(&mut doc, 100.0, Some(&agent()));
    let mine = shape(&mut doc, 10.0, None);
    assert!(done(doc.execute_as("edit.undo", json!({}), &agent()).unwrap()));
    assert!(!has(&doc, &theirs), "the agent's undo takes back its own step");
    assert!(has(&doc, &mine), "and keeps the person's later one");
    assert!(doc.execute("edit.undo", json!({ "scope": "nobody" })).is_err(), "a scope is the person's or the agent's");
}

// regressions/issue-failed-run-undo
#[test]
fn an_undo_back_to_the_save_leaves_nothing_unsaved() {
    let mut doc = board();
    shape(&mut doc, 10.0, Some(&agent()));
    assert!(doc.dirty());
    // A save whose write failed is none.
    doc.save(None).unwrap();
    doc.save_dropped();
    assert!(doc.dirty());
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());

    // A second step that is taken back, as a failed run is: the first is still the agent's to undo.
    let again = json!({ "scope": "agent" });
    shape(&mut doc, 100.0, Some(&agent()));
    assert!(doc.dirty());
    assert!(done(doc.execute("edit.undo", again.clone()).unwrap()));
    assert!(!doc.dirty(), "the board is what its file holds");
    assert!(done(doc.execute("edit.redo", again.clone()).unwrap()));
    assert!(doc.dirty());
    assert!(done(doc.execute("edit.undo", again.clone()).unwrap()));
    assert!(!doc.dirty());
    assert!(done(doc.execute("edit.undo", again.clone()).unwrap()), "the step before the save");
    assert!(doc.dirty(), "the file holds what was undone");
    assert!(done(doc.execute("edit.redo", again).unwrap()));
    assert!(!doc.dirty());
    shape(&mut doc, 200.0, None);
    assert!(doc.dirty());
}

#[test]
fn the_last_value_of_a_gesture_is_taken_back_alone() {
    let mut doc = board();
    let id = shape(&mut doc, 10.0, None);
    let run = |doc: &mut BoardDocument, command: &str, params: Value| doc.execute(command, params).map(|_| ());
    kition_kit::testing::check_take_back(
        &mut doc,
        |doc| run(doc, "element.move", json!({ "ids": [id], "delta": [50, 0] })),
        |doc| run(doc, "element.style", json!({ "ids": [id], "style": { "opacity": 0.5 } })),
    )
    .unwrap();
}
