//! Writes the conformance fixtures: `basic.kboard`, which `board_check` finds clean, and one board
//! per code of `agent/checks.json` that `board_check` reports on it.
//! `cargo run -p kition-board-kit --example checks -- conformance [fixture names]` (from the
//! repository root; with names, only those are written, the others keep their bytes).
//!
//! Each board is made with the kit's own commands and saved by its own writer, with the document,
//! page and element ids the committed file has ([`Ids`]: the cases name some of them, and a file
//! written again is the same document), and without a `Board.size` unless the file has one. The
//! case inputs copied from these boards are written by `inputs.rs`;
//! `bindings/wasm/tests/committed_boards.rs` checks every committed board is what its writer makes.
//!
//! Three fixtures are written below the commands, since no command makes their state:
//! - `check-image-no-asset`: a picture whose `image` names a path instead of an asset the host
//!   keeps (`kition-asset:<sha256>`).
//! - `check-dangling-binding`: a connector end bound to an element that does not exist. Opening
//!   the file detaches it (rule V6); `board_check` reports the end the file had dangling while it
//!   stays detached. It is the one committed board a save after opening changes.
//! - `check-card-target-changed`: a board card whose stored `docId` (KitModel M7, as KitLinks
//!   `target.docId` stores it) is not the one the file at its path names. A conformance run puts
//!   only the fixture in its workspace, so the card's path is the fixture itself: the path holds a
//!   board, but another one than the card was made for.

use std::collections::HashMap;

use kition_board_kboard as kboard;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::{ActorId, KdmState, ObjectId, Origin};
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

/// A `docId` no board has: what the card in `check-card-target-changed` was made for.
const OTHER_BOARD: &str = "0192f0a0-0000-7000-8000-00000000c0de";

/// No `Board.size`: the board is framed by its content (`BoardDocument::create` with a zero size).
pub const UNSIZED: (u32, u32) = (0, 0);

/// The ids a committed board has: its document, its pages in order, and the elements its build
/// makes, in the order the build answers them.
pub struct Ids {
    pub doc: &'static str,
    pub pages: &'static [&'static str],
    pub elements: &'static [&'static str],
}

/// `value` with every id `renames` names, as a member name or a string, renamed.
fn renamed(value: Value, renames: &HashMap<String, String>) -> Value {
    match value {
        Value::String(text) => Value::String(renames.get(&text).cloned().unwrap_or(text)),
        Value::Array(items) => Value::Array(items.into_iter().map(|item| renamed(item, renames)).collect()),
        Value::Object(members) => {
            Value::Object(members.into_iter().map(|(key, member)| (renames.get(&key).cloned().unwrap_or(key), renamed(member, renames))).collect())
        }
        other => other,
    }
}

