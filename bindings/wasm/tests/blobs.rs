//! Pictures are references to assets the host keeps (the kit asset standard): the `.kboard` file
//! and the changes between KDM states hold `kition-asset:<sha256>` and never the bytes, the blob
//! bundles of the SDK's contract stay empty, and the engine draws a picture with the bytes the
//! editor hands it from the host's store (`addPicture`), which no save keeps. Saves write the
//! content the document holds now.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use kition_board_kboard as kboard;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kit::session::{KitSessionDocument, sha256_hex};
use serde_json::json;

/// A red PNG of 2 × 2: the engine draws a picture it can read alone.
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x02\x08\x06\x00\x00\x00\x72\xb6\x0d\x24\
    \x00\x00\x00\x11IDAT\x78\x9c\x63\x38\x21\x27\xf7\x1f\x84\x19\x60\x0c\x00\x47\x34\x08\x0d\x66\xc8\x0e\xa9\
    \x00\x00\x00\x00IEND\xae\x42\x60\x82";
const OTHER: &[u8] = b"\x89PNG\r\n\x1a\n another picture";

fn reference(bytes: &[u8]) -> String {
    format!("kition-asset:{}", sha256_hex(bytes))
}

/// Inserts a picture of `bytes` as the editor does once the host kept them: by reference.
fn add_picture(doc: &mut BoardDocument, bytes: &[u8]) -> String {
    let image = json!({ "asset": reference(bytes), "mime": "image/png", "size": bytes.len(), "name": "chart.png" });
    let answer = doc
        .execute("image.insert", json!({ "image": image, "frame": { "x": 10, "y": 10, "width": 100, "height": 80 }, "altText": "A chart" }))
        .unwrap();
    let id = answer["id"].as_str().unwrap().to_owned();
    // The picture holds the asset reference it was given (image.insert answers the new element's id).
    let held = doc.model().element(&kition_kit::kdm::ObjectId::from_string(&id)).unwrap().image.clone().unwrap();
    assert_eq!(format!("kition-asset:{}", held.hash), reference(bytes));
    id
}

/// Whether a `.kboard` file holds only `mimetype`, `meta.json` and `content.json`: no `blobs/`
/// entry, nothing else.
fn only_content(file: &[u8]) -> bool {
    kboard::read(file).unwrap().extra.is_empty() && !holds(file, b"blobs/")
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

#[test]
fn pictures_are_references_in_the_file() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let id = add_picture(&mut doc, PICTURE);
    let bytes = doc.save(None).unwrap();
    assert!(only_content(&bytes), "no blobs/ entries: the file holds no picture bytes");
    assert!(!holds(&bytes, PICTURE));
    let content = String::from_utf8(kboard::read(&bytes).unwrap().content).unwrap();
    assert!(content.contains(&reference(PICTURE)), "the content names the asset: {content}");
    assert!(!holds(content.as_bytes(), PICTURE));

    let back = BoardDocument::open("Plan.kboard", &bytes).unwrap();
    let element = back.model().element(&kition_kit::kdm::ObjectId::from_string(&id)).unwrap();
    let image = element.image.as_ref().unwrap();
    assert_eq!(
        (image.hash.as_str(), image.mime.as_str(), image.size, image.name.as_deref()),
        (&sha256_hex(PICTURE)[..], "image/png", PICTURE.len() as u64, Some("chart.png"))
    );
    assert_eq!(back.inspect().unwrap()["assets"], json!([reference(PICTURE)]));
    assert_eq!(back.wanted_pictures(), vec![reference(PICTURE)], "an opened board holds no picture bytes");
}

#[test]
fn the_engine_draws_a_picture_with_the_bytes_it_is_given_and_saves_none() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    add_picture(&mut doc, PICTURE);
    let saved = doc.save(None).unwrap();
    doc.mark_saved();
    let svg = |doc: &mut BoardDocument| {
        let exported = doc.execute("file.export", json!({ "format": "svg" })).unwrap();
        exported["base64"].as_str().unwrap().to_owned()
    };
    let without = svg(&mut doc);
    assert!(
        doc.add_picture(&reference(PICTURE), OTHER).is_err_and(|error| error.starts_with("invalid-params")),
        "bytes that do not hash to the reference are refused"
    );
    assert!(doc.add_picture("pictures/chart.png", PICTURE).is_err(), "a path is no reference");
    let revision = doc.revision();
    assert!(doc.add_picture(&reference(PICTURE), PICTURE).unwrap());
    assert!(!doc.add_picture(&reference(PICTURE), PICTURE).unwrap(), "given once");
    assert_eq!(doc.revision(), revision, "not an edit");
    assert!(!doc.dirty());
    assert!(doc.wanted_pictures().is_empty());
    assert_ne!(svg(&mut doc), without, "the export draws the picture once the engine has its bytes");
    assert_eq!(doc.save(None).unwrap(), saved, "the bytes the engine holds are never saved");
}

