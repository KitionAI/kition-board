//! `file.export` (design note 5.1: PNG, SVG and PDF): the page or one frame, drawn
//! from the scene the editor shows; a reading command that leaves the board as it was.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use base64::Engine as _;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::session::KitSessionDocument;
use serde_json::{Value, json};

fn board() -> (BoardDocument, String) {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    doc.execute(
        "element.add",
        json!({ "elements": [
            { "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "Idea", "fillColor": { "preset": "purple" } },
            { "kind": "shape", "frame": { "x": 300, "y": 200, "width": 100, "height": 100 }, "shapeKind": "ellipse" },
        ] }),
    )
    .unwrap();
    let frame = doc.execute("frame.add", json!({ "frame": { "x": 600, "y": 0, "width": 300, "height": 200 }, "text": "Later" })).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (doc, frame)
}

fn export(doc: &mut BoardDocument, params: Value) -> (Value, Vec<u8>) {
    let answer = doc.execute("file.export", params.clone()).unwrap_or_else(|error| panic!("{params}: {error}"));
    let bytes = base64::engine::general_purpose::STANDARD.decode(answer["base64"].as_str().unwrap()).unwrap();
    (answer, bytes)
}

#[test]
fn a_page_exports_as_png_svg_and_pdf() {
    let (mut doc, _) = board();
    let revision = doc.revision();
    let undo = doc.session().can_undo();
    // The content (0, 0)–(900, 300) with a 40-unit margin, at twice the size.
    let (png, bytes) = export(&mut doc, json!({ "format": "png" }));
    assert_eq!(png["mime"], json!("image/png"));
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!((png["width"].as_f64(), png["height"].as_f64()), (Some(1960.0), Some(760.0)));
    let (_, one) = export(&mut doc, json!({ "format": "png", "scale": 1 }));
    assert!(one.len() < bytes.len(), "a smaller scale is a smaller picture");
    let (svg, bytes) = export(&mut doc, json!({ "format": "svg" }));
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(svg["mime"], json!("image/svg+xml"));
    assert!(text.starts_with("<svg") && text.contains(r#"width="980""#), "{}", &text[..text.len().min(200)]);
    assert!(text.to_ascii_lowercase().contains("#ece9fb"), "the purple fill is written as its colour");
    let (pdf, bytes) = export(&mut doc, json!({ "format": "pdf" }));
    assert_eq!(pdf["mime"], json!("application/pdf"));
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(doc.revision(), revision, "exporting is no edit");
    assert_eq!(doc.session().can_undo(), undo);
}

#[test]
fn a_frame_exports_alone_and_bad_requests_are_refused() {
    let (mut doc, frame) = board();
    let (answer, bytes) = export(&mut doc, json!({ "format": "png", "frame": frame, "scale": 1, "background": "transparent" }));
    assert_eq!((answer["width"].as_f64(), answer["height"].as_f64()), (Some(300.0), Some(200.0)), "the frame's box");
    assert!(bytes.starts_with(b"\x89PNG"));
    let (_, svg) = export(&mut doc, json!({ "format": "svg", "frame": frame }));
    assert!(!String::from_utf8(svg).unwrap().to_ascii_lowercase().contains("#ece9fb"), "what is outside the frame is left out");
    // Too large at its scale, a PNG is refused, or drawn smaller with `fit`.
    let big =
        doc.execute("element.add", json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 40000, "height": 100 } }] })).unwrap();
    assert!(big["ids"].is_array());
    assert!(doc.execute("file.export", json!({ "format": "png", "scale": 1 })).unwrap_err().starts_with("invalid-params"));
    let (fitted, _) = export(&mut doc, json!({ "format": "png", "scale": 1, "fit": true }));
    assert!(fitted["width"].as_f64().unwrap() <= 16384.0, "{fitted}");
    let shape = doc.model().pages()[0].elements[0].as_str().to_owned();
    for (params, code) in [
        (json!({}), "invalid-params"),
        (json!({ "format": "gif" }), "invalid-params"),
        (json!({ "format": "png", "scale": 100 }), "invalid-params"),
        (json!({ "format": "png", "frame": shape }), "invalid-params"),
        (json!({ "format": "png", "frame": "missing" }), "not-found"),
        (json!({ "format": "png", "pages": "9" }), "not-found"),
    ] {
        let error = doc.execute("file.export", params.clone()).unwrap_err();
        assert!(error.starts_with(code), "{params}: {error}");
    }
}

