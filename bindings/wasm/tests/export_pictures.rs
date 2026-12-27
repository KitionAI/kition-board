//! What an export, a print and an agent's look say of a picture they could not draw (case
//! `regressions/issue-export-missing-pictures`): the engine draws a picture with the bytes it was
//! given and an empty box without them, so the answer names the pictures drawn as empty boxes. One
//! picture the PDF writer cannot read is left out alone, and the others stay. A picture the raster cannot
//! read is an empty box in a PNG, an SVG and a preview too (case `regressions/issue-export-broken-picture`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use base64::Engine as _;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::kdm::Origin;
use kition_kit::session::{KitSessionDocument, sha256_hex};
use serde_json::{Value, json};

/// A 2 × 2 PNG.
fn png() -> Vec<u8> {
    let text = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGMIc73yH4QZYAwAUnYJuZK5ts8AAAAASUVORK5CYII=";
    base64::engine::general_purpose::STANDARD.decode(text).unwrap()
}

/// A 2 × 2 GIF whose picture data is cut off: its size reads, its pixels do not.
fn cut_gif() -> Vec<u8> {
    let mut gif = b"GIF89a".to_vec();
    gif.extend([2, 0, 2, 0, 0, 0, 0]);
    gif.extend([0x2c, 0, 0, 0, 0, 2, 0, 2, 0, 0x80, 0, 0, 0, 255, 255, 255, 2, 4, 0x84]);
    gif
}

/// An 8 × 8 grey JPEG.
fn jpeg() -> Vec<u8> {
    let text = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA0JCgsKCA0LCgsODg0PEyAVExISEyccHhcgLikxMC4pLSwzOko+MzZGNywtQFdBRkxOUlNSMj5aYVpQYEpRUk//wAALCAAIAAgBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAABv/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AWP/Z";
    base64::engine::general_purpose::STANDARD.decode(text).unwrap()
}

/// An 8 × 8 JPEG whose colours are stored as RGB, which the raster cannot read and other readers can.
fn rgb_jpeg() -> Vec<u8> {
    let text = "/9j/7gAOQWRvYmUAZAAAAAAA/9sAQwANCQoLCggNCwoLDg4NDxMgFRMSEhMnHB4XIC4pMTAuKS0sMzpKPjM2RjcsLUBXQUZMTlJTUjI+WmFaUGBKUVJP/8AAEQgACAAIA1IRAEcRAEIRAP/EABUAAQEAAAAAAAAAAAAAAAAAAAQG/8QAIBAAAQEIAwAAAAAAAAAAAAAAEhEAFDE2YWSDkjRigf/aAAwDUgBHAEIAAD8AJIl+/YgDZVOkGnuV1H1VY88WLllM9UQKxb//2Q==";
    base64::engine::general_purpose::STANDARD.decode(text).unwrap()
}

/// [`jpeg`] without its quantization table: its headers read, its pixels do not.
fn jpeg_without_its_table() -> Vec<u8> {
    let mut jpeg = jpeg();
    let table = jpeg.windows(2).position(|marker| marker == [0xff, 0xdb]).unwrap();
    let length = usize::from(u16::from_be_bytes([jpeg[table + 2], jpeg[table + 3]]));
    jpeg.drain(table..table + 2 + length);
    jpeg
}

/// The pixel at (`x`, `y`) in a PNG answer at scale 1 of a board whose content is 300 units wide and starts at 0, 0.
fn pixel(answer: &Value, x: f64, y: f64) -> [u8; 4] {
    let text = answer.get("base64").or(answer.get("png")).unwrap().as_str().unwrap();
    let shown = image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(text).unwrap()).unwrap().to_rgba8();
    let margin = (f64::from(shown.width()) - 300.0) / 2.0;
    shown.get_pixel((margin + x) as u32, (margin + y) as u32).0
}

/// Whether the 100 × 100 picture that starts at `x` is drawn as an empty box: the mountain in the
/// middle of one is darker than the box. A picture left blank is the box alone.
fn is_empty_box(answer: &Value, x: f64) -> bool {
    let (mountain, surface) = (pixel(answer, x + 50.0, 62.0), pixel(answer, x + 10.0, 90.0));
    surface[3] == 255 && mountain[3] == 255 && u32::from(mountain[0]) + 40 < u32::from(surface[0])
}

