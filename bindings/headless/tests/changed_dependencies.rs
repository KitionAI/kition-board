//! Refuse changed dependencies and allow unrelated saved-file edits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;
use kition_kit::kdm::ObjectId;
use serde_json::json;
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn container_membership_ignores_isolated_creation_but_holds_new_children() {
    for child in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        let mut element = json!({"kind":"shape","frame":{"x":900,"y":0,"width":160,"height":100},"text":"Colleague"});
        if child {
            element["parent"] = f.frame.clone();
        }
        f.outside(&[("element.add", json!({"page":f.page,"elements":[element]}))]);
        let before = f.file();
        let result = f.write(basis, "element.transform", json!({"ids":[f.frame],"dx":20,"dy":0})).await;
        if child {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), before);
        } else {
            result.unwrap();
            assert_eq!(f.doc().model().element(&ObjectId::from_string(bare(&f.child))).unwrap().position.unwrap().x, 50.0);
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn keys_are_held_only_when_creation_checks_uniqueness() {
    for keyed in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.outside(&[("element.set", json!({"id":f.b,"set":{"key":"agent"}}))]);
        let mut element = json!({"kind":"shape","frame":{"x":900,"y":0,"width":160,"height":100}});
        if keyed {
            element["key"] = json!("agent");
        }
        let before = f.file();
        let result = f.write(basis, "element.add", json!({"page":f.page,"elements":[element]})).await;
        if keyed {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), before);
        } else {
            result.unwrap();
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn link_summaries_ignore_view_changes_but_hold_target_paths() {
    for target in [false, true] {
        let f = Fixture::new();
        f.outside(&[("card.add", json!({"page":f.page,"file":"notes/A.md","frame":{"x":900,"y":0, "width": 320, "height": 200 }}))]);
        let card = f.doc().model().elements_of(&f.doc().model().pages()[0]).find(|e| e.card.is_some()).unwrap().id.clone();
        let basis = f.basis().await;
        f.outside(&[("card.setTarget", json!({"id":card.as_str(),"file":if target {"notes/B.md"} else {"notes/A.md"},"view":{"heading":["New"]}}))]);
        let before = f.file();
        let result = f.write(basis, "link.retarget", json!({"from":"notes/A.md","to":"archive/A.md"})).await;
        if target {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), before);
        } else {
            result.unwrap();
            let doc = f.doc();
            let value = doc.model().element(&card).unwrap().card.as_ref().unwrap();
            assert_eq!(value.pointer("/target/path"), Some(&json!("archive/A.md")));
            assert_eq!(value["view"], json!({"heading":["New"]}));
        }
        f.shutdown().await;
    }
}

