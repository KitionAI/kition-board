//! `kition-board` served headless keeps the editor's state (the page it shows) out of what an agent
//! reads of the board, and sets it for one call and puts it back through the Kit Process Protocol's
//! `context.get`, `context.set` and `context.restore` (section 7a), so nothing an agent does
//! depends on or leaves behind the person's page.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_board_kit::BoardDocument;
use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit::KitDocument;
use kition_kit_server::protocol::Origin;
use kition_kit_server::{KitBackend, OpenRequest};
use serde_json::{Map, Value, json};

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The headless kit as the `kition-board` executable makes it.
fn kit() -> Headless<BoardDocument> {
    Headless::<BoardDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), kition_board_kit::SANDBOXED, kition_board_kit::EDITOR_STATE).unwrap(),
    )
}

/// A folder holding `Plan.kboard` with the pages `Plan` (a shape `Start`), `Ideas` and `Later`,
/// `Plan` shown; the kit opens it.
fn open(name: &str) -> (Headless<BoardDocument>, String, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("kition-board-context-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let mut board = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let first = board.model().pages()[0].id.as_str().to_owned();
    board.execute("page.rename", json!({ "page": first, "name": "Plan" })).unwrap();
    board
        .execute(
            "element.add",
            json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "Start" }] }),
        )
        .unwrap();
    for name in ["Ideas", "Later"] {
        board.execute("page.add", json!({ "name": name })).unwrap();
    }
    std::fs::write(root.join("Plan.kboard"), board.save(None).unwrap()).unwrap();
    let mut kit = kit();
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file("Plan.kboard").unwrap(), read_only: false, create: None }).unwrap().id;
    (kit, id, root)
}

fn run(kit: &mut Headless<BoardDocument>, id: &str, command: &str, value: Value, origin: Origin) -> Value {
    kit.execute(id, command, params(value), origin).unwrap_or_else(|error| panic!("{command}: {error:?}")).result.unwrap_or(Value::Null)
}