fn svg_of(answer: &Value) -> String {
    String::from_utf8(base64::engine::general_purpose::STANDARD.decode(answer["base64"].as_str().unwrap()).unwrap()).unwrap()
}

fn reference(bytes: &[u8]) -> String {
    format!("kition-asset:{}", sha256_hex(bytes))
}

/// Puts the picture on the shown page; answers its id.
fn picture(doc: &mut BoardDocument, bytes: &[u8], mime: &str, name: Option<&str>, x: f64) -> String {
    let mut image = json!({ "asset": reference(bytes), "mime": mime, "size": bytes.len() });
    if let Some(name) = name {
        image["name"] = json!(name);
    }
    let frame = json!({ "x": x, "y": 0, "width": 100, "height": 100 });
    let made = doc.execute("image.insert", json!({ "image": image, "frame": frame })).unwrap();
    made["id"].as_str().unwrap().to_owned()
}

fn run(doc: &mut BoardDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params.clone()).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn images_in(answer: &Value) -> usize {
    let bytes = base64::engine::general_purpose::STANDARD.decode(answer["base64"].as_str().unwrap()).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    String::from_utf8_lossy(&bytes).replace("/Subtype /", "/Subtype/").matches("/Subtype/Image").count()
}

#[test]
fn a_file_names_the_pictures_it_does_not_show() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let (logo, plan) = (png(), b"not given yet".to_vec());
    picture(&mut doc, &logo, "image/png", Some("logo.png"), 0.0);
    let absent = picture(&mut doc, &plan, "image/png", Some("plan.png"), 200.0);
    assert!(doc.add_picture(&reference(&logo), &logo).unwrap());
    for (command, params) in [
        ("file.export", json!({ "format": "png" })),
        ("file.export", json!({ "format": "svg" })),
        ("file.export", json!({ "format": "pdf" })),
        ("file.print", json!({ "copies": 2 })),
        ("file.render", json!({})),
    ] {
        let answer = run(&mut doc, command, params.clone());
        let note = answer["note"].as_str().unwrap_or_else(|| panic!("{command} {params} says nothing"));
        assert_eq!(note, "1 picture is drawn as an empty box, because its data is not here or cannot be read: \"plan.png\".", "{command} {params}");
    }
    // An agent reads the id its other commands take.
    let seen = doc.execute_as("file.render", json!({}), &Origin::agent("agent:test")).unwrap();
    assert!(seen["note"].as_str().unwrap().ends_with(&format!("\"plan.png\" (shape:{absent}).")), "{}", seen["note"]);
    // What the file or the view does not hold is not named.
    let elsewhere = run(&mut doc, "file.render", json!({ "target": { "area": [0, 0, 100, 100] } }));
    assert!(elsewhere.get("note").is_none(), "{}", elsewhere["note"]);
    let frame = run(&mut doc, "frame.add", json!({ "frame": { "x": 600, "y": 0, "width": 300, "height": 200 }, "text": "Later" }));
    let alone = run(&mut doc, "file.export", json!({ "format": "png", "frame": frame["id"] }));
    assert!(alone.get("note").is_none(), "{}", alone["note"]);
}

#[test]
fn a_file_with_every_picture_says_nothing() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let logo = png();
    picture(&mut doc, &logo, "image/png", Some("logo.png"), 0.0);
    assert!(doc.add_picture(&reference(&logo), &logo).unwrap());
    for format in ["png", "svg", "pdf"] {
        assert!(run(&mut doc, "file.export", json!({ "format": format })).get("note").is_none(), "{format}");
    }
    assert!(run(&mut doc, "file.print", json!({})).get("note").is_none());
}

#[test]
fn a_picture_the_pdf_writer_cannot_read_is_left_out_alone() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let (logo, cut) = (png(), cut_gif());
    picture(&mut doc, &logo, "image/png", Some("logo.png"), 0.0);
    let whole = images_in(&{
        doc.add_picture(&reference(&logo), &logo).unwrap();
        run(&mut doc, "file.export", json!({ "format": "pdf" }))
    });
    assert!(whole > 0, "the PDF holds the picture");
    picture(&mut doc, &cut, "image/gif", None, 200.0);
    assert!(doc.add_picture(&reference(&cut), &cut).unwrap());
    let second = run(&mut doc, "page.add", json!({ "name": "Later" }));
    assert!(second["id"].is_string());
    for (command, params) in [
        ("file.export", json!({ "format": "pdf", "pages": "1" })),
        ("file.export", json!({ "format": "pdf", "pages": "1-2" })),
        ("file.print", json!({})),
    ] {
        let answer = run(&mut doc, command, params.clone());
        assert_eq!(images_in(&answer), whole, "{command} {params}: the other picture stays");
        let note = answer["note"].as_str().unwrap();
        assert_eq!(note, "1 picture is drawn as an empty box, because its data is not here or cannot be read: one without a name.");
    }
}

