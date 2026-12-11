//! The kit's own agent check is an allow-list (kition-plan `standards/agent-interface.md`,
//! section 4): every engine command is in exactly one of the agent's set below, the shared list
//! (commands kition-sdk gives every kit or keeps from agents itself), or `agent.editorOnly` in
//! `kit.json`; a new command fails here until it is placed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::Value;

/// What an agent writes and reads with, by id.
const AGENT: &[&str] = &[
    "edit.duplicate",
    "edit.delete",
    "element.add",
    "element.set",
    "element.transform",
    "element.reparent",
    "element.style",
    "element.setText",
    "text.mark",
    "connector.add",
    "template.insert",
    "card.add",
    "image.insert",
    "connector.bind",
    "connector.setLabel",
    "connector.setWaypoints",
    "connector.getRoute",
    "card.setTarget",
    "image.setAlt",
    "frame.fit",
    "arrange.group",
    "arrange.ungroup",
    "arrange.bringToFront",
    "arrange.bringForward",
    "arrange.sendBackward",
    "arrange.sendToBack",
    "element.lock",
    "arrange.align",
    "arrange.distribute",
    "layout.stack",
    "layout.apply",
    "diagram.add",
    "diagram.import",
    "diagram.getPreview",
    "layout.mindmap",
    "mindmap.addChild",
    "mindmap.addSibling",
    "mindmap.collapse",
    "mindmap.setDirection",
    "mindmap.move",
    "page.add",
    "page.rename",
    "page.duplicate",
    "page.delete",
    "page.move",
    "file.properties",
    "link.retarget",
];

/// What kition-sdk owns: the shared comment commands, the undo and redo of the caller's own
/// steps, and the reads the tools cover (`file.inspect`, `file.render`, `file.export`, closed
/// to agents by the SDK's default).
const SHARED: &[&str] = &[
    "comment.list",
    "comment.add",
    "comment.reply",
    "comment.edit",
    "comment.resolve",
    "edit.undo",
    "edit.redo",
    "file.inspect",
    "file.render",
    "file.export",
];

#[test]
fn every_command_is_in_exactly_one_of_the_agents_set_the_shared_list_and_editor_only() {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let editor_only: BTreeSet<&str> =
        manifest["agent"]["editorOnly"].as_object().unwrap().keys().filter(|key| !key.contains('#')).map(String::as_str).collect();
    let doc = BoardDocument::create("Sets.kboard", 800, 600).unwrap();
    let commands: BTreeSet<String> = doc.commands().into_iter().map(|command| command.id).collect();
    let mut wrong = Vec::new();
    for command in &commands {
        let places = [AGENT.contains(&command.as_str()), SHARED.contains(&command.as_str()), editor_only.contains(command.as_str())];
        if places.iter().filter(|placed| **placed).count() != 1 {
            wrong.push(format!("{command}: agent {}, shared {}, editorOnly {}", places[0], places[1], places[2]));
        }
    }
    for listed in AGENT.iter().chain(SHARED).chain(editor_only.iter()) {
        if !commands.contains(*listed) {
            wrong.push(format!("{listed} is listed but is no command"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
