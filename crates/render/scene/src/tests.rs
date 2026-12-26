#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_board_kdm::pictures::PictureCache;
use kition_board_kdm::{BoardModel, create_kdm_state};
use kition_kit::kdm::{ActorId, ObjectId, Origin};
use kition_kit::session::KitSession;
use serde_json::{Value, json};

use crate::fragment::{Lod, Options, Pictures, fragment};
use crate::raster::{Raster, area};
use crate::style::Colors;
use crate::{Revisions, raster};

/// A board driven through the engine's commands.
struct Board {
    session: KitSession<BoardModel>,
    /// The picture bytes the engine was given (as the editor hands them over from the host).
    blobs: PictureCache,
}

impl Board {
    fn new() -> Self {
        let kdm_state = create_kdm_state("Plan", None, ActorId::random(), &Origin::system("create")).unwrap();
        let blobs = PictureCache::default();
        let session = KitSession::from_kdm_state(kdm_state, Box::new(blobs.clone())).unwrap();
        Self { session, blobs }
    }

    fn run(&mut self, command: &str, params: Value) -> Value {
        let page = self.session.model().pages()[0].id.clone();
        self.session
            .execute(&Origin::person("person:test"), |model, tx| {
                let mut ctx = kition_board_model::Ctx { doc_id: "doc", active_page: Some(&page) };
                kition_board_model::run(model, tx, &mut ctx, command, &params)
            })
            .unwrap()
            .0
    }

    /// Creates one element and answers its id.
    fn create(&mut self, element: Value) -> String {
        let answer = self.run("element.add", json!({ "elements": [element] }));
        answer["ids"][0].as_str().unwrap().to_owned()
    }

    fn model(&self) -> &BoardModel {
        self.session.model()
    }

    fn fragment(&self, id: &str, lod: Lod, pictures: Pictures) -> crate::Fragment {
        let element = self.model().element(&ObjectId::from_string(id)).unwrap();
        fragment(self.model(), element, &Options { colors: Colors::Css, lod, pictures, blobs: &self.blobs })
    }

    fn svg(&self, id: &str) -> String {
        self.fragment(id, Lod::Full, Pictures::Reference).svg
    }
}

/// A 2 × 2 PNG, all red.
const RED_PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x02\x00\x00\x00\x02\x08\x02\x00\x00\x00\xfd\xd4\x9a\x73\x00\x00\x00\x12\x49\x44\x41\x54\x78\x9c\x63\xf8\xcf\xc0\xc0\xc0\xc0\xc0\xc0\xc0\x00\x00\x0d\x04\x01\xff\x67\xf2\xe2\xe1\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

