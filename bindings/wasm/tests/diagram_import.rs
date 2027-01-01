//! `diagram.import` and `diagram.getPreview` (design
//! note 5.1): a Markdown outline into one mind map and a Mermaid flowchart (with subgraphs as
//! frames) into a laid-out flow chart, one undo step each; what is not understood is refused with
//! its line number and changes nothing; hostile text never panics; the preview is the import's own
//! reader and writer on a scratch board and leaves the board alone. Cases `board.diagram/import`,
//! `board.diagram/import-errors`, `board.diagram/preview`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::BTreeMap;

use kition_board_kdm::mindmap::Topology;
use kition_board_kdm::{Kind, Rect};
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::ObjectId;
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

/// The codes a laid-out diagram must not leave.
const LAYOUT_CODES: [&str; 3] = ["board.overlap", "board.connector-crosses-node", "board.overlapping-label"];

const OUTLINE: &str = "# Launch plan\n## Product\n- Pricing\n- Onboarding\n  - First run\n  - Help\n## Marketing\n- Blog post\n- Newsletter\n## Support\n1. FAQ\n2. Training\n";

const FLOWCHART: &str = "flowchart TD\n    start([Start]) --> collect[Collect requirements]\n    collect --> review(Review with the team)\n    review --> ok{Approved?}\n    ok -->|yes| build[Build it]\n    ok -- no --> revise[Revise the plan]\n    revise --> review\n    build --> test[Test]\n    test --> pass{Do the tests pass?}\n    pass -->|yes| release([Release])\n    pass -->|no| fix[Fix the bugs]\n    fix --> test\n";

const SUBGRAPHS: &str = "flowchart LR\n  %% two teams\n  subgraph web [Web app]\n    ui[Screens] --> client[API client]\n  end\n  subgraph server [Server]\n    direction TB\n    api[API] --> logic[Business rules] --> db[(Database)]\n  end\n  client --> api\n  user((Person)) --> ui\n";

fn board() -> BoardDocument {
    BoardDocument::create("Text.kboard", 1920, 1080).unwrap()
}

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn state(doc: &BoardDocument) -> Value {
    doc.session().kdm_state().state_json().unwrap()
}

fn import(doc: &mut BoardDocument, format: &str, text: &str) -> Value {
    run(doc, "diagram.import", json!({ "format": format, "text": text, "at": [0, 0] }))
}

fn element(doc: &BoardDocument, id: &str) -> kition_board_kdm::Element {
    doc.model().element(&ObjectId::from_string(id)).cloned().unwrap_or_else(|| panic!("no element {id}"))
}

fn rect(doc: &BoardDocument, id: &str) -> Rect {
    doc.model().rect(&element(doc, id)).unwrap()
}

fn ids(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect()
}

fn keyed(value: &Value) -> BTreeMap<String, String> {
    value.as_object().unwrap().iter().map(|(key, id)| (key.clone(), id.as_str().unwrap().to_owned())).collect()
}

fn layout_codes(doc: &BoardDocument) -> Vec<String> {
    doc.check()
        .into_iter()
        .filter(|found| LAYOUT_CODES.contains(&found.code.as_str()))
        .map(|found| format!("{} {}", found.code, found.message))
        .collect()
}

/// Refused with `invalid-params` naming each of `naming`, and nothing changed.
fn refused(doc: &mut BoardDocument, format: &str, text: &str, naming: &[&str]) -> String {
    let before = state(doc);
    let error =
        doc.execute("diagram.import", json!({ "format": format, "text": text })).err().unwrap_or_else(|| panic!("{text:?} should be refused"));
    assert!(error.starts_with("invalid-params"), "{text:?}: untyped {error}");
    for name in naming {
        assert!(error.contains(name), "{text:?}: `{error}` does not name {name}");
    }
    assert_eq!(state(doc), before, "a refused import changes nothing: {text:?}");
    // The preview refuses the same text with the same error, and changes nothing either.
    let preview = doc.execute("diagram.getPreview", json!({ "format": format, "text": text })).err().unwrap();
    assert_eq!(preview, error, "the preview refuses as the import does");
    assert_eq!(state(doc), before);
    error
}

