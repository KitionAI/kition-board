//! The page-context matrix. Expectations below are written before the first execution, from necessity:
//! a UUID follows its object; a positional address holds its observed occupant; a derived
//! write holds the facts its result uses. A/C/R/D = apply/changed/relocated/deleted.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod support;

use kition_board_kit::BoardDocument;
use kition_kit::{KitDocument, session::KitSessionDocument};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use support::*;

struct Board {
    f: Fixture,
    ids: BTreeMap<&'static str, Value>,
}

impl Board {
    fn new() -> Self {
        static FONTS: std::sync::Once = std::sync::Once::new();
        FONTS.call_once(|| {
            kition_board_kit::fonts_from_package();
            kition_headless::give_resources::<BoardDocument>(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        });
        let f = Fixture::new();
        let mut doc = f.doc();
        let mut ids = BTreeMap::from([
            ("a", f.a.clone()),
            ("b", f.b.clone()),
            ("c", f.child.clone()),
            ("f", f.frame.clone()),
            ("p", f.page.clone()),
            ("q", f.other_page.clone()),
        ]);
        let made = exec(
            &mut doc,
            "element.add",
            json!({"page":f.page,"elements":[
                {"kind":"text","frame":{"x":230,"y":440},"text":"Sibling","parent":f.frame},
                {"kind":"shape","frame":{"x":700,"y":400,"width":160,"height":100},"text":"G1"},
                {"kind":"shape","frame":{"x":900,"y":400,"width":160,"height":100},"text":"G2"},
                {"kind":"shape","frame":{"x":0,"y":1200,"width":160,"height":100},"shapeStyle":"mindNode","text":"Root"}
            ]}),
        )
        .unwrap();
        for (name, id) in ["s", "g1", "g2", "m"].into_iter().zip(made["ids"].as_array().unwrap()) {
            ids.insert(name, id.clone());
        }
        let group = exec(&mut doc, "arrange.group", json!({"ids":[ids["g1"],ids["g2"]]})).unwrap();
        ids.insert("g", group["id"].clone());
        let branch = exec(&mut doc, "mindmap.addChild", json!({"id":ids["m"],"text":"Branch"})).unwrap();
        ids.insert("n", branch["id"].clone());
        ids.insert("edge", branch_of(&doc, &branch["id"]));
        let connector = exec(&mut doc, "connector.add", json!({"page":f.page,"start":{"element":f.child},"end":{"element":f.b}})).unwrap();
        ids.insert("k", connector["id"].clone());
        let other = exec(
            &mut doc,
            "element.add",
            json!({"page":f.other_page,"elements":[
                {"kind":"shape","frame":{"x":0,"y":0,"width":160,"height":100},"text":"Unrelated"},
                {"kind":"frame","frame":{"x":600,"y":0,"width":640,"height":400},"text":"Other container"}
            ]}),
        )
        .unwrap();
        ids.insert("u", other["ids"][0].clone());
        ids.insert("uf", other["ids"][1].clone());
        for name in ["r", "v", "w"] {
            ids.insert(name, exec(&mut doc, "page.add", json!({"name":name})).unwrap()["id"].clone());
        }
        std::fs::write(f.dir.path().join("Test.kboard"), doc.save(None).unwrap()).unwrap();
        Self { f, ids }
    }

    /// `element.reparent` of `id` into `parent`, keeping its place in the stacking order.
    fn in_place(&self, id: &Value, parent: &Value) -> Value {
        let doc = self.f.doc();
        let bare_id = bare(id);
        let page = doc.model().page_of(&kition_kit::kdm::ObjectId::from_string(&bare_id)).unwrap().clone();
        let moving = doc.model().with_descendants(&kition_kit::kdm::ObjectId::from_string(&bare_id));
        let at = page.elements.iter().position(|item| item.as_str() == bare_id).unwrap();
        let mut params = json!({"ids":[id],"parent":parent});
        if let Some(next) = page.elements.iter().skip(at + 1).find(|item| !moving.contains(item)) {
            params["before"] = json!(format!("shape:{}", next.as_str()));
        }
        params
    }

    fn change(&self, role: &str, change: &str) {
        let id = &self.ids[role];
        let step = match change {
            "fill" => ("element.style", json!({"ids":[id],"style":{if role == "s" {"strokeColor"} else {"fillColor"}:{"preset":"red"}}})),
            "text" => ("element.setText", json!({"id":id,"text":"Colleague"})),
            "delete" => ("edit.delete", json!({"ids":[id]})),
            "move" => ("element.move", json!({"ids":[id],"delta":[17,11]})),
            "resize" => (
                "element.resize",
                json!({"id":id,"frame":if role == "f" {json!({"x":600,"y":450,"width":220,"height":130})} else {json!({"x":40,"y":450,"width":220,"height":130})}}),
            ),
            "rotate" => ("element.rotate", json!({"ids":[id],"angle":37})),
            "reorder" => ("arrange.bringToFront", json!({"ids":[id]})),
            // A new parent where it is in the stacking order: before the element now in front of it.
            "out" => ("element.reparent", self.in_place(id, &self.ids[if matches!(role, "u" | "uf") { "q" } else { "p" }])),
            "in" => (
                "element.reparent",
                self.in_place(
                    id,
                    &self.ids[match role {
                        "u" => "uf",
                        "g" | "g1" => "f",
                        _ => "g",
                    }],
                ),
            ),
            "lock" => ("element.lock", json!({"ids":[id],"locked":true})),
            _ => panic!("unknown change {change}"),
        };
        self.f.outside(&[step]);
    }
}

const CHANGES: [&str; 10] = ["fill", "text", "delete", "move", "resize", "rotate", "reorder", "out", "in", "lock"];
const ROLES: [&str; 4] = ["c", "f", "s", "u"];

struct Row {
    name: &'static str,
    command: &'static str,
    // Each string follows CHANGES, one string per target/container/sibling/unrelated role.
    expected: [&'static str; 4],
}

const ADDRESS: &[Row] = &[
    Row { name: "id-fill", command: "element.style", expected: ["CADAAAAAAC", "AADAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "id-delta", command: "element.transform", expected: ["AADRRAAAAC", "AADRARAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "frame-child", command: "element.add", expected: ["AAAAAAAAAA", "AADAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "group-child", command: "element.add", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "bound-end", command: "connector.bind", expected: ["AADAAAAAAA", "AADAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "mind-node", command: "element.style", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "page-id", command: "element.add", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    // A run's `target` page (decision D17, 2026-12-11): refused naming the step's own `page`.
    Row { name: "page-index", command: "element.add", expected: ["NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN"] },
    // A step naming no page, on the page the editor shows (decision D17, 2026-12-11): refused
    // naming `page`.
    Row { name: "active-page", command: "element.add", expected: ["NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN"] },
    // `edit.paste` is the editor's (2026-12-11): an agent's paste is refused naming edit.duplicate.
    Row { name: "paste-ref", command: "edit.paste", expected: ["NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN"] },
    Row { name: "paste-at", command: "edit.paste", expected: ["NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN"] },
    // A point-addressed reparent (`element.move {reparent: true}`) is the editor's (2026-12-11):
    // an agent's call is refused naming element.reparent.
    Row { name: "point-frame", command: "element.move", expected: ["NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN", "NNNNNNNNNN"] },
];

fn params(b: &Board, row: &Row) -> Value {
    let i = &b.ids;
    match row.name {
        "id-fill" => json!({"ids":[i["c"]],"style":{"fillColor": { "preset": "blue" }}}),
        "id-delta" => json!({"ids":[i["c"]],"dx":10,"dy":0}),
        "frame-child" | "group-child" => {
            json!({"page":i["p"],"elements":[{"kind":"shape","frame":{"x":50,"y":450,"width":160,"height":100},"text":"Agent","parent":i[if row.name == "frame-child" {"f"} else {"g"}]}]})
        }
        "bound-end" => json!({"id":i["k"],"end":"start","to":{"element":i["c"],"anchor":[1,0.5]}}),
        "mind-node" => json!({"ids":[i["n"]],"style":{"fillColor": { "preset": "blue" }}}),
        "page-id" => json!({"page":i["q"],"elements":[{"kind":"shape","frame":{"x":50,"y":50,"width":160,"height":100},"text":"Agent"}]}),
        "page-index" | "active-page" => json!({"elements":[{"kind":"shape","frame":{"x":50,"y":50,"width":160,"height":100},"text":"Agent"}]}),
        "page-gap" => json!({"name":"Agent","before":i["q"]}),
        "paste-ref" | "paste-at" => {
            let mut doc = b.f.doc();
            let payload = exec(&mut doc, "edit.copy", json!({"ids":[i["c"]]})).unwrap();
            let mut p = json!({"page":i["p"],"payload":payload});
            if row.name == "paste-at" {
                p["at"] = json!([800, 800]);
            }
            p
        }
        "point-frame" => json!({"ids":[i["a"]],"delta":[50,400],"reparent":true}),
        "align" => json!({"ids":[i["a"],i["c"],i["b"]],"horizontal": "left"}),
        "distribute" => json!({"ids":[i["a"],i["c"],i["b"]],"axis":"horizontal"}),
        "stack" => json!({"ids":[i["a"],i["c"],i["b"]],"axis":"horizontal","gap":20}),
        "fit" => json!({"id":i["f"],"padding":20}),
        "connect" => json!({"page":i["p"],"start":{"element":i["c"]},"end":{"element":i["b"]}}),
        "route" => json!({"id":i["k"],"waypoints":[[500,600]]}),
        "group" => json!({"ids":[i["c"],i["s"]]}),
        "ungroup" => json!({"ids":[i["g"]]}),
        "forward" | "front" => json!({"ids":[i["c"]]}),
        "card-auto" => json!({"page":i["p"],"url":"https://example.com"}),
        "card-fixed" => json!({"page":i["p"],"url":"https://example.com","frame":{"x":1200,"y":50,"width":320,"height":200}}),
        "text-measure" => json!({"id":i["s"],"text":"Agent's measured text"}),
        "font-measure" => json!({"ids":[i["s"]],"style":{"fontSize":30}}),
        "map-layout" => json!({"id":i["m"]}),
        "map-child" => json!({"id":i["m"],"text":"Agent branch"}),
        "map-child-node" => json!({"id":i["n"],"text":"Agent branch"}),
        "map-sibling" => json!({"id":i["n"],"text":"Agent branch"}),
        "map-collapse" => json!({"id":i["n"],"collapsed":true}),
        "map-direction" => json!({"id":i["n"],"direction":"left"}),
        "group-delta" => json!({"ids":[i["g"]],"dx":10,"dy":0}),
        "image-auto" | "image-fixed" => {
            let image = json!({"asset":format!("kition-asset:{}", "3b".repeat(32)),"mime":"image/png","size":70,"pixelWidth":1,"pixelHeight":1});
            let mut p = json!({"page":i["p"],"image":image});
            if row.name == "image-fixed" {
                p["frame"] = json!({"x":1200,"y":50,"width":1,"height":1});
            }
            p
        }
        "frame-scale" => json!({"ids":[i["f"]],"scaleX":2,"scaleY":2}),
        _ => panic!("unknown row {}", row.name),
    }
}

// UUIDs created by the two executions differ. Pair new objects by their saved page/list order;
// keep every pre-existing id exact, including refs in ends, parents and sourceRefIds.
/// An in-process (editor) command, given the ids an agent reads: answers with them typed again.
fn exec(doc: &mut BoardDocument, command: &str, params: Value) -> Result<Value, String> {
    doc.execute(command, untyped(&params)).map(|answer| typed(doc, answer))
}

/// `value` with every KDM state id of a page or an element as an agent reads it.
fn typed(doc: &BoardDocument, value: Value) -> Value {
    match value {
        Value::String(text) => {
            let id = kition_kit::kdm::ObjectId::from_string(&text);
            if doc.model().page(&id).is_some() {
                json!(format!("page:{text}"))
            } else if doc.model().element(&id).is_some() {
                json!(format!("shape:{text}"))
            } else {
                Value::String(text)
            }
        }
        Value::Array(items) => Value::Array(items.into_iter().map(|item| typed(doc, item)).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, typed(doc, value))).collect()),
        other => other,
    }
}

/// The branch (connector) into the mind-map node `node`, as an agent reads it.
fn branch_of(doc: &BoardDocument, node: &Value) -> Value {
    let node = untyped(node);
    let model = doc.model();
    let page = model.page_of(&kition_kit::kdm::ObjectId::from_string(node.as_str().unwrap())).unwrap();
    let id = model
        .elements_of(page)
        .find(|element| {
            element.end.as_ref().and_then(|end| end.binding.as_ref()).is_some_and(|binding| Some(binding.target.as_str()) == node.as_str())
        })
        .unwrap()
        .id
        .clone();
    json!(format!("shape:{}", id.as_str()))
}

fn saved(doc: &BoardDocument, existing: &BTreeMap<&str, Value>) -> Value {
    let existing: BTreeMap<&str, Value> = existing.iter().map(|(name, id)| (*name, untyped(id))).collect();
    let existing = &existing;
    let mut names = BTreeMap::new();
    for page in doc.model().pages() {
        if !existing.values().any(|value| value.as_str() == Some(page.id.as_str())) {
            names.insert(page.id.as_str().to_owned(), json!(format!("page-{}", names.len())));
        }
        for id in &page.elements {
            if !existing.values().any(|value| value.as_str() == Some(id.as_str())) {
                names.insert(id.as_str().to_owned(), json!(format!("new-{}", names.len())));
            }
        }
    }
    fn normalize(value: Value, names: &BTreeMap<String, Value>) -> Value {
        match value {
            Value::String(ref s) => names.get(s).cloned().unwrap_or(value),
            Value::Array(a) => Value::Array(a.into_iter().map(|v| normalize(v, names)).collect()),
            Value::Object(o) => Value::Object(
                o.into_iter().map(|(k, v)| (names.get(&k).and_then(Value::as_str).unwrap_or(&k).to_owned(), normalize(v, names))).collect(),
            ),
            other => other,
        }
    }
    normalize(doc.session().kdm_state().state_json().unwrap(), &names)
}

#[derive(Default)]
struct Counts {
    cells: usize,
    applied: usize,
    necessary: usize,
    wrong: usize,
    false_refusals: usize,
    reasons: usize,
    kit: usize,
}

impl Counts {
    fn merge(&mut self, other: Self) {
        self.cells += other.cells;
        self.applied += other.applied;
        self.necessary += other.necessary;
        self.wrong += other.wrong;
        self.false_refusals += other.false_refusals;
        self.reasons += other.reasons;
        self.kit += other.kit;
    }
    fn record(&mut self, label: &str, expected: char, answer: &Result<Value, Value>, merged: bool) {
        self.cells += 1;
        // `N`: a form closed to agents since 2026-12-11 (a run's `target`, a step naming no
        // page, `edit.paste`, a point-addressed `element.move`): refused before anything runs,
        // naming the kept way (the caller checks the file is unchanged).
        if expected == 'N' {
            // The guard may refuse first when another writer changed the page the step names (a
            // conflict); any other refusal names the kept way.
            let refused = answer.as_ref().err().filter(|e| {
                e["error"]["code"] == "conflict"
                    || e["error"]["message"].as_str().is_some_and(|said| {
                        said.contains("`page`")
                            || said.contains("its own `params`")
                            || said.contains("element.reparent")
                            || said.contains("edit.duplicate")
                    })
            });
            if refused.is_some() {
                self.necessary += 1;
            } else {
                self.kit += 1;
                println!("problem {label} expected=N (refused naming the kept way): {answer:?}");
            }
            return;
        }
        let problem = match answer {
            Ok(_) if expected != 'A' || !merged => {
                self.wrong += 1;
                true
            }
            Ok(_) => {
                self.applied += 1;
                false
            }
            Err(e) if e["error"]["code"] != "conflict" => {
                self.kit += 1;
                true
            }
            Err(_) if expected == 'A' => {
                self.false_refusals += 1;
                true
            }
            Err(e) => {
                self.necessary += 1;
                let reason = match expected {
                    'D' => "deleted",
                    'R' => "relocated",
                    'C' => "changed",
                    _ => panic!("{expected}"),
                };
                if !e["conflicts"].as_array().unwrap().iter().any(|c| c["reason"] == reason) {
                    self.reasons += 1;
                    true
                } else {
                    false
                }
            }
        };
        if problem {
            println!(
                "problem {label} expected={expected} merge={merged}: {}",
                match answer {
                    Ok(_) => json!("applied"),
                    Err(e) => json!({"error":e["error"]["code"],"conflicts":e["conflicts"]}),
                }
            );
        }
    }
    fn finish(&self, name: &str) {
        println!(
            "{name}: cells={} applied={} necessary={} wrong={} false={} reason={} kit={}",
            self.cells, self.applied, self.necessary, self.wrong, self.false_refusals, self.reasons, self.kit
        );
        assert_eq!((self.wrong, self.false_refusals, self.reasons, self.kit), (0, 0, 0, 0), "{name}");
    }
}

async fn cell(b: &Board, row: &Row, p: Value, basis: Value, expected: char, label: &str, counts: &mut Counts) {
    let before = b.f.file();
    let mut oracle = b.f.doc();
    // Result oracle: execute on the colleague's saved state, with the observed UUID page.
    // Necessity is independently fixed above; this comparison checks the ENTIRE merged board.
    let mut oracle_params = p.clone();
    if matches!(row.name, "page-index" | "active-page") {
        oracle_params["page"] = b.ids[if row.name == "page-index" { "q" } else { "p" }].clone();
    }
    let oracle = exec(&mut oracle, row.command, oracle_params).map(|_| saved(&oracle, &b.ids));
    let mut input = json!({"basis":basis,"steps":[{"command":row.command,"params":p}]});
    if row.name == "page-index" {
        input["target"] = json!({"page":2});
    }
    let answer = b.f.call("run", input).await;
    let merged = answer.is_ok() && oracle.is_ok_and(|want| saved(&b.f.doc(), &b.ids) == want);
    if answer.is_err() {
        assert_eq!(b.f.file(), before, "{label}: refusal wrote bytes");
    }
    counts.record(label, expected, &answer, merged);
}

async fn addresses(waiting: bool) {
    let mut counts = Counts::default();
    let mut jobs = tokio::task::JoinSet::new();
    for row in ADDRESS {
        for (scope, role) in ROLES.iter().enumerate() {
            let expected: Vec<char> = row.expected[scope].chars().filter(|c| !c.is_whitespace()).collect();
            assert_eq!(expected.len(), CHANGES.len(), "{}", row.name);
            for (column, change) in CHANGES.iter().enumerate() {
                if (row.name == "point-frame" && *change == "delete" && matches!(*role, "c" | "s" | "u")) != waiting {
                    continue;
                }
                let expected = expected[column];
                jobs.spawn(async move {
                    let mut counts = Counts::default();
                    let b = Board::new();
                    let p = params(&b, row);
                    let basis = b.f.basis().await;
                    b.change(role, change);
                    cell(&b, row, p, basis, expected, &format!("address/{}/{role}/{change}", row.name), &mut counts).await;
                    b.f.shutdown().await;
                    counts
                });
                if jobs.len() >= 4 {
                    counts.merge(jobs.join_next().await.unwrap().unwrap());
                }
            }
        }
    }
    while let Some(answer) = jobs.join_next().await {
        counts.merge(answer.unwrap());
    }
    counts.finish(if waiting { "waiting-address" } else { "address" });
}

#[tokio::test(flavor = "multi_thread")]
async fn address_matrix() {
    addresses(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_for_sdk_deleted_object_coverage() {
    addresses(true).await;
}

// Geometry commands below select c/a/b, so c's parent is immaterial: none can contain another
// selected object. Fit reads its children's boxes/membership, not their locks or paint. A route
// changes stored bends; its bound targets are derived readers, not inputs to that write. The
// maps occupy a separate area and do not depend on the four address roles' hierarchy.
const DERIVED: &[Row] = &[
    Row { name: "align", command: "arrange.align", expected: ["AADRRC AAAC", "AADRARAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "distribute", command: "arrange.distribute", expected: ["AADRRC AAAC", "AADRARAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "stack", command: "layout.stack", expected: ["AADRRC AAAC", "AADRARAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "fit", command: "frame.fit", expected: ["AADRR CARRA", "AADRR RAAAC", "ACDRRCARRA", "AAAAAAAAAA"] },
    Row { name: "connect", command: "connector.add", expected: ["AADRRCAAAA", "AADRARAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "route", command: "connector.setWaypoints", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "group", command: "arrange.group", expected: ["AADAAAARRC", "AADAAAAAAA", "AADAAAARRC", "AAAAAAAAAA"] },
    Row { name: "ungroup", command: "arrange.ungroup", expected: ["AAAAAAAARA", "AAAAAAAARA", "AAAAAAAARA", "AAAAAAAAAA"] },
    Row { name: "forward", command: "arrange.bringForward", expected: ["AADAAARAAA", "AADAAARAAA", "AADAAARAAA", "AAAAAAAAAA"] },
    Row { name: "front", command: "arrange.bringToFront", expected: ["AADAAAAAAA", "AADAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "card-auto", command: "card.add", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "card-fixed", command: "card.add", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "text-measure", command: "element.setText", expected: ["AAAAAAAAAA", "AADAAAAAAA", "ACDAAAAAAC", "AAAAAAAAAA"] },
    Row { name: "font-measure", command: "element.style", expected: ["AAAAAAAAAA", "AADAAAAAAA", "AADAAAAAAC", "AAAAAAAAAA"] },
    Row { name: "map-layout", command: "layout.mindmap", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "map-child", command: "mindmap.addChild", expected: ["AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA", "AAAAAAAAAA"] },
    Row { name: "frame-scale", command: "element.transform", expected: ["AADRR AARRC", "AADRR RAAAC", "AADRR AARRC", "AAAAAAAAAA"] },
];

// The pin cannot replay a scoped derived predicate: root values are whole-register facts, and
// a Within window holds every positional field even when only the list index is requested.
// Keep these cells, with the same oracle, in SDK tests that are ignored until kition-sdk can
// (`cargo test -p kition-board --test guard_matrix -- --ignored`).
fn sdk_derived(row: &str, role: &str, change: &str) -> bool {
    match row {
        "fit" => matches!((role, change), ("c" | "s", "delete" | "out" | "in") | ("f", "in")),
        "ungroup" => matches!((role, change), ("c" | "s", "delete" | "out") | ("f", "delete")),
        "forward" => matches!((role, change), ("c" | "s", "move" | "resize" | "out" | "in") | ("f", "move" | "resize" | "rotate" | "in")),
        "frame-scale" => matches!((role, change), ("c" | "s", "delete" | "out" | "in") | ("f", "in")),
        _ => false,
    }
}

async fn derived(waiting: bool) {
    let mut counts = Counts::default();
    let mut jobs = tokio::task::JoinSet::new();
    for row in DERIVED {
        for (scope, role) in ROLES.iter().enumerate() {
            let expected: Vec<char> = row.expected[scope].chars().filter(|c| !c.is_whitespace()).collect();
            assert_eq!(expected.len(), CHANGES.len(), "{}", row.name);
            for (column, change) in CHANGES.iter().enumerate() {
                if sdk_derived(row.name, role, change) != waiting {
                    continue;
                }
                let expected = expected[column];
                jobs.spawn(async move {
                    let mut counts = Counts::default();
                    let b = Board::new();
                    let p = params(&b, row);
                    let basis = b.f.basis().await;
                    b.change(role, change);
                    cell(&b, row, p, basis, expected, &format!("derived/{}/{role}/{change}", row.name), &mut counts).await;
                    b.f.shutdown().await;
                    counts
                });
                if jobs.len() >= 4 {
                    counts.merge(jobs.join_next().await.unwrap().unwrap());
                }
            }
        }
    }
    while let Some(answer) = jobs.join_next().await {
        counts.merge(answer.unwrap());
    }
    counts.finish(if waiting { "waiting-derived" } else { "derived" });
}

#[tokio::test(flavor = "multi_thread")]
async fn derived_results_matrix() {
    derived(false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "waits for kition-sdk: scoped derived facts (a frame's or group's membership held per subtree, not as a whole root register), z-order Within windows that hold only the list index, and `deleted`/`relocated` instead of `changed` for a removed or moved derived dependency"]
async fn waiting_for_sdk_scoped_facts_and_z_windows() {
    derived(true).await;
}

const PAGE_CHANGES: [&str; 9] =
    ["insert-before", "delete-before", "move-before", "insert-after", "delete-after", "move-after", "rename-target", "delete-target", "move-target"];
const PAGES: &[(&str, &str, &str)] = &[
    ("page-id", "element.add", "AAAAAAADA"),
    // A run's `target` page and a step naming no page (decision D17, 2026-12-11): refused naming `page`.
    ("page-index", "element.add", "NNNNNNNNN"),
    ("active-page", "element.add", "NNNNNNNNN"),
    // `before` names the page the new one goes before (decision D4: an id that follows its page),
    // translated from HEAD's index `at`: changes before or after that page leave the place, a
    // rename of it too; only its deletion refuses the write ("RRRAAAARR" by index).
    ("page-gap", "page.add", "AAAAAAADA"),
];

async fn pages(waiting: bool) {
    let mut counts = Counts::default();
    for (name, command, expected) in PAGES {
        let row = Row { name, command, expected: [""; 4] };
        for (change, expected) in PAGE_CHANGES.iter().zip(expected.chars()) {
            let sdk = (*name == "page-index"
                && matches!(*change, "insert-before" | "delete-before" | "move-before" | "delete-target" | "move-target"))
                || (*name == "active-page" && matches!(*change, "insert-before" | "delete-before" | "move-before"));
            if sdk != waiting {
                continue;
            }
            let b = Board::new();
            let p = params(&b, &row);
            let basis = b.f.basis().await;
            let i = &b.ids;
            let step = match *change {
                "insert-before" => ("page.add", json!({"name":"Colleague","before":i["p"]})),
                "delete-before" => ("page.delete", json!({"page":i["p"]})),
                "move-before" => ("page.move", json!({"page":i["p"],"before":i["w"]})),
                "insert-after" => ("page.add", json!({"name":"Colleague"})),
                "delete-after" => ("page.delete", json!({"page":i["w"]})),
                "move-after" => ("page.move", json!({"page":i["w"],"before":i["v"]})),
                "rename-target" => ("page.rename", json!({"page":i["q"],"name":"Colleague"})),
                "delete-target" => ("page.delete", json!({"page":i["q"]})),
                "move-target" => ("page.move", json!({"page":i["q"],"before":i["w"]})),
                _ => panic!("{change}"),
            };
            b.f.outside(&[step]);
            cell(&b, &row, p, basis, expected, &format!("pages/{name}/{change}"), &mut counts).await;
            b.f.shutdown().await;
        }
    }
    counts.finish(if waiting { "waiting-pages" } else { "pages" });
}

#[tokio::test(flavor = "multi_thread")]
async fn page_addresses_matrix() {
    pages(false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "waits for kition-sdk: a numeric (`target {page:N}`) or implicit (active page) page context that holds the page the agent observed when another writer inserts, deletes or moves pages before it, and the list gap of a deleted page"]
async fn waiting_for_sdk_page_context_and_deleted_gap() {
    pages(true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ungroup_holds_member_locks() {
    let b = Board::new();
    let basis = b.f.basis().await;
    b.f.outside(&[("element.lock", json!({"ids":[b.ids["g1"]],"locked":true}))]);
    let before = b.f.file();
    let answer = b.f.write(basis, "arrange.ungroup", json!({"ids":[b.ids["g"]]})).await;
    assert!(answer.as_ref().is_err_and(|error| error["error"]["code"] == "conflict"), "{answer:?}");
    assert_eq!(b.f.file(), before);
    b.f.shutdown().await;
}

#[test]
fn ungroup_refuses_a_locked_member_without_writing() {
    let b = Board::new();
    let mut doc = b.f.doc();
    exec(&mut doc, "element.lock", json!({"ids":[b.ids["g1"]],"locked":true})).unwrap();
    let before = doc.session().kdm_state().state_json().unwrap();
    let answer = exec(&mut doc, "arrange.ungroup", json!({"ids":[b.ids["g"]]}));
    assert!(answer.as_ref().is_err_and(|error| error.contains("locked")), "{answer:?}");
    assert_eq!(doc.session().kdm_state().state_json().unwrap(), before);
}

// Each dependent column really changes a member of this command's own group or mind map.
// The second scope is on the other page. These expectations predate this supplement's run.
const DEPENDENTS: &[(&str, &str, &str, &str)] = &[
    ("group-delta", "element.transform", "g1", "AADRRAARRC"),
    ("ungroup", "arrange.ungroup", "g1", "AADAAAARRC"),
    ("map-layout", "layout.mindmap", "n", "AADRRCAAAC"),
    ("map-child-node", "mindmap.addChild", "n", "AADRRCAARC"),
    ("map-sibling", "mindmap.addSibling", "n", "AADRRCAAAC"),
    ("map-collapse", "mindmap.collapse", "n", "AADRRCAAAC"),
    ("map-direction", "mindmap.setDirection", "n", "AADRRCAAAC"),
];

async fn own_dependencies(waiting: bool) {
    let mut counts = Counts::default();
    for (name, command, dependent, expected) in DEPENDENTS {
        let row = Row { name, command, expected: [""; 4] };
        for (role, expected) in [(*dependent, *expected), ("u", "AAAAAAAAAA")] {
            for (change, expected) in CHANGES.iter().zip(expected.chars()) {
                let sdk =
                    matches!((*name, role, *change), ("group-delta" | "ungroup", "g1", "delete" | "out" | "in") | ("map-layout", "n", "delete"));
                if sdk != waiting {
                    continue;
                }
                let mut b = Board::new();
                if *name == "map-collapse" {
                    let mut doc = b.f.doc();
                    let added = exec(&mut doc, "mindmap.addChild", json!({"id":b.ids["n"],"text":"Grandchild"})).unwrap();
                    b.ids.insert("nn", added["id"].clone());
                    b.ids.insert("nn-edge", branch_of(&doc, &added["id"]));
                    std::fs::write(b.f.dir.path().join("Test.kboard"), doc.save(None).unwrap()).unwrap();
                }
                let p = params(&b, &row);
                let basis = b.f.basis().await;
                b.change(role, change);
                cell(&b, &row, p, basis, expected, &format!("own/{name}/{role}/{change}"), &mut counts).await;
                b.f.shutdown().await;
            }
        }
    }
    counts.finish(if waiting { "waiting-own" } else { "own" });
}

#[tokio::test(flavor = "multi_thread")]
async fn own_dependencies_matrix() {
    own_dependencies(false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "waits for kition-sdk: a held member of the command's own group or mind map that another writer deleted or re-parented is refused as `deleted`/`relocated`, not `changed`"]
async fn waiting_for_sdk_own_dependencies() {
    own_dependencies(true).await;
}

async fn image_placements(waiting: bool) {
    let mut counts = Counts::default();
    for name in ["image-auto", "image-fixed"] {
        let row = Row { name, command: "image.insert", expected: [""; 4] };
        for role in ROLES {
            for change in CHANGES {
                let sdk = name == "image-auto" && role == "u" && matches!(change, "delete" | "move" | "resize" | "rotate");
                if sdk != waiting {
                    continue;
                }
                let b = Board::new();
                let p = params(&b, &row);
                let basis = b.f.basis().await;
                b.change(role, change);
                cell(&b, &row, p, basis, 'A', &format!("images/{name}/{role}/{change}"), &mut counts).await;
                b.f.shutdown().await;
            }
        }
    }
    counts.finish(if waiting { "waiting-images" } else { "images" });
}

#[tokio::test(flavor = "multi_thread")]
async fn image_placement_matrix() {
    image_placements(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn other_page_geometry_does_not_refuse_image_placement() {
    image_placements(true).await;
}

async fn z_indexes(waiting: bool) {
    let mut counts = Counts::default();
    for (role, expected) in ROLES.iter().zip(["AADAAARAAA", "AADAAARAAA", "AARAAARAAA", "AAAAAAAAAA"]) {
        for (change, expected) in CHANGES.iter().zip(expected.chars()) {
            if (expected != 'A') != waiting {
                continue;
            }
            let b = Board::new();
            let doc = b.f.doc();
            let from = doc.model().pages()[0].elements.iter().position(|id| id.as_str() == bare(&b.ids["c"])).unwrap();
            let ops = json!([{"op":"list.move","target":b.ids["p"],"field":"elements","from":from,"to":from+2}]);
            let basis = b.f.basis().await;
            b.change(role, change);
            let before = b.f.file();
            let mut oracle = b.f.doc();
            let want = kition_kit::session::model::session_batch(&mut oracle, &json!({"ops":ops}), false).map(|_| saved(&oracle, &b.ids));
            let answer = b.f.call("batch", json!({"basis":basis,"ops":ops})).await;
            let merged = answer.is_ok() && want.is_ok_and(|want| saved(&b.f.doc(), &b.ids) == want);
            if answer.is_err() {
                assert_eq!(b.f.file(), before);
            }
            counts.record(&format!("z-index/{role}/{change}"), expected, &answer, merged);
            b.f.shutdown().await;
        }
    }
    counts.finish(if waiting { "waiting-z-index" } else { "z-index" });
}

#[tokio::test(flavor = "multi_thread")]
async fn z_index_matrix() {
    z_indexes(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_for_sdk_raw_z_indexes() {
    z_indexes(true).await;
}

// Directly exercise the named parent/node, a content-extreme contributor, and a new
// point candidate. The broad matrix's four fixed roles do not stand in for these objects.
async fn named_targets_and_content_extremes(waiting: bool) {
    let mut counts = Counts::default();
    for (name, command, role, expected) in [
        ("group-child", "element.add", "g", "AADAAAAAAA"),
        ("mind-node", "element.style", "n", "CADAAAAAAC"),
        ("card-auto", "card.add", "extreme", "AADRRCAAAA"),
        ("image-auto", "image.insert", "extreme", "AADRRCAAAA"),
    ] {
        let row = Row { name, command, expected: [""; 4] };
        for (change, expected) in CHANGES.iter().zip(expected.chars()) {
            // A group has no fill or text field; those colleague edits are invalid.
            if role == "g" && matches!(*change, "fill" | "text") {
                continue;
            }
            if (role == "extreme" && matches!(*change, "delete" | "move" | "resize")) != waiting {
                continue;
            }
            let mut b = Board::new();
            if role == "extreme" {
                let mut doc = b.f.doc();
                let added = exec(
                    &mut doc,
                    "element.add",
                    json!({"page":b.ids["p"],"elements":[
                        {"kind":"shape","frame":{"x":5000,"y":-500,"width":300,"height":100},"text":"Extreme"}
                    ]}),
                )
                .unwrap();
                b.ids.insert("extreme", added["ids"][0].clone());
                std::fs::write(b.f.dir.path().join("Test.kboard"), doc.save(None).unwrap()).unwrap();
            }
            let p = params(&b, &row);
            let basis = b.f.basis().await;
            b.change(role, change);
            cell(&b, &row, p, basis, expected, &format!("named/{name}/{role}/{change}"), &mut counts).await;
            b.f.shutdown().await;
        }
    }
    counts.finish(if waiting { "waiting-named" } else { "named" });
}

#[tokio::test(flavor = "multi_thread")]
async fn named_targets_and_content_extremes_matrix() {
    named_targets_and_content_extremes(false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "waits for kition-sdk: a content-extreme contributor of default card or image placement that another writer deleted, moved or resized is refused as `deleted`/`relocated`, not `changed`"]
async fn waiting_for_sdk_content_extreme_reasons() {
    named_targets_and_content_extremes(true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn new_point_candidates_matrix() {
    let mut counts = Counts::default();
    // An agent's point-addressed reparent is the editor's since 2026-12-11: refused naming
    // element.reparent, whatever new candidate another writer added.
    for (kind, expected) in [("shape", 'N'), ("frame", 'N')] {
        let b = Board::new();
        b.f.outside(&[(
            "element.add",
            json!({"page":b.ids["p"],"elements":[
                {"kind":kind,"frame":{"x":1500,"y":400,"width":200,"height":200},"text":"Candidate"}
            ]}),
        )]);
        let doc = b.f.doc();
        let candidate =
            doc.model().pages().iter().find(|page| page.id.as_str() == bare(&b.ids["p"])).unwrap().elements.last().unwrap().as_str().to_owned();
        let row = Row { name: "point-frame", command: "element.move", expected: [""; 4] };
        let p = params(&b, &row);
        let basis = b.f.basis().await;
        b.f.outside(&[("element.move", json!({"ids":[candidate],"delta":[-1450,0]}))]);
        cell(&b, &row, p, basis, expected, &format!("point-candidate/{kind}"), &mut counts).await;
        b.f.shutdown().await;
    }
    counts.finish("point-candidates");
}