#[test]
fn every_shape_kind_draws_its_outline_and_label() {
    let mut board = Board::new();
    for shape in kition_board_model::fields::SHAPE_KINDS {
        let id =
            board.create(json!({ "kind": "shape", "shapeKind": shape, "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "Plan" }));
        let piece = board.fragment(&id, Lod::Full, Pictures::Reference);
        assert!(piece.local, "{shape} is drawn in its local frame");
        assert!(piece.svg.contains("stroke=\"var(--kb-stroke-ink, #1e1e1e)\""), "{shape}: {}", piece.svg);
        let labelled = !matches!(*shape, "line" | "check");
        assert_eq!(piece.svg.contains("<tspan"), labelled, "{shape} label");
        assert!(piece.bounds.x0 <= 0.0 && piece.bounds.x1 >= 160.0, "{shape} bounds {:?}", piece.bounds);
    }
}

#[test]
fn labels_wrap_inside_the_shape_and_centre_each_line() {
    let mut board = Board::new();
    let id = board.create(
        json!({ "kind": "shape", "frame": { "x": 10, "y": 20, "width": 120, "height": 200 }, "text": "one two three four five six seven", "fontFamily": "mono" }),
    );
    let svg = board.svg(&id);
    let lines = svg.matches("<tspan").count();
    assert!(lines >= 3, "wrapped to the shape's width: {svg}");
    assert!(svg.contains("font-kerning:none;font-variant-ligatures:none"), "the browser draws the measured advances");
    assert!(svg.contains("font-family=\"monospace\""));
    // mono is 0.6 em: "one two" is 7 × 9.6 = 67.2 wide, centred in 120.
    assert!(svg.contains("x=\"26.4\""), "{svg}");
}

#[test]
fn styles_fill_dash_and_opacity() {
    let mut board = Board::new();
    let id = board.create(json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 }, "fillColor": { "preset": "purple" }, "fillStyle": "pattern", "dashStyle": "dashed", "opacity": 0.5, "strokeColor": { "rgb": "#336699" } }));
    let svg = board.svg(&id);
    assert!(svg.contains("<pattern id=\"kb-hatch-"), "{svg}");
    assert!(svg.contains("stroke-dasharray=\"8 5.5\""));
    assert!(svg.starts_with("<g opacity=\"0.5\">"));
    assert!(svg.contains("stroke=\"#336699\""));
    let semi = board.create(json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 }, "fillStyle": "semi" }));
    assert!(board.svg(&semi).contains("fill-opacity=\"0.48\""));
    let none = board.create(json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 }, "fillStyle": "none" }));
    assert!(board.svg(&none).contains("fill=\"none\""));
    let sticky = board.create(json!({ "kind": "shape", "shapeStyle": "sticky", "frame": { "x": 0, "y": 0, "width": 180, "height": 140 } }));
    assert!(board.svg(&sticky).contains("var(--kb-fill-yellow"));
}

#[test]
fn text_frames_cards_and_pictures() {
    let mut board = Board::new();
    let text = board.create(json!({ "kind": "text", "frame": { "x": 0, "y": 0 }, "text": "Hello\nworld" }));
    let svg = board.svg(&text);
    assert_eq!(svg.matches("<tspan").count(), 2);
    assert!(svg.contains("fill=\"transparent\""), "the whole text box takes clicks");

    let frame = board.create(json!({ "kind": "frame", "frame": { "x": 0, "y": 0, "width": 400, "height": 300 }, "text": "Sprint" }));
    let piece = board.fragment(&frame, Lod::Full, Pictures::Reference);
    assert!(piece.svg.contains(">Sprint</tspan>"));
    assert!(piece.bounds.y0 < -10.0, "the title sits above the frame: {:?}", piece.bounds);

    let card =
        board.run("card.add", json!({ "file": "notes/Plan.ktable", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 }, "text": "Budget" }));
    let card = card["id"].as_str().unwrap().to_owned();
    let piece = board.fragment(&card, Lod::Full, Pictures::Reference);
    assert!(piece.svg.contains(">Plan.ktable</tspan>") && piece.svg.contains(">notes/Plan.ktable</tspan>"), "{}", piece.svg);
    assert!(piece.svg.contains(">Budget</tspan>"), "the caption is drawn under the card");
    assert_eq!(piece.slot.map(|slot| (slot.x0, slot.y0)), Some((12.0, 56.0)), "a table card has a preview slot");
    let link = board.run("card.add", json!({ "url": "https://kition.ai/docs", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }));
    let link = board.svg(link["id"].as_str().unwrap());
    assert!(link.contains(">kition.ai</tspan>"), "{link}");

    // A picture names the host's asset: the editor's fragment holds the reference over the
    // placeholder, never bytes; what the engine draws itself inlines the bytes it was given, and
    // draws the placeholder without them.
    let hash = kition_kit::session::sha256_hex(RED_PNG);
    let image = json!({ "asset": format!("kition-asset:{hash}"), "mime": "image/png", "size": RED_PNG.len() });
    let picture = board.run("image.insert", json!({ "image": image, "frame": { "x": 0, "y": 0, "width": 40, "height": 40 }, "altText": "red" }));
    let picture = picture["id"].as_str().unwrap().to_owned();
    let reference = board.svg(&picture);
    assert!(
        reference.contains(&format!("data-asset=\"kition-asset:{hash}\"")) && reference.contains("data-placeholder") && !reference.contains("base64"),
        "{reference}"
    );
    let without = board.fragment(&picture, Lod::Full, Pictures::Inline).svg;
    assert!(!without.contains("<image") && without.contains("stroke-dasharray"), "the placeholder without the bytes: {without}");
    board.blobs.insert(&hash, RED_PNG).unwrap();
    let inline = board.fragment(&picture, Lod::Full, Pictures::Inline).svg;
    assert!(inline.contains("href=\"data:image/png;base64,iVBOR"), "{inline}");
}