/// Each node's parent in the page's mind maps, by text.
fn parents(doc: &BoardDocument) -> BTreeMap<String, Option<String>> {
    let page = doc.model().pages()[0].clone();
    let topology = Topology::read(doc.model(), &page);
    let text = |id: &ObjectId| element(doc, id.as_str()).text.clone();
    doc.model()
        .elements_of(&page)
        .filter(|element| kition_board_kdm::mindmap::is_node(element))
        .map(|element| (element.text.clone(), topology.parent.get(&element.id).map(text)))
        .collect()
}

#[test]
fn an_outline_becomes_one_mind_map_in_one_undo_step() {
    let mut doc = board();
    let empty = state(&doc);
    let answer = import(&mut doc, "outline", OUTLINE);
    assert_eq!(answer["format"], "outline");
    let nodes = ids(&answer["nodes"]);
    assert_eq!(nodes.len(), 12);
    assert_eq!(ids(&answer["branches"]).len(), 11);
    assert_eq!(ids(&answer["created"]).len(), 23);
    assert_eq!(answer["root"], json!(nodes[0]));
    let found = parents(&doc);
    let expect = |child: &str, parent: Option<&str>| assert_eq!(found.get(child), Some(&parent.map(str::to_owned)), "{child}: {found:?}");
    expect("Launch plan", None);
    expect("Product", Some("Launch plan"));
    expect("Pricing", Some("Product"));
    expect("First run", Some("Onboarding"));
    expect("Marketing", Some("Launch plan"));
    expect("Training", Some("Support"));
    // The children keep the outline's order.
    let page = doc.model().pages()[0].clone();
    let topology = Topology::read(doc.model(), &page);
    let kids: Vec<String> = topology.children[&ObjectId::from_string(&nodes[0])].iter().map(|id| element(&doc, id.as_str()).text).collect();
    assert_eq!(kids, ["Product", "Marketing", "Support"]);
    // Laid out by the map's own layout: no two nodes overlap, the root grows right, centred at `at`.
    let boxes: Vec<Rect> = nodes.iter().map(|id| rect(&doc, id)).collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in boxes.iter().skip(i + 1) {
            assert!(!a.intersects(b), "{a:?} overlaps {b:?}");
        }
    }
    assert!(boxes[1..].iter().all(|b| b.x0 > boxes[0].x1), "every node is right of the root");
    let whole = boxes.iter().copied().reduce(Rect::union).unwrap();
    assert!(whole.center().x.abs() < 1.0 && whole.center().y.abs() < 1.0, "centred at `at`: {whole:?}");
    assert_eq!(element(&doc, &nodes[0]).register("mindMapDirection").and_then(Value::as_str), Some("right"));
    assert!(doc.check().iter().all(|found| found.code != "board.missing-label"));
    // One Undo takes it all back.
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), empty);
    // A further node by hand joins the same map.
    let again = import(&mut doc, "outline", "- a\n- b\n");
    let root = again["root"].as_str().unwrap().to_owned();
    assert_eq!(element(&doc, &root).text, "Outline", "several top-level items get a root of their own");
    run(&mut doc, "mindmap.addChild", json!({ "id": root, "text": "c" }));
    assert_eq!(parents(&doc).get("c"), Some(&Some("Outline".to_owned())));
}