/// A point-addressed reparent (`element.move {reparent: true}`) is the editor's since 2026-12-11:
/// after another writer restacked or deleted either of two equal-area frames, an agent's call in
/// that form is refused naming the kept way (`element.reparent {ids, parent}`), and the file is
/// unchanged. The premise is declared on the editor's path (`declarations_independent.rs`).
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_point_addressed_reparent_among_equal_area_frames_is_refused_naming_the_kept_way() {
    for delete in [false, true] {
        for winner in [false, true] {
            let f = Fixture::new();
            f.outside(&[
                ("frame.add", json!({"page":f.page,"frame": { "x": 0, "y": 400, "width": 500, "height": 300 },"text":"Second"})),
                ("frame.add", json!({"page":f.page,"frame": { "x": 900, "y": 400, "width": 500, "height": 300 },"text":"Third"})),
            ]);
            let doc = f.doc();
            let second = doc.model().elements_of(&doc.model().pages()[0]).find(|e| e.text == "Second").unwrap().id.clone();
            let basis = f.basis().await;
            let changed = if winner { bare(&f.frame) } else { second.as_str().to_owned() };
            f.outside(&[if delete { ("edit.delete", json!({"ids":[changed]})) } else { ("arrange.bringToFront", json!({"ids":[changed]})) }]);
            let before = f.file();
            let refused = f.write(basis, "element.move", json!({"ids":[f.a],"delta":[50,400],"reparent":true})).await.unwrap_err();
            assert_eq!(refused["error"]["code"], "unknown-command", "{refused}");
            assert!(refused["error"]["message"].as_str().unwrap().contains("element.reparent {ids, parent}"), "{refused}");
            assert_eq!(f.file(), before);
            f.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn page_move_destinations_hold_the_gap_before_removing_the_source() {
    for forward in [false, true] {
        for before in [false, true] {
            let f = Fixture::new();
            f.outside(&[("page.add", json!({"name":"Third"})), ("page.add", json!({"name":"Fourth"}))]);
            let doc = f.doc();
            let pages: Vec<serde_json::Value> = doc.model().pages().iter().map(|page| json!(format!("page:{}", page.id.as_str()))).collect();
            let source = if forward { f.page.clone() } else { pages[3].clone() };
            // Its place: index 1, before the page there once the source leaves (`to: 1` was).
            let neighbour = if forward { pages[2].clone() } else { pages[1].clone() };
            let basis = f.basis().await;
            f.outside(&[if before { ("page.add", json!({"name":"Colleague","before":f.page})) } else { ("page.add", json!({"name":"Colleague"})) }]);
            let result = f.write(basis, "page.move", json!({"page":source,"before":neighbour})).await;
            // The place is the page `before` names (an id that follows its page, decision D4): a
            // page another added before it leaves that place, and the move applies there
            // (translated from HEAD's index `to: 1`, which that addition shifted and so refused).
            result.unwrap();
            let doc = f.doc();
            let order: Vec<&str> = doc.model().pages().iter().map(|page| page.id.as_str()).collect();
            let at = order.iter().position(|id| *id == bare(&source)).unwrap();
            assert_eq!(order[at + 1], bare(&neighbour), "the source sits just before the page `before` names");
            if !before {
                assert_eq!(order[1], bare(&source));
            }
            f.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn link_discovery_ignores_other_paths_and_holds_new_matching_cards() {
    for matching in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.outside(&[(
            "card.add",
            json!({"page":f.page,"file":if matching {"notes/A.md"} else {"other/A.md"},"frame":{"x":900,"y":0,"width":320,"height":200}}),
        )]);
        let before = f.file();
        let result = f.write(basis, "link.retarget", json!({"from":"notes","to":"archive"})).await;
        if matching {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), before);
        } else {
            result.unwrap();
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicate_drops_keys_but_still_holds_membership() {
    for child in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        if child {
            f.outside(&[(
                "element.add",
                json!({"page":f.page,"elements":[{"kind":"shape","parent":f.frame,"frame":{"x":50,"y":450,"width":160,"height":100}}]}),
            )]);
        } else {
            f.outside(&[("element.set", json!({"id":f.b,"set":{"key":"colleague"}}))]);
        }
        let before = f.file();
        let result = f.write(basis, "edit.duplicate", json!({"ids":[f.frame]})).await;
        if child {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), before);
        } else {
            result.unwrap();
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn keyed_creation_ignores_stacking_order_of_existing_keys() {
    let f = Fixture::new();
    f.outside(&[("element.set", json!({"id":f.a,"set":{"key":"a"}})), ("element.set", json!({"id":f.b,"set":{"key":"b"}}))]);
    let basis = f.basis().await;
    f.outside(&[("arrange.bringToFront", json!({"ids":[f.a]}))]);
    f.write(basis, "element.add", json!({"page":f.page,"elements":[{"kind":"shape","frame":{"x":900,"y":0,"width":160,"height":100},"key":"new"}]}))
        .await
        .unwrap();
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn link_deletion_ignores_other_paths_but_holds_matching_cards() {
    for matching in [false, true] {
        let f = Fixture::new();
        f.outside(&[(
            "card.add",
            json!({"page":f.page,"file":if matching {"notes/A.md"} else {"other/A.md"},"frame":{"x":900,"y":0,"width":320,"height":200}}),
        )]);
        let doc = f.doc();
        let card = doc.model().elements_of(&doc.model().pages()[0]).find(|element| element.card.is_some()).unwrap().id.clone();
        let basis = f.basis().await;
        f.outside(&[("edit.delete", json!({"ids":[card.as_str()]}))]);
        let before = f.file();
        let result = f.write(basis, "link.retarget", json!({"from":"notes","to":"archive"})).await;
        if matching {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), before);
        } else {
            result.unwrap();
        }
        f.shutdown().await;
    }
}
