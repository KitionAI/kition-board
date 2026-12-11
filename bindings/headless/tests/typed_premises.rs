//! The premises the kit answers the guard name objects by the ids the guard reads in others'
//! changes (`shape:…`, `page:…`, the schema's tool ids): for each kept write family, through the
//! real tools with `basis`, another writer's change of what the write reads on the same object
//! refuses it as a conflict naming that object, and a change of another object lets it apply with
//! both in the file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;
use kition_board_kit::BoardDocument;
use kition_kit::kdm::ObjectId;
use serde_json::{Value, json};
use support::*;

/// One write family: the agent's step, the colleague's change of the same member of the object
/// it acts on (and that object), the colleague's change of another object, and what the file holds
/// when both apply.
struct Family {
    name: &'static str,
    write: fn(&Fixture) -> (&'static str, Value),
    same: fn(&Fixture) -> ((&'static str, Value), Value),
    other: fn(&Fixture) -> (&'static str, Value),
    both: fn(&Fixture, &BoardDocument) -> bool,
}

fn element<'a>(doc: &'a BoardDocument, id: &Value) -> &'a kition_board_kdm::Element {
    doc.model().element(&ObjectId::from_string(bare(id))).unwrap()
}

fn page_name(doc: &BoardDocument, id: &Value) -> String {
    doc.model().page(&ObjectId::from_string(bare(id))).unwrap().name.clone()
}

const FAMILIES: &[Family] = &[
    Family {
        name: "element.style",
        write: |f| ("element.style", json!({"ids":[f.a],"style":{"fillColor":{"preset":"blue"}}})),
        same: |f| (("element.style", json!({"ids":[f.a],"style":{"fillColor":{"preset":"red"}}})), f.a.clone()),
        other: |f| ("element.style", json!({"ids":[f.b],"style":{"fillColor":{"preset":"red"}}})),
        both: |f, doc| {
            element(doc, &f.a).register("fillColor") == Some(&json!({"preset":"blue"}))
                && element(doc, &f.b).register("fillColor") == Some(&json!({"preset":"red"}))
        },
    },
    Family {
        name: "element.setText",
        write: |f| ("element.setText", json!({"id":f.a,"text":"Mine"})),
        same: |f| (("element.setText", json!({"id":f.a,"text":"Theirs"})), f.a.clone()),
        other: |f| ("element.setText", json!({"id":f.b,"text":"Theirs"})),
        both: |f, doc| element(doc, &f.a).text == "Mine" && element(doc, &f.b).text == "Theirs",
    },
    Family {
        name: "element.transform dx",
        write: |f| ("element.transform", json!({"ids":[f.a],"dx":10,"dy":0})),
        same: |f| (("element.move", json!({"ids":[f.a],"delta":[5,0]})), f.a.clone()),
        other: |f| ("element.move", json!({"ids":[f.b],"delta":[5,0]})),
        both: |f, doc| element(doc, &f.a).position.unwrap().x == 10.0 && element(doc, &f.b).position.unwrap().x == 305.0,
    },
    Family {
        name: "element.transform rotateBy",
        write: |f| ("element.transform", json!({"ids":[f.a],"rotateBy":30})),
        same: |f| (("element.rotate", json!({"ids":[f.a],"angle":10})), f.a.clone()),
        other: |f| ("element.rotate", json!({"ids":[f.b],"angle":10})),
        both: |f, doc| element(doc, &f.a).rotation == 30.0 && element(doc, &f.b).rotation == 10.0,
    },
    Family {
        name: "edit.delete",
        write: |f| ("edit.delete", json!({"ids":[f.a]})),
        same: |f| (("element.setText", json!({"id":f.a,"text":"Theirs"})), f.a.clone()),
        other: |f| ("element.setText", json!({"id":f.b,"text":"Theirs"})),
        both: |f, doc| doc.model().element(&ObjectId::from_string(bare(&f.a))).is_none() && element(doc, &f.b).text == "Theirs",
    },
    Family {
        name: "element.transform frame",
        write: |f| ("element.transform", json!({"ids":[f.a],"frame":{"x":0,"y":0,"width":200,"height":120}})),
        same: |f| (("element.resize", json!({"id":f.a,"frame":{"x":0,"y":0,"width":300,"height":200}})), f.a.clone()),
        other: |f| ("element.resize", json!({"id":f.b,"frame":{"x":300,"y":0,"width":300,"height":200}})),
        both: |f, doc| {
            element(doc, &f.a).size == Some(kition_board_kdm::Size::new(200.0, 120.0))
                && element(doc, &f.b).size == Some(kition_board_kdm::Size::new(300.0, 200.0))
        },
    },
    Family {
        name: "element.set",
        write: |f| ("element.set", json!({"id":f.a,"set":{"shapeKind":"ellipse"}})),
        same: |f| (("element.set", json!({"id":f.a,"set":{"shapeKind":"diamond"}})), f.a.clone()),
        other: |f| ("element.set", json!({"id":f.b,"set":{"shapeKind":"diamond"}})),
        both: |f, doc| {
            element(doc, &f.a).register("shapeKind") == Some(&json!("ellipse")) && element(doc, &f.b).register("shapeKind") == Some(&json!("diamond"))
        },
    },
    Family {
        name: "element.lock",
        write: |f| ("element.lock", json!({"ids":[f.a],"locked":true})),
        same: |f| (("element.lock", json!({"ids":[f.a],"locked":true})), f.a.clone()),
        other: |f| ("element.lock", json!({"ids":[f.b],"locked":true})),
        both: |f, doc| element(doc, &f.a).locked && element(doc, &f.b).locked,
    },
    Family {
        name: "element.reparent",
        write: |f| ("element.reparent", json!({"ids":[f.a],"parent":f.frame})),
        same: |f| (("element.reparent", in_place(&f.doc(), &f.a, &f.frame)), f.a.clone()),
        other: |f| ("element.style", json!({"ids":[f.b],"style":{"fillColor":{"preset":"red"}}})),
        both: |f, doc| {
            element(doc, &f.a).parent.as_ref().map(ObjectId::as_str) == Some(bare(&f.frame).as_str())
                && element(doc, &f.b).register("fillColor") == Some(&json!({"preset":"red"}))
        },
    },
    Family {
        name: "arrange.bringToFront",
        write: |f| ("arrange.bringToFront", json!({"ids":[f.a]})),
        same: |f| (("edit.delete", json!({"ids":[f.a]})), f.a.clone()),
        other: |f| ("element.setText", json!({"id":f.b,"text":"Theirs"})),
        both: |f, doc| {
            let page = &doc.model().pages()[0];
            page.elements.last().map(ObjectId::as_str) == Some(bare(&f.a).as_str()) && element(doc, &f.b).text == "Theirs"
        },
    },
    Family {
        name: "connector.add",
        write: |f| ("connector.add", json!({"page":f.page,"start":{"element":f.a},"end":{"element":f.b}})),
        same: |f| (("element.rotate", json!({"ids":[f.a],"angle":30})), f.a.clone()),
        other: |f| ("element.setText", json!({"id":f.child,"text":"Theirs"})),
        both: |f, doc| {
            let page = &doc.model().pages()[0];
            doc.model().elements_of(page).any(|element| element.kind == kition_board_kdm::Kind::Connector) && element(doc, &f.child).text == "Theirs"
        },
    },
    Family {
        name: "page.rename",
        write: |f| ("page.rename", json!({"page":f.other_page,"name":"Mine"})),
        same: |f| (("page.rename", json!({"page":f.other_page,"name":"Theirs"})), f.other_page.clone()),
        other: |f| ("page.rename", json!({"page":f.page,"name":"Theirs"})),
        both: |f, doc| page_name(doc, &f.other_page) == "Mine" && page_name(doc, &f.page) == "Theirs",
    },
];

#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_what_a_write_reads_refuses_it_and_a_change_elsewhere_lets_it_apply() {
    for family in FAMILIES {
        // (a) The same member of the same object: refused, naming the object as the guard reads it.
        let f = Fixture::new();
        let basis = f.basis().await;
        let ((command, params), object) = (family.same)(&f);
        f.outside(&[(command, params)]);
        let before = f.file();
        let (command, params) = (family.write)(&f);
        let refused = f.write(basis, command, params).await.expect_err(family.name);
        assert_eq!(refused["error"]["code"], "conflict", "{}: {refused}", family.name);
        assert!(object.as_str().is_some_and(|id| id.starts_with("shape:") || id.starts_with("page:")), "{object}");
        assert!(
            refused["conflicts"].as_array().unwrap().iter().any(|conflict| conflict["id"] == object),
            "{}: names {object}: {refused}",
            family.name
        );
        assert_eq!(f.file(), before, "{}: nothing written", family.name);
        f.shutdown().await;
        // (b) Another object: the write applies, and the file holds both changes.
        let f = Fixture::new();
        let basis = f.basis().await;
        let (command, params) = (family.other)(&f);
        f.outside(&[(command, params)]);
        let (command, params) = (family.write)(&f);
        f.write(basis, command, params).await.unwrap_or_else(|error| panic!("{}: {error}", family.name));
        assert!((family.both)(&f, &f.doc()), "{}: the file holds both changes", family.name);
        f.shutdown().await;
    }
}

/// Another writer's change of a box an agent moves, and what the file holds of it after.
type Beside = (&'static str, Value, fn(&kition_board_kdm::Element) -> bool);

/// An agent reads and writes a box as one `frame` (the schema's `agentNames`), while the board
/// keeps it as three stored members, `position`, `size` and `rotation`, which the guard compares:
/// another writer's resize or turn of the box an agent moves lets the move apply with both in the
/// file, and an agent's write of a whole `frame` holds all three members, so another writer's
/// move, resize or turn of that box refuses it as a conflict naming the box.
#[tokio::test(flavor = "multi_thread")]
async fn a_frame_is_three_stored_members_a_move_beside_a_resize_applies_and_a_whole_frame_holds_all_three() {
    // A move by the agent beside another writer's resize, and beside another writer's turn.
    let beside: [Beside; 2] = [
        ("element.resize", json!({"frame":{"x":0,"y":0,"width":300,"height":200}}), |a| a.size == Some(kition_board_kdm::Size::new(300.0, 200.0))),
        ("element.rotate", json!({"angle":30}), |a| a.rotation == 30.0),
    ];
    for (command, mut params, theirs) in beside {
        let f = Fixture::new();
        let basis = f.basis().await;
        if command == "element.resize" {
            params["id"] = f.a.clone();
        } else {
            params["ids"] = json!([f.a]);
        }
        f.outside(&[(command, params)]);
        f.write(basis, "element.transform", json!({"ids":[f.a],"dx":10,"dy":0}))
            .await
            .unwrap_or_else(|error| panic!("a move beside {command}: {error}"));
        let doc = f.doc();
        let a = element(&doc, &f.a);
        assert_eq!(a.position.unwrap().x, 10.0, "the move beside {command} applies");
        assert!(theirs(a), "{command} stays beside the move: {a:?}");
        f.shutdown().await;
    }
    // The agent reads the box as `frame`, and a write of a whole frame holds each stored member.
    let others: [(&str, Value); 3] = [
        ("element.move", json!({"delta":[5,0]})),
        ("element.resize", json!({"frame":{"x":0,"y":0,"width":300,"height":200}})),
        ("element.rotate", json!({"angle":30})),
    ];
    // Each frame twice: as `board_query` read it (`rotation` null on an unturned box), and as
    // the guide writes one (`rotation` left out).
    let mut written_over = Vec::new();
    for ((command, mut params), as_read) in others.iter().flat_map(|other| [(other.clone(), true), (other.clone(), false)]) {
        let f = Fixture::new();
        let read = f.ok("query", json!({"follow":"pages.0.elements","fields":["frame"]})).await;
        let objects = read.get("objects").or_else(|| read.get("results")).cloned().unwrap_or(read.clone());
        let mine = objects.as_array().unwrap().iter().find(|object| object["id"] == f.a).cloned().unwrap_or_else(|| panic!("{read}"));
        assert_eq!(
            mine["fields"]["frame"],
            json!({"x":0,"y":0,"width":160,"height":100,"rotation":null}),
            "board_query reads the box as one frame: {mine}"
        );
        let basis = f.basis().await;
        if command == "element.resize" {
            params["id"] = f.a.clone();
        } else {
            params["ids"] = json!([f.a]);
        }
        f.outside(&[(command, params)]);
        let before = f.file();
        let mut frame = mine["fields"]["frame"].clone();
        frame["width"] = json!(200);
        if !as_read {
            frame.as_object_mut().unwrap().retain(|_, member| !member.is_null());
        }
        match f.write(basis, "element.transform", json!({"ids":[f.a],"frame":frame})).await {
            Ok(applied) => written_over.push(format!("{command}, frame {frame}: {applied}")),
            Err(refused) => {
                assert_eq!(refused["error"]["code"], "conflict", "a frame after {command}: {refused}");
                assert!(refused["conflicts"].as_array().unwrap().iter().any(|conflict| conflict["id"] == f.a), "{command}: names the box: {refused}");
                assert_eq!(f.file(), before, "{command}: nothing written");
            }
        }
        f.shutdown().await;
    }
    assert!(written_over.is_empty(), "a whole frame was written over another writer's change of the box: {written_over:#?}");
}
