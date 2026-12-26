#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kdm::pictures::PictureCache;
use kition_board_kdm::{BoardModel, create_kdm_state};
use kition_kit::diagnostics::{Diagnostic, Severity};
use kition_kit::kdm::{ActorId, ObjectId, Origin};
use kition_kit::session::KitSession;
use serde_json::{Value, json};

use crate::check;

struct Board {
    session: KitSession<BoardModel>,
}

impl Board {
    fn new() -> Self {
        let kdm_state = create_kdm_state("Plan", None, ActorId::random(), &Origin::system("create")).unwrap();
        let session = KitSession::from_kdm_state(kdm_state, Box::new(PictureCache::default())).unwrap();
        Self { session }
    }

    fn run(&mut self, command: &str, params: Value) -> Value {
        let page = self.session.model().pages()[0].id.clone();
        self.session
            .execute(&Origin::person("person:test"), |model, tx| {
                let mut ctx = kition_board_model::Ctx { doc_id: "doc", active_page: Some(&page) };
                kition_board_model::run(model, tx, &mut ctx, command, &params)
            })
            .unwrap()
            .0
    }

    fn shape(&mut self, x: f64, y: f64, extra: Value) -> String {
        let mut element = json!({ "kind": "shape", "frame": { "x": x, "y": y, "width": 160, "height": 80 } });
        if let (Some(target), Some(extra)) = (element.as_object_mut(), extra.as_object()) {
            target.extend(extra.clone());
        }
        self.run("element.add", json!({ "elements": [element] }))["ids"][0].as_str().unwrap().to_owned()
    }

    fn check(&self) -> Vec<Diagnostic> {
        check(self.session.model())
    }

    fn codes(&self) -> Vec<String> {
        self.check().into_iter().map(|found| found.code).collect()
    }
}

fn count(codes: &[String], code: &str) -> usize {
    codes.iter().filter(|found| *found == code).count()
}

#[test]
fn a_healthy_board_has_nothing_to_report() {
    let mut board = Board::new();
    let a = board.shape(0.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "Start" }));
    let b = board.shape(300.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "End" }));
    board.run("connector.add", json!({ "start": { "element": a }, "end": { "element": b } }));
    board.run("frame.add", json!({ "frame": { "x": -40, "y": -40, "width": 540, "height": 240 }, "children": [a, b] }));
    assert_eq!(board.codes(), Vec::<String>::new());
}

#[test]
fn flow_chart_rules() {
    let mut board = Board::new();
    let a = board.shape(0.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "Start" }));
    let b = board.shape(100.0, 20.0, json!({ "shapeStyle": "flowNode" }));
    let c = board.shape(600.0, 0.0, json!({ "shapeStyle": "mindNode" }));
    let found = board.check();
    let codes: Vec<String> = found.iter().map(|found| found.code.clone()).collect();
    assert_eq!(count(&codes, "board.missing-label"), 2, "{codes:?}");
    assert_eq!(count(&codes, "board.disconnected-node"), 2, "two flow nodes, neither connected");
    assert_eq!(count(&codes, "board.overlap"), 1, "the two flow nodes overlap");
    let missing = found
        .iter()
        .find(|found| found.code == "board.missing-label" && found.target.object_id.as_ref().and_then(|id| id.as_str()) == Some(c.as_str()))
        .unwrap();
    assert!(missing.fix.is_none(), "the label is the author's to give");
    assert!(missing.message.contains("element.setText {id, text}"), "the message says which command takes it: {}", missing.message);
    // The page it is on, by the id an agent reads and names in a command's `page` (the first page).
    let first = format!("page:{}", board.session.model().pages()[0].id.as_str());
    assert_eq!(missing.target.part.as_deref(), Some(first.as_str()));
    assert_eq!(missing.target.page, None, "a page is named one way");
    let _ = (a, b);
}

