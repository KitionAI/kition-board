//! Comment threads on a board (KitModel M23, KitCommon CM-C; cases `board.review.comments/*`):
//! a thread on an element or a point of a page, replies, edits by the author only, resolve,
//! move, delete; the thread follows its element as it moves, is kept in the saved file, survives
//! the element's deletion as `orphaned`, and is written as its caller. The commands are the SDK's shared ones
//! (`kition_kit::comments`: `thread:…` and `comment:…` ids, `{id}` answers) with the board's anchor.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

fn board() -> BoardDocument {
    BoardDocument::create("Plan.kboard", 1920, 1080).unwrap()
}

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn fails(doc: &mut BoardDocument, command: &str, params: Value, code: &str) -> String {
    let error = doc.execute(command, params.clone()).err().unwrap_or_else(|| panic!("{command} {params} should fail"));
    assert!(error.starts_with(code), "{command} {params}: {error}");
    error
}

fn shape(doc: &mut BoardDocument, x: f64, y: f64) -> String {
    let made = run(
        doc,
        "element.add",
        json!({ "elements": [{ "kind": "shape", "frame": { "x": x, "y": y, "width": 100, "height": 60 }, "text": "Idea" }] }),
    );
    made["ids"][0].as_str().unwrap().to_owned()
}

fn page(doc: &BoardDocument) -> String {
    doc.model().pages()[0].id.as_str().to_owned()
}

fn threads(doc: &mut BoardDocument) -> Vec<Value> {
    run(doc, "comment.list", json!({}))["threads"].as_array().unwrap().clone()
}

/// An anchor with its point's coordinates as plain numbers (however the register stored them).
fn anchor_of(thread: &Value) -> Value {
    let mut anchor = thread["anchor"].clone();
    if let Some(point) = anchor.get_mut("point") {
        *point = json!({ "x": point["x"].as_f64().unwrap(), "y": point["y"].as_f64().unwrap() });
    }
    anchor
}

/// The id of the `n`th comment of the first thread.
fn comment(doc: &mut BoardDocument, n: usize) -> String {
    threads(doc)[0]["comments"][n]["id"].as_str().unwrap().to_owned()
}