#[test]
fn a_damaged_picture_is_drawn_as_missing_in_a_pdf() {
    let (mut doc, _) = board();
    // A PNG whose data chunk fails its CRC: the raster draws what it can, the PDF writer refuses it.
    let damaged = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAFklEQVR4nGP8z8DwnwEIGBkZGBgAGEoCAWFhc/YAAAAASUVORK5CYII=";
    let damaged = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, damaged).unwrap();
    let reference = format!("kition-asset:{}", kition_kit::session::sha256_hex(&damaged));
    let image = json!({ "asset": reference, "mime": "image/png", "size": damaged.len(), "pixelWidth": 2, "pixelHeight": 2 });
    doc.execute("image.insert", json!({ "image": image, "frame": { "x": 0, "y": 400, "width": 320, "height": 240 } })).unwrap();
    // The editor hands the engine the bytes it read from the host's store.
    assert!(doc.add_picture(&reference, &damaged).unwrap());
    let (_, bytes) = export(&mut doc, json!({ "format": "pdf" }));
    assert!(bytes.starts_with(b"%PDF-"));
    let (_, png) = export(&mut doc, json!({ "format": "png", "scale": 1 }));
    assert!(png.starts_with(b"\x89PNG"));
}

/// The number of pages in a PDF: its `/Type/Page` objects (the page tree is `/Type/Pages`).
fn pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes).replace("/Type /", "/Type/");
    text.matches("/Type/Page").count() - text.matches("/Type/Pages").count()
}