/// The raster leaves out what it cannot read, so the picture's place was blank and nothing said so.
#[test]
fn a_picture_that_cannot_be_read_is_an_empty_box_wherever_it_is_drawn() {
    let whole = json!({ "target": { "area": [0, 0, 300, 100] } });
    let looks = [("file.export", json!({ "format": "png", "scale": 1 })), ("file.export", json!({ "format": "svg" })), ("file.render", whole)];
    let shown = |answer: &Value| answer.get("base64").or(answer.get("png")).unwrap().as_str().unwrap().to_owned();
    // Its size reads and its pixels do not; nothing of it reads.
    for (broken, mime, name) in [
        (cut_gif(), "image/gif", "cut.gif"),
        (b"\x89PNG\r\n\x1a\n not a picture".to_vec(), "image/png", "broken.png"),
        (jpeg_without_its_table(), "image/jpeg", "no-table.jpg"),
    ] {
        let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
        let logo = png();
        assert!(doc.add_picture(&reference(&logo), &logo).unwrap());
        picture(&mut doc, &logo, "image/png", Some("logo.png"), 0.0);
        picture(&mut doc, &broken, mime, Some(name), 200.0);
        let absent = looks.clone().map(|(command, params)| run(&mut doc, command, params));
        assert!(doc.add_picture(&reference(&broken), &broken).unwrap());
        for ((command, params), absent) in looks.clone().into_iter().zip(absent) {
            let answer = run(&mut doc, command, params.clone());
            let note = answer["note"].as_str().unwrap_or_else(|| panic!("{command} {params} says nothing of {name}"));
            assert_eq!(note, format!("1 picture is drawn as an empty box, because its data is not here or cannot be read: \"{name}\"."));
            assert!(shown(&answer) == shown(&absent), "{command} {params}: {name} is drawn as one whose data is not here");
            if params["format"] == "svg" {
                assert!(svg_of(&answer).contains("stroke-dasharray"), "{name}: the empty box's dashes");
            } else {
                assert!(is_empty_box(&answer, 200.0) && !is_empty_box(&answer, 0.0), "{command} {params}: {name}");
            }
        }
        let pdf = run(&mut doc, "file.export", json!({ "format": "pdf" }));
        assert!(pdf["note"].as_str().unwrap().contains(name), "{name}");
    }
}

/// So was its place in the minimap and a thumbnail, which draw the page the editor shows.
#[test]
fn a_picture_that_cannot_be_read_is_an_empty_box_in_the_minimap() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let (logo, broken) = (png(), cut_gif());
    picture(&mut doc, &logo, "image/png", Some("logo.png"), 0.0);
    picture(&mut doc, &broken, "image/gif", Some("cut.gif"), 200.0);
    let looks = |doc: &BoardDocument| {
        let map = |scheme: &str| doc.render_scheme(scheme, 0.0, 0.0, 0.5, 960, 540).unwrap();
        [map("light"), map("dark"), doc.render(0.0, 0.0, 1.0, 1920, 1080).unwrap()]
    };
    let absent = looks(&doc);
    // The empty box at 200 is on every picture: something is drawn at its left edge that is not beside it.
    for (picture, scale) in absent.iter().zip([0.5, 0.5, 1.0]) {
        let width = if scale < 1.0 { 960 } else { 1920 };
        let at = |x: f64, y: f64| (0..4).map(|n| picture[((y * scale) as usize * width + (x * scale) as usize) * 4 + n]).collect::<Vec<u8>>();
        let edge = (196..206).any(|x| (20..80).any(|y| at(f64::from(x), f64::from(y)) != at(180.0, f64::from(y))));
        assert!(edge, "an empty box is drawn at {scale}");
    }
    assert!(doc.add_picture(&reference(&broken), &broken).unwrap());
    assert!(looks(&doc) == absent, "drawn as one whose data is not here");
    assert!(doc.add_picture(&reference(&logo), &logo).unwrap());
    let whole = looks(&doc);
    assert!(whole.iter().zip(&absent).all(|(whole, absent)| whole != absent), "the one that can be read is drawn");
    run(&mut doc, "element.add", json!({ "elements": [{ "kind": "text", "frame": { "x": 0, "y": 200 }, "text": "Later" }] }));
    run(&mut doc, "edit.undo", json!({}));
    assert!(looks(&doc) == whole, "and after an edit");
}

