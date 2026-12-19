//! `template.instantiate` (`KitTemplates 1.0`, the kits' engine row of section 12) on the board kit,
//! as a host calls it: kition-headless's conformance check (`template_ready`) with sample boards.
//! A `.kboard` embeds its KDM state, so a new board made from one is a fork under a new internal id
//! with no history (TI1, `BoardDocument::fork_file`); the comments a template holds are left out
//! by default and kept on request (TI4); a file of another format and a package of another kit's
//! document are refused, and an existing target is never replaced (TI6). The page's steps
//! (`BoardDocument::fork_file` and `instantiate_format`) are checked on the same samples
//! (`check_with_page`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;

use kition_board::BoardFiles;
use kition_board_kit::BoardDocument;
use kition_headless::template_ready::{self, Page, Template, TemplateProbe};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");

/// The comments a board holds: `Comment` objects in its embedded KDM state.
struct Probe;

impl TemplateProbe for Probe {
    fn comments(&self, file: &[u8], _format: &str) -> Result<usize, String> {
        template_ready::kdm_comments(&BoardFiles, file)
    }
}

/// A board with two shapes: a template with no comments.
fn plan() -> Vec<u8> {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    doc.execute(
        "element.add",
        json!({ "elements": [
            { "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "Goal" },
            { "kind": "shape", "frame": { "x": 300, "y": 0, "width": 160, "height": 100 }, "text": "Steps" },
        ] }),
    )
    .unwrap();
    doc.save(None).unwrap()
}

/// A board with a shape that carries one comment.
fn reviewed() -> Vec<u8> {
    let mut doc = BoardDocument::create("Review.kboard", 1920, 1080).unwrap();
    let made = doc
        .execute(
            "element.add",
            json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "Fill in" }] }),
        )
        .unwrap();
    doc.execute("comment.add", json!({ "anchor": { "ids": [made["ids"][0].clone()] }, "body": "Replace this with the week's goal." })).unwrap();
    doc.save(None).unwrap()
}

#[test]
fn boards_instantiate_as_templates_by_the_rules() {
    let templates = [Template::new("plan.kboard", plan()), Template::new("review.kboard", reviewed()).comments(1)];
    let kit = || {
        let info = KitInfo::from_manifest(MANIFEST, kition_board_kit::SANDBOXED, kition_board_kit::EDITOR_STATE).unwrap();
        Headless::<BoardDocument>::with_kdm_state_port(info).with_file_identity(FileIdentity::Embedded(Arc::new(BoardFiles))).with_document_data()
    };
    if let Err(failures) = template_ready::check_with_page(MANIFEST, &templates, &Probe, Page::of::<BoardDocument>(), kit) {
        panic!("template.instantiate breaks the rules:\n{}", failures.join("\n"));
    }
}