#[test]
fn changes_between_kdm_states_carry_references_not_bytes() {
    let mut a = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    // A KDM state that follows `a` (the page's or a draft's): from its snapshot, on its line of changes.
    let mut b = BoardDocument::open_with_kdm_state("Plan.kboard", &[], &kition_kit::session::__snapshot(&a).unwrap(), &[]).unwrap();
    let since = b.version().encode();
    a.add_picture(&reference(PICTURE), PICTURE).unwrap();
    add_picture(&mut a, PICTURE);
    let changes = kition_kit::session::__export_changes(&a, &since).unwrap();
    assert!(!holds(&changes, PICTURE), "the changes hold no picture bytes");
    assert!(a.blobs_bundle().is_empty(), "the blob bundle of the SDK's contract is empty");
    KitSessionDocument::import_changes(&mut b, &changes).unwrap();
    assert_eq!(b.inspect().unwrap()["assets"], json!([reference(PICTURE)]));
    assert_eq!(b.wanted_pictures(), vec![reference(PICTURE)], "b reads the bytes from the host, by the reference");
    assert!(!b.add_blobs(&[]).unwrap());
    assert!(b.add_blobs(b"bytes").is_err(), "a board's changes carry no blobs");
    assert!(only_content(&b.save(None).unwrap()));
}

#[test]
fn a_board_opens_from_a_stored_kdm_state_without_blobs() {
    let mut a = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    add_picture(&mut a, PICTURE);
    let snapshot = kition_kit::session::__snapshot(&a).unwrap();
    let alone = BoardDocument::open_with_kdm_state("Plan.kboard", &[], &snapshot, &a.blobs_bundle()).unwrap();
    assert_eq!(alone.doc_id(), a.doc_id());
    assert_eq!(alone.assets(), vec![reference(PICTURE)]);
    // With the file too, edits only the file has are kept.
    let file = a.save(None).unwrap();
    let mut later = BoardDocument::open("Plan.kboard", &file).unwrap();
    later.execute("element.add", json!({ "elements": [{ "kind": "shape", "frame": { "x": 300, "y": 300, "width": 50, "height": 50 } }] })).unwrap();
    let newer_file = later.save(None).unwrap();
    let both = BoardDocument::open_with_kdm_state("Plan.kboard", &newer_file, &snapshot, &[]).unwrap();
    assert_eq!(both.doc_id(), a.doc_id());
    assert_eq!(both.model().element_count(), 2);
    assert_eq!(both.assets(), vec![reference(PICTURE)]);
    assert!(BoardDocument::open_with_kdm_state("Plan.kboard", &[], b"not a KDM state", &[]).is_err());
    assert!(BoardDocument::open_with_kdm_state("Plan.kboard", &[], &snapshot, b"bytes").is_err(), "a board takes no blob bundle");
}

#[test]
fn saves_write_the_content_the_document_holds_now() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    let shapes: Vec<_> = (0..40).map(|x| json!({ "kind": "shape", "frame": { "x": x * 30, "y": 400, "width": 20, "height": 20 } })).collect();
    doc.execute("element.add", json!({ "elements": shapes })).unwrap();
    let first = doc.save(None).unwrap();
    doc.mark_saved();
    assert_eq!(doc.save(None).unwrap(), first, "a save of the version the file holds writes the same bytes");
    let mut doc = BoardDocument::open("Plan.kboard", &first).unwrap();
    doc.execute("element.add", json!({ "elements": [{ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 50, "height": 50 } }] })).unwrap();
    let second = doc.save(None).unwrap();
    assert!(doc.dirty(), "save leaves the document dirty until mark_saved");
    doc.mark_saved();
    assert!(!doc.dirty());
    let parts = kboard::read(&second).unwrap();
    assert_ne!(parts.content, kboard::read(&first).unwrap().content);
    assert_eq!(doc.save(None).unwrap(), second, "an unchanged session saves the same bytes");
    assert_eq!(BoardDocument::open("Plan.kboard", &second).unwrap().model().element_count(), 41);
}

/// Pictures come and go and the file never holds their bytes: after one of two pictures is
/// deleted, the file names only the one left, and neither picture's bytes are in it.
#[test]
fn a_file_holds_no_picture_bytes_whatever_pictures_come_and_go() {
    let mut doc = BoardDocument::create("Plan.kboard", 1920, 1080).unwrap();
    doc.add_picture(&reference(PICTURE), PICTURE).unwrap();
    doc.add_picture(&reference(OTHER), OTHER).unwrap();
    add_picture(&mut doc, PICTURE);
    let gone = add_picture(&mut doc, OTHER);
    doc.execute("edit.delete", json!({ "ids": [gone] })).unwrap();
    let file = doc.save(None).unwrap();
    assert!(only_content(&file));
    assert!(!holds(&file, PICTURE) && !holds(&file, OTHER), "no picture's bytes are in the file");
    let content = String::from_utf8(kboard::read(&file).unwrap().content).unwrap();
    assert!(content.contains(&reference(PICTURE)) && !content.contains(&reference(OTHER)), "only the picture left is named: {content}");
    let back = BoardDocument::open("Plan.kboard", &file).unwrap();
    assert_eq!(back.inspect().unwrap()["assets"], json!([reference(PICTURE)]));
}
