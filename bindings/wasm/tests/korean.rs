//! Korean is drawn with real glyphs once the engine has the face the editor serves for it (Nanum
//! Gothic): the engine says it wants a font when a board's text has a character no face covers, and
//! takes it after the board opened. What Droid Sans Fallback has keeps its face. A test binary of
//! its own: added fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_board_kit::{BoardDocument, add_font, wants_fonts};
use kition_kit::KitDocument;
use serde_json::json;

fn font(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_FONTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-fonts")));
    let path = dir.join("fonts").join(file);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error} (needs the kition-fonts checkout)", path.display()))
}

fn board(text: &str) -> BoardDocument {
    let mut doc = BoardDocument::create("Words.kboard", 1600, 1000).unwrap();
    let node =
        json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 400, "height": 100 }, "text": text, "strokeColor": { "rgb": "#000000" } });
    doc.execute("element.add", json!({ "elements": [node] })).unwrap();
    doc
}

fn drawn(doc: &BoardDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, 400, 100).unwrap()
}

#[test]
fn korean_is_drawn_once_the_late_font_is_in() {
    assert_eq!(add_font(&font("inter/Inter-Variable.ttf")) + add_font(&font("droid-sans-fallback/DroidSansFallbackFull.ttf")), 2);
    let (hangul, other, chinese) = (board("한국어"), board("가나다"), board("你好 Hello"));
    let before = drawn(&chinese);
    let _ = wants_fonts();
    let _ = drawn(&board("你好 Hello"));
    assert!(!wants_fonts(), "Chinese and Latin have their faces");
    assert_eq!(drawn(&hangul), drawn(&other), "no face has Hangul: every syllable is the same box");
    assert!(wants_fonts(), "the engine wants a face it does not have");
    assert!(!wants_fonts(), "asking clears it");

    assert_eq!(add_font(&font("nanum-gothic/NanumGothic-Regular.ttf")), 1);
    assert_ne!(drawn(&hangul), drawn(&other), "two Korean words draw their own glyphs");
    assert!(!wants_fonts(), "nothing is missing any more");
    assert_eq!(drawn(&chinese), before, "Chinese keeps its face");
}
