//! Receipt bytes and the stored-child meaning of a container move.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;
use serde_json::{Value, json};
use support::*;

fn bytes(label: &str, receipt: &Value) {
    println!("receipt-bytes {label}: changes={} whole={}", receipt["changes"].to_string().len(), receipt.to_string().len());
    for list in ["changed", "moved"] {
        for entry in receipt["changes"][list].as_array().into_iter().flatten() {
            assert!(entry.get("carries").is_none(), "stored child changes are not derived carries: {receipt}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn property_move_parent_and_uniform_offset_receipt_sizes() {
    let f = Fixture::new();
    let receipt = f.write(f.basis().await, "element.style", json!({"ids":[f.a],"style":{"fillColor": { "preset": "blue" }}})).await.unwrap();
    bytes("one-property", &receipt);
    let receipt = f.write(f.basis().await, "element.transform", json!({"ids":[f.a],"dx":10,"dy":20})).await.unwrap();
    bytes("one-move", &receipt);
    f.shutdown().await;
    for count in [5, 200] {
        let f = Fixture::new();
        let elements = (1..count)
            .map(|n| json!({"kind":"shape","parent":f.frame,"frame":{"x":f64::from(n)*5.0,"y":450.0,"width":160,"height":100}}))
            .collect::<Vec<_>>();
        f.outside(&[("element.add", json!({"elements":elements}))]);
        let receipt = f.write(f.basis().await, "element.transform", json!({"ids":[f.frame],"dx":10,"dy":20})).await.unwrap();
        // The step's result names every element moved; one over the tool's 8,000-byte cut (the
        // typed ids, `shape:…`, are longer than the bare ones were) is shown in part and says how
        // many it names in all (`truncated.total` of `moved`).
        let step = &receipt["completed"][0];
        let moved = match step.get("truncated") {
            Some(cut) => {
                assert_eq!(cut["field"], "moved", "{cut}");
                cut["total"].as_u64().unwrap() as usize
            }
            None => step["result"]["moved"].as_array().unwrap().len(),
        };
        assert_eq!(moved, count as usize + 1);
        bytes(&format!("parent-{count}-children"), &receipt);
        f.shutdown().await;
    }
    let f = Fixture::new();
    let elements = (0..200).map(|n| json!({"kind":"shape","frame":{"x":f64::from(n)*5.0,"y":800.0,"width":160,"height":100}})).collect::<Vec<_>>();
    f.outside(&[("element.add", json!({"elements":elements}))]);
    let doc = f.doc();
    let ids = doc
        .model()
        .pages()
        .iter()
        .flat_map(|page| doc.model().elements_of(page))
        .filter(|element| element.position.is_some_and(|point| point.y == 800.0))
        .map(|element| shape_id(&json!(element.id.as_str())))
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 200);
    let receipt = f.write(f.basis().await, "element.transform", json!({"ids":ids,"dx":10,"dy":20})).await.unwrap();
    bytes("offset-200-objects", &receipt);
    f.shutdown().await;
}

/// Every string in `value` that is a bare KDM state id (a UUID with no `shape:` or `page:`), with
/// where it is.
fn bare_ids(value: &Value, at: &str, out: &mut Vec<String>) {
    match value {
        Value::String(text) if is_uuid(text) => out.push(format!("{at}: {text}")),
        Value::Array(items) => items.iter().enumerate().for_each(|(index, item)| bare_ids(item, &format!("{at}[{index}]"), out)),
        Value::Object(members) => members.iter().for_each(|(name, member)| {
            if is_uuid(name) {
                out.push(format!("{at}: key {name}"));
            }
            bare_ids(member, &format!("{at}.{name}"), out);
        }),
        _ => {}
    }
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36 && text.chars().enumerate().all(|(at, c)| if [8, 13, 18, 23].contains(&at) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// A receipt names every object by the typed id an agent reads, also inside the derived values it
/// shows (a frame's order, `~frameOrder`): never a bare KDM state id.
#[tokio::test(flavor = "multi_thread")]
async fn a_receipt_names_every_object_by_its_typed_id_also_in_derived_values() {
    let f = Fixture::new();
    // A new frame changes the frames' order.
    let receipt = f
        .write(
            f.basis().await,
            "element.add",
            json!({"page":f.page,"elements":[{"kind":"frame","frame":{"x":900,"y":900,"width":200,"height":100}}]}),
        )
        .await
        .unwrap();
    assert!(receipt.to_string().contains("~frameOrder"), "the receipt shows the frames' order: {receipt}");
    let mut found = Vec::new();
    bare_ids(&receipt, "receipt", &mut found);
    assert!(found.is_empty(), "bare ids in the receipt: {found:?}\n{receipt}");
    // A comment: the receipt's created thread and comment are `thread:…` and `comment:…`, as the
    // step's result names them.
    let receipt = f.write(f.basis().await, "comment.add", json!({"anchor":{"ids":[f.a]},"body":"Why?"})).await.unwrap();
    let shown = receipt["changes"]["created"].to_string();
    assert!(shown.contains("\"thread:") && shown.contains("\"comment:"), "{receipt}");
    let mut found = Vec::new();
    bare_ids(&receipt, "receipt", &mut found);
    assert!(found.is_empty(), "bare ids in the receipt: {found:?}\n{receipt}");
    f.shutdown().await;
}
