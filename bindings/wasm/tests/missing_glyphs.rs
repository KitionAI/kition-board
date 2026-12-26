//! A character no font of the kit has is reported by `board_check` (`board.missing-glyphs`), never
//! silently an empty box (regressions/issue-missing-glyphs). The engine knows which characters each
//! font has before its file came, as in a page. A test binary of its own: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use serde_json::{Value, json};

const CODE: &str = "board.missing-glyphs";

/// What the check says of `element` alone on a board: the messages of `board.missing-glyphs`.
fn found(element: Value) -> Vec<String> {
    let mut doc = BoardDocument::create("Words.kboard", 1920, 1080).unwrap();
    doc.execute("element.add", json!({ "elements": [element] })).unwrap();
    messages(&doc)
}

fn messages(doc: &BoardDocument) -> Vec<String> {
    let check = doc.check();
    let glyphs = check.iter().filter(|diagnostic| diagnostic.code == CODE);
    glyphs
        .map(|diagnostic| {
            assert!(diagnostic.fix.is_none(), "what to write instead is the author's to say");
            assert!(diagnostic.target.object_id.is_some() && diagnostic.target.part.is_some());
            diagnostic.message.clone()
        })
        .collect()
}

fn node(text: &str) -> Value {
    json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 600, "height": 300 }, "text": text })
}

#[test]
fn a_character_no_font_of_the_kit_has_is_reported() {
    kition_board_kit::fonts_from_package();

    let rocket = found(node("Launch \u{1F680}, then \u{1F680} again"));
    assert_eq!(rocket.len(), 1, "one diagnostic for the element: {rocket:?}");
    assert!(rocket[0].contains("\u{1F680} (U+1F680)") && !rocket[0].contains("U+1F680), \u{1F680}"), "each character once: {rocket:?}");

    // Arabic and Hindi, whose letters are more than the message names.
    let arabic = found(node("\u{645}\u{631}\u{62D}\u{628}\u{627}"));
    assert!(arabic.len() == 1 && arabic[0].contains("(U+0645)") && arabic[0].contains("(U+0627)"), "{arabic:?}");
    let hindi = found(node("\u{928}\u{92E}\u{938}\u{94D}\u{924}\u{947} \u{926}\u{941}\u{928}\u{93F}\u{92F}\u{93E}"));
    assert!(hindi.len() == 1 && hindi[0].contains("(U+0928)") && hindi[0].contains("3 more"), "{hindi:?}");

    // Every element that draws text: a text, a frame's title, a card's heading.
    assert_eq!(found(json!({ "kind": "text", "frame": { "x": 0, "y": 0 }, "text": "\u{1F680}" })).len(), 1);
    assert_eq!(found(json!({ "kind": "frame", "frame": { "x": 0, "y": 0, "width": 600, "height": 300 }, "text": "\u{1F680}" })).len(), 1);
    let mut cards = BoardDocument::create("Cards.kboard", 1920, 1080).unwrap();
    let frame = json!({ "x": 0, "y": 0, "width": 320, "height": 200 });
    cards.execute("card.add", json!({ "url": "https://example.com", "title": "Launch \u{1F680}", "frame": frame })).unwrap();
    assert_eq!(messages(&cards).len(), 1);
}

/// A frame's title and a card's lines are cut to their width with an ellipsis: what is cut off is in no
/// picture, so it is not reported, and it is once the box is wide enough to draw it.
#[test]
fn a_character_cut_off_with_the_rest_of_its_line_is_not() {
    kition_board_kit::fonts_from_package();
    let nothing: [String; 0] = [];

    let frame = |text: &str, width: u32| json!({ "kind": "frame", "frame": { "x": 0, "y": 0, "width": width, "height": 300 }, "text": text });
    let title = "A plan for the whole of next year \u{1F680}";
    assert_eq!(found(frame(title, 100)), nothing);
    assert_eq!(found(frame(title, 600)).len(), 1);
    // The title is one line: its first.
    assert_eq!(found(frame("Plan\n\u{1F680}", 600)), nothing);

    let card = |url: &str, title: &str, width: u32, height: u32| {
        let mut doc = BoardDocument::create("Card.kboard", 1920, 1080).unwrap();
        let frame = json!({ "x": 0, "y": 0, "width": width, "height": height });
        doc.execute("card.add", json!({ "url": url, "title": title, "frame": frame })).unwrap();
        messages(&doc)
    };
    let plain = "https://example.com";
    assert_eq!(card(plain, title, 120, 200), nothing);
    assert_eq!(card(plain, title, 600, 200).len(), 1);
    // The address under the heading: cut to the same width, and left out of a low card.
    let address = "https://example.com/a-plan-for-the-whole-of-next-year/\u{1F680}";
    assert_eq!(card(address, "Plan", 120, 200), nothing);
    assert_eq!(card(address, "Plan", 600, 200).len(), 1);
    assert_eq!(card(address, "Plan", 600, 50), nothing);
}

#[test]
fn what_the_kits_fonts_have_and_what_draws_nothing_are_not() {
    kition_board_kit::fonts_from_package();
    let nothing: [String; 0] = [];
    // Latin, Greek, Cyrillic, Chinese, Japanese, Korean, arrows and signs; a tab, a line break, a no-break
    // space, a joiner, a variation selector and a byte order mark.
    let words =
        "Plan \u{E9} \u{3B3} \u{416} \u{4E2D}\u{6587} \u{3042} \u{D55C} \u{2192} \u{2713} \u{221A} \u{2026}\t\n\u{A0}\u{200D}\u{FE0F}\u{FEFF}";
    assert_eq!(found(node(words)), nothing);
    // A Markdown task list draws marks the fonts have; its brackets are not drawn.
    let tasks = json!({ "kind": "text", "frame": { "x": 0, "y": 0 }, "text": "- [ ] To do\n- [x] Done\n- Item\n\n> Said", "textFormat": "markdown" });
    assert_eq!(found(tasks), nothing);
}
