//! Independent writers replace the file between observation and writing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;
use kition_kit::kdm::ObjectId;
use kition_kits::tools::{CallOptions, Guard};
use serde_json::{Value, json};
use support::*;

fn fill(id: &Value, color: &str) -> Value {
    json!({"ids":[id],"style":{"fillColor":{"preset":color}}})
}

#[tokio::test(flavor = "multi_thread")]
async fn unrelated_fields_apply_and_others_names_only_the_changed_object() {
    for same in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        let other = if same { &f.a } else { &f.b };
        f.outside(&[("element.setText", json!({"id":other,"text":"Colleague"}))]);
        let ran = f.write(basis, "element.style", fill(&f.a, "blue")).await.unwrap();
        assert_eq!(
            ran["others"]["changed"].as_array().unwrap().iter().map(|item| item["id"].clone()).collect::<Vec<_>>(),
            vec![other.clone()],
            "{ran}"
        );
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_field_or_deleted_target_is_refused_without_writing() {
    for deleted in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        if deleted {
            f.outside(&[("edit.delete", json!({"ids":[f.a]}))]);
        } else {
            f.outside(&[("element.style", fill(&f.a, "red"))]);
        }
        let before = f.file();
        let refused = f.write(basis, "element.style", fill(&f.a, "blue")).await.unwrap_err();
        conflict(&refused, &f.a, if deleted { "deleted" } else { "changed" });
        assert_eq!(f.file(), before);
        f.shutdown().await;
    }
}

/// A point-addressed reparent (`element.move {reparent: true}`) is the editor's (decision
/// 2026-12-11, closed to agents): after another writer moved the destination frame, an agent's
/// call in that form is refused naming the kept way, and the file is unchanged. Its premise is
/// declared on the editor's path (`declarations_independent.rs`, the `element.move` reparent row).
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_point_addressed_reparent_after_the_destination_moved_is_refused_naming_the_kept_way() {
    let f = Fixture::new();
    let basis = f.basis().await;
    f.outside(&[("element.move", json!({"ids":[f.frame],"delta":[800,0]}))]);
    let before = f.file();
    let refused = f.write(basis, "element.move", json!({"ids":[f.a],"delta":[50,400],"reparent":true})).await.unwrap_err();
    assert_eq!(refused["error"]["code"], "unknown-command", "{refused}");
    assert!(refused["error"]["message"].as_str().unwrap().contains("element.reparent {ids, parent}"), "{refused}");
    assert_eq!(f.file(), before);
    f.shutdown().await;
}

/// After another writer restacked one of two equal-area frames, an agent's point-addressed
/// reparent (`element.move {reparent: true}`, the editor's since 2026-12-11) is refused naming the
/// kept way, and the file is unchanged.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_point_addressed_reparent_after_equal_area_frames_were_restacked_is_refused_naming_the_kept_way() {
    let f = Fixture::new();
    f.outside(&[("frame.add", json!({"page":f.page,"frame": { "x": 0, "y": 400, "width": 500, "height": 300 },"text":"Second"}))]);
    let basis = f.basis().await;
    f.outside(&[("arrange.bringToFront", json!({"ids":[f.frame]}))]);
    let before = f.file();
    let refused = f.write(basis, "element.move", json!({"ids":[f.a],"delta":[50,400],"reparent":true})).await.unwrap_err();
    assert_eq!(refused["error"]["code"], "unknown-command", "{refused}");
    assert!(refused["error"]["message"].as_str().unwrap().contains("element.reparent {ids, parent}"), "{refused}");
    assert_eq!(f.file(), before);
    f.shutdown().await;
}

/// The agent's insertion place is the page `before` names (decision D4: an id that follows its
/// page). Translated from HEAD's index `at: 1`, where another's insertion before the index shifted
/// it and refused the write: now an insertion before or after leaves the place, and the write
/// applies just before that page; the page it names going away refuses it.
#[tokio::test(flavor = "multi_thread")]
async fn insertion_before_an_index_refuses_but_insertion_after_applies() {
    for change in ["before", "after", "anchor-deleted"] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.outside(&[match change {
            "before" => ("page.add", json!({"before":f.page,"name":"Colleague"})),
            "after" => ("page.add", json!({"name":"Colleague"})),
            _ => ("page.delete", json!({"page":f.other_page})),
        }]);
        let bytes = f.file();
        let answer = f.write(basis, "page.add", json!({"before":f.other_page,"name":"Agent"})).await;
        if change == "anchor-deleted" {
            conflict(&answer.unwrap_err(), &f.other_page, "deleted");
            assert_eq!(f.file(), bytes);
        } else {
            answer.unwrap();
            let doc = f.doc();
            let names = doc.model().pages().iter().map(|page| page.name.clone()).collect::<Vec<_>>();
            if change == "before" {
                assert_eq!(names, ["Colleague", "Page 1", "Agent", "Other"]);
            } else {
                assert_eq!(names, ["Page 1", "Agent", "Other", "Colleague"]);
            }
        }
        f.shutdown().await;
    }
}