fn bodies(thread: &Value) -> Vec<String> {
    thread["comments"].as_array().unwrap().iter().map(|comment| comment["body"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_thread_on_an_element_takes_replies_edits_resolve_and_delete() {
    let mut doc = board();
    let a = shape(&mut doc, 100.0, 100.0);
    let page = page(&doc);
    let added = run(
        &mut doc,
        "comment.add",
        json!({ "anchor": { "ids": [a], "point": { "x": 20, "y": 10 }, "label": "Idea" }, "body": "Why this?", "author": "person:ann", "name": "Ann", "created": "2026-12-03T09:00:00Z" }),
    );
    let thread = added["id"].as_str().unwrap().to_owned();
    assert!(thread.starts_with("thread:"), "{thread}");
    let first = comment(&mut doc, 0);
    let listed = threads(&mut doc);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["id"], json!(thread));
    assert_eq!(anchor_of(&listed[0]), json!({ "ids": [a], "page": page, "point": { "x": 20.0, "y": 10.0 }, "label": "Idea" }));
    // The page it shows on is its anchor's page.
    assert_eq!(listed[0]["anchor"]["page"], json!(page));
    assert_eq!(listed[0]["orphaned"], Value::Null);
    assert_eq!(listed[0]["resolved"], json!(false));
    assert_eq!(
        listed[0]["comments"][0],
        json!({ "id": first, "author": "person:ann", "name": "Ann", "body": "Why this?", "created": "2026-12-03T09:00:00Z" })
    );

    let reply = run(&mut doc, "comment.reply", json!({ "id": thread, "body": "Because.", "author": "person:bob" }));
    let second = reply["id"].as_str().unwrap().to_owned();
    assert_eq!(second, comment(&mut doc, 1));
    assert_eq!(bodies(&threads(&mut doc)[0]), ["Why this?", "Because."]);
    // A comment written without `created` is dated now.
    let created = threads(&mut doc)[0]["comments"][1]["created"].as_str().unwrap().to_owned();
    assert!(created.len() == 20 && created.ends_with('Z') && created.as_str() > "2026-01-01", "{created}");

    run(&mut doc, "comment.edit", json!({ "id": first, "body": "Why this shape?", "author": "person:ann" }));
    assert_eq!(bodies(&threads(&mut doc)[0]), ["Why this shape?", "Because."]);

    run(&mut doc, "comment.resolve", json!({ "id": thread }));
    assert_eq!(threads(&mut doc)[0]["resolved"], json!(true));
    assert_eq!(run(&mut doc, "comment.list", json!({ "resolved": false }))["threads"], json!([]));
    run(&mut doc, "comment.resolve", json!({ "id": thread, "resolved": false }));
    assert_eq!(threads(&mut doc)[0]["resolved"], json!(false));

    run(&mut doc, "comment.delete", json!({ "id": second }));
    assert_eq!(bodies(&threads(&mut doc)[0]), ["Why this shape?"]);
    run(&mut doc, "comment.delete", json!({ "id": thread }));
    assert!(threads(&mut doc).is_empty());
    fails(&mut doc, "comment.reply", json!({ "id": thread, "body": "Late" }), "not-found");
    // The element was never touched.
    assert!(doc.model().element(&kition_kit::kdm::ObjectId::from_string(&a)).is_some());
}

#[test]
fn a_thread_follows_its_element_and_is_orphaned_when_it_goes() {
    let mut doc = board();
    let a = shape(&mut doc, 100.0, 100.0);
    let thread = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "point": { "x": 100, "y": 0 } }, "body": "Corner" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = threads(&mut doc)[0]["anchor"].clone();
    run(&mut doc, "element.move", json!({ "ids": [a], "delta": [300, 200] }));
    let after = threads(&mut doc);
    // The anchor names the element and a point on it: where the element goes, the thread goes.
    assert_eq!(after[0]["anchor"], before, "moving the element leaves the anchor as it was");
    assert_eq!(after[0]["anchor"]["page"], json!(page(&doc)));
    let moved = doc.model().element(&kition_kit::kdm::ObjectId::from_string(&a)).unwrap().position.unwrap();
    assert_eq!((moved.x, moved.y), (400.0, 300.0));

    run(&mut doc, "edit.delete", json!({ "ids": [a] }));
    let gone = threads(&mut doc);
    assert_eq!(gone[0]["id"], json!(thread));
    assert_eq!(gone[0]["orphaned"], json!(true), "{gone:?}");
    // The thread stays, on an element that is gone (orphaned).
    assert!(doc.model().element(&kition_kit::kdm::ObjectId::from_string(gone[0]["anchor"]["ids"][0].as_str().unwrap())).is_none(), "{gone:?}");
    // Undo brings the element back, and the thread is on it again.
    KitSessionDocument::undo(&mut doc).unwrap();
    let back = threads(&mut doc);
    assert!(doc.model().element(&kition_kit::kdm::ObjectId::from_string(back[0]["anchor"]["ids"][0].as_str().unwrap())).is_some());
    assert_eq!(back[0]["anchor"]["page"], json!(page(&doc)));
    assert_eq!(back[0]["orphaned"], Value::Null);
}

#[test]
fn a_thread_on_a_point_of_a_page_and_moved_to_an_element() {
    let mut doc = board();
    let page = page(&doc);
    let other = run(&mut doc, "page.add", json!({ "name": "Other" }))["id"].as_str().unwrap().to_owned();
    let thread = run(&mut doc, "comment.add", json!({ "anchor": { "page": other, "point": { "x": 40, "y": 50 } }, "body": "Empty here" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(anchor_of(&threads(&mut doc)[0]), json!({ "page": other, "point": { "x": 40.0, "y": 50.0 } }));
    // The page a thread shows on is its anchor's.
    assert_eq!(threads(&mut doc).iter().filter(|thread| thread["anchor"]["page"] == json!(page)).count(), 0);
    assert_eq!(threads(&mut doc).iter().filter(|thread| thread["anchor"]["page"] == json!(other)).count(), 1);
    let a = shape(&mut doc, 0.0, 0.0);
    run(&mut doc, "comment.move", json!({ "id": thread, "anchor": { "ids": [a] } }));
    let moved = threads(&mut doc);
    assert_eq!(moved[0]["anchor"], json!({ "ids": [a], "page": page }));
    assert_eq!(moved[0]["anchor"]["page"], json!(page));
}

#[test]
fn anchors_and_comments_are_checked() {
    let mut doc = board();
    let a = shape(&mut doc, 0.0, 0.0);
    let page = page(&doc);
    let other = run(&mut doc, "page.add", json!({ "name": "Other" }))["id"].as_str().unwrap().to_owned();
    fails(&mut doc, "comment.add", json!({ "body": "Where?" }), "invalid-params");
    fails(&mut doc, "comment.add", json!({ "anchor": {}, "body": "Where?" }), "invalid-params");
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": ["missing"] }, "body": "Where?" }), "not-found");
    fails(&mut doc, "comment.add", json!({ "anchor": { "page": "missing", "point": { "x": 0, "y": 0 } }, "body": "Where?" }), "not-found");
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "page": other }, "body": "Where?" }), "invalid-params");
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "range": { "start": 0, "end": 1 } }, "body": "Text" }), "invalid-params");
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": [a] }, "body": "   " }), "invalid-params");
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "point": { "x": 1e300, "y": 0 } }, "body": "Far" }), "invalid-params");
    fails(&mut doc, "comment.reply", json!({ "id": a, "body": "An element is no thread" }), "invalid-params");
    fails(&mut doc, "comment.reply", json!({ "id": format!("thread:{a}"), "body": "An element is no thread" }), "not-found");
    // Nothing was written by the refused calls.
    assert!(threads(&mut doc).is_empty());
    let thread = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "page": page }, "body": "Fine" }))["id"].as_str().unwrap().to_owned();
    assert!(thread.starts_with("thread:"));
    fails(&mut doc, "comment.delete", json!({ "id": "comment:missing" }), "not-found");
    fails(&mut doc, "comment.edit", json!({ "id": "comment:missing", "body": "x" }), "not-found");
}