#[test]
fn a_mermaid_flowchart_is_laid_out_clean_in_one_undo_step() {
    let mut doc = board();
    let empty = state(&doc);
    let answer = import(&mut doc, "mermaid", FLOWCHART);
    assert_eq!(answer["format"], "mermaid");
    let nodes = keyed(&answer["nodes"]);
    let edges = ids(&answer["edges"]);
    assert_eq!((nodes.len(), edges.len()), (10, 11));
    let shape = |key: &str| element(&doc, &nodes[key]).register("shapeKind").and_then(Value::as_str).map(str::to_owned);
    assert_eq!(shape("start").as_deref(), Some("pill"));
    assert_eq!(shape("ok").as_deref(), Some("diamond"));
    assert_eq!(shape("collect").as_deref(), Some("rectangle"));
    assert_eq!(element(&doc, &nodes["review"]).register("roundness").and_then(Value::as_f64), Some(16.0));
    assert_eq!(element(&doc, &nodes["review"]).text, "Review with the team");
    let labels: Vec<String> = edges.iter().map(|id| element(&doc, id).text).collect();
    assert_eq!(labels.iter().filter(|text| *text == "yes").count(), 2);
    assert_eq!(labels.iter().filter(|text| *text == "no").count(), 2);
    assert_eq!(layout_codes(&doc), Vec::<String>::new());
    assert!(doc.check().iter().all(|found| found.code != "board.disconnected-node"));
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(state(&doc), empty, "one undo step");
}

#[test]
fn edge_looks_follow_the_link() {
    let mut doc = board();
    let answer = import(&mut doc, "mermaid", "graph LR\nA -.-> B\nB ==> C\nC --- D\nD <--> E\nE -. maybe .- F");
    let edges = ids(&answer["edges"]);
    let get = |id: &str, field: &str| element(&doc, id).register(field).and_then(Value::as_str).map(str::to_owned);
    assert_eq!(get(&edges[0], "dashStyle").as_deref(), Some("dotted"));
    assert_eq!(get(&edges[1], "strokeSize").as_deref(), Some("large"));
    assert_eq!(get(&edges[2], "endArrowhead").as_deref(), Some("none"));
    assert_eq!((get(&edges[3], "startArrowhead").as_deref(), get(&edges[3], "endArrowhead").as_deref()), (Some("arrow"), Some("arrow")));
    assert_eq!(element(&doc, &edges[4]).text, "maybe");
    assert_eq!(get(&edges[4], "endArrowhead").as_deref(), Some("none"));
}

/// Every frame holds its nodes and nothing else: no node outside it and no frame other than the
/// ones it is in or holds overlaps it.
fn frames_hold_their_own(doc: &BoardDocument, frames: &BTreeMap<String, String>) {
    let page = doc.model().pages()[0].clone();
    let elements: Vec<kition_board_kdm::Element> = doc.model().elements_of(&page).cloned().collect();
    let inside = |id: &ObjectId, frame: &ObjectId| -> bool {
        let mut at = doc.model().element(id).and_then(|element| element.parent.clone());
        while let Some(parent) = at {
            if parent == *frame {
                return true;
            }
            at = doc.model().element(&parent).and_then(|element| element.parent.clone());
        }
        false
    };
    for frame_id in frames.values() {
        let frame = ObjectId::from_string(frame_id);
        let area = rect(doc, frame_id);
        for other in elements.iter().filter(|element| matches!(element.kind, Kind::Shape | Kind::Frame) && element.id != frame) {
            let r = doc.model().rect(other).unwrap();
            if inside(&other.id, &frame) {
                assert!(area.contains_rect(&r), "{} is in frame {frame_id} but reaches outside it: {r:?} vs {area:?}", other.text);
            } else if !inside(&frame, &other.id) {
                assert!(!area.intersects(&r), "frame {frame_id} {area:?} overlaps {} {r:?}, which it does not hold", other.text);
            }
        }
    }
}

