//! A host's steps through the tools (`origin: "system"`) are in the form `board_commands` lists, as
//! an agent's are, on a closed board and on an open one (agent-interface R16), and the board is
//! summed up by what is on it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::session::KitSessionDocument;
use kition_kit::testing::check_host_steps;
use serde_json::{Value, json};

fn board() -> BoardDocument {
    BoardDocument::create("Plan.kboard", 0, 0).unwrap()
}

fn step(doc: &mut BoardDocument, step: &Value, origin: &Origin) -> Result<Value, String> {
    doc.execute_as(step["command"].as_str().unwrap(), step["params"].clone(), origin)
}

/// The steps of every `board_run` in the guide.
fn guide() -> Vec<Value> {
    let guide = include_str!("../../../agent/guide.md");
    let runs = guide.split("board_run ").skip(1).filter_map(|run| serde_json::Deserializer::from_str(run).into_iter::<Value>().next()?.ok());
    runs.map(|run| run["steps"].clone()).filter(Value::is_array).collect()
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_steps_run_as_an_agents_do() {
    let runs = guide();
    assert_eq!(runs.len(), 4, "the guide's examples");
    for steps in &runs {
        check_host_steps(steps, board, step).unwrap();
    }
}

// regressions/issue-host-steps-refused
#[test]
fn a_hosts_step_is_the_hosts_and_leaves_the_page_shown() {
    let steps = json!([
        { "command": "page.add", "params": { "name": "Mail" }, "as": "page" },
        { "command": "element.add", "params": { "page": "$page", "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "New" }] } },
    ]);
    let shown = board().inspect().unwrap()["pages"].as_array().unwrap().len();
    let doc = check_host_steps(&steps, board, step).unwrap();
    let inspected = doc.inspect().unwrap();
    assert_eq!(inspected["pages"].as_array().unwrap().len(), shown + 1);
    assert_ne!(inspected["page"], inspected["pages"][shown]["id"], "the person's page stays: {inspected}");
    // Neither the person's Undo nor the agent's takes the host's change back.
    assert_eq!((&inspected["canUndo"], &inspected["canRedo"]), (&json!(false), &json!(false)));
}

// regressions/issue-summary-is-a-size
#[test]
fn a_board_is_summed_up_by_what_is_on_it() {
    let mut doc = board();
    assert_eq!(doc.summary(), "empty");
    let agent = Origin::agent("a1");
    let page = doc.execute_as("page.add", json!({ "name": "Plan" }), &agent).unwrap();
    let pages = doc.inspect().unwrap()["pages"].as_array().unwrap().len();
    let shape = json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 } });
    doc.execute_as("element.add", json!({ "page": page["id"], "elements": [shape] }), &agent).unwrap();
    let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
    assert_eq!(doc.summary(), format!("{}, 1 element", count(pages, "page")));
    doc.execute_as("element.add", json!({ "page": page["id"], "elements": [shape, shape] }), &agent).unwrap();
    assert_eq!(doc.summary(), format!("{}, 3 elements", count(pages, "page")));
}
