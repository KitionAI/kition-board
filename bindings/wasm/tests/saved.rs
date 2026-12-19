//! Native f64/KDM values, materialised geometry and derived facts survive save.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
use kition_board_kit::BoardDocument;
use kition_kit::{KitDocument, session::KitSessionDocument};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn check(doc: &mut BoardDocument, label: &str) -> Value {
    let state = doc.session().kdm_state().state_json().unwrap();
    let saved = doc.save(None).unwrap();
    let back = BoardDocument::open("Invariant.kboard", &saved).unwrap();
    assert_eq!(state, back.session().kdm_state().state_json().unwrap(), "KDM state after {label}");
    assert_eq!(doc.model(), back.model(), "engine view after {label}");
    assert_eq!(doc.derived(&[], &[]).unwrap(), back.derived(&[], &[]).unwrap(), "derived values after {label}");
    back.session().kdm_state().state_json().unwrap()
}

fn run(doc: &mut BoardDocument, command: &str, params: Value, count: &mut usize) -> Value {
    let before = doc.session().kdm_state().state_json().unwrap();
    let version = doc.version();
    let result = doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    let saved = check(doc, command);
    let receipt = serde_json::to_value(doc.session().kdm_state().changes_since(&version).unwrap()).unwrap();
    let reopened_diff = serde_json::to_value(kition_kit::kdm::reread::diff_paired(&kition_board_kdm::schema(), &before, &saved)).unwrap();
    for list in ["created", "changed", "moved", "deleted"] {
        assert_eq!(receipt[list], reopened_diff[list], "stored-field receipt {list} after {command}");
    }
    *count += 1;
    result
}

fn fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            fixtures(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "kboard") {
            out.push(path);
        }
    }
}

#[test]
fn every_fixture_and_representative_command_reopens_as_the_exact_in_memory_state() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = Vec::new();
    fixtures(&root.join("conformance"), &mut paths);
    fixtures(&root.join("cases"), &mut paths);
    paths.sort();
    assert!(!paths.is_empty());
    let mut commands = 0;
    for path in &paths {
        let mut doc = BoardDocument::open("Invariant.kboard", &std::fs::read(path).unwrap()).unwrap();
        check(&mut doc, "open");
        let made = run(
            &mut doc,
            "element.add",
            json!({"elements":[
                {"kind":"shape","frame":{"x":0.1,"y":1.0/3.0,"width":120.123456789,"height":60.987654321},"text":"Alpha"},
                {"kind":"text","frame":{"x":400.1,"y":30.2},"text":"Beta"}
            ]}),
            &mut commands,
        );
        let (a, b) = (made["ids"][0].clone(), made["ids"][1].clone());
        let frame = run(
            &mut doc,
            "frame.add",
            json!({"frame": { "x": -10.1, "y": -10.2, "width": 310.4, "height": 310.6 },"children":[a]}),
            &mut commands,
        )["id"]
            .clone();
        for (command, params) in [
            ("element.style", json!({"ids":[a,b],"style":{"opacity":0.123456789123,"fontSize":27.123456789}})),
            ("element.move", json!({"ids":[frame],"delta":[1.0/7.0,1.0/3.0]})),
            ("element.resize", json!({"id":a,"frame": { "x": 0.123, "y": 0.456, "width": 120.666, "height": 59.556 }})),
            ("element.rotate", json!({"ids":[a],"angle":17.123456789})),
            ("element.setText", json!({"id":b,"text":"Changed text"})),
            ("text.mark", json!({"id":b,"range":{ "start": 0, "end": 7 },"mark":"bold","value":true})),
            ("frame.fit", json!({"id":frame,"padding":12.3456789})),
            ("arrange.align", json!({"ids":[a,b],"vertical": "top"})),
            ("layout.stack", json!({"ids":[a,b],"axis":"horizontal","gap":1.0/3.0})),
        ] {
            run(&mut doc, command, params, &mut commands);
        }
        let connector = run(&mut doc, "connector.add", json!({"start":{"element":a},"end":{"element":b},"text":"Edge"}), &mut commands)["id"].clone();
        for (command, params) in [
            ("connector.setLabel", json!({"id":connector,"text":"Next","labelPosition":1.0/3.0})),
            ("connector.setWaypoints", json!({"id":connector,"waypoints":[[222.222,111.111]]})),
            ("connector.bind", json!({"id":connector,"end":"end","to":{"point":[500.123456789,300.987654321]}})),
        ] {
            run(&mut doc, command, params, &mut commands);
        }
        let group = run(&mut doc, "arrange.group", json!({"ids":[a,b]}), &mut commands)["id"].clone();
        run(&mut doc, "arrange.ungroup", json!({"ids":[group]}), &mut commands);
        let duplicate = run(&mut doc, "edit.duplicate", json!({"ids":[a],"offset":[0.1,0.2]}), &mut commands)["ids"].clone();
        run(&mut doc, "edit.delete", json!({"ids":duplicate}), &mut commands);
        run(&mut doc, "stroke.add", json!({"points":[[1.123456789,2.987654321],[100.1,200.2]]}), &mut commands);
        run(
            &mut doc,
            "card.add",
            json!({"url":"https://example.com","frame":{"x":123.123456789,"y":321.987654321, "width": 320, "height": 200 }}),
            &mut commands,
        );
        let first_page = doc.model().pages()[0].id.as_str().to_owned();
        run(&mut doc, "page.add", json!({"name":"Invariant","before":first_page}), &mut commands);
    }
    println!("in-memory == saved: {} fixture files, {commands} commands, 0 KDM state/view/derived/receipt mismatches", paths.len());
}