/// After another writer's move, an agent's field write by id applies; its point-dependent move
/// (`element.move {reparent: true}`, the editor's since 2026-12-11) is refused naming the kept
/// way, and the file is unchanged.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_allows_a_field_write_by_id_and_an_agents_point_dependent_move_is_refused_naming_the_kept_way() {
    for point in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.outside(&[("element.move", json!({"ids":[f.a],"delta":[800,0]}))]);
        let bytes = f.file();
        if point {
            let error = f.write(basis, "element.move", json!({"ids":[f.a],"delta":[50,400],"reparent":true})).await.unwrap_err();
            assert_eq!(error["error"]["code"], "unknown-command", "{error}");
            assert!(error["error"]["message"].as_str().unwrap().contains("element.reparent {ids, parent}"), "{error}");
            assert_eq!(f.file(), bytes);
        } else {
            f.write(basis, "element.style", fill(&f.a, "blue")).await.unwrap();
            assert_eq!(
                f.doc().model().element(&ObjectId::from_string(bare(&f.a))).unwrap().register("fillColor"),
                Some(&json!({ "preset": "blue" }))
            );
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parents_move_refuses_a_child_move_but_allows_its_property_write() {
    for moving in [false, true] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.outside(&[("element.move", json!({"ids":[f.frame],"delta":[20,0]}))]);
        let bytes = f.file();
        if moving {
            let error = f.write(basis, "element.transform", json!({"ids":[f.child],"dx":10,"dy":0})).await.unwrap_err();
            conflict(&error, &f.child, "relocated");
            assert_eq!(f.file(), bytes);
        } else {
            f.write(basis, "element.style", fill(&f.child, "blue")).await.unwrap();
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn name_swaps_do_not_change_uuid_addresses_and_names_are_not_addresses() {
    let f = Fixture::new();
    let basis = f.basis().await;
    f.outside(&[("page.rename", json!({"page":f.page,"name":"Other"})), ("page.rename", json!({"page":f.other_page,"name":"Page 1"}))]);
    f.write(basis, "element.style", fill(&f.a, "blue")).await.unwrap();
    let bytes = f.file();
    let basis = f.basis().await;
    let error = f.write(basis, "page.rename", json!({"page":"Other","name":"Agent"})).await.unwrap_err();
    assert_ne!(error["error"]["code"], "conflict", "a name is an invalid UUID address: {error}");
    assert_eq!(f.file(), bytes);
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rename_away_keeps_the_page_uuid_and_rejects_the_old_name() {
    let f = Fixture::new();
    let basis = f.basis().await;
    f.outside(&[("page.rename", json!({"page":f.page,"name":"Away"}))]);
    let bytes = f.file();
    let error = f.write(basis.clone(), "page.rename", json!({"page":"Page 1","name":"Agent"})).await.unwrap_err();
    assert_ne!(error["error"]["code"], "conflict", "names are not resolved: {error}");
    assert_eq!(f.file(), bytes);
    let error = f.write(basis, "page.rename", json!({"page":f.page,"name":"Agent"})).await.unwrap_err();
    conflict(&error, &f.page, "changed");
    assert_eq!(f.file(), bytes);
    f.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn epoch_premise_and_off_have_their_declared_meaning() {
    for (guard, same, refused) in
        [(Guard::Premise, false, false), (Guard::Premise, true, true), (Guard::Epoch, false, true), (Guard::Off, true, false)]
    {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.outside(&[("element.style", fill(if same { &f.a } else { &f.b }, "red"))]);
        let bytes = f.file();
        let result = f
            .call_with(
                "run",
                json!({"basis":basis,"steps":[{"command":"element.style","params":fill(&f.a,"blue")}]}),
                CallOptions { guard, ..CallOptions::default() },
            )
            .await;
        assert_eq!(result.is_err(), refused, "{guard:?}: {result:?}");
        if refused {
            assert_eq!(result.unwrap_err()["error"]["code"], "conflict");
            assert_eq!(f.file(), bytes);
        }
        f.shutdown().await;
    }
}