#[test]
fn strokes_and_connectors_are_in_world_coordinates() {
    let mut board = Board::new();
    let stroke = board.run("stroke.add", json!({ "points": [[0, 0], [10, 0], [20, 10]] }));
    let piece = board.fragment(stroke["id"].as_str().unwrap(), Lod::Full, Pictures::Reference);
    assert!(!piece.local && piece.svg.contains("d=\"M 0 0 Q 10 0 15 5 L 20 10\""), "{}", piece.svg);

    let a = board.create(json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 } }));
    let b = board.create(json!({ "kind": "shape", "frame": { "x": 300, "y": 0, "width": 100, "height": 100 } }));
    let link = board.run(
        "connector.add",
        json!({ "start": { "element": a, "anchor": [1, 0.5] }, "end": { "element": b, "anchor": [0, 0.5] }, "text": "next", "style": { "startArrowhead": "dot" } }),
    );
    let link = link["id"].as_str().unwrap().to_owned();
    let piece = board.fragment(&link, Lod::Full, Pictures::Reference);
    assert!(!piece.local);
    assert!(piece.svg.contains("class=\"kb-hit\""));
    assert!(piece.svg.contains("<path d=\"M 300 50 L"), "the arrowhead's tip is on the target: {}", piece.svg);
    assert!(piece.svg.contains("<circle cx=\"100\" cy=\"50\""), "a dot at the start");
    assert!(piece.svg.contains(">next</tspan>"));
    assert!(piece.bounds.x0 <= 100.0 && piece.bounds.x1 >= 300.0);
}

#[test]
fn low_detail_draws_bars_instead_of_glyphs() {
    let mut board = Board::new();
    let id = board.create(json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 160, "height": 100 }, "text": "Plan" }));
    let low = board.fragment(&id, Lod::Low, Pictures::Reference).svg;
    assert!(!low.contains("<text") && low.contains("fill-opacity=\"0.35\""), "{low}");
}

/// The editor draws bars for letters too small on screen to read, so a fragment says how large its
/// largest letters are, and only one that draws some does.
#[test]
fn a_fragment_says_how_large_its_letters_are() {
    let mut board = Board::new();
    let frame = json!({ "x": 0, "y": 0, "width": 320, "height": 200 });
    let made = [
        (json!({ "kind": "shape", "frame": frame, "text": "Plan" }), Some(16.0)),
        (json!({ "kind": "shape", "frame": frame }), None),
        (json!({ "kind": "text", "frame": frame, "text": "Roadmap", "fontSize": 44 }), Some(44.0)),
        (json!({ "kind": "text", "frame": frame, "text": "# Roadmap\n\nFour streams", "textFormat": "markdown", "fontSize": 10 }), Some(20.0)),
        (json!({ "kind": "frame", "frame": frame, "text": "Sprint" }), Some(14.0)),
        (json!({ "kind": "stroke", "points": [[0, 0], [40, 20], [80, 0]] }), None),
    ];
    for (element, expected) in made {
        let id = board.create(element.clone());
        for lod in ["full", "low"] {
            let answer = Revisions::default().answer(board.model(), &json!({ "ids": [id], "lod": lod }), &board.blobs).unwrap();
            assert_eq!(answer["fragments"][0].get("letters").and_then(Value::as_f64), expected, "{element} ({lod})");
        }
    }
    let card = board.run("card.add", json!({ "file": "notes/Plan.ktable", "frame": frame }))["id"].as_str().unwrap().to_owned();
    assert_eq!(board.fragment(&card, Lod::Full, Pictures::Reference).letters, 15.0, "a card's heading");
}

