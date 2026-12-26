//! What an export, a print and an agent's look say of a picture they could not draw (case
//! `regressions/issue-export-missing-pictures`): the engine draws a picture with the bytes it was
//! given and an empty box without them, so the answer names the pictures drawn as empty boxes. One
//! picture the PDF writer cannot read is left out alone, and the others stay.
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