#[test]
fn overflowing_overlapping_and_outside_text() {
    let mut board = Board::new();
    board.shape(
        0.0,
        0.0,
        json!({ "text": "A label far too long to fit inside a small box at all, wrapping onto many many lines", "frame": { "x": 0, "y": 0, "width": 80, "height": 40 } }),
    );
    board.run(
        "element.add",
        json!({ "elements": [
        { "kind": "text", "frame": { "x": 0, "y": 300 }, "text": "Notes" },
        { "kind": "text", "frame": { "x": 10, "y": 305 }, "text": "More notes" },
    ] }),
    );
    let frame = board.run("frame.add", json!({ "frame": { "x": 500, "y": 0, "width": 200, "height": 200 } }))["id"].as_str().unwrap().to_owned();
    let inside = board.shape(520.0, 20.0, json!({ "parent": frame, "text": "In" }));
    board.run("element.move", json!({ "ids": [inside], "delta": [150, 0] }));
    let codes = board.codes();
    assert_eq!(count(&codes, "board.label-overflow"), 1, "{codes:?}");
    assert_eq!(count(&codes, "board.overlapping-label"), 1, "{codes:?}");
    assert_eq!(count(&codes, "board.outside-frame"), 1, "{codes:?}");
    assert_eq!(count(&codes, "board.empty-frame"), 0, "the frame has a child");
    let empty = board.run("frame.add", json!({ "frame": { "x": 900, "y": 0, "width": 100, "height": 100 } }));
    assert!(empty["id"].is_string());
    assert_eq!(count(&board.codes(), "board.empty-frame"), 1);
}