/// A JPEG that can be read is no broken one. One stored as RGB stays in an SVG and a PDF, which hold its
/// data as it is; the raster cannot read it, so a PNG and a preview draw an empty box and name it.
#[test]
fn a_jpeg_is_in_every_file_that_can_show_it() {
    let whole = json!({ "target": { "area": [0, 0, 300, 100] } });
    for (picture_of, raster_reads) in [(jpeg(), true), (rgb_jpeg(), false)] {
        let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
        let logo = png();
        assert!(doc.add_picture(&reference(&logo), &logo).unwrap());
        picture(&mut doc, &logo, "image/png", Some("logo.png"), 0.0);
        let alone = images_in(&run(&mut doc, "file.export", json!({ "format": "pdf" })));
        picture(&mut doc, &picture_of, "image/jpeg", Some("photo.jpg"), 200.0);
        assert!(doc.add_picture(&reference(&picture_of), &picture_of).unwrap());
        let svg = run(&mut doc, "file.export", json!({ "format": "svg" }));
        assert!(svg.get("note").is_none(), "{}", svg["note"]);
        assert!(svg_of(&svg).contains(&base64::engine::general_purpose::STANDARD.encode(&picture_of)));
        let pdf = run(&mut doc, "file.export", json!({ "format": "pdf" }));
        assert!(pdf.get("note").is_none(), "{}", pdf["note"]);
        assert_eq!(images_in(&pdf), alone + 1, "the PDF holds both");
        for (command, params) in [("file.export", json!({ "format": "png", "scale": 1 })), ("file.render", whole.clone())] {
            let answer = run(&mut doc, command, params);
            assert_eq!(answer.get("note").is_none(), raster_reads, "{command}: {}", answer["note"]);
            assert_eq!(is_empty_box(&answer, 200.0), !raster_reads, "{command}");
        }
    }
}

/// Nothing of a picture that is clear all over shows, and it is not a broken one.
#[test]
fn a_clear_picture_is_no_broken_one() {
    let clear = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAC0lEQVR4nGNgQAcAABIAAXfx+gAAAAAASUVORK5CYII=";
    let clear = base64::engine::general_purpose::STANDARD.decode(clear).unwrap();
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    picture(&mut doc, &clear, "image/png", Some("clear.png"), 0.0);
    assert!(doc.add_picture(&reference(&clear), &clear).unwrap());
    for (command, params) in [("file.export", json!({ "format": "png" })), ("file.export", json!({ "format": "svg" })), ("file.render", json!({}))] {
        let answer = run(&mut doc, command, params);
        assert!(answer.get("note").is_none(), "{}", answer["note"]);
    }
}

#[test]
fn a_long_list_is_cut() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    for index in 0..12u8 {
        picture(&mut doc, &[index], "image/png", Some(&format!("{index}.png")), f64::from(index) * 120.0);
    }
    let note = run(&mut doc, "file.export", json!({ "format": "svg" }))["note"].as_str().unwrap().to_owned();
    assert!(note.starts_with("12 pictures are drawn as empty boxes, because their data is not here or cannot be read: \"0.png\", "), "{note}");
    assert!(note.ends_with("\"9.png\" and 2 more."), "{note}");
}

