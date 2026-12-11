//! Retained SDK regression for deleted page positions in empty windows.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;
use serde_json::json;
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn page_gaps_track_removal_and_movement_before_but_allow_later_edits() {
    let mut failures = Vec::new();
    for moving in [false, true] {
        // The agent's place is the page `before` names (decision D4, an id that follows its page):
        // pages removed or moved before or after it leave that place as it was, and the write
        // applies; only the page it names going away refuses it (translated from HEAD's index `at`/
        // `to` 1, where a removal or move before the index shifted it and refused the write).
        for change in ["remove-before", "move-before", "remove-after", "move-after", "remove-anchor"] {
            let f = Fixture::new();
            f.outside(&[("page.add", json!({"name":"Third"})), ("page.add", json!({"name":"Fourth"})), ("page.add", json!({"name":"Fifth"}))]);
            let doc = f.doc();
            let pages: Vec<serde_json::Value> = doc.model().pages().iter().map(|page| json!(format!("page:{}", page.id.as_str()))).collect();
            let (third, fourth, fifth) = (pages[2].clone(), pages[3].clone(), pages[4].clone());
            let basis = f.basis().await;
            let step = match change {
                "remove-before" => ("page.delete", json!({"page":f.page})),
                "move-before" => ("page.move", json!({"page":f.page,"before":fourth})),
                "remove-after" => ("page.delete", json!({"page":fifth})),
                "remove-anchor" => ("page.delete", json!({"page":f.other_page})),
                _ => ("page.move", json!({"page":fifth,"before":fourth})),
            };
            f.outside(&[step]);
            let bytes = f.file();
            let (command, params) = if moving {
                ("page.move", json!({"page":third,"before":f.other_page}))
            } else {
                ("page.add", json!({"name":"Agent","before":f.other_page}))
            };
            let result = f.write(basis, command, params).await;
            let refused = change == "remove-anchor";
            let valid = if refused {
                result.as_ref().err().is_some_and(|error| error["error"]["code"] == "conflict") && f.file() == bytes
            } else {
                result.is_ok()
            };
            println!(
                "{command}/{change}: expected {}, got {}",
                if refused { "conflict" } else { "applied" },
                if result.is_ok() { "applied" } else { "refused" }
            );
            if !valid {
                failures.push(format!("{command}/{change}: {result:?}"));
            }
            f.shutdown().await;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