/// The file of `doc`, written by the kit's own writer with the ids `ids` names in place of the ones
/// the commands minted (`made`: the elements, in the order of `ids.elements`).
pub fn with_ids(doc: &BoardDocument, made: &[String], ids: &Ids) -> Result<Vec<u8>, String> {
    let saved = kboard::read(&doc.save(None)?).map_err(|error| error.to_string())?;
    let content: Value = serde_json::from_slice(&saved.content).map_err(|error| error.to_string())?;
    let minted_pages: Vec<String> = content
        .pointer("/objects/board/pages")
        .and_then(Value::as_array)
        .map(|pages| pages.iter().filter_map(|page| page.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    if minted_pages.len() != ids.pages.len() || made.len() != ids.elements.len() {
        return Err(format!(
            "the build made {} pages and {} elements; the ids name {} and {}",
            minted_pages.len(),
            made.len(),
            ids.pages.len(),
            ids.elements.len()
        ));
    }
    let mut renames = HashMap::new();
    renames.insert(text_at(&content, "/docId"), ids.doc.to_owned());
    for (minted, wanted) in minted_pages.iter().chain(made).zip(ids.pages.iter().chain(ids.elements)) {
        renames.insert(minted.clone(), (*wanted).to_owned());
    }
    let content = serde_json::to_vec(&renamed(content, &renames)).map_err(|error| error.to_string())?;
    let kdm_state = KdmState::load(kition_board_kdm::schema(), &content, ActorId::random()).map_err(|error| error.to_string())?;
    Ok(kition_board_kdm::file::save_file(&kdm_state, None).map_err(|error| error.to_string())?.bytes)
}

/// Writes `value` to `field` of `id` without a command (states no command makes).
fn write_raw(doc: &mut BoardDocument, id: &str, field: &str, value: Value) -> Result<(), String> {
    let id = ObjectId::from_string(id);
    doc.session_mut().record(&Origin::system("fixture"), |tx| Ok(tx.set(&id, field, value)?)).map_err(|error| error.to_string())
}

/// The one element a command answers it made: its `id`, or the first of its `ids`.
fn created(value: &Value) -> String {
    let id = text_at(value, "/id");
    if id.is_empty() { text_at(value, "/ids/0") } else { id }
}

/// Every element a command answers it made.
pub fn all_created(value: &Value) -> Vec<String> {
    value.get("ids").and_then(Value::as_array).map(|ids| ids.iter().filter_map(|id| id.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

/// The text at `pointer` in `value` (empty when there is none).
pub fn text_at(value: &Value, pointer: &str) -> String {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// The board `build` makes on a new board named `name` of `size`, written with `ids`. `build`
/// answers the elements it made, in the order of `ids.elements`.
pub fn board(
    name: &str,
    size: (u32, u32),
    ids: &Ids,
    build: impl FnOnce(&mut BoardDocument) -> Result<Vec<String>, String>,
) -> Result<Vec<u8>, String> {
    let mut doc = BoardDocument::create(name, size.0, size.1)?;
    let made = build(&mut doc)?;
    with_ids(&doc, &made, ids)
}

pub fn shape(doc: &mut BoardDocument, x: f64, y: f64, extra: Value) -> Result<String, String> {
    let mut element = json!({ "kind": "shape", "frame": { "x": x, "y": y, "width": 160, "height": 80 } });
    if let (Some(target), Some(extra)) = (element.as_object_mut(), extra.as_object()) {
        target.extend(extra.clone());
    }
    doc.execute("element.add", json!({ "elements": [element] })).map(|answer| created(&answer))
}

/// The board the conformance suite edits, on `page` (the first when absent): a frame "Sprint" with
/// two labelled flow nodes "Plan" and "Build", connected; answers the frame, the nodes and the
/// connector.
pub fn sprint(doc: &mut BoardDocument, page: Option<&str>) -> Result<Vec<String>, String> {
    let on = |mut params: Value| {
        if let (Some(page), Some(params)) = (page, params.as_object_mut()) {
            params.insert("page".into(), json!(page));
        }
        params
    };
    let frame = doc.execute("frame.add", on(json!({ "frame": { "x": 0, "y": 0, "width": 640, "height": 320 }, "text": "Sprint" })))?;
    let frame = frame.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
    let node = |doc: &mut BoardDocument, x: f64, text: &str| {
        let element = json!({ "kind": "shape", "frame": { "x": x, "y": 120.0, "width": 160, "height": 80 }, "parent": frame, "shapeStyle": "flowNode", "text": text });
        doc.execute("element.add", on(json!({ "elements": [element] }))).map(|answer| created(&answer))
    };
    let a = node(doc, 60.0, "Plan")?;
    let b = node(doc, 420.0, "Build")?;
    let connector =
        doc.execute("connector.add", on(json!({ "start": { "element": a, "anchor": [1, 0.5] }, "end": { "element": b, "anchor": [0, 0.5] } })))?;
    Ok(vec![frame, a, b, created(&connector)])
}

/// Every conformance fixture, by its file name in `conformance/`.
pub fn fixtures() -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    Ok(vec![
        // The board the conformance suite edits, on which `board_check` reports nothing.
        (
            "basic.kboard",
            board(
                "Plan.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a18a90-f63b-766f-ba5b-794fcb84f314",
                    pages: &["01a18a90-f63c-76bf-bdef-245dd84b017f"],
                    elements: &[
                        "01a18a90-f63d-74f3-bebb-52aee9e169c1",
                        "01a18a90-f63e-7428-86a6-6e44f54b183d",
                        "01a18a90-f63e-7428-86a6-6e459211c5e1",
                        "01a18a90-f63f-7732-949b-6134beda5069",
                    ],
                },
                |doc| sprint(doc, None),
            )?,
        ),
        (
            "check-card-target-missing.kboard",
            board(
                "Cards.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e647-7170-88e2-d9d7e8acb605",
                    pages: &["01a16848-e649-715e-88c7-24c1e752aa7a"],
                    elements: &["01a16848-e64a-7474-bd9a-b8fad4e8dbb0"],
                },
                |doc| {
                    Ok(vec![created(
                        &doc.execute("card.add", json!({ "file": "plans/Missing.md", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))?,
                    )])
                },
            )?,
        ),
        (
            "check-image-no-asset.kboard",
            board(
                "Pictures.kboard",
                (1920, 1080),
                &Ids {
                    doc: "7be662e3-0e37-72bd-bf5d-2bdeca5ba147",
                    pages: &["48916ea8-46dc-756d-8b9d-556b3bd6187c"],
                    elements: &["7fc9967e-a25e-721c-a7e7-2a2986f117f6"],
                },
                |doc| {
                    let image = json!({ "asset": format!("kition-asset:{}", "0".repeat(64)), "mime": "image/png", "size": 67 });
                    let made =
                        created(&doc.execute("image.insert", json!({ "image": image, "frame": { "x": 0, "y": 0, "width": 200, "height": 120 } }))?);
                    write_raw(doc, &made, "image", json!({ "asset": "pictures/chart.png", "mime": "image/png", "size": 67 }))?;
                    Ok(vec![made])
                },
            )?,
        ),
        (
            "check-label-overflow.kboard",
            board(
                "Overflow.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64c-70b8-b752-fab0ce81c2dd",
                    pages: &["01a16848-e64c-70b8-b752-fab10b6d28eb"],
                    elements: &["01a16848-e64c-70b8-b752-fab281907308"],
                },
                |doc| {
                    Ok(vec![shape(
                        doc,
                        0.0,
                        0.0,
                        json!({ "frame": { "x": 0, "y": 0, "width": 80, "height": 40 }, "text": "A label far too long for its small box, on many lines" }),
                    )?])
                },
            )?,
        ),
        (
            "check-overlapping-label.kboard",
            board(
                "Labels.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64d-76be-b587-68385c4cadfc",
                    pages: &["01a16848-e64d-76be-b587-68397bf463f1"],
                    elements: &["01a16848-e64d-76be-b587-683a09883139", "01a16848-e64d-76be-b587-683bf38d46c7"],
                },
                |doc| {
                    let made = doc.execute(
                        "element.add",
                        json!({ "elements": [
                            { "kind": "text", "frame": { "x": 0, "y": 0 }, "text": "Notes" },
                            { "kind": "text", "frame": { "x": 10, "y": 6 }, "text": "More notes" },
                        ] }),
                    )?;
                    Ok(all_created(&made))
                },
            )?,
        ),
        (
            "check-overlap.kboard",
            board(
                "Overlap.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64d-76be-b587-683c31297873",
                    pages: &["01a16848-e64d-76be-b587-683de03f5154"],
                    elements: &[
                        "01a16848-e64d-76be-b587-683efec08b74",
                        "01a16848-e64d-76be-b587-683fa3e1370f",
                        "01a16848-e64d-76be-b587-6840af5e08fa",
                    ],
                },
                |doc| {
                    let a = shape(doc, 0.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "Plan" }))?;
                    let b = shape(doc, 80.0, 20.0, json!({ "shapeStyle": "flowNode", "text": "Build" }))?;
                    let connector = created(&doc.execute("connector.add", json!({ "start": { "element": a }, "end": { "element": b } }))?);
                    Ok(vec![a, b, connector])
                },
            )?,
        ),
        (
            "check-disconnected-node.kboard",
            board(
                "Flow.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64d-76be-b587-68413c7c8da4",
                    pages: &["01a16848-e64d-76be-b587-6842225f4208"],
                    elements: &["01a16848-e64d-76be-b587-6843e3e683e3", "01a16848-e64e-745b-b4c7-e7b1a2bd7d78"],
                },
                |doc| {
                    let a = shape(doc, 0.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "Plan" }))?;
                    let b = shape(doc, 400.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "Build" }))?;
                    Ok(vec![a, b])
                },
            )?,
        ),
        (
            "check-missing-label.kboard",
            board(
                "Mind.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64e-745b-b4c7-e7b24d1c7a4c",
                    pages: &["01a16848-e64e-745b-b4c7-e7b38785b33a"],
                    elements: &["01a16848-e64e-745b-b4c7-e7b4150dfe47"],
                },
                |doc| Ok(vec![shape(doc, 0.0, 0.0, json!({ "shapeStyle": "mindNode" }))?]),
            )?,
        ),
        (
            "check-outside-frame.kboard",
            board(
                "Frame.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64e-745b-b4c7-e7b556a35c9f",
                    pages: &["01a16848-e64e-745b-b4c7-e7b6eec6fb5b"],
                    elements: &["01a16848-e64e-745b-b4c7-e7b7fab47290", "01a16848-e64e-745b-b4c7-e7b8a9e4dced"],
                },
                |doc| {
                    let frame = doc.execute("frame.add", json!({ "frame": { "x": 0, "y": 0, "width": 300, "height": 200 }, "text": "Sprint" }))?;
                    let frame = frame.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                    let late = shape(doc, 250.0, 150.0, json!({ "parent": frame, "text": "Late" }))?;
                    Ok(vec![frame, late])
                },
            )?,
        ),
        (
            "check-connector-crosses-node.kboard",
            board(
                "Route.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64e-745b-b4c7-e7b989ff55f2",
                    pages: &["01a16848-e64e-745b-b4c7-e7ba50c18ec2"],
                    elements: &[
                        "01a16848-e64e-745b-b4c7-e7bba0b2f9d8",
                        "01a16848-e64e-745b-b4c7-e7bc76763b84",
                        "01a16848-e64f-70b4-bee6-7d892ec6192c",
                        "01a16848-e64f-70b4-bee6-7d8a7180eec4",
                    ],
                },
                |doc| {
                    let a = shape(doc, 0.0, 0.0, json!({ "text": "From" }))?;
                    let between = shape(doc, 300.0, 0.0, json!({ "text": "In the way" }))?;
                    let b = shape(doc, 600.0, 0.0, json!({ "text": "To" }))?;
                    let connector = created(&doc.execute(
                        "connector.add",
                        json!({ "start": { "element": a, "anchor": [1, 0.5] }, "end": { "element": b, "anchor": [0, 0.5] } }),
                    )?);
                    Ok(vec![a, between, b, connector])
                },
            )?,
        ),
        (
            "check-dangling-binding.kboard",
            board(
                "Dangling.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a168df-fc56-7327-9f97-91eb0832eee9",
                    pages: &["01a168df-fc56-7327-9f97-91ec5e5b0c97"],
                    elements: &[
                        "01a168df-fc56-7327-9f97-91edf2330d40",
                        "01a168df-fc56-7327-9f97-91ee25f85638",
                        "01a168df-fc56-7327-9f97-91efc076320c",
                    ],
                },
                |doc| {
                    let a = shape(doc, 0.0, 0.0, json!({ "text": "Plan" }))?;
                    let b = shape(doc, 400.0, 0.0, json!({ "text": "Build" }))?;
                    let connector = created(&doc.execute("connector.add", json!({ "start": { "element": a }, "end": { "element": b } }))?);
                    write_raw(doc, &connector, "end", json!({ "point": [400, 40], "binding": { "target": "gone-element", "anchor": [0, 0.5] } }))?;
                    Ok(vec![a, b, connector])
                },
            )?,
        ),
        (
            "check-card-target-changed.kboard",
            board(
                "Changed.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a168df-fc57-769e-af84-0106510a2fca",
                    pages: &["01a168df-fc57-769e-af84-010758a2e10e"],
                    elements: &["01a168df-fc57-769e-af84-0108453d4d85"],
                },
                |doc| {
                    let made = created(
                        &doc.execute("card.add", json!({ "file": "plans/Roadmap.md", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))?,
                    );
                    let card = json!({ "kind": "board", "target": { "path": "check-card-target-changed.kboard", "docId": OTHER_BOARD } });
                    write_raw(doc, &made, "card", card)?;
                    Ok(vec![made])
                },
            )?,
        ),
        (
            "check-empty-frame.kboard",
            board(
                "Empty.kboard",
                UNSIZED,
                &Ids {
                    doc: "01a16848-e64f-70b4-bee6-7d8b74f7c647",
                    pages: &["01a16848-e64f-70b4-bee6-7d8c40945867"],
                    elements: &["01a16848-e64f-70b4-bee6-7d8d7d5bdd75"],
                },
                |doc| {
                    let frame = doc.execute("frame.add", json!({ "frame": { "x": 0, "y": 0, "width": 300, "height": 200 }, "text": "Later" }))?;
                    Ok(vec![frame.get("id").and_then(Value::as_str).unwrap_or_default().to_owned()])
                },
            )?,
        ),
    ])
}

#[allow(dead_code)]
fn main() -> Result<(), String> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).ok_or("usage: checks <conformance folder> [fixture names]")?);
    let only: Vec<String> = std::env::args().skip(2).collect();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    for (name, bytes) in fixtures()? {
        if !only.is_empty() && !only.iter().any(|wanted| wanted == name) {
            continue;
        }
        std::fs::write(dir.join(name), bytes).map_err(|error| format!("{name}: {error}"))?;
        println!("wrote {name}");
    }
    Ok(())
}
