//! The seven comment commands as an agent runs them, in every kit alike (KitCommon CM-C2a), through
//! kition-sdk's shared contract (`kition_headless::comments_ready`) against the backend
//! `kition-board` serves: a thread on elements, moved to a point of the page, and `orphaned` once
//! its element is gone (case `board.review.comments/agent`).
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::Path;
use std::sync::Arc;

use kition_board_kit::BoardDocument;
use kition_headless::comments_ready::{self, CommentPlace, CommentPlaces, Comments, Orphan, Selection};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::session::KitSessionDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");

/// The page of `conformance/basic.kboard`, and the node "Plan" on it, as the editor names them.
const PAGE: &str = "01a18a90-f63c-76bf-bdef-245dd84b017f";
const NODE: &str = "01a18a90-f63e-7428-86a6-6e44f54b183d";

fn kit() -> Headless<BoardDocument> {
    let info = KitInfo::from_manifest(MANIFEST, kition_board_kit::SANDBOXED, kition_board_kit::EDITOR_STATE).unwrap();
    Headless::<BoardDocument>::with_kdm_state_port(info)
        .with_file_identity(FileIdentity::Embedded(Arc::new(kition_board::BoardFiles)))
        .with_document_data()
}

/// The thread's page is filled in from its element. An agent names both by their type (`shape:…`).
fn places() -> CommentPlaces {
    let (page, node) = (format!("page:{PAGE}"), format!("shape:{NODE}"));
    let on_node = |id: &str| json!({ "ids": [id], "point": { "x": 20, "y": 10 }, "quote": "Plan" });
    let on_page = |id: &str| json!({ "page": id, "point": { "x": 700, "y": 40 } });
    let mut listed = on_node(&node);
    listed["page"] = json!(page);
    CommentPlaces {
        anchor: CommentPlace { listed, editor: Some(on_node(NODE)), ..CommentPlace::new(on_node(&node)) },
        elsewhere: CommentPlace { editor: Some(on_page(PAGE)), ..CommentPlace::new(on_page(&page)) },
        orphan: Orphan::After(vec![("edit.delete".to_owned(), json!({ "ids": [node] }))]),
    }
}

#[test]
fn an_agents_comments_are_as_in_every_kit() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    kition_board_kit::fonts_from_package();
    kition_headless::give_resources::<BoardDocument>(repo).unwrap();
    let comments = Comments {
        file: "basic.kboard",
        places: |_| Ok(places()),
        select: Selection::Never("a board keeps no selection: the page its editor shows is where an anchor without elements would go"),
        role: |doc: &mut BoardDocument, role| doc.session_mut().set_comment_role(role),
        undoes: true,
    };
    if let Err(failures) = comments_ready::check(MANIFEST, repo, kit, comments) {
        panic!("{failures:#?}");
    }
}
