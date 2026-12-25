//! The page has the kit's fonts as files (Kition platform E9c): a board asks for the ones its text
//! needs, before a command measures with them, since a diagram's boxes are stored as wide as their
//! labels (regressions/issue-package-fonts). A test binary of its own, in one test: the fonts are
//! the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_board_kit::BoardDocument;
use kition_board_text::package;
use kition_kit::KitDocument;
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

const INTER: &str = "Inter-Variable.ttf";
const DROID: &str = "DroidSansFallbackFull.ttf";
const NANUM: &str = "NanumGothic-Regular.ttf";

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

/// "Plan of the quarter" and "Hello".
const CHINESE: &str = "\u{5b63}\u{5ea6}\u{8ba1}\u{5212}: iiii\u{5b63}\u{5ea6}\u{8ba1}\u{5212}";
const KOREAN: &str = "\u{c548}\u{b155}\u{d558}\u{c138}\u{c694} \u{c548}\u{b155}\u{d558}\u{c138}\u{c694}";

fn read(file: &str) -> Vec<u8> {
    let fonts = std::env::var_os("KITION_FONTS_DIR")
        .map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../kition-fonts"), std::path::PathBuf::from);
    let paths = ["inter", "droid-sans-fallback", "nanum-gothic"].map(|folder| fonts.join("fonts").join(folder).join(file));
    paths.iter().find_map(|path| std::fs::read(path).ok()).unwrap_or_else(|| panic!("{file} (needs the kition-fonts checkout)"))
}

fn give(file: &str) {
    assert!(give_font(file, read(file)), "{file}");
}

/// Runs a command as the page's worker does: the fonts it names are read before it runs. Answers them.
fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Vec<String> {
    let families = doc.command_fonts(command, &params);
    let files = doc.fonts_wanted();
    assert_eq!(families.len(), files.len(), "{command} waits for each of them");
    files.iter().for_each(|file| give(file));
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"));
    files
}

/// The boxes of the board's elements, its fragments' text, and the page as drawn.
fn stored_and_drawn(doc: &BoardDocument) -> (Vec<Option<String>>, Vec<u8>) {
    let model = doc.model();
    let elements = model.pages().iter().flat_map(|page| model.elements_of(page));
    let boxes = elements.map(|element| element.size.map(|size| format!("{:?} {} x {}", element.position, size.w, size.h))).collect();
    (boxes, doc.render(-600.0, -400.0, 1.0, 1200, 800).unwrap())
}

fn flowchart(labels: [&str; 2]) -> Value {
    json!({ "nodes": [{ "key": "a", "text": labels[0] }, { "key": "b", "text": labels[1] }], "edges": [{ "from": "a", "to": "b", "text": labels[1] }], "at": [-500, -300] })
}

fn write() -> (BoardDocument, [Vec<String>; 3]) {
    let mut doc = BoardDocument::create("Plan.kboard", 1600, 1000).unwrap();
    doc.fonts_wanted().iter().for_each(|file| give(file));
    let read = [["Report", "Caf\u{e9} \u{2014} \u{201C}x\u{201D}"], ["Report", CHINESE], [KOREAN, "Report"]];
    let read = read.map(|labels| run(&mut doc, "diagram.add", flowchart(labels)));
    (doc, read)
}

#[test]
fn a_board_asks_for_the_fonts_its_text_needs_before_it_measures_it() {
    let nothing: [&str; 0] = [];
    // What an engine with every font from the start makes.
    package::as_in_a_page();
    [INTER, DROID, NANUM].into_iter().for_each(give);
    let (every, asked) = write();
    assert!(asked.iter().all(Vec::is_empty));
    let every_font = stored_and_drawn(&every);
    let file = every.save(None).unwrap();

    // Every board has Inter; Chinese and Korean labels bring their files, each its own, before the
    // boxes are measured.
    package::as_in_a_page();
    assert_eq!(BoardDocument::create("Empty.kboard", 1600, 1000).unwrap().fonts_wanted(), [INTER]);
    package::as_in_a_page();
    let (doc, asked) = write();
    assert_eq!(asked, [vec![], vec![DROID.to_owned()], vec![NANUM.to_owned()]]);
    assert_eq!(stored_and_drawn(&doc), every_font);

    // The file asks for all of them once it is open, before it is drawn.
    package::as_in_a_page();
    let opened = BoardDocument::open("Plan.kboard", &file).unwrap();
    assert_eq!(opened.fonts_wanted(), [INTER, DROID, NANUM]);
    let without = stored_and_drawn(&opened);
    assert_eq!(without.0, every_font.0, "the boxes are the file's");
    assert!(without.1 != every_font.1);
    [NANUM, INTER, DROID].into_iter().for_each(give);
    assert_eq!(opened.fonts_wanted(), nothing);
    assert_eq!(stored_and_drawn(&opened), every_font, "whichever file came first");

    // A drawing names the fonts the engine has, text being typed those to come as well.
    package::as_in_a_page();
    give(INTER);
    let asked = BoardDocument::create("Empty.kboard", 1600, 1000).unwrap().text_metrics(r#"{ "texts": [{ "text": "a" }] }"#).unwrap();
    let asked: Value = serde_json::from_str(&asked).unwrap();
    assert_eq!(asked["results"][0]["css"], "'Inter', 'Droid Sans Fallback', 'NanumGothic', sans-serif");
    assert_eq!(kition_board_text::css_family(kition_board_text::Family::Sans), "'Inter', sans-serif");

    // Another person's text is looked through when it comes.
    let plain = BoardDocument::create("Shared.kboard", 1600, 1000).unwrap();
    let shared = plain.save(None).unwrap();
    let mut mine = BoardDocument::open("Shared.kboard", &shared).unwrap();
    assert_eq!(mine.fonts_wanted(), nothing);
    let version = mine.version();
    let mut theirs = BoardDocument::open("Shared.kboard", &shared).unwrap();
    theirs.execute("diagram.add", flowchart([KOREAN, "Report"])).unwrap();
    let change = theirs.session().export_changes(&version).unwrap();
    package::as_in_a_page();
    give(INTER);
    KitSessionDocument::import_changes(&mut mine, &change).unwrap();
    assert_eq!(mine.fonts_wanted(), [NANUM]);

    // A file that could not be read is not asked for again, and its text is a box.
    assert!(!give_font(NANUM, Vec::new()));
    assert_eq!(mine.fonts_wanted(), nothing);
    assert!(mine.command_fonts("element.setText", &json!({ "text": KOREAN })).is_empty());
}