/// The pages as the agent reads them: `(id, name)` in board order.
fn pages(kit: &mut Headless<BoardDocument>, id: &str) -> Vec<(String, String)> {
    let state = kit.describe(id).unwrap().state;
    state["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| (page["id"].as_str().unwrap().to_owned(), page["name"].as_str().unwrap().to_owned()))
        .collect()
}

fn page_id(kit: &mut Headless<BoardDocument>, id: &str, name: &str) -> String {
    pages(kit, id).into_iter().find(|(_, n)| n == name).unwrap().0
}

/// How many elements each page holds, by name.
fn counts(kit: &mut Headless<BoardDocument>, id: &str) -> Vec<(String, u64)> {
    let state = kit.describe(id).unwrap().state;
    state["pages"].as_array().unwrap().iter().map(|page| (page["name"].as_str().unwrap().to_owned(), page["elements"].as_u64().unwrap())).collect()
}

fn shape() -> Value {
    json!({ "elements": [{ "kind": "shape", "frame": { "x": 400, "y": 100, "width": 160, "height": 100 }, "text": "New" }] })
}

#[test]
fn what_an_agent_reads_of_the_board_leaves_out_the_page_the_editor_shows() {
    let (mut kit, id, root) = open("reads");
    let before = kit.describe(&id).unwrap().state;
    let ideas = page_id(&mut kit, &id, "Ideas");
    // The person goes to another page (the editor names it by its KDM state id).
    run(&mut kit, &id, "page.activate", json!({ "page": ideas.strip_prefix("page:").unwrap() }), Origin::User);
    let moved = kit.describe(&id).unwrap().state;
    assert_eq!(moved, before, "the shown page changed what the agent reads of the board");
    let shown = Value::Object(moved);
    for key in kition_board_kit::EDITOR_STATE {
        assert!(shown.pointer(key).is_none(), "{key} is the editor's, not the board's: {shown}");
    }
    // Every page is listed with its id, name, element count and its area (the default view).
    let listed = shown["pages"].as_array().unwrap();
    assert_eq!(listed.iter().map(|page| page["name"].clone()).collect::<Vec<_>>(), [json!("Plan"), json!("Ideas"), json!("Later")]);
    assert!(listed.iter().all(|page| page["area"]["width"].as_u64() == Some(1920)), "{shown}");
    let _ = std::fs::remove_dir_all(root);
}

/// A run's `context.set` with a part (a run's `target`, a step's `at.part`), by the page's id or
/// its number, is refused since 2026-12-11 (decision D17: a step names its page in the command's
/// own `page`): the refusal names `page`, and neither the editor nor the board changes.
#[test]
fn a_runs_part_is_refused_naming_the_commands_own_page_and_changes_nothing() {
    let (mut kit, id, root) = open("run");
    let saved = kit.context_get(&id).unwrap();
    let (ideas, later) = (page_id(&mut kit, &id, "Ideas"), page_id(&mut kit, &id, "Later"));
    let before = counts(&mut kit, &id);
    // By id, and by number, as the agent's tools passed a run's `target`: Later is page 3.
    assert_eq!(pages(&mut kit, &id)[2].0, later);
    for part in [json!({ "page": ideas }), json!({ "page": 3 })] {
        let error = kit.context_set(&id, &params(json!({ "part": part }))).unwrap_err();
        assert_eq!(error.code, kition_kit_server::ErrorReason::InvalidParams.code(), "{part}: {error:?}");
        let said = format!("{} {:?}", error.message, error.data);
        assert!(said.contains("`page` parameter"), "{part}: the refusal names the kept way: {said}");
        assert_eq!(kit.context_get(&id).unwrap(), saved, "{part} changed the editor");
    }
    assert_eq!(counts(&mut kit, &id), before, "nothing landed anywhere");
    let _ = std::fs::remove_dir_all(root);
}

/// Every context a call could set (a part in any form, `on`, a time) is refused since 2026-12-11
/// (decision D17: a step names its page in the command's own `page` and its elements in its own
/// `id`/`ids`), each refusal naming the kept way, and the editor is unchanged.
#[test]
fn every_call_context_is_refused_naming_the_commands_own_parameters() {
    let (mut kit, id, root) = open("refused");
    let saved = kit.context_get(&id).unwrap();
    let ideas = page_id(&mut kit, &id, "Ideas");
    let start = kit.describe(&id).unwrap().state["pages"][0]["id"].clone();
    for (given, says) in [
        (json!({ "part": { "page": "nowhere" } }), "`page` parameter"),
        (json!({ "part": { "page": 4 } }), "`page` parameter"),
        (json!({ "part": { "page": 0 } }), "`page` parameter"),
        (json!({ "part": { "slide": 1 } }), "`page` parameter"),
        (json!({ "part": { "page": ideas }, "on": ["nothing"] }), "`page` parameter"),
        (json!({ "part": "Ideas" }), "`page` parameter"),
        (json!({ "time": 1.5 }), "leave out `at.time`"),
        (json!({ "part": { "page": start } }), "`page` parameter"),
        (json!({ "on": ["shape:nothing"] }), "own `id` or `ids`"),
    ] {
        let error = kit.context_set(&id, &params(given.clone())).unwrap_err();
        let said = format!("{} {:?}", error.message, error.data);
        assert!(said.contains(says), "{given}: {said}");
        assert_eq!(kit.context_get(&id).unwrap(), saved, "{given} changed the editor");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// An agent's command acts where its parameters say and leaves the person's page as it was, also
/// when it fails. Since 2026-12-11 the navigation commands are the person's (`page.activate`,
/// `page.add`'s `activate`: not offered to an agent) and a step that names no page is refused
/// naming `page`, so nothing an agent does lands on the page the editor shows.
#[test]
fn an_agents_command_given_its_page_moves_nothing_and_one_naming_none_is_refused() {
    let (mut kit, id, root) = open("named");
    let saved = kit.context_get(&id).unwrap();
    let ideas = page_id(&mut kit, &id, "Ideas");
    run(&mut kit, &id, "element.add", json!({ "page": ideas, "elements": shape()["elements"] }), Origin::Agent);
    assert_eq!(kit.context_get(&id).unwrap(), saved, "an agent's command given its page moved the editor");
    assert_eq!(counts(&mut kit, &id)[1], ("Ideas".to_owned(), 1), "it landed on the page it named");
    let failed = kit.execute(&id, "element.add", params(json!({ "page": "nowhere", "elements": shape()["elements"] })), Origin::Agent);
    assert!(failed.is_err(), "a page the board lacks is refused");
    assert_eq!(kit.context_get(&id).unwrap(), saved, "a failed command moved the editor");
    // A step naming no page is refused naming `page`; nothing lands on the shown page.
    let before = counts(&mut kit, &id);
    let unnamed = kit.execute(&id, "element.add", params(shape()), Origin::Agent).unwrap_err();
    assert!(format!("{} {:?}", unnamed.message, unnamed.data).contains("`page` is required"), "{unnamed:?}");
    assert_eq!(counts(&mut kit, &id), before, "nothing landed");
    assert_eq!(kit.context_get(&id).unwrap(), saved);
    // The navigation commands are the person's: page.activate is not offered to an agent;
    // page.add's `activate` is refused at the agents' tools (one_way.rs, premise.rs).
    let commands = kit.agent_commands(Some(&id)).unwrap();
    assert!(commands.iter().all(|listed| listed.id != "page.activate"), "page.activate is not offered");
    let _ = std::fs::remove_dir_all(root);
}

/// `kition_kit::testing::check_context` with the one context a call sets now (none), and a
/// context with another page refused since 2026-12-11 (decision D17) without moving the editor;
/// the editor-state hooks put back the person's page after the person's own navigation.
#[test]
fn the_editor_state_hooks_pass_the_sdks_contract_check_and_a_part_is_refused() {
    let mut board = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let other = board.execute("page.add", json!({ "name": "Other" })).unwrap()["id"].clone();
    let none = kition_kit::CallContext { on: Vec::new(), part: None, time: None };
    kition_kit::testing::check_context(&mut board, &none, kition_board_kit::EDITOR_STATE).unwrap();
    let context = kition_kit::CallContext { on: Vec::new(), part: Some(json!({ "page": other })), time: None };
    let before = board.editor_state();
    let refused = board.set_context(&context).unwrap_err();
    assert!(refused.contains("`page` parameter"), "{refused}");
    assert_eq!(board.editor_state(), before, "a refused context leaves the editor");
    // The person moves the editor; the hooks put it back.
    board.execute("page.activate", json!({ "page": other })).unwrap();
    assert_ne!(board.editor_state(), before, "page.activate moved the editor");
    board.restore_editor_state(&before).unwrap();
    assert_eq!(board.editor_state(), before);
}

/// What the kit publishes for the agent: the editor state each command reads (`x-khp-reads`), the
/// parameter `on` fills (`x-khp-role`), and the view the render command draws.
#[test]
fn the_agents_commands_say_what_they_read_and_the_view_the_render_takes() {
    let (mut kit, id, root) = open("published");
    let commands = kit.agent_commands(Some(&id)).unwrap();
    let params = |command: &str| commands.iter().find(|listed| listed.id == command).map(|listed| listed.params.clone()).unwrap();
    assert_eq!(params("element.add")["x-khp-reads"], json!(["part"]));
    assert_eq!(params("file.export")["x-khp-reads"], json!(["part"]));
    assert!(params("element.style").get("x-khp-reads").is_none());
    assert_eq!(params("element.style")["properties"]["ids"]["x-khp-role"], "targets");
    assert_eq!(params("element.setText")["properties"]["id"]["x-khp-role"], "targets");
    assert_eq!(params("arrange.ungroup")["properties"]["ids"]["x-khp-role"], "targets");
    assert_eq!(params("mindmap.addChild")["properties"]["id"]["x-khp-role"], "targets");
    assert_eq!(params("layout.mindmap")["properties"]["id"]["x-khp-role"], "targets");
    // frame.add is the person's since 2026-12-11 (its `children` declaration is audited on the
    // editor's path, object_params.rs): not offered to an agent.
    assert!(commands.iter().all(|listed| listed.id != "frame.add"), "frame.add is not offered to an agent");
    assert!(params("file.render").get("x-khp-reads").is_none());
    let mut view = params("file.render")["properties"]["target"]["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    view.sort();
    assert_eq!(view, ["area", "frame", "id", "objectId", "page", "part"]);
    let _ = std::fs::remove_dir_all(root);
}

/// A preview's answer names what it drew as every read does (`page:…`, `shape:…`), whether the
/// tools ask for it as the agent or, as the inspect tool's preview does, as the person.
#[test]
fn a_preview_names_what_it_drew_by_the_ids_the_reads_answer() {
    let (mut kit, id, root) = open("preview-ids");
    let plan = page_id(&mut kit, &id, "Plan");
    let elements = json!([
        { "kind": "frame", "frame": { "x": 300, "y": 0, "width": 200, "height": 200 }, "text": "Box" },
        { "kind": "shape", "frame": { "x": 600, "y": 0, "width": 160, "height": 100 }, "text": "Next" }
    ]);
    let made = run(&mut kit, &id, "element.add", json!({ "page": plan, "elements": elements }), Origin::Agent);
    let (frame, shape) = (made["ids"][0].clone(), made["ids"][1].clone());
    for origin in [Origin::Agent, Origin::User] {
        let framed = run(&mut kit, &id, "file.render", json!({ "target": { "frame": frame } }), origin);
        assert_eq!((framed["page"].clone(), framed["frame"].clone()), (json!(plan), frame.clone()));
        let drawn = run(&mut kit, &id, "file.render", json!({ "target": { "objectId": shape } }), origin);
        assert_eq!((drawn["page"].clone(), drawn["objectId"].clone()), (json!(plan), shape.clone()));
    }
    assert!(frame.as_str().is_some_and(|id| id.starts_with("shape:")) && plan.starts_with("page:"), "{frame} {plan}");
    let _ = std::fs::remove_dir_all(root);
}
