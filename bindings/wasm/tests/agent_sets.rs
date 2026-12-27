//! The kit's own agent check is an allow-list (the agent interface standard, kition-sdk
//! `docs/standards/agent-interface.md`, T8): every engine command is in exactly one of the
//! agent's set below, the shared list (commands kition-sdk gives every kit or keeps from agents
//! itself), or `agent.editorOnly` in `kit.json`; a new command fails here until it is placed.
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
    "diagram.addPreset",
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
    "comment.move",
    "comment.delete",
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

/// Through the person's editor (`ai/commands`, `ai/run`) an agent meets the face the headless kit
/// gives it: the editor's own commands (`agent.editorOnly`) are not offered, and a step that names
/// one as the agent is refused, saying what to use instead.
#[test]
fn through_the_editor_an_agent_is_not_offered_the_editors_commands_and_is_refused_them() {
    use kition_kit::kdm::Origin;
    use kition_kit::session::KitSessionDocument;
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let editor_only: BTreeSet<&str> =
        manifest["agent"]["editorOnly"].as_object().unwrap().keys().filter(|key| !key.contains('#')).map(String::as_str).collect();
    let mut doc = BoardDocument::create("Face.kboard", 800, 600).unwrap();
    let offered: BTreeSet<String> = doc.agent_commands().into_iter().map(|command| command.id).collect();
    let all: BTreeSet<String> = doc.commands().into_iter().map(|command| command.id).collect();
    for command in &all {
        assert_eq!(offered.contains(command), !editor_only.contains(command.as_str()), "{command}");
    }
    let page = format!("page:{}", doc.model().pages()[0].id.as_str());
    let made = doc
        .execute_as(
            "element.add",
            serde_json::json!({ "page": page, "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 40, "height": 30 } }] }),
            &Origin::agent("agent:test"),
        )
        .unwrap();
    let refused = doc.execute_as("edit.copy", serde_json::json!({ "ids": [made["ids"][0]] }), &Origin::agent("agent:test")).unwrap_err();
    assert!(refused.starts_with("not-allowed: `edit.copy` is the editor's") && refused.contains("edit.duplicate"), "{refused}");
    // The person's editor runs it as before.
    let id = made["ids"][0].as_str().unwrap().strip_prefix("shape:").unwrap();
    assert!(doc.execute("edit.copy", serde_json::json!({ "ids": [id] })).is_ok());
}