#[test]
fn revisions_move_with_the_look_not_the_place() {
    let mut board = Board::new();
    let a = board.create(json!({ "kind": "shape", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 } }));
    let b = board.create(json!({ "kind": "shape", "frame": { "x": 300, "y": 0, "width": 100, "height": 100 } }));
    let link = board.run("connector.add", json!({ "start": { "element": a }, "end": { "element": b } }))["id"].as_str().unwrap().to_owned();
    let mut revisions = Revisions::default();
    let ask = |board: &Board, revisions: &mut Revisions, known: Value| {
        revisions.answer(board.model(), &json!({ "ids": [a, b, link, "nope"], "known": known }), &board.blobs).unwrap()
    };
    let first = ask(&board, &mut revisions, json!({}));
    assert_eq!(first["fragments"].as_array().unwrap().len(), 3);
    assert_eq!(first["missing"], json!(["nope"]));
    let rev = |answer: &Value, id: &str| answer["fragments"].as_array().unwrap().iter().find(|f| f["id"] == id).map(|f| f["rev"].as_u64().unwrap());
    let known = json!({ a.clone(): rev(&first, &a), b.clone(): rev(&first, &b), link.clone(): rev(&first, &link) });
    let again = ask(&board, &mut revisions, known.clone());
    assert_eq!(again["fragments"], json!([]), "nothing changed");
    assert_eq!(again["unchanged"].as_array().unwrap().len(), 3);

    board.run("element.move", json!({ "ids": [a], "delta": [0, 40] }));
    let moved = ask(&board, &mut revisions, known.clone());
    let changed: Vec<&str> = moved["fragments"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(changed, [link.as_str()], "moving a shape keeps its fragment; its connector's route changes");

    board.run("element.style", json!({ "ids": [b], "style": { "fillColor": { "preset": "green" } } }));
    let styled = ask(&board, &mut revisions, known);
    assert!(styled["fragments"].as_array().unwrap().iter().any(|f| f["id"] == b.as_str()));
    assert!(revisions.answer(board.model(), &json!({ "ids": vec!["x"; 501] }), &board.blobs).is_err());
    assert!(revisions.answer(board.model(), &json!({ "ids": [a], "lod": "tiny" }), &board.blobs).is_err());
    assert!(revisions.answer(board.model(), &json!({}), &board.blobs).is_err());
}

fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

#[test]
fn the_raster_draws_the_same_scene() {
    let mut board = Board::new();
    board.create(json!({ "kind": "shape", "frame": { "x": 100, "y": 100, "width": 200, "height": 100 }, "fillColor": { "preset": "purple" } }));
    board.create(
        json!({ "kind": "shape", "frame": { "x": 400, "y": 100, "width": 100, "height": 100, "rotation": 45 }, "fillColor": { "rgb": "#FF0000" } }),
    );
    let page = board.model().pages()[0].clone();
    let frame = area(board.model(), Some(&page));
    assert_eq!((frame.x, frame.y, frame.unit, frame.width, frame.height), (60.0, 39.0, 1.0, 1920, 1080));
    let raster = Raster::build(board.model(), Some(&page), &board.blobs).unwrap();
    let full = raster.render(0.0, 0.0, 1.0, frame.width, frame.height).unwrap();
    assert_eq!(full.len(), 1920 * 1080 * 4);
    assert_eq!(pixel(&full, 1920, 140, 90), [0xec, 0xe9, 0xfb, 255], "the purple fill inside the first shape");
    assert_eq!(pixel(&full, 1920, 5, 5), [255, 255, 255, 255], "paper outside");
    assert_eq!(pixel(&full, 1920, 390, 90), [255, 0, 0, 255], "the rotated square's centre");
    assert_eq!(pixel(&full, 1920, 343, 43), [255, 255, 255, 255], "its unrotated corner is empty");
    // render_area at 1/2 is the box mean of the 1:1 pixels.
    let half = raster.render_area(0, 0, 400, 200, 200, 100).unwrap();
    for (x, y) in [(70, 45), (40, 20), (0, 0), (199, 99)] {
        for channel in 0..4 {
            let mut sum = 0u32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                sum += u32::from(pixel(&full, 1920, x * 2 + dx, y * 2 + dy)[channel]);
            }
            let mean = ((f64::from(sum) / 4.0).round()) as u8;
            let got = pixel(&half, 200, x, y)[channel];
            assert!(got.abs_diff(mean) <= 1, "({x}, {y}) channel {channel}: {got} vs {mean}");
        }
    }
    let small = raster.render(0.0, 0.0, 0.1, 192, 108).unwrap();
    assert_eq!(small.len(), 192 * 108 * 4);
}