#[test]
fn subgraphs_become_frames_around_their_nodes_alone() {
    let mut doc = board();
    let answer = import(&mut doc, "mermaid", SUBGRAPHS);
    let nodes = keyed(&answer["nodes"]);
    let frames = keyed(&answer["frames"]);
    assert_eq!(frames.len(), 2);
    assert_eq!(element(&doc, &frames["web"]).text, "Web app");
    assert_eq!(element(&doc, &frames["server"]).text, "Server");
    for (key, frame) in [("ui", "web"), ("client", "web"), ("api", "server"), ("logic", "server"), ("db", "server")] {
        assert_eq!(element(&doc, &nodes[key]).parent.as_ref().map(ObjectId::as_str), Some(frames[frame].as_str()), "{key}");
    }
    assert_eq!(element(&doc, &nodes["user"]).parent, None);
    assert_eq!(element(&doc, &nodes["db"]).register("shapeKind").and_then(Value::as_str), Some("cylinder"));
    frames_hold_their_own(&doc, &frames);
    // `direction TB` inside the server: its nodes stand in a column.
    let (api, db) = (rect(&doc, &nodes["api"]), rect(&doc, &nodes["db"]));
    assert!(db.y0 > api.y1 && (db.center().x - api.center().x).abs() < 1.0, "{api:?} {db:?}");
    assert_eq!(layout_codes(&doc), Vec::<String>::new());
    assert!(doc.check().iter().all(|found| found.code != "board.outside-frame" && found.code != "board.empty-frame"), "{:?}", doc.check());

    // Nested subgraphs are frames in frames; a frame drawn behind what it holds.
    let mut doc = board();
    let answer = import(
        &mut doc,
        "mermaid",
        "graph TD\nsubgraph outer [Outer]\n  a --> b\n  subgraph inner [Inner]\n    c --> d\n  end\n  b --> c\nend\nx --> a\nd --> y\nsubgraph side\n  e\nend\ny --> e\n",
    );
    let frames = keyed(&answer["frames"]);
    let nodes = keyed(&answer["nodes"]);
    assert_eq!(element(&doc, &frames["inner"]).parent.as_ref().map(ObjectId::as_str), Some(frames["outer"].as_str()));
    assert_eq!(element(&doc, &nodes["c"]).parent.as_ref().map(ObjectId::as_str), Some(frames["inner"].as_str()));
    frames_hold_their_own(&doc, &frames);
    let page = doc.model().pages()[0].clone();
    let order: Vec<String> = doc.model().elements_of(&page).map(|element| element.id.as_str().to_owned()).collect();
    let at = |id: &str| order.iter().position(|found| found == id).unwrap();
    assert!(at(&frames["outer"]) < at(&frames["inner"]) && at(&frames["inner"]) < at(&nodes["c"]));
    assert!(doc.check().iter().all(|found| found.code != "board.overlap" && found.code != "board.outside-frame"), "{:?}", doc.check());
}

#[test]
fn the_same_text_gives_the_same_board() {
    for (format, text) in [("outline", OUTLINE), ("mermaid", FLOWCHART), ("mermaid", SUBGRAPHS)] {
        let layout = || {
            let mut doc = board();
            let answer = import(&mut doc, format, text);
            let created = ids(&answer["created"]);
            created
                .iter()
                .map(|id| {
                    let element = element(&doc, id);
                    let place = doc.model().rect(&element).map(|r| [r.x0, r.y0, r.x1, r.y1]);
                    (element.kind.as_str().to_owned(), element.text.clone(), place, element.waypoints.clone())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(layout(), layout(), "{format}");
    }
}

#[test]
fn without_at_it_goes_right_of_the_content_and_on_the_page_named() {
    let mut doc = board();
    run(&mut doc, "element.add", json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 60 } }] }));
    let answer = run(&mut doc, "diagram.import", json!({ "format": "mermaid", "text": "graph\nA-->B" }));
    let b = [answer["area"]["x"].as_f64().unwrap()];
    assert!(b[0] >= 100.0 + 80.0 - 1e-6, "{b:?}");
    let page = run(&mut doc, "page.add", json!({}))["id"].as_str().unwrap().to_owned();
    let answer = run(&mut doc, "diagram.import", json!({ "format": "outline", "text": "- one", "page": page }));
    let root = answer["root"].as_str().unwrap();
    assert_eq!(doc.model().page_of(&ObjectId::from_string(root)).unwrap().id.as_str(), page);
}

