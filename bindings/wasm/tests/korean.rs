//! Korean is drawn with real glyphs once the engine has the face the editor serves for it (Nanum
//! Gothic): the engine asks for its file when a board's text has a character no other face covers,
//! and takes it after the board opened. What Droid Sans Fallback has keeps its face. A test binary
//! of its own: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::path::PathBuf;

use kition_board_kit::BoardDocument;
use kition_board_text::package;
use kition_kit::KitDocument;
use serde_json::json;

const NANUM: &str = "nanum-gothic/NanumGothic-Regular.ttf";

/// The font files a document needs of the kit's package, by name.
trait FontsWanted {
    fn fonts_wanted(&self) -> Vec<String>;
}

impl FontsWanted for BoardDocument {
    fn fonts_wanted(&self) -> Vec<String> {
        font_files(self.package_resources())
    }
}

fn font_files(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).expect("a font of the package").to_owned()).collect()
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn give_font(file: &str, bytes: Vec<u8>) -> bool {
    BoardDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

fn font(file: &str) -> Vec<u8> {
    let dir = std::env::var_os("KITION_RESOURCES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    let path = dir.join("fonts").join(file);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error} (needs the kition-resources checkout)", path.display()))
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
    package::fonts_from_package();
    assert!(give_font("inter/Inter-Variable.ttf", font("inter/Inter-Variable.ttf")));
    assert!(give_font("droid-sans-fallback/DroidSansFallbackFull.ttf", font("droid-sans-fallback/DroidSansFallbackFull.ttf")));
    let (hangul, other, chinese) = (board("한국어"), board("나라말"), board("你好 Hello"));
    let before = drawn(&chinese);
    let nothing: [&str; 0] = [];
    assert_eq!(chinese.fonts_wanted(), nothing, "Chinese and Latin have their faces");
    assert!(drawn(&hangul) == drawn(&other), "no face has Hangul: every syllable is the same box");
    assert_eq!(hangul.fonts_wanted(), [NANUM], "the engine wants a face it does not have");
    assert_eq!(hangul.fonts_wanted(), [NANUM], "until it came");

    assert!(give_font(NANUM, font("nanum-gothic/NanumGothic-Regular.ttf")));
    assert!(drawn(&hangul) != drawn(&other), "two Korean words draw their own glyphs");
    assert_eq!(hangul.fonts_wanted(), nothing, "nothing is missing any more");
    assert!(drawn(&chinese) == before, "Chinese keeps its face");
}