#[test]
fn the_frame_follows_the_content_and_scales_huge_boards() {
    let mut board = Board::new();
    let page = board.model().pages()[0].clone();
    assert_eq!(area(board.model(), Some(&page)).width, 1920, "an empty page is one view");
    board.create(json!({ "kind": "shape", "frame": { "x": -5000, "y": 0, "width": 100, "height": 100 } }));
    board.create(json!({ "kind": "shape", "frame": { "x": 20000, "y": 0, "width": 100, "height": 100 } }));
    let page = board.model().pages()[0].clone();
    let frame = area(board.model(), Some(&page));
    assert_eq!(frame.x, -5040.0);
    assert_eq!(frame.unit, 4.0, "25,180 units over 8,192 pixels");
    assert!(frame.width <= kition_kit::MAX_RENDER_SIDE);
    let svg = raster::page_svg(board.model(), &page, &frame, &board.blobs);
    assert!(svg.contains("viewBox=\"-5040 -40"), "{}", &svg[..200]);
}

/// WCAG contrast of two `#rrggbb` colours.
fn hex_contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex: &str| {
        let channel = |at: usize| {
            let c = f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn card_badges_read_in_both_schemes() {
    let mut board = Board::new();
    let card = |board: &mut Board, params: Value| board.run("card.add", params)["id"].as_str().unwrap().to_owned();
    let cards = [
        ("purple", card(&mut board, json!({ "file": "plans/Roadmap.md", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))),
        ("green", card(&mut board, json!({ "file": "data/Budget.ktable", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))),
        ("orange", card(&mut board, json!({ "file": "Other.kboard", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))),
        ("blue", card(&mut board, json!({ "url": "https://kition.ai", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))),
        ("gray", card(&mut board, json!({ "file": "docs/Spec.pdf", "frame": { "x": 0, "y": 0, "width": 320, "height": 200 } }))),
    ];
    for (token, id) in cards {
        let element = board.model().element(&ObjectId::from_string(&id)).unwrap();
        for (colors, palette, glyph) in
            [(Colors::Literal, crate::style::PALETTE, "#ffffff"), (Colors::Dark, crate::style::DARK_PALETTE, crate::style::DARK_PAPER)]
        {
            let svg = fragment(board.model(), element, &Options { colors, lod: Lod::Full, pictures: Pictures::Reference, blobs: &board.blobs }).svg;
            let badge = palette.iter().find(|(name, _, _)| *name == token).unwrap().1;
            assert!(svg.contains(&format!(r#"rx="5" fill="{badge}""#)), "{token} badge in {colors:?}: {svg}");
            // The glyph is the paper's colour: white on the light badge, the dark paper on the dark
            // scheme's lightened one, and it reads there (3:1, a graphic).
            assert!(svg.contains(&format!(r#"fill="none" stroke="{glyph}" stroke-width="1.5""#)), "{token} glyph in {colors:?}: {svg}");
            if colors == Colors::Dark {
                let ratio = hex_contrast(glyph, badge);
                assert!(ratio >= 3.0, "the {token} badge's glyph in the dark scheme: {ratio:.2}");
            }
        }
        // The editor's fragment writes the paper's property, light by default.
        assert!(board.svg(&id).contains(r#"stroke="var(--kb-paper, #ffffff)" stroke-width="1.5""#), "{}", board.svg(&id));
    }
}

/// The `fill` of a fragment's label (`<text … fill="…"`).
fn label_fill(svg: &str) -> String {
    let at = svg.find("<text ").unwrap();
    let rest = &svg[at..];
    let start = rest.find(r#" fill=""#).unwrap() + 7;
    rest[start..start + rest[start..].find('"').unwrap()].to_owned()
}

/// A sticky note's text is chosen for contrast against the sticky's own fill, not the scheme: a
/// pastel sticky in a file's own `#rrggbb` (never restyled) reads dark in the dark scheme too, a
/// deep one reads light in the light scheme, and token fills, which the scheme restyles with the
/// text, keep the ink as they were.
#[test]
fn sticky_text_reads_on_the_stickys_own_fill_in_both_schemes() {
    let mut board = Board::new();
    let pastels = ["#fff9b1", "#fde4e4", "#e5f0fb", "#e6f4ea", "#ffffff"];
    let deep = ["#1e1e1e", "#5645d4", "#2f2f6f"];
    for fill in pastels.into_iter().chain(deep) {
        let id = board
            .create(json!({ "kind": "shape", "shapeStyle": "sticky", "frame": { "x": 0, "y": 0, "width": 200, "height": 200 }, "text": "Read me", "fillColor": { "rgb": fill } }));
        let element = board.model().element(&ObjectId::from_string(&id)).unwrap();
        for colors in [Colors::Css, Colors::Literal, Colors::Dark] {
            let svg = fragment(board.model(), element, &Options { colors, lod: Lod::Full, pictures: Pictures::Reference, blobs: &board.blobs }).svg;
            let text = label_fill(&svg);
            // A literal colour: the editor's stylesheet must not restyle it away from the fill.
            assert!(text.starts_with('#') && text.len() == 7, "{fill} in {colors:?}: {text}");
            let ratio = hex_contrast(&text, fill);
            assert!(ratio >= 4.5, "text {text} on the sticky's {fill} in {colors:?}: {ratio:.2}");
            // The ink of one scheme or the other, never a colour of its own.
            assert!([crate::style::PALETTE[0].1, crate::style::DARK_PALETTE[0].1].contains(&text.as_str()), "{text}");
            // The outline stays the ink the scheme gives it.
            if colors == Colors::Css {
                assert!(svg.contains(r#"stroke="var(--kb-stroke-ink, #1e1e1e)""#), "{svg}");
            }
        }
    }
    // A light sticky is drawn as before in the light scheme and its exports.
    let light = board.create(
        json!({ "kind": "shape", "shapeStyle": "sticky", "frame": { "x": 0, "y": 0, "width": 200, "height": 200 }, "text": "Read me", "fillColor": { "rgb": "#FFF9B1" } }),
    );
    let element = board.model().element(&ObjectId::from_string(&light)).unwrap();
    let svg =
        fragment(board.model(), element, &Options { colors: Colors::Literal, lod: Lod::Full, pictures: Pictures::Reference, blobs: &board.blobs })
            .svg;
    assert_eq!(label_fill(&svg), "#1e1e1e");
    // Token fills: the scheme restyles the fill and the text together; the text stays the ink token.
    let token =
        board.create(json!({ "kind": "shape", "shapeStyle": "sticky", "frame": { "x": 0, "y": 0, "width": 200, "height": 200 }, "text": "Read me" }));
    assert_eq!(label_fill(&board.svg(&token)), "var(--kb-stroke-ink, #1e1e1e)");
    // A text colour of the file's own is the file's, whatever the fill.
    let own = board.create(json!({ "kind": "shape", "shapeStyle": "sticky", "frame": { "x": 0, "y": 0, "width": 200, "height": 200 }, "text": "Read me", "fillColor": { "rgb": "#FFF9B1" }, "strokeColor": { "rgb": "#336699" } }));
    assert_eq!(label_fill(&board.svg(&own)), "#336699");
}