#[test]
fn styling_lines_are_ignored_counted_and_previewed_alike() {
    // A model's Mermaid often carries styling; it is
    // left out (not refused), and the receipt and the preview say on how many lines.
    let mut doc = board();
    let text = "flowchart TD\n  A[Start]:::warm --> B\n  style A fill:#f9f\n  classDef warm fill:#f96\n  linkStyle 0 stroke:red\n  class B warm\n";
    let preview = run(&mut doc, "diagram.getPreview", json!({ "format": "mermaid", "text": text }));
    assert_eq!(preview["ignored"].as_u64(), Some(5));
    assert_eq!((preview["nodes"].as_u64(), preview["edges"].as_u64()), (Some(2), Some(1)));
    let answer = import(&mut doc, "mermaid", text);
    assert_eq!(answer["ignored"].as_u64(), Some(5));
    assert_eq!(keyed(&answer["nodes"]).len(), 2);
    assert_eq!(element(&doc, keyed(&answer["nodes"])["A"].as_str()).text, "Start");
    let plain = run(&mut doc, "diagram.getPreview", json!({ "format": "mermaid", "text": "graph\nA --> B" }));
    assert_eq!(plain["ignored"].as_u64(), Some(0));
    assert_eq!(import(&mut doc, "outline", "- one")["ignored"].as_u64(), Some(0));
    // A click handler is still refused with its line.
    refused(&mut doc, "mermaid", "graph\n  A --> B\n  style A fill:#f9f\n  click A callback", &["line 4", "click"]);
}

/// The style is skipped, even when the next link touches the class name. The link itself stays.
#[test]
fn styling_stops_before_the_next_link() {
    for line in ["A:::warm---B", "A:::warm --- B", "A:::warm--blue-->B", "A:::warm-blue --> B"] {
        let mut doc = board();
        let answer = import(&mut doc, "mermaid", &format!("flowchart LR\n{line}"));
        assert_eq!(keyed(&answer["nodes"]).len(), 2, "{line}");
        assert_eq!(ids(&answer["edges"]).len(), 1, "{line}");
    }
    for link in ["---", "-->", "-.->", "---->", "-- yes -->", "-->|yes|"] {
        let mut doc = board();
        let text = format!("flowchart LR\nA:::warm-blue{link}B---C");
        let preview = run(&mut doc, "diagram.getPreview", json!({ "format": "mermaid", "text": text }));
        assert_eq!((preview["nodes"].as_u64(), preview["edges"].as_u64()), (Some(3), Some(2)), "{link}");
        assert_eq!(preview["ignored"], 1);
        let answer = import(&mut doc, "mermaid", &text);
        let nodes = keyed(&answer["nodes"]);
        let edges = ids(&answer["edges"]);
        assert_eq!((nodes.len(), edges.len()), (3, 2));
        assert_eq!(answer["ignored"], 1);
        let saved = BoardDocument::open("Text.kboard", &doc.save(None).unwrap()).unwrap();
        for (id, (from, to)) in edges.iter().zip([("A", "B"), ("B", "C")]) {
            let edge = element(&saved, id);
            assert_eq!(edge.start.unwrap().binding.unwrap().target.as_str(), nodes[from]);
            assert_eq!(edge.end.unwrap().binding.unwrap().target.as_str(), nodes[to]);
        }
        assert_eq!(element(&saved, &edges[0]).text, if link.contains("yes") { "yes" } else { "" });
    }
    let mut doc = board();
    refused(&mut doc, "mermaid", "graph\nA:::---B", &["line 2", "class name"]);
    refused(&mut doc, "mermaid", "graph\nA:::warm---", &["line 2", "no node"]);
}

