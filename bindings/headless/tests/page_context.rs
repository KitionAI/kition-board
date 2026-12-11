//! Stable page context through the real agent tools.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;
use serde_json::json;
use support::*;

/// A run's `target` naming a page by its id is refused since 2026-12-11 (decision D17), and the
/// file is unchanged; the same step with its own `page` reaches the page it names.
#[tokio::test(flavor = "multi_thread")]
async fn a_runs_target_page_is_refused_and_the_steps_own_page_reaches_the_page_the_agent_named() {
    let f = Fixture::new();
    let before = f.file();
    let refused = f
        .call(
            "run",
            json!({"target":{"page":f.other_page},"steps":[
                {"command":"element.add","params":{"elements":[{"kind":"shape","position":[50,50],"text":"Explicit page"}]}}
            ]}),
        )
        .await
        .unwrap_err();
    // kition-sdk refuses a page named by a string in `target` before the kit, by its own words
    // (`target.page` … counted from 1); naming the step's own `page` there waits for kition-sdk
    // (a run's `target` given to a kit without `agent.parts`). A target by number reaches the kit,
    // whose refusal names `page` (premise.rs).
    assert_eq!(refused["error"]["code"], "invalid-params", "{refused}");
    assert!(refused.to_string().contains("`target.page`"), "{refused}");
    assert_eq!(f.file(), before, "nothing was written");
    let ran = f
        .ok(
            "run",
            json!({"steps":[
                {"command":"element.add","params":{"page":f.other_page,"elements":[{"kind":"shape","frame":{"x":50,"y":50,"width":160,"height":100},"text":"Explicit page"}]}}
            ]}),
        )
        .await;
    assert_eq!(ran["saved"], true);
    let doc = f.doc();
    assert_eq!(doc.model().pages()[0].elements.len(), 4);
    assert_eq!(doc.model().pages()[1].elements.len(), 1);
    f.shutdown().await;
}