/// KitCommon 1.0 (CM-F2, CM-F3): `pages` counts from 1 and takes a range; several pages are one
/// PDF and are refused for PNG and SVG; a parameter that does not apply to the format is refused.
#[test]
fn common_pages_and_format_parameters() {
    let (mut doc, frame) = board();
    let second = doc.execute("page.add", json!({ "name": "Later" })).unwrap()["id"].as_str().unwrap().to_owned();
    doc.execute(
        "element.add",
        json!({ "page": second, "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 } }] }),
    )
    .unwrap();
    let (_, both) = export(&mut doc, json!({ "format": "pdf", "pages": "1-2" }));
    assert_eq!(pdf_pages(&both), 2, "a range is one PDF page per board page");
    let (_, one) = export(&mut doc, json!({ "format": "pdf", "pages": "2" }));
    assert_eq!(pdf_pages(&one), 1);
    let (shown, _) = export(&mut doc, json!({ "format": "png", "pages": "1", "scale": 1 }));
    let (first, _) = export(&mut doc, json!({ "format": "png", "scale": 1 }));
    assert_eq!(shown, first, "without pages, the shown page (the first)");
    let (_, red) = export(&mut doc, json!({ "format": "svg", "background": { "rgb": "#FF0000" } }));
    assert!(String::from_utf8(red).unwrap().to_ascii_lowercase().contains("#ff0000"), "the background is the colour given");
    let revision = doc.revision();
    for (params, code) in [
        (json!({ "format": "png", "pages": "1-2" }), "invalid-params"),
        (json!({ "format": "svg", "pages": "1,2" }), "invalid-params"),
        (json!({ "format": "pdf", "pages": "2-1" }), "invalid-params"),
        (json!({ "format": "pdf", "pages": "x" }), "invalid-params"),
        (json!({ "format": "pdf", "pages": "0" }), "invalid-params"),
        (json!({ "format": "pdf", "pages": "3" }), "not-found"),
        (json!({ "format": "png", "pages": "2", "frame": frame }), "invalid-params"),
        (json!({ "format": "svg", "scale": 2 }), "invalid-params"),
        (json!({ "format": "svg", "fit": true }), "invalid-params"),
        (json!({ "format": "pdf", "background": { "rgb": "#FFFFFF" } }), "invalid-params"),
        (json!({ "format": "png", "background": "red" }), "invalid-params"),
        (json!({ "format": "png", "background": "#fff\"/><script" }), "invalid-params"),
        (json!({ "format": "png", "background": { "rgb": "#fff\"/><script" } }), "invalid-params"),
        (json!({ "format": "png", "background": "#ff0000" }), "invalid-params"),
        (json!({ "format": "png", "background": { "preset": "purple" } }), "invalid-params"),
    ] {
        let error = doc.execute("file.export", params.clone()).unwrap_err();
        assert!(error.starts_with(code), "{params}: {error}");
    }
    assert_eq!(doc.revision(), revision, "a refused export is no edit");
}

/// KitCommon 1.0 (CM-F15): `file.print` answers every page (or `pages`) as one PDF, as `file.export`
/// answers a file, `copies` times; the board does not change.
#[test]
fn print_answers_the_pages_as_one_pdf() {
    let (mut doc, _) = board();
    doc.execute("page.add", json!({ "name": "Later" })).unwrap();
    let revision = doc.revision();
    let answer = doc.execute("file.print", json!({})).unwrap();
    assert_eq!((answer["format"].as_str(), answer["mime"].as_str()), (Some("pdf"), Some("application/pdf")));
    let bytes = base64::engine::general_purpose::STANDARD.decode(answer["base64"].as_str().unwrap()).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf_pages(&bytes), 2, "every page");
    let twice = doc.execute("file.print", json!({ "pages": "2", "copies": 2 })).unwrap();
    let bytes = base64::engine::general_purpose::STANDARD.decode(twice["base64"].as_str().unwrap()).unwrap();
    assert_eq!(pdf_pages(&bytes), 2, "page 2, twice");
    assert!(doc.execute("file.print", json!({ "copies": 0 })).unwrap_err().starts_with("invalid-params"));
    assert!(doc.execute("file.print", json!({ "pages": "5" })).unwrap_err().starts_with("not-found"));
    assert_eq!(doc.revision(), revision, "printing is no edit");
}

/// KitCommon 1.0 (section 3.1, CM-S10): `file.inspect` reads the whole board's structure, without
/// the page the editor shows; `file.properties` answers `{ facts, metadata }`.
#[test]
fn inspect_and_properties_read_the_board() {
    let (mut doc, _) = board();
    let second = doc.execute("page.add", json!({ "name": "Later", "activate": true })).unwrap()["id"].as_str().unwrap().to_owned();
    let inspected = doc.execute("file.inspect", json!({})).unwrap();
    assert_eq!(inspected["pages"].as_array().map(Vec::len), Some(2));
    assert_eq!(inspected["pages"][1]["id"].as_str(), Some(second.as_str()));
    assert_eq!(inspected["elements"].as_u64(), Some(3), "two shapes and a frame");
    assert!(inspected.get("page").is_none(), "the shown page is the editor's, not the file's");
    let properties = doc.execute("file.properties", json!({})).unwrap();
    let facts: Vec<(String, String)> = properties["facts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|fact| (fact["label"].as_str().unwrap().to_owned(), fact["value"].as_str().unwrap().to_owned()))
        .collect();
    assert!(facts.contains(&("Pages".to_owned(), "2".to_owned())), "{facts:?}");
    assert!(facts.contains(&("Frames".to_owned(), "1".to_owned())), "{facts:?}");
    // What `set` changes, the title (decision: file.properties {set: {title}}).
    assert_eq!(properties["metadata"], json!({ "title": doc.model().title() }));
    let set = doc.execute("file.properties", json!({ "set": { "title": "Launch plan" } })).unwrap();
    assert_eq!(set["metadata"], json!({ "title": "Launch plan" }));
    assert!(doc.execute("file.properties", json!({ "set": { "author": "x" } })).unwrap_err().starts_with("invalid-params"));
}
