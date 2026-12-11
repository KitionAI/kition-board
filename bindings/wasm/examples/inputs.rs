//! Writes the boards the eval cases start from (`cases/*/*/input/*.kboard`) with the kit's own
//! commands and writer, and the ids each case names:
//!
//! - `board.agent.act/ship-step`, `board.agent.conversation/backlog-frame` and
//!   `board.agent.observe/frame-title` (`plan.kboard`): the conformance board `basic.kboard` (a
//!   frame "Sprint" with the flow nodes "Plan" and "Build", connected);
//! - `board.agent.recover/disconnected-flow` (`flow.kboard`): `check-disconnected-node.kboard` (the
//!   flow nodes "Plan" and "Build", not connected);
//! - `board.agent.context/two-pages-one-run` (`retro.kboard`): a board "retro" of 1920 x 1080 with
//!   the page "Plan" (the board of `basic.kboard`) and the page "Retro" (a frame "Went well" holding
//!   a sticky note "Demo").
//!
//! `cargo run -p kition-board-kit --example inputs -- .` (from the repository root). The editor's
//! sample, [`sample`], is here too; `examples/sample.rs` writes it.
//! `bindings/wasm/tests/committed_boards.rs` checks the committed files are these boards.

#[path = "checks.rs"]
#[allow(dead_code)]
pub mod checks;

use checks::{Ids, UNSIZED, all_created, board, sprint, text_at};
use kition_kit::KitDocument;
use serde_json::json;

/// `retro.kboard` of `board.agent.context/two-pages-one-run`.
pub fn retro() -> Result<Vec<u8>, String> {
    let ids = Ids {
        doc: "01a1cef6-5ad9-7151-9fc8-ab973b099684",
        pages: &["01a1cef6-5adb-77d7-823a-abd15b5f077a", "01a1cef6-5adf-70ae-a855-bed52ad2dc19"],
        elements: &[
            "01a1cef6-5ade-703b-9d65-4d56573cbb49",
            "01a1cef6-5add-727c-8750-4e5cfaf0ec5d",
            "01a1cef6-5add-727c-8750-4e5dab844504",
            "01a1cef6-5ade-703b-9d65-4d554e052e60",
            "01a1cef6-5adf-70ae-a855-bed7df6b4dd8",
            "01a1cef6-5adf-70ae-a855-bed634009e5c",
        ],
    };
    board("retro.kboard", (1920, 1080), &ids, |doc| {
        let first = doc.model().pages().first().map(|page| page.id.as_str().to_owned()).unwrap_or_default();
        doc.execute("page.rename", json!({ "page": first, "name": "Plan" }))?;
        let mut made = sprint(doc, None)?;
        let retro = doc.execute("page.add", json!({ "name": "Retro" }))?;
        let retro = text_at(&retro, "/id");
        let frame =
            doc.execute("frame.add", json!({ "page": retro, "frame": { "x": 0, "y": 0, "width": 640, "height": 320 }, "text": "Went well" }))?;
        let frame = text_at(&frame, "/id");
        let sticky = json!({ "kind": "shape", "shapeStyle": "sticky", "parent": frame, "frame": { "x": 40, "y": 80, "width": 160, "height": 120 }, "text": "Demo" });
        let sticky = doc.execute("element.add", json!({ "page": retro, "elements": [sticky] }))?;
        made.push(frame);
        made.push(text_at(&sticky, "/ids/0"));
        Ok(made)
    })
}

/// The editor's sample, `web/public/sample/Sample.kboard`: a frame "Plan" holding a sticky note
/// "Idea" and a pill "Ship", connected by "build".
pub fn sample() -> Result<Vec<u8>, String> {
    let ids = Ids {
        doc: "01a167b8-27ad-75e7-a9a4-ec8bf563085d",
        pages: &["01a167b8-27af-735e-8da1-24e3e8382811"],
        elements: &[
            "01a167b8-27b0-713c-90df-3fad3fdad2e8",
            "01a167b8-27b0-713c-90df-3fae464b2f91",
            "01a167b8-27b1-73ba-ab85-02a842abfabe",
            "01a167b8-27b1-73ba-ab85-02a9a32f5880",
        ],
    };
    board("Sample.kboard", UNSIZED, &ids, |doc| {
        let shapes = doc.execute(
            "element.add",
            json!({ "elements": [
                { "kind": "shape", "frame": { "x": 140, "y": 180, "width": 200, "height": 110 }, "text": "Idea", "fillColor": { "preset": "yellow" }, "shapeStyle": "sticky" },
                { "kind": "shape", "frame": { "x": 520, "y": 180, "width": 200, "height": 110 }, "text": "Ship", "shapeKind": "pill", "fillColor": { "preset": "purple" } },
            ] }),
        )?;
        let shapes = all_created(&shapes);
        let (Some(idea), Some(ship)) = (shapes.first().cloned(), shapes.get(1).cloned()) else { return Err("no shapes".into()) };
        let frame = doc
            .execute("frame.add", json!({ "frame": { "x": 80, "y": 80, "width": 760, "height": 320 }, "text": "Plan", "children": [idea, ship] }))?;
        let connector = doc.execute("connector.add", json!({ "start": { "element": idea }, "end": { "element": ship }, "text": "build" }))?;
        Ok(vec![idea, ship, text_at(&frame, "/id"), text_at(&connector, "/id")])
    })
}

/// The conformance fixture `name` (in `conformance/`), as `checks.rs` writes it.
fn fixture(fixtures: &[(&'static str, Vec<u8>)], name: &str) -> Result<Vec<u8>, String> {
    fixtures.iter().find(|(file, _)| *file == name).map(|(_, bytes)| bytes.clone()).ok_or_else(|| format!("no fixture {name}"))
}

/// Every case input, by its path from the repository root.
pub fn files() -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let fixtures = checks::fixtures()?;
    let basic = fixture(&fixtures, "basic.kboard")?;
    Ok(vec![
        ("cases/board.agent.act/ship-step/input/plan.kboard", basic.clone()),
        ("cases/board.agent.conversation/backlog-frame/input/plan.kboard", basic.clone()),
        ("cases/board.agent.observe/frame-title/input/plan.kboard", basic),
        ("cases/board.agent.recover/disconnected-flow/input/flow.kboard", fixture(&fixtures, "check-disconnected-node.kboard")?),
        ("cases/board.agent.context/two-pages-one-run/input/retro.kboard", retro()?),
    ])
}

#[allow(dead_code)]
fn main() -> Result<(), String> {
    let root = std::path::PathBuf::from(std::env::args().nth(1).ok_or("usage: inputs <repository root>")?);
    for (path, bytes) in files()? {
        std::fs::write(root.join(path), bytes).map_err(|error| format!("{path}: {error}"))?;
        println!("wrote {path}");
    }
    Ok(())
}