#[test]
fn refusals_name_the_line_and_change_nothing() {
    let mut doc = board();
    import(&mut doc, "mermaid", "graph\nkeep --> this");
    refused(&mut doc, "mermaid", "sequenceDiagram\n  A->>B: hi", &["line 1", "sequenceDiagram"]);
    refused(&mut doc, "mermaid", "classDiagram\n  A <|-- B", &["line 1", "classDiagram"]);
    refused(&mut doc, "mermaid", "graph LR\n  A --> B\n  click A callback", &["line 3", "click"]);
    refused(&mut doc, "mermaid", "graph\n\n%% fine\n  A>Flag] --> B", &["line 4", "flag"]);
    refused(&mut doc, "mermaid", "graph\n  subgraph S\n  A", &["line 2", "end"]);
    refused(&mut doc, "mermaid", "graph\n  A[unclosed --> B", &["line 2", "not closed"]);
    refused(&mut doc, "mermaid", "", &["flowchart"]);
    refused(&mut doc, "outline", "# Title\nJust a sentence.", &["line 2", "neither a heading"]);
    refused(&mut doc, "outline", "# Title\n- ok\n> quoted", &["line 3"]);
    refused(&mut doc, "outline", "", &["no heading or list item"]);
    // Parameters.
    let before = state(&doc);
    for params in [
        json!({ "format": "dot", "text": "a -> b" }),
        json!({ "format": "mermaid" }),
        json!({ "text": "graph\nA" }),
        json!({ "format": "mermaid", "text": 5 }),
        json!({ "format": "mermaid", "text": "graph\nA", "at": [1e300, 0] }),
        json!({ "format": "mermaid", "text": "graph\nA", "page": "no-page" }),
        json!({ "format": "mermaid", "text": "graph\nA", "extra": true }),
    ] {
        let error = doc.execute("diagram.import", params.clone()).unwrap_err();
        assert!(error.starts_with("invalid-params") || error.starts_with("not-found"), "{params}: {error}");
        assert_eq!(state(&doc), before);
    }
    let long = format!("graph\nA[{}]", "x".repeat(100_001));
    refused(&mut doc, "mermaid", &long, &["longer than 100000"]);
}

/// A small deterministic generator (no clock, no randomness of the platform).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

