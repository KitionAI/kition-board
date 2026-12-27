//! Text set in serif or in monospace is drawn in a face of its own, Lora and JetBrains Mono, files the kit
//! brings as it brings the others (regressions/issue-serif-mono-drawn): the engine measures with the file the
//! browser and an export draw with, and asks for it once a text needs it. A test binary of its own: the fonts
//! are the process's, so the tests take turns.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::{Mutex, MutexGuard, PoisonError};

use kition_board_kit::BoardDocument;
use kition_board_text::{Family, css_family, package};
use kition_kit::KitDocument;
use serde_json::{Value, json};

const INTER: &str = "inter/Inter-Variable.ttf";
const DROID: &str = "droid-sans-fallback/DroidSansFallbackFull.ttf";
const NANUM: &str = "nanum-gothic/NanumGothic-Regular.ttf";
const LORA: &str = "lora/Lora-Variable.ttf";
const JETBRAINS: &str = "jetbrains-mono/JetBrainsMono-Variable.ttf";
const FAMILIES: [&str; 3] = ["sans", "serif", "mono"];

/// The process's fonts, none of their files read yet.
fn fonts() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    package::fonts_from_package();
    turn
}

fn give(file: &str) {
    let folder = std::env::var_os("KITION_RESOURCES_DIR")
        .map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-resources"), std::path::PathBuf::from);
    let bytes = std::fs::read(folder.join("fonts").join(file)).unwrap_or_else(|_| panic!("{file} (needs the kition-resources checkout)"));
    assert!(take(file, bytes), "{file}");
}

/// Gives the engine a font file of the kit's package: whether it has something new.
fn take(file: &str, bytes: Vec<u8>) -> bool {
    BoardDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes)
}

fn wanted(doc: &BoardDocument) -> Vec<String> {
    let paths = doc.package_resources();
    paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).unwrap().to_owned()).collect()
}

fn board() -> BoardDocument {
    BoardDocument::create("Words.kboard", 1600, 1000).unwrap()
}

/// A text at the board's corner, in letters 100 units high.
fn text(words: &str, family: &str) -> Value {
    json!({ "elements": [{ "kind": "text", "frame": { "x": 0, "y": 0 }, "text": words, "fontFamily": family, "fontSize": 100 }] })
}

fn written(words: &str, family: &str) -> BoardDocument {
    let mut doc = board();
    doc.execute("element.add", text(words, family)).unwrap();
    doc
}

const SIDE: (u32, u32) = (1600, 160);

fn drawn(doc: &BoardDocument) -> Vec<u8> {
    doc.render(0.0, 0.0, 1.0, SIDE.0, SIDE.1).unwrap()
}

/// Where the ink of the picture ends on the right.
fn ink_ends(picture: &[u8]) -> f64 {
    let dark = picture.chunks(4).enumerate().filter(|(_, pixel)| pixel[0] < 128 && pixel[1] < 128);
    f64::from(dark.map(|(at, _)| at as u32 % SIDE.0).max().expect("the text is drawn") + 1)
}

fn box_width(doc: &BoardDocument) -> f64 {
    let model = doc.model();
    let element = model.pages().iter().flat_map(|page| model.elements_of(page)).next().unwrap();
    model.rect(element).unwrap().width()
}

#[test]
fn a_text_is_drawn_as_wide_as_its_box_in_the_face_of_its_family() {
    let _turn = fonts();
    [INTER, DROID, NANUM, LORA, JETBRAINS].into_iter().for_each(give);

    // The box of "...H" is wider than that of "H" by the words before it, and so is what is drawn: letters a
    // font would draw as one (`fi`, `->`) and a Chinese one among them.
    for words in ["Report 12", "office ", "a -> b ", "Plan \u{5b63}"] {
        for family in FAMILIES {
            let (alone, whole) = (written("H", family), written(&format!("{words}H"), family));
            let boxes = box_width(&whole) - box_width(&alone);
            let ink = ink_ends(&drawn(&whole)) - ink_ends(&drawn(&alone));
            assert!((boxes - ink).abs() <= 1.5, "{family} {words:?}: the box has {boxes} for it, the picture {ink}");
        }
    }

    let pictures = FAMILIES.map(|family| drawn(&written("Report 12", family)));
    assert!(pictures[0] != pictures[1] && pictures[0] != pictures[2] && pictures[1] != pictures[2], "each family has its own letters");
    assert_eq!(css_family(Family::Sans), "'Inter', 'Droid Sans Fallback', 'NanumGothic', sans-serif");
    assert_eq!(css_family(Family::Serif), "'Lora', 'Inter', 'Droid Sans Fallback', 'NanumGothic', serif");
    assert_eq!(css_family(Family::Mono), "'JetBrains Mono', 'Inter', 'Droid Sans Fallback', 'NanumGothic', monospace");

    // A character only the monospace face has is drawn in monospace text and is missing in any other.
    let corner = "\u{2554}";
    let missing = |family: &str| written(corner, family).check().iter().any(|found| found.code == "board.missing-glyphs");
    assert_eq!(FAMILIES.map(missing), [true, true, false]);
    let another = |family: &str| drawn(&written(corner, family)) != drawn(&written("\u{2557}", family));
    assert_eq!(FAMILIES.map(another), [false, false, true], "an empty box where it is missing");
}