#[test]
fn a_thread_on_words_of_an_element_carries_them_as_its_quote() {
    // comments-by-hand-1216, H1: the person selected words in a sticky note's text; the thread is on
    // the note and carries those words, and keeps them as the note moves and is saved.
    let mut doc = board();
    let a = shape(&mut doc, 100.0, 100.0);
    let page = page(&doc);
    let thread = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "quote": "Idea", "label": "Idea" }, "body": "Which idea?" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let listed = threads(&mut doc);
    assert_eq!(anchor_of(&listed[0]), json!({ "ids": [a], "page": page, "quote": "Idea", "label": "Idea" }));
    run(&mut doc, "element.move", json!({ "ids": [a], "delta": [40, 0] }));
    assert_eq!(threads(&mut doc)[0]["anchor"]["quote"], json!("Idea"));
    let mut reopened = BoardDocument::open("Plan.kboard", &doc.save(None).unwrap()).unwrap();
    assert_eq!(threads(&mut reopened)[0]["anchor"]["quote"], json!("Idea"));
    // Moved to other elements, a thread takes the quote it is given (none: none).
    run(&mut doc, "comment.move", json!({ "id": thread, "anchor": { "ids": [a] } }));
    assert_eq!(threads(&mut doc)[0]["anchor"].get("quote"), None);
    // A quote is words of an element's text: not on a point of a page, not empty, not too long.
    fails(
        &mut doc,
        "comment.add",
        json!({ "anchor": { "page": page, "point": { "x": 0, "y": 0 }, "quote": "Idea" }, "body": "Here" }),
        "invalid-params",
    );
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "quote": 7 }, "body": "Here" }), "invalid-params");
    fails(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "quote": "x".repeat(2001) }, "body": "Here" }), "invalid-params");
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a], "quote": "  " }, "body": "Blank" }));
    assert_eq!(threads(&mut doc)[1]["anchor"].get("quote"), None);
}

#[test]
fn a_comment_is_written_as_its_caller_and_changed_by_its_author_only() {
    let mut doc = board();
    let a = shape(&mut doc, 0.0, 0.0);
    // A commenter (another principal than the page's own person): written as them, never as someone else.
    let carol = Origin::person("person:carol");
    let added = doc.execute_as("comment.add", json!({ "anchor": { "ids": [a] }, "body": "From Carol" }), &carol).unwrap();
    let thread = added["id"].as_str().unwrap().to_owned();
    let first = comment(&mut doc, 0);
    assert_eq!(threads(&mut doc)[0]["comments"][0]["author"], json!("person:carol"));
    // A caller that is not a person never writes as someone else (the shared contract lets a
    // person, the host's own, name the principal it writes as).
    let error = doc
        .execute_as("comment.reply", json!({ "id": thread, "body": "As Dave", "author": "person:dave" }), &Origin::agent("agent:helper"))
        .unwrap_err();
    assert!(error.starts_with("invalid-params") && error.contains("caller"), "{error}");
    // Another person does not change Carol's comment; Carol does.
    let dave = Origin::person("person:dave");
    let error = doc.execute_as("comment.edit", json!({ "id": first, "body": "Dave's words" }), &dave).unwrap_err();
    assert!(error.starts_with("invalid-params") && error.contains("only its author"), "{error}");
    doc.execute_as("comment.edit", json!({ "id": first, "body": "Carol's words" }), &carol).unwrap();
    assert_eq!(bodies(&threads(&mut doc)[0]), ["Carol's words"]);
    // An agent writes as itself.
    let agent = Origin::agent("agent:helper");
    doc.execute_as("comment.reply", json!({ "id": thread, "body": "Noted" }), &agent).unwrap();
    assert_eq!(threads(&mut doc)[0]["comments"][1]["author"], json!("agent:helper"));
}