#[test]
fn hostile_text_never_panics_and_is_refused_typed_or_imported() {
    let mut doc = board();
    let pieces = [
        "graph",
        "flowchart",
        " TD",
        " LR",
        "\n",
        "\n",
        ";",
        " ",
        "A",
        "B",
        "c1",
        "end",
        "subgraph ",
        "subgraph S\n",
        "end\n",
        "-->",
        "---",
        "-.->",
        "==>",
        "<-->",
        "-- t -->",
        "|x|",
        "[",
        "]",
        "(",
        ")",
        "{",
        "}",
        "((",
        "))",
        "([",
        "])",
        "[[",
        "]]",
        "[(",
        ")]",
        "{{",
        "}}",
        "[/",
        "/]",
        "\\]",
        "\"",
        "&",
        "%%",
        "<br>",
        "#quot;",
        "#",
        "-",
        "*",
        "+",
        "1.",
        "\t",
        "  ",
        "中文",
        "é",
        "\u{0}",
        "\r",
        "direction RL\n",
        "style ",
        ":::",
        "@{",
        "o",
        "x",
        "\nA --> B",
        "\nB -- t --> C[c]",
        "\n- item",
        "\n  - sub",
        "\n# Head",
    ];
    let mut random = Lcg(7);
    let before_shapes = doc.model().element_count();
    let mut imported = 0;
    for round in 0..600 {
        let length = random.next(40);
        let format = if round % 3 == 0 { "outline" } else { "mermaid" };
        // Half the texts start as their format does, so that some of them get far.
        let start = match (round % 2, format) {
            (0, "outline") => "- start",
            (0, _) => "graph TD",
            _ => "",
        };
        let text: String = std::iter::once(start).chain((0..length).map(|_| pieces[random.next(pieces.len())])).collect();
        let before = state(&doc);
        match doc.execute("diagram.import", json!({ "format": format, "text": text, "at": [0, 0] })) {
            Ok(_) => imported += 1,
            Err(error) => {
                assert!(error.starts_with("invalid-params"), "{format} {text:?}: untyped {error}");
                assert_eq!(state(&doc), before, "{text:?}");
            }
        }
        let preview = doc.execute("diagram.getPreview", json!({ "format": format, "text": text }));
        assert!(preview.is_ok() || preview.as_ref().unwrap_err().starts_with("invalid-params"), "{text:?}: {preview:?}");
    }
    assert!(imported > 0 && doc.model().element_count() > before_shapes);
    // Large but allowed, and too large.
    let chain: String = std::iter::once("graph LR\n".to_owned()).chain((0..499).map(|n| format!("n{n} --> n{}\n", n + 1))).collect();
    run(&mut doc, "diagram.getPreview", json!({ "format": "mermaid", "text": chain }));
    let outline: String = std::iter::once("# Root\n".to_owned()).chain((0..499).map(|n| format!("{}- item {n}\n", "  ".repeat(n % 5)))).collect();
    run(&mut doc, "diagram.import", json!({ "format": "outline", "text": outline, "at": [5000, 5000] }));
    let deep: String = std::iter::once("graph\n".to_owned())
        .chain((0..9).map(|n| format!("subgraph s{n}\n")))
        .chain(std::iter::once("a\n".to_owned()))
        .chain((0..9).map(|_| "end\n".to_owned()))
        .collect();
    refused(&mut doc, "mermaid", &deep, &["deeper"]);
}

#[test]
fn the_preview_is_what_the_import_makes_and_writes_nothing() {
    let mut doc = board();
    for (format, text) in [("outline", OUTLINE), ("mermaid", FLOWCHART), ("mermaid", SUBGRAPHS)] {
        let before = state(&doc);
        let revision = doc.revision();
        let preview = run(&mut doc, "diagram.getPreview", json!({ "format": format, "text": text }));
        assert_eq!(state(&doc), before, "the preview writes nothing");
        assert_eq!(doc.revision(), revision);
        assert!(!doc.session().can_undo());
        let svg = preview["svg"].as_str().unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("var(--kb-"), "drawn by the engine's fragments in the editor's colours");
        let answer = run(&mut doc, "diagram.import", json!({ "format": format, "text": text, "at": [0, 0] }));
        let page = doc.model().pages()[0].clone();
        let made: Vec<kition_board_kdm::Element> = ids(&answer["created"]).iter().map(|id| element(&doc, id)).collect();
        let count = |kind: Kind| made.iter().filter(|element| element.kind == kind).count() as u64;
        assert_eq!(preview["nodes"].as_u64(), Some(count(Kind::Shape)), "{format}");
        assert_eq!(preview["edges"].as_u64(), Some(count(Kind::Connector)));
        assert_eq!(preview["frames"].as_u64(), Some(count(Kind::Frame)));
        // The same layout: the preview's box is the import's, both centred on the origin.
        let bounds = made.iter().filter_map(|element| doc.model().bounds(element)).reduce(Rect::union).unwrap();
        let area = |key: &str| preview["area"][key].as_f64().unwrap();
        let shown: Vec<f64> = vec![area("x"), area("y"), area("x") + area("width"), area("y") + area("height")];
        for (a, b) in shown.iter().zip([bounds.x0, bounds.y0, bounds.x1, bounds.y1]) {
            assert!((a - b).abs() < 1e-6, "{format}: preview box {shown:?} vs import {bounds:?}");
        }
        assert!(doc.model().elements_of(&page).count() >= made.len());
        run(&mut doc, "edit.undo", json!({}));
    }
}