#[test]
fn a_board_asks_for_the_face_of_a_family_once_a_text_is_set_in_it() {
    let _turn = fonts();
    let nothing: [&str; 0] = [];
    let asked = |doc: &BoardDocument, command: &str, params: Value| -> Vec<String> {
        doc.command_fonts(command, &params).into_iter().map(|font| font.font_family).collect()
    };
    let mut doc = board();
    assert_eq!(wanted(&doc), [INTER]);
    give(INTER);
    doc.execute("element.add", text("Report", "sans")).unwrap();
    drawn(&doc);
    assert_eq!(wanted(&doc), nothing);

    // A command is waited for, so it measures with the file.
    assert_eq!(asked(&doc, "element.add", text("Report", "serif")), ["Lora"]);
    assert_eq!(wanted(&doc), [LORA]);
    give(LORA);
    assert_eq!(asked(&doc, "element.add", text("Report", "serif")), nothing);
    doc.execute("element.add", text("Report", "serif")).unwrap();
    let code = json!({ "elements": [{ "kind": "text", "frame": { "x": 0, "y": 120 }, "text": "Run `make`", "textFormat": "markdown" }] });
    assert_eq!(asked(&doc, "element.add", code.clone()), ["JetBrains Mono"]);
    give(JETBRAINS);
    doc.execute("element.add", code).unwrap();
    drawn(&doc);
    assert_eq!(wanted(&doc), nothing);
    let file = doc.save(None).unwrap();
    let every_font = drawn(&doc);

    // The file asks for them once it is open, and is drawn alike.
    package::fonts_from_package();
    let opened = BoardDocument::open("Words.kboard", &file).unwrap();
    assert_eq!(wanted(&opened), [INTER, LORA, JETBRAINS]);
    let typed = opened.text_metrics(r#"{ "texts": [{ "text": "a", "family": "serif" }] }"#).unwrap();
    let typed: Value = serde_json::from_str(&typed).unwrap();
    assert_eq!(
        typed["results"][0]["css"], "'Lora', 'Inter', 'Droid Sans Fallback', 'NanumGothic', serif",
        "text being typed names the faces to come"
    );
    [JETBRAINS, INTER, LORA].into_iter().for_each(give);
    assert!(drawn(&opened) == every_font, "whichever file came first");
}

#[test]
fn a_face_that_could_not_be_read_leaves_its_text_in_the_next() {
    let _turn = fonts();
    [INTER, DROID, NANUM].into_iter().for_each(give);
    assert!(!take(LORA, Vec::new()));
    let (serif, sans) = (written("Report 12", "serif"), written("Report 12", "sans"));
    assert!((box_width(&serif) - box_width(&sans)).abs() < 1e-9);
    assert!(drawn(&serif) == drawn(&sans));
}

/// A face is asked for by what sets it, never by the words of a text.
#[test]
fn the_words_of_a_text_ask_for_no_face() {
    let _turn = fonts();
    let asked = |doc: &BoardDocument, command: &str, params: Value| -> Vec<String> {
        doc.command_fonts(command, &params).into_iter().map(|font| font.font_family).collect()
    };
    let nothing: [&str; 0] = [];
    let mut doc = board();
    give(INTER);
    for words in ["serif", "mono", "Run `make`"] {
        assert_eq!(asked(&doc, "element.add", text(words, "sans")), nothing, "{words}");
        let plain = doc.execute("element.add", text(words, "sans")).unwrap()["ids"][0].clone();
        assert_eq!(asked(&doc, "element.setText", json!({ "id": plain, "text": words })), nothing, "{words}");
    }
    assert_eq!(wanted(&doc), nothing);

    // Code in a text that is Markdown already, or that becomes it.
    let written = |doc: &mut BoardDocument, format: &str, words: &str| {
        let text = json!({ "kind": "text", "frame": { "x": 0, "y": 0 }, "text": words, "textFormat": format });
        doc.execute("element.add", json!({ "elements": [text] })).unwrap()["ids"][0].clone()
    };
    let markdown = written(&mut doc, "markdown", "Run it");
    assert_eq!(asked(&doc, "element.setText", json!({ "id": markdown, "text": "Run it" })), nothing);
    let typed = json!(format!("shape:{}", markdown.as_str().unwrap()));
    assert_eq!(asked(&doc, "element.setText", json!({ "id": typed, "text": "Run `make`" })), ["JetBrains Mono"]);
    let plain = written(&mut doc, "plain", "Run `make`");
    let set = json!({ "id": plain, "set": { "textFormat": "markdown" } });
    assert_eq!(asked(&doc, "element.set", set.clone()), ["JetBrains Mono"]);
    // In a batch, by a command and by the field itself.
    let batch = |op: Value| json!({ "ops": [op] });
    let field = json!({ "op": "set", "target": plain, "field": "fontFamily", "value": "serif" });
    assert_eq!(asked(&doc, "model.batch", batch(field)), ["Lora"]);
    assert_eq!(asked(&doc, "model.batch", batch(json!({ "op": "command", "id": "element.set", "params": set }))), ["JetBrains Mono"]);
    assert_eq!(asked(&doc, "element.style", json!({ "ids": [plain], "style": { "fontFamily": "serif" } })), ["Lora"]);
    // By the letters put into the text: the format is that of the element they go into.
    let insert =
        |target: &Value, index: usize, words: &str| json!({ "op": "text.insert", "target": target, "field": "text", "index": index, "text": words });
    assert_eq!(asked(&doc, "model.batch", batch(insert(&markdown, 6, " or `make`"))), ["JetBrains Mono"]);
    assert_eq!(asked(&doc, "model.batch", batch(insert(&markdown, 6, " or make"))), nothing);
    assert_eq!(asked(&doc, "model.batch", batch(insert(&plain, 0, "Do `make`. "))), nothing);
    let half = written(&mut doc, "markdown", "Run `make it");
    assert_eq!(asked(&doc, "model.batch", batch(insert(&half, 9, "`"))), ["JetBrains Mono"], "code with what is there");
    let format = json!({ "op": "set", "target": plain, "field": "textFormat", "value": "markdown" });
    assert_eq!(asked(&doc, "model.batch", batch(format.clone())), ["JetBrains Mono"]);
    // An operation finds the text as those before it leave it, also that of an element the batch makes.
    let empty = written(&mut doc, "plain", "Later");
    let ops = |ops: &[Value]| json!({ "ops": ops });
    let mut format = format;
    format["target"] = empty.clone();
    assert_eq!(asked(&doc, "model.batch", ops(&[format.clone(), insert(&empty, 5, ": `make`")])), ["JetBrains Mono"]);
    assert_eq!(asked(&doc, "model.batch", ops(&[insert(&empty, 5, ": `make"), insert(&empty, 12, "`"), format.clone()])), ["JetBrains Mono"]);
    let cut = json!({ "op": "text.delete", "target": empty, "field": "text", "index": 5, "count": 8 });
    assert_eq!(asked(&doc, "model.batch", ops(&[insert(&empty, 5, ": `make`"), cut, format.clone()])), nothing);
    let made = json!({ "op": "create", "type": "Element", "ref": "$note", "fields": { "text": "", "textFormat": "markdown" } });
    assert_eq!(asked(&doc, "model.batch", ops(&[made, insert(&json!("$note"), 0, "Run `make`")])), ["JetBrains Mono"]);
}

/// A label's box is measured in semibold, and a picture draws it in semibold (board.text/label-weight).
#[test]
fn a_label_is_drawn_in_the_weight_it_is_measured_in() {
    let _turn = fonts();
    [INTER, LORA, JETBRAINS].into_iter().for_each(give);
    // The columns the label of a node takes, whose outline is outside the rows and columns looked at.
    let ink = |words: &str, family: &str| {
        let mut doc = board();
        let frame = json!({ "x": 0, "y": 0, "width": SIDE.0, "height": SIDE.1 });
        let node = json!({ "kind": "shape", "shapeStyle": "flowNode", "frame": frame, "text": words, "fontFamily": family, "fontSize": 80 });
        doc.execute("element.add", json!({ "elements": [node] })).unwrap();
        let picture = drawn(&doc);
        let dark = picture.chunks(4).enumerate().filter(|(_, pixel)| pixel[0] < 128 && pixel[1] < 128);
        let (rows, columns) = (20..SIDE.1 - 20, 40..SIDE.0 - 40);
        let label = dark.map(|(at, _)| (at as u32 / SIDE.0, at as u32 % SIDE.0)).filter(|(y, x)| rows.contains(y) && columns.contains(x));
        let xs: Vec<u32> = label.map(|(_, x)| x).collect();
        f64::from(xs.iter().max().unwrap() - xs.iter().min().unwrap())
    };
    let width = |words: &str, family: &str, weight: u16| {
        let asked = json!({ "texts": [{ "text": words, "size": 80, "weight": weight, "family": family }] });
        let answer: Value = serde_json::from_str(&board().text_metrics(&asked.to_string()).unwrap()).unwrap();
        answer["results"][0]["width"].as_f64().unwrap()
    };
    for (family, letters_grow) in [("sans", true), ("serif", true), ("mono", false)] {
        let of = |weight: u16| width("HReport 12H", family, weight) - width("H", family, weight);
        let shown = ink("HReport 12H", family) - ink("H", family);
        assert!((of(600) - shown).abs() <= 2.0, "{family}: measured {}, drawn {shown}", of(600));
        assert_eq!(of(600) - of(400) > 6.0, letters_grow, "{family}: a semibold line is wider, or the letters are all as wide");
    }
}