#[test]
fn threads_are_saved_with_the_board_and_undone_as_one_step() {
    let mut doc = board();
    let a = shape(&mut doc, 0.0, 0.0);
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a] }, "body": "Keep me", "created": "2026-12-03T10:00:00Z" }));
    let listed = threads(&mut doc);
    let mut reopened = BoardDocument::open("Plan.kboard", &doc.save(None).unwrap()).unwrap();
    assert_eq!(threads(&mut reopened), listed, "the saved board keeps its threads");
    // The comment is one undo step of the person, and Redo puts it back.
    KitSessionDocument::undo(&mut doc).unwrap();
    assert!(threads(&mut doc).is_empty());
    KitSessionDocument::redo(&mut doc).unwrap();
    assert_eq!(bodies(&threads(&mut doc)[0]), ["Keep me"]);
}

#[test]
fn comment_navigation_uses_the_listed_anchors_without_writing() -> Result<(), String> {
    let mut doc = board();
    let page = page(&doc);
    for x in [1, 2] {
        doc.execute("comment.add", json!({"body":format!("Review {x}"), "anchor":{"page":page,"point":{"x":x,"y":24}}}))?;
    }
    let commands = doc.commands();
    for id in ["comment.goto", "comment.next", "comment.previous"] {
        assert!(commands.iter().any(|c| c.id == id && !c.mutates && c.enabled), "{id}");
        assert!(!doc.agent_commands().iter().any(|c| c.id == id), "{id} is for the editor");
    }
    let before = doc.execute("comment.list", json!({}))?;
    let first = &before["threads"][0];
    let second = &before["threads"][1];
    assert_ne!(first["id"], second["id"]);
    let visit = doc.execute("comment.goto", json!({"id":first["id"]}))?;
    assert_eq!(visit, json!({"id":first["id"],"anchor":first["anchor"]}));
    assert_eq!(doc.execute("comment.previous", json!({"id":first["id"]}))?["anchor"], second["anchor"]);
    assert_eq!(doc.execute("comment.next", json!({"id":second["id"]}))?["id"], first["id"]);
    assert!(doc.execute("comment.goto", json!({"id":"missing"})).is_err());
    assert_eq!(doc.execute("comment.list", json!({}))?, before);
    Ok(())
}

/// A commenter's thread lives in the stored KDM state alone (a read-only document's file is never
/// written, Kit UI protocol UI-R7): opened again with the file unchanged since (`fileUnchanged`),
/// the KDM state's threads stay; with a file changed since, the file wins, its comments with it.
#[test]
fn a_commenters_thread_in_the_stored_kdm_state_stays_while_the_file_is_unchanged() {
    let mut doc = board();
    let a = shape(&mut doc, 100.0, 100.0);
    let b = shape(&mut doc, 400.0, 100.0);
    run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a] }, "body": "In the file" }));
    let bytes = doc.save(None).unwrap();
    let mut commenter = BoardDocument::open("Plan.kboard", &bytes).unwrap();
    let theirs = run(&mut commenter, "comment.add", json!({ "anchor": { "ids": [b] }, "body": "Can it wait?" }));
    let snapshot = kition_kit::session::__snapshot(&commenter).unwrap();

    let mut kept = BoardDocument::open_with_kdm_state_keeping("Plan.kboard", &bytes, &snapshot, &[], true).unwrap();
    let listed = threads(&mut kept);
    assert_eq!(listed.iter().map(|thread| bodies(thread)[0].clone()).collect::<Vec<_>>(), ["In the file", "Can it wait?"]);
    assert!(listed.iter().any(|thread| thread["id"] == theirs["id"]));

    let mut file_wins = BoardDocument::open_with_kdm_state_keeping("Plan.kboard", &bytes, &snapshot, &[], false).unwrap();
    assert_eq!(threads(&mut file_wins).iter().map(|thread| bodies(thread)[0].clone()).collect::<Vec<_>>(), ["In the file"]);
}