/// `layout.stack` moves the later of two elements and `frame.fit` changes the frame, and both are refused
/// where that one is locked (regressions/issue-check-fix-locked).
#[test]
fn a_fix_a_lock_would_refuse_is_not_given() {
    let given = |board: &Board, code: &str| {
        let found = board.check().into_iter().find(|found| found.code == code).unwrap();
        (found.message, found.fix.map(|fix| (fix.command, fix.params.unwrap())))
    };
    let lock = |board: &mut Board, id: &str, locked: bool| board.run("element.lock", json!({ "ids": [id], "locked": locked }));

    let node = |x: f64, text: &str| json!({ "kind": "shape", "shapeStyle": "flowNode", "frame": { "x": x, "y": 0, "width": 160, "height": 80 }, "text": text });
    let text = |y: f64, text: &str| json!({ "kind": "text", "frame": { "x": 0, "y": y }, "text": text });
    let overlaps =
        [("board.overlap", node(0.0, "Start"), node(100.0, "End")), ("board.overlapping-label", text(0.0, "Notes"), text(5.0, "More notes"))];
    // Ids are drawn at random, and which of the two is named first follows them: every order comes up.
    for (code, first, second) in overlaps.iter().cycle().take(16) {
        let mut board = Board::new();
        let made = board.run("element.add", json!({ "elements": [first, second] }));
        let ids: Vec<&str> = made["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap()).collect();
        lock(&mut board, ids[1], true);
        let (message, fix) = given(&board, code);
        assert_eq!(fix, None, "{code}: the one that would move is locked");
        assert!(message.ends_with(&format!("{} is locked, so it is not moved out of the way.", second["text"])), "{message}");
        // The one that stays where it is may be locked.
        lock(&mut board, ids[1], false);
        lock(&mut board, ids[0], true);
        let (_, fix) = given(&board, code);
        let (command, params) = fix.unwrap();
        board.run(&command, params);
        assert_eq!(count(&board.codes(), code), 0, "{code}: the fix ran and cleared it");
    }

    let mut board = Board::new();
    let frame = board.run("frame.add", json!({ "frame": { "x": 0, "y": 0, "width": 200, "height": 200 } }))["id"].as_str().unwrap().to_owned();
    let inside = board.shape(20.0, 20.0, json!({ "parent": frame, "text": "In" }));
    board.run("element.move", json!({ "ids": [inside], "delta": [150, 0] }));
    lock(&mut board, &frame, true);
    let (message, fix) = given(&board, "board.outside-frame");
    assert_eq!(fix, None);
    assert!(message.ends_with("The frame is locked, so it is not resized."), "{message}");
    lock(&mut board, &frame, false);
    let (command, params) = given(&board, "board.outside-frame").1.unwrap();
    board.run(&command, params);
    assert_eq!(count(&board.codes(), "board.outside-frame"), 0);
}

#[test]
fn connectors_through_nodes_and_dangling_bindings() {
    let mut board = Board::new();
    let a = board.shape(0.0, 0.0, json!({ "text": "A" }));
    let b = board.shape(600.0, 0.0, json!({ "text": "B" }));
    let middle = board.shape(300.0, 0.0, json!({ "text": "In the way" }));
    let link =
        board.run("connector.add", json!({ "start": { "element": a, "anchor": [1, 0.5] }, "end": { "element": b, "anchor": [0, 0.5] } }))["id"]
            .as_str()
            .unwrap()
            .to_owned();
    let found = board.check();
    let crossing = found.iter().find(|found| found.code == "board.connector-crosses-node").unwrap();
    assert_eq!(crossing.severity, Severity::Info);
    assert_eq!(crossing.target.object_id.as_ref().and_then(|id| id.as_str()), Some(link.as_str()));
    // A target deleted without the repair (an unrepaired import, a read-only reader).
    let target = ObjectId::from_string(&b);
    board.session.execute(&Origin::person("person:test"), |_, tx| Ok(tx.delete(&target)?)).unwrap();
    let found = board.check();
    let dangling: Vec<&Diagnostic> = found.iter().filter(|found| found.code == "board.dangling-binding").collect();
    assert_eq!(dangling.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "board.dangling-binding", "errors come first");
    assert!(dangling[0].fix.is_none(), "what the end should reach is the author's to say");
    assert!(dangling[0].message.contains("connector.bind {id, end: \"end\", to}"), "{}", dangling[0].message);
    let _ = middle;
}

#[test]
fn pictures_without_an_asset_and_cards_without_targets() {
    let mut board = Board::new();
    let hash = "ab".repeat(32);
    let image = json!({ "asset": format!("kition-asset:{hash}"), "mime": "image/png", "size": 67 });
    let picture = board.run("image.insert", json!({ "image": image, "frame": { "x": 0, "y": 0, "width": 40, "height": 40 } }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(count(&board.codes(), "board.image-no-asset"), 0, "the picture names its asset; its bytes are the host's");
    // A picture whose `image` is not a reference (a value written around the commands).
    let id = ObjectId::from_string(&picture);
    board
        .session
        .execute(&Origin::person("person:test"), |_, tx| Ok(tx.set(&id, "image", json!({ "hash": hash, "mime": "image/png", "size": 67 }))?))
        .unwrap();
    assert_eq!(count(&board.codes(), "board.image-no-asset"), 1);

    // A card's target is checked only when files are lent.
    board.run("card.add", json!({ "file": "plans/Missing.md", "frame": { "x": 0, "y": 200, "width": 320, "height": 200 } }));
    board.run("card.add", json!({ "url": "https://kition.ai", "frame": { "x": 400, "y": 200, "width": 320, "height": 200 } }));
    assert_eq!(count(&board.codes(), "board.card-target-missing"), 0, "nothing lent: unknown, not missing");
    let root = std::env::temp_dir().join(format!("kition-board-check-{}", std::process::id()));
    std::fs::create_dir_all(root.join("plans")).unwrap();
    kition_kit::host::set_root(Some(root.clone()));
    kition_kit::host::set_folder("");
    let missing = count(&board.codes(), "board.card-target-missing");
    std::fs::write(root.join("plans/Missing.md"), "# Here now").unwrap();
    let present = count(&board.codes(), "board.card-target-missing");
    kition_kit::host::set_root(None);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!((missing, present), (1, 0));
}

#[test]
fn an_agent_reads_a_check_naming_each_element_by_the_id_it_writes() {
    let mut board = Board::new();
    let frame = board.run("frame.add", json!({ "frame": { "x": 0, "y": 0, "width": 100, "height": 100 } }))["id"].as_str().unwrap().to_owned();
    let named = board.shape(400.0, 0.0, json!({ "shapeStyle": "flowNode", "text": "Alone" }));
    let bare = board.shape(800.0, 0.0, json!({ "shapeStyle": "flowNode" }));
    let person = board.check();
    let agent = crate::agent_check_opened(board.session.model(), &[]);
    let message = |found: &[Diagnostic], code: &str, id: &str| {
        found
            .iter()
            .find(|found| found.code == code && found.target.object_id.as_ref().and_then(|object| object.as_str()) == Some(id))
            .unwrap()
            .message
            .clone()
    };
    assert_eq!(message(&person, "board.empty-frame", &frame), format!("The frame frame {frame} holds no elements."));
    assert_eq!(message(&agent, "board.empty-frame", &frame), format!("The frame shape:{frame} holds no elements."));
    assert_eq!(message(&person, "board.disconnected-node", &bare), format!("The flow-chart node shape {bare} has no connector."));
    assert_eq!(message(&agent, "board.disconnected-node", &bare), format!("The flow-chart node shape:{bare} has no connector."));
    assert_eq!(
        message(&agent, "board.disconnected-node", &named),
        "The flow-chart node \"Alone\" has no connector.",
        "a labelled node is named by its text"
    );
    let rest = |found: &[Diagnostic]| found.iter().map(|found| (found.code.clone(), found.target.clone(), found.fix.clone())).collect::<Vec<_>>();
    assert_eq!(format!("{:?}", rest(&agent)), format!("{:?}", rest(&person)), "the same codes, targets and fixes");
}
