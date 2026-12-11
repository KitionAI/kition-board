//! One way per thing (kition-plan `standards/agent-interface.md`, section 4): what an agent is
//! offered is exactly what the kit takes, through the kits' MCP server's tools on the
//! `kition-board` executable, as an agent calls them.
//!
//! - The guide's start section stays within 3,500 characters, and every example in the guide runs
//!   as written from a new board: each call succeeds and answers what the guide says it answers.
//! - Written forms: each member of an element's `frame`, of a connector end and of the style is
//!   taken; an unlisted member, a bare id and the other spellings of a box or a point are refused,
//!   naming the one form.
//! - Each command and parameter `kit.json` keeps for a person (`agent.editorOnly`) is refused,
//!   naming the kept way, and is not listed.
//! - Read and write: an element `board_query` reads, written back with `element.transform`
//!   (its `frame` from the stored `position`, `size` and `rotation`), `element.style` and
//!   `element.set`, is the same.
//! - On the boards of `conformance/` (the kit's corpus): two runs of two steps each with `basis`
//!   are not refused, and a board opened and saved without a change keeps its parts and ids.
//! - Where a step acts is named once: `target`, `at.part` and `on` are refused.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_kits::tools::{self, CallOptions, KitToolError, KitToolOutput};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");
const MANIFEST: &str = include_str!("../../../kit.json");
const AGENT: &str = "agent-one-way";

/// The kit's own boards, each written by its generator (`bindings/wasm/examples/checks.rs`).
const CORPUS: &[&str] = &[
    "basic.kboard",
    "check-connector-crosses-node.kboard",
    "check-disconnected-node.kboard",
    "check-label-overflow.kboard",
    "check-outside-frame.kboard",
    "check-overlap.kboard",
];

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(MANIFEST).unwrap()
}

/// `agent.editorOnly`: each key with what an agent uses instead.
fn closed() -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["agent"]["editorOnly"].as_object().unwrap().iter().map(|(key, instead)| (key.clone(), instead.as_str().unwrap().to_owned())).collect()
}