/// The same bytes named twice, once with a type they are not of: the bytes say what they are, and
/// what stands outside the frame has no say in what the frame shows.
#[test]
fn a_picture_stored_with_the_wrong_type_takes_no_other_with_it() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let logo = png();
    assert!(doc.add_picture(&reference(&logo), &logo).is_ok());
    picture(&mut doc, &logo, "image/jpeg", Some("wrong.jpg"), 0.0);
    let frame = run(&mut doc, "frame.add", json!({ "frame": { "x": 600, "y": 0, "width": 300, "height": 200 }, "text": "Later" }));
    let inside = picture(&mut doc, &logo, "image/png", Some("logo.png"), 650.0);
    run(&mut doc, "element.reparent", json!({ "ids": [inside], "parent": frame["id"] }));
    for params in [json!({ "format": "pdf", "frame": frame["id"] }), json!({ "format": "pdf" })] {
        let answer = run(&mut doc, "file.export", params.clone());
        assert!(images_in(&answer) > 0, "{params}: the frame's picture is there");
        assert!(answer.get("note").is_none(), "{params}: {}", answer["note"]);
    }
}

#[test]
fn a_picture_that_names_no_asset_is_counted() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/check-image-no-asset.kboard");
    let mut doc = BoardDocument::open("Pictures.kboard", &std::fs::read(path).unwrap()).unwrap();
    let one = run(&mut doc, "file.export", json!({ "format": "svg" }));
    assert!(one["note"].as_str().unwrap().starts_with("1 picture is drawn as an empty box"), "{}", one["note"]);
    picture(&mut doc, b"not given", "image/png", Some("plan.png"), 400.0);
    let two = run(&mut doc, "file.print", json!({}));
    assert!(two["note"].as_str().unwrap().starts_with("2 pictures are drawn as empty boxes"), "{}", two["note"]);
}

#[test]
fn a_long_description_is_cut() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let absent = picture(&mut doc, b"not given", "image/png", None, 0.0);
    run(&mut doc, "image.setAlt", json!({ "id": absent, "altText": "图".repeat(50_000) }));
    let note = run(&mut doc, "file.export", json!({ "format": "svg" }))["note"].as_str().unwrap().to_owned();
    assert!(note.ends_with(&format!("\"{}…\".", "图".repeat(80))), "{} letters", note.chars().count());
}

/// What the editor waits for: the pictures of the pages and the frame an export draws, not those of
/// the rest of the board; and the pages it meant, wherever they stand when the wait is over.
#[test]
fn an_export_names_the_pictures_it_waits_for_and_keeps_its_page() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let (here, there) = (b"on the first page".to_vec(), b"on the second page".to_vec());
    picture(&mut doc, &here, "image/png", None, 0.0);
    let frame = run(&mut doc, "frame.add", json!({ "frame": { "x": 600, "y": 0, "width": 300, "height": 200 }, "text": "Empty" }));
    let first = doc.model().pages()[0].id.as_str().to_owned();
    let second = run(&mut doc, "page.add", json!({ "name": "Later" }))["id"].as_str().unwrap().to_owned();
    run(&mut doc, "page.activate", json!({ "page": second }));
    picture(&mut doc, &there, "image/png", None, 0.0);
    let drawn = |doc: &BoardDocument, command: &str, params: Value| doc.drawn_by(command, &params).unwrap();
    let only =
        |page: &str, pictures: &[&Vec<u8>]| json!({ "pages": [page], "pictures": pictures.iter().map(|bytes| reference(bytes)).collect::<Vec<_>>() });
    assert_eq!(drawn(&doc, "file.export", json!({ "format": "png", "pages": "1" })), only(&first, &[&here]));
    assert_eq!(drawn(&doc, "file.export", json!({ "format": "png" })), only(&second, &[&there]));
    assert_eq!(drawn(&doc, "file.export", json!({ "format": "png", "pages": "1", "frame": frame["id"] })), only(&first, &[]));
    let print = drawn(&doc, "file.print", json!({}));
    assert!(print["pages"].is_null() && print["pictures"].as_array().unwrap().len() == 2, "{print}");
    assert!(doc.add_picture(&reference(&here), &here).unwrap());
    assert_eq!(drawn(&doc, "file.export", json!({ "format": "png", "pages": "1" })), only(&first, &[]));
    assert!(doc.drawn_by("file.export", &json!({ "pages": "7" })).is_err());

    let pages = [first.clone()];
    assert_eq!(doc.page_range(&pages).unwrap(), "1");
    run(&mut doc, "page.move", json!({ "page": first }));
    assert_eq!(doc.page_range(&pages).unwrap(), "2", "the page moved while the export waited");
    run(&mut doc, "page.delete", json!({ "page": first }));
    assert!(doc.page_range(&pages).unwrap_err().starts_with("not-found:"));
}