/// A workspace served by the kits' MCP server's tools, with the `kition-board` executable.
struct Workspace {
    kits: KitManager,
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kition-board-one-way-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let kits = KitManager::new(Some(dir.clone()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-board"))))]);
        Self { kits, dir }
    }

    fn copy(&self, name: &str) {
        let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance").join(name);
        std::fs::copy(from, self.dir.join(name)).unwrap();
    }

    async fn call(&self, tool: &str, input: &Value) -> Result<KitToolOutput, KitToolError> {
        tools::call_as(&self.kits, tool, input, CallOptions::default(), AGENT).await.unwrap_or_else(|| panic!("{tool} is no tool"))
    }

    async fn ok(&self, tool: &str, input: Value) -> Value {
        self.call(tool, &input).await.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
    }

    /// The refusal's message: the call must not run.
    async fn refused(&self, tool: &str, input: Value) -> String {
        match self.call(tool, &input).await {
            Ok(output) => panic!("{tool} {input} ran: {}", output.output),
            Err(error) => format!("{} {}", error.message, error.structured()),
        }
    }

    /// The id of the board's first page, as board_inspect lists it.
    async fn first_page(&self, path: &str) -> String {
        let inspected = self.ok("board_inspect", json!({ "path": path })).await;
        inspected["details"]["pages"][0]["id"].as_str().unwrap_or_else(|| panic!("the pages: {inspected}")).to_owned()
    }

    /// One `board_run` of `steps` as an agent: each step's result.
    async fn run(&self, path: &str, steps: Value) -> Vec<Value> {
        let ran = self.ok("board_run", json!({ "path": path, "steps": steps })).await;
        ran["completed"].as_array().unwrap().iter().map(|step| step["result"].clone()).collect()
    }

    /// One step's refusal.
    async fn refused_step(&self, path: &str, command: &str, params: Value) -> String {
        self.refused("board_run", json!({ "path": path, "steps": [{ "command": command, "params": params }] })).await
    }

    /// The elements of the first page, as `board_query` reads them.
    async fn elements(&self, path: &str) -> Vec<Value> {
        let read = self.ok("board_query", json!({ "path": path, "follow": "pages.0.elements", "fields": ["kind", "position", "size", "rotation", "text", "parent", "fillColor", "fillStyle", "shapeKind", "shapeStyle"] })).await;
        let objects = read.get("objects").or_else(|| read.get("results")).cloned().unwrap_or(read.clone());
        objects.as_array().cloned().unwrap_or_else(|| panic!("board_query answers a list: {read}"))
    }

    async fn close(self) {
        self.kits.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// An element's box as `element.transform` takes it, from what `board_query` reads: the stored
/// `position` `{x, y}`, `size` `{width, height}` (absent on a text that sizes itself) and
/// `rotation` (absent: 0), each its own field so that concurrent moves and resizes merge.
fn frame_of(fields: &Value) -> Value {
    let mut frame = json!({ "x": fields["position"]["x"], "y": fields["position"]["y"] });
    if fields["size"].is_object() {
        frame["width"] = fields["size"]["width"].clone();
        frame["height"] = fields["size"]["height"].clone();
    }
    if fields["rotation"].as_f64().is_some_and(|turn| turn != 0.0) {
        frame["rotation"] = fields["rotation"].clone();
    }
    frame
}

fn names(list: &[String]) -> BTreeSet<String> {
    list.iter().cloned().collect()
}

// The guide.

/// The start section, trimmed.
fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    GUIDE[from..to].trim()
}

/// A call of an example in the guide: the tool, its input, and what the guide says it answers.
struct Call {
    tool: String,
    input: Value,
    answer: Option<Value>,
}

/// Each `json` block of the guide: its calls, in order.
fn examples() -> Vec<Vec<Call>> {
    fn finish(text: &mut String, calls: &mut Vec<Call>) {
        let call = std::mem::take(text);
        if call.trim().is_empty() {
            return;
        }
        let (tool, input) = call.trim().split_once(' ').unwrap_or_else(|| panic!("a call is `<tool> <input>`: {call}"));
        let input = serde_json::from_str(input).unwrap_or_else(|error| panic!("{tool}'s input is JSON ({error}): {input}"));
        calls.push(Call { tool: tool.to_owned(), input, answer: None });
    }
    let mut blocks = Vec::new();
    for block in GUIDE.split("```json").skip(1) {
        let block = block.split("```").next().unwrap();
        let (mut calls, mut text) = (Vec::new(), String::new());
        for line in block.lines() {
            if let Some(answer) = line.strip_prefix("→ ") {
                finish(&mut text, &mut calls);
                let answer = serde_json::from_str(answer).unwrap_or_else(|error| panic!("an answer is JSON ({error}): {answer}"));
                calls.last_mut().unwrap_or_else(|| panic!("an answer follows a call: {line}")).answer = Some(answer);
            } else if line.starts_with("board_") {
                finish(&mut text, &mut calls);
                text = line.to_owned();
            } else {
                text.push('\n');
                text.push_str(line);
            }
        }
        finish(&mut text, &mut calls);
        blocks.push(calls);
    }
    blocks
}

fn codes(diagnostics: &Value) -> Vec<String> {
    diagnostics.as_array().unwrap().iter().map(|diagnostic| diagnostic["code"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let length = start().chars().count();
    assert!(length <= 3_500, "the start section is {length} characters");
    for said in ["shape:", "page:", "frame", "[x, y]", "basis", "\"as\""] {
        assert!(start().contains(said), "the start section says `{said}`");
    }
    for never in ["board_batch", "at.part", "\"on\":", "\"position\"", "premise"] {
        assert!(!GUIDE.contains(never), "the guide does not teach `{never}`");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_example_in_the_guide_runs_as_written() {
    let blocks = examples();
    assert!(blocks.len() >= 4, "the start example and the examples below it: {}", blocks.len());
    assert_eq!(blocks[0][0].tool, "board_create", "the start section's example starts from a new board");
    for (n, calls) in blocks.iter().enumerate() {
        let ws = Workspace::new(&format!("example-{n}"));
        for call in calls {
            let got = ws.ok(&call.tool, call.input.clone()).await;
            if call.tool == "board_run" {
                let steps = call.input["steps"].as_array().unwrap().len();
                assert_eq!(got["completed"].as_array().map(Vec::len), Some(steps), "example {n}: every step ran: {got}");
            }
            if let Some(said) = &call.answer {
                assert_eq!(codes(&got["diagnostics"]), codes(&said["diagnostics"]), "example {n}: {}: {got}", call.tool);
            }
        }
        ws.close().await;
    }
}

// Closed commands.

#[tokio::test(flavor = "multi_thread")]
async fn each_command_kept_for_a_person_is_refused_naming_the_kept_way() {
    let ws = Workspace::new("closed");
    ws.ok("board_create", json!({ "path": "Plan.kboard" })).await;
    let page = ws.first_page("Plan.kboard").await;
    let made = ws.run("Plan.kboard", json!([{ "command": "element.add", "params": { "page": page, "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "A" }] } }])).await;
    let id = made[0]["ids"][0].as_str().unwrap().to_owned();
    let listed = ws.ok("board_commands", json!({ "path": "Plan.kboard" })).await.to_string();
    for (key, instead) in closed() {
        let (command, parameter) = key.split_once('#').map_or((key.as_str(), None), |(command, parameter)| (command, Some(parameter)));
        let mut params = match command {
            "element.setText" => json!({ "id": id, "text": "B" }),
            "text.mark" => json!({ "id": id, "range": { "start": 0, "end": 1 }, "mark": "bold" }),
            "page.add" => json!({}),
            "page.move" => json!({ "page": page }),
            _ => json!({}),
        };
        if let Some(parameter) = parameter {
            params[parameter] = json!(match parameter {
                "units" => json!("utf16"),
                "activate" => json!(true),
                "placement" => json!("next"),
                _ => json!("A"),
            });
        } else {
            assert!(!listed.contains(&format!("\"{command}\"")), "{command} is not listed to an agent");
        }
        let refusal = ws.refused_step("Plan.kboard", command, params).await;
        assert!(refusal.contains(&instead), "{key} is refused naming {instead:?}: {refusal}");
    }
    ws.close().await;
}

// Written forms.

#[tokio::test(flavor = "multi_thread")]
async fn each_listed_member_is_taken_and_each_other_spelling_is_refused_naming_the_one_form() {
    let ws = Workspace::new("written");
    ws.ok("board_create", json!({ "path": "Plan.kboard" })).await;
    let page = ws.first_page("Plan.kboard").await;
    let shape = |frame: Value| json!({ "page": page, "elements": [{ "kind": "shape", "frame": frame }] });
    // Every member of a frame, and every style field, is taken.
    let made = ws
        .run(
            "Plan.kboard",
            json!([
                { "command": "element.add", "params": shape(json!({ "x": 0, "y": 0, "width": 160, "height": 100, "rotation": 30 })) },
                { "command": "element.add", "params": { "page": page, "elements": [{ "kind": "text", "frame": { "x": 0, "y": 300 }, "text": "Auto" }] } },
                { "command": "element.add", "params": { "page": page, "elements": [{ "kind": "stroke", "points": [[0, 0], [10, 10]] }] } },
            ]),
        )
        .await;
    let a = made[0]["ids"][0].as_str().unwrap().to_owned();
    assert!(a.starts_with("shape:"), "a create answers the typed id: {a}");
    ws.run(
        "Plan.kboard",
        json!([{ "command": "element.style", "params": { "ids": [a], "style": {
            "strokeColor": { "preset": "ink" }, "fillColor": { "rgb": "#FFCC00" }, "fillStyle": "solid", "dashStyle": "dashed", "strokeSize": "large",
            "opacity": 0.5, "roundness": 8, "fontSize": 24, "fontFamily": "serif", "align": "left" } } }]),
    )
    .await;
    // The other spellings: each refused, naming the one form.
    for (command, params, says) in [
        ("element.add", json!({ "page": page, "elements": [{ "kind": "shape", "position": [0, 0], "size": [10, 10] }] }), "frame"),
        ("element.add", shape(json!({ "x": 0, "y": 0, "w": 10, "h": 10 })), "height, rotation, width, x, y"),
        ("element.add", shape(json!({ "x": 0, "y": 0 })), "width"),
        (
            "element.add",
            json!({ "page": page, "elements": [{ "kind": "frame", "frame": { "x": 0, "y": 0, "width": 10, "height": 10, "rotation": 5 } }] }),
            "rotation",
        ),
        ("element.add", json!({ "page": page, "elements": [{ "kind": "stroke", "points": [{ "x": 0, "y": 0 }, [1, 1]] }] }), "[x, y]"),
        ("element.add", json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 1, "height": 1 } }] }), "`page` is required"),
        ("element.add", json!({ "page": page.strip_prefix("page:").unwrap(), "elements": [] }), "page:"),
        ("edit.delete", json!({ "ids": [a.strip_prefix("shape:").unwrap()] }), "shape:"),
        ("element.set", json!({ "id": a, "set": { "fillColor": { "preset": "red" } } }), "element.style"),
        ("element.set", json!({ "id": a, "set": { "frame": { "x": 0, "y": 0, "width": 1, "height": 1 } } }), "element.transform"),
        ("element.set", json!({ "id": a, "set": { "parent": a } }), "element.reparent"),
        ("element.set", json!({ "id": a, "set": { "mindMapCollapsed": true } }), "mindmap.collapse"),
        ("element.style", json!({ "ids": [a], "style": { "fill": "red" } }), "fill"),
        ("element.transform", json!({ "ids": [a], "dx": 1, "rotateBy": 2 }), "one change per call"),
        ("text.mark", json!({ "id": a, "range": [0, 1], "mark": "bold" }), "{ start, end }"),
        ("arrange.align", json!({ "ids": [a], "horizontal": "left" }), "horizontal"),
    ] {
        let refusal = ws.refused_step("Plan.kboard", command, params.clone()).await;
        assert!(refusal.contains(says), "{command} {params} is refused naming {says:?}: {refusal}");
    }
    ws.close().await;
}

// Read and write use one name.

#[tokio::test(flavor = "multi_thread")]
async fn an_element_read_and_written_back_is_the_same() {
    let ws = Workspace::new("read-write");
    ws.ok("board_create", json!({ "path": "Plan.kboard" })).await;
    let page = ws.first_page("Plan.kboard").await;
    ws.run(
        "Plan.kboard",
        json!([{ "command": "element.add", "params": { "page": page, "elements": [
            { "kind": "shape", "shapeKind": "ellipse", "shapeStyle": "flowNode", "frame": { "x": 10, "y": 20, "width": 160, "height": 100, "rotation": 15 }, "fillColor": { "preset": "green" }, "fillStyle": "solid", "text": "Read me" },
            { "kind": "text", "frame": { "x": 0, "y": 300 }, "text": "Auto width" }
        ] } }]),
    )
    .await;
    let before = ws.elements("Plan.kboard").await;
    for element in &before {
        let id = element["id"].as_str().unwrap();
        assert!(id.starts_with("shape:"), "board_query reads the typed id: {element}");
        let mut steps = vec![json!({ "command": "element.transform", "params": { "ids": [id], "frame": frame_of(&element["fields"]) } })];
        if element["fields"]["fillColor"].is_object() {
            let style = json!({ "fillColor": element["fields"]["fillColor"], "fillStyle": element["fields"]["fillStyle"] });
            steps.push(json!({ "command": "element.style", "params": { "ids": [id], "style": style } }));
        }
        ws.run("Plan.kboard", Value::Array(steps)).await;
    }
    let shape = &before[0];
    ws.run("Plan.kboard", json!([{ "command": "element.set", "params": { "id": shape["id"], "set": { "shapeKind": shape["fields"]["shapeKind"], "shapeStyle": shape["fields"]["shapeStyle"] } } }])).await;
    assert_eq!(ws.elements("Plan.kboard").await, before, "what was read, written back, reads the same");
    ws.close().await;
}

// The corpus.

#[tokio::test(flavor = "multi_thread")]
async fn two_runs_of_two_steps_with_basis_are_not_refused_on_the_corpus() {
    let ws = Workspace::new("corpus");
    for name in CORPUS {
        ws.copy(name);
        let inspected = ws.ok("board_inspect", json!({ "path": name })).await;
        let page = inspected["details"]["pages"][0]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: board_inspect lists the pages: {inspected}"))
            .to_owned();
        assert!(page.starts_with("page:"), "{name}: {page}");
        let mut revision = inspected["revision"].clone();
        let elements = ws.elements(name).await;
        let first = elements.iter().find(|element| element["fields"]["position"].is_object()).map(|element| element["id"].clone());
        for round in 0..2 {
            let mut steps = vec![
                json!({ "command": "element.add", "params": { "page": page, "elements": [{ "kind": "shape", "frame": { "x": 2000 + round * 300, "y": 0, "width": 160, "height": 100 }, "text": "Added" }] }, "as": "added" }),
            ];
            steps.push(match &first {
                Some(id) => json!({ "command": "element.transform", "params": { "ids": [id], "dx": 10, "dy": 0 } }),
                None => json!({ "command": "element.setText", "params": { "id": "$added", "text": "Changed" } }),
            });
            let ran = ws.ok("board_run", json!({ "path": name, "basis": revision, "steps": steps })).await;
            assert_eq!(ran["completed"].as_array().map(Vec::len), Some(2), "{name}, round {round}: {ran}");
            revision = ran["revision"].clone();
        }
    }
    ws.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_opened_and_saved_without_a_change_keeps_its_parts_and_ids() {
    let ws = Workspace::new("unchanged");
    for name in CORPUS {
        ws.copy(name);
        let before = std::fs::read(ws.dir.join(name)).unwrap();
        let ids: BTreeSet<String> = ws.elements(name).await.iter().map(|element| element["id"].as_str().unwrap().to_owned()).collect();
        // A run whose one step changes nothing and is taken back saves the board as it was.
        ws.run(name, json!([{ "command": "file.properties", "params": {} }])).await;
        let after = std::fs::read(ws.dir.join(name)).unwrap();
        assert_eq!(after, before, "{name}: saved unchanged");
        let again: BTreeSet<String> = ws.elements(name).await.iter().map(|element| element["id"].as_str().unwrap().to_owned()).collect();
        assert_eq!(names(&again.into_iter().collect::<Vec<_>>()), ids, "{name}: the same ids");
    }
    ws.close().await;
}

// Where a step acts.

#[tokio::test(flavor = "multi_thread")]
async fn a_step_names_its_page_and_elements_in_its_own_parameters() {
    let ws = Workspace::new("context");
    ws.ok("board_create", json!({ "path": "Plan.kboard" })).await;
    let page = ws.first_page("Plan.kboard").await;
    let made = ws.run("Plan.kboard", json!([{ "command": "element.add", "params": { "page": page, "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 } }] } }])).await;
    let id = made[0]["ids"][0].clone();
    let element = json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 1, "height": 1 } });
    for (input, says) in [
        (
            json!({ "path": "Plan.kboard", "target": { "page": 1 }, "steps": [{ "command": "element.add", "params": { "page": page, "elements": [element] } }] }),
            "its own `params`",
        ),
        (
            json!({ "path": "Plan.kboard", "steps": [{ "command": "element.add", "at": { "part": { "page": 1 } }, "params": { "page": page, "elements": [element] } }] }),
            "its own `params`",
        ),
        (json!({ "path": "Plan.kboard", "steps": [{ "command": "edit.delete", "on": [id] }] }), "ids"),
    ] {
        let refusal = ws.refused("board_run", input.clone()).await;
        assert!(refusal.contains(says), "{input}: {refusal}");
    }
    ws.close().await;
}

// A step's `as` under `basis` (R14 of the agent-interface standard).

/// A run with `basis` whose steps name, by `as`, what earlier steps made: a page, an element, a
/// mind-map node (which brings its branch with it) and a connector, each taken by a later step,
/// as the same run without `basis` takes them. Waits for kition-sdk ed46993 ("A step's `as` name
/// binds under `basis` to the object its step answered"): before it, the guard bound a name only to
/// the one object a step's plan created, and `mindmap.addChild` makes two (the node and its branch).
#[tokio::test(flavor = "multi_thread")]
async fn a_run_with_basis_takes_each_named_step_as_one_without_basis_does() {
    let ws = Workspace::new("named-basis");
    ws.ok("board_create", json!({ "path": "Named.kboard" })).await;
    let steps = json!([
        { "command": "page.add", "params": { "name": "Map" }, "as": "page" },
        { "command": "element.add", "params": { "page": "$page", "elements": [{ "kind": "shape", "shapeStyle": "mindNode", "frame": { "x": 0, "y": 0, "width": 160, "height": 60 }, "text": "Root" }] }, "as": "root" },
        { "command": "mindmap.addChild", "params": { "id": "$root", "text": "A" }, "as": "a" },
        { "command": "mindmap.addChild", "params": { "id": "$a", "text": "A1" } },
        { "command": "element.add", "params": { "page": "$page", "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 400, "width": 160, "height": 100 }, "text": "Note" }] }, "as": "note" },
        { "command": "connector.add", "params": { "page": "$page", "start": { "element": "$note" }, "end": { "element": "$root" } }, "as": "link" },
        { "command": "connector.setLabel", "params": { "id": "$link", "text": "explains" } }
    ]);
    let without = ws.ok("board_run", json!({ "path": "Named.kboard", "steps": steps })).await;
    assert_eq!(without["completed"].as_array().map(Vec::len), Some(7), "{without}");
    let revision = ws.ok("board_inspect", json!({ "path": "Named.kboard" })).await["revision"].clone();
    let with = ws.ok("board_run", json!({ "path": "Named.kboard", "basis": revision, "steps": steps })).await;
    assert_eq!(with["completed"].as_array().map(Vec::len), Some(7), "{with}");
    ws.close().await;
}
