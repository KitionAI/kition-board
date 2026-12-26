//! One element as an SVG fragment (design note 4.2): boxed kinds in their local frame (origin at
//! `position`, unrotated, the editor places them), strokes and connectors in world coordinates.
//!
//! Text is laid out by the engine with real font metrics (one `tspan` per line with explicit `x` and
//! `y`), arrowheads are paths (a fragment needs no page `<defs>`), line weights are in board units (no
//! `non-scaling-stroke`, so the editor, the raster and exports draw the same widths).

use kition_board_kdm::{BoardModel, Element, Kind, Point, Rect};
use kition_board_text::{Family, LABEL_SIZE, Line, REGULAR, RichLine, SEMIBOLD, Style, TEXT_SIZE, layout, layout_rich, width};
use kition_kit::session::BlobSource;
use serde_json::Value;

use crate::route::{self, Path};
use crate::shapes;
use crate::style::{self, Colors, Look, MUTED, PAPER, Role, SURFACE};
use crate::svg::{base64, esc, id_part, num, place, place_rich, rich_text_block, text_block};

/// Level of detail (design note 4.2): `Low` draws text as bars, for letters too small on screen to
/// read ([`Fragment::letters`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lod {
    Full,
    Low,
}

/// How pictures are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictures {
    /// `<image data-asset="kition-asset:<hash>">` without bytes, over the missing-picture
    /// placeholder (`<g data-placeholder>`): the editor sets `href` from the host's asset store and
    /// hides the placeholder once the picture shows.
    Reference,
    /// The bytes inline as a `data:` URL (the raster, exports), from the bytes the engine was
    /// given; without them, the placeholder.
    Inline,
}

/// What a fragment is drawn with.
pub struct Options<'a> {
    pub colors: Colors,
    pub lod: Lod,
    pub pictures: Pictures,
    /// The picture bytes the engine holds, by hash (`kition_board_kdm::pictures::PictureCache`).
    pub blobs: &'a dyn BlobSource,
}

/// One element's fragment.
#[derive(Clone, Debug, PartialEq)]
pub struct Fragment {
    pub svg: String,
    /// The box the fragment covers: in the local frame (unrotated) when `local`, so moving or
    /// rotating the element leaves the fragment as it is; in world coordinates otherwise.
    pub bounds: Rect,
    /// `true`: the SVG is in the element's local frame; `false`: world coordinates.
    pub local: bool,
    /// Where the editor puts a host preview (table and board cards), in the local frame.
    pub slot: Option<Rect>,
    /// The element's box size for local fragments (a `text` element is measured here, so the
    /// editor needs this to select and bind it).
    pub size: Option<(f64, f64)>,
    /// Where the element's text is laid out (a shape that takes a label, a text, a frame's title, a
    /// card's caption in the local frame; a connector's label in world coordinates), so the
    /// editor's text box sits exactly where the lines are drawn and wraps where they wrap.
    pub text: Option<TextFrame>,
    /// The size of the largest letters drawn, in board units (a Markdown heading's, a card's
    /// heading's); 0 when it draws none. The editor asks for bars instead ([`Lod::Low`]) when these
    /// letters are too small on screen to read.
    pub letters: f64,
}

/// How and where an element's text is laid out, in the fragment's local frame.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFrame {
    /// The lines wrap at `x1 - x0` when `wrap` (left-aligned lines start at `x0`, right-aligned
    /// ones end at `x1`, centred ones are centred between them). They are placed from `y0`, or
    /// centred between `y0` and `y1` when `middle`.
    pub area: Rect,
    pub style: Style,
    /// `left`, `center` or `right`.
    pub align: String,
    pub middle: bool,
    /// Whether the lines wrap at the area's width (else one line per paragraph).
    pub wrap: bool,
    /// The text's colour, as the SVG paints it.
    pub color: String,
}

impl TextFrame {
    /// As the editor reads it: `{ area, size, weight, family, lineHeight, align, valign, wrap, color }`,
    /// `family` the CSS `font-family` list text typed there is drawn with.
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "area": [self.area.x0, self.area.y0, self.area.x1, self.area.y1],
            "size": self.style.size,
            "weight": self.style.weight,
            "family": kition_board_text::css_family_to_type(self.style.family),
            "lineHeight": self.style.line_height(),
            "align": self.align,
            "valign": if self.middle { "middle" } else { "top" },
            "wrap": self.wrap,
            "color": self.color,
        })
    }
}

/// `align` as the layout reads it: `left`, `right`, anything else `center`, `fallback` when unset.
fn align_of(element: &Element, fallback: &str) -> String {
    match text_of(element, "align").unwrap_or(fallback) {
        "left" => "left".to_owned(),
        "right" => "right".to_owned(),
        _ => "center".to_owned(),
    }
}

fn text_of<'a>(element: &'a Element, field: &str) -> Option<&'a str> {
    element.register(field).and_then(Value::as_str)
}

fn number_of(element: &Element, field: &str) -> Option<f64> {
    element.register(field).and_then(Value::as_f64).filter(|v| v.is_finite())
}

/// The font of an element's text, `size` when it sets none.
pub fn font(element: &Element, size: f64, weight: u16) -> Style {
    Style::new(number_of(element, "fontSize").unwrap_or(size), weight, Family::parse(text_of(element, "fontFamily")))
}

/// The weight of a shape's label: semibold for mind-map and flow nodes, as v1.
pub fn label_weight(element: &Element) -> u16 {
    match text_of(element, "shapeStyle") {
        Some("mindNode" | "flowNode") => SEMIBOLD,
        _ => 500,
    }
}

/// The label padding of a box `w` wide.
pub fn label_pad(w: f64) -> f64 {
    12.0_f64.min(w / 6.0).max(2.0)
}

/// The lines of a shape's label, wrapped inside its padding in a label box `w` wide
/// ([`shapes::label_box`]).
pub fn shape_label(element: &Element, w: f64) -> (Style, Vec<Line>) {
    let style = font(element, LABEL_SIZE, label_weight(element));
    let max = (w - 2.0 * label_pad(w)).max(style.size);
    (style, layout(&element.text, style, Some(max)))
}

/// The lines of a `text` element: wrapped to its stored width, unwrapped when it sizes itself.
pub fn text_lines(element: &Element) -> (Style, Vec<Line>) {
    let style = font(element, TEXT_SIZE, REGULAR);
    let max = element.size.map(|size| size.w);
    (style, layout(&element.text, style, max))
}

/// The font of a frame's title.
fn title_style(element: &Element) -> Style {
    font(element, 14.0, 500)
}

/// The line drawn over a frame `w` wide: its title's first paragraph, cut to the frame's width.
fn frame_title(element: &Element, w: f64) -> Line {
    let style = title_style(element);
    ellipsized(element.text.lines().next().unwrap_or_default(), style, w.max(style.size))
}

/// The size of the largest letters in `text` set plainly in `style`; 0 when it has none.
fn plain_letters(text: &str, style: Style) -> f64 {
    if text.trim().is_empty() { 0.0 } else { style.size }
}

/// The size of the largest letters in styled lines; 0 when they have none.
fn rich_letters(lines: &[RichLine]) -> f64 {
    lines.iter().flat_map(|line| &line.pieces).filter(|piece| !piece.text.trim().is_empty()).map(|piece| piece.style.size).fold(0.0, f64::max)
}

/// The box styled lines placed at `placed` cover (italic overhang included).
fn rich_bounds(lines: &[RichLine], placed: &[(f64, f64)]) -> Rect {
    let mut bounds: Option<Rect> = None;
    for (line, (x, baseline)) in lines.iter().zip(placed) {
        let top = baseline - line.baseline;
        let rect = Rect::new(*x, top, x + line.width + 0.25 * line.height, top + line.height);
        bounds = Some(bounds.map_or(rect, |bounds| bounds.union(rect)));
    }
    bounds.unwrap_or_default()
}

/// `text` cut to `max` wide with an ellipsis.
fn ellipsized(text: &str, style: Style, max: f64) -> Line {
    let full = width(text, style);
    if full <= max {
        return Line { text: text.to_owned(), width: full };
    }
    let mut kept = String::new();
    for ch in text.chars() {
        let next = format!("{kept}{ch}…");
        if width(&next, style) > max {
            break;
        }
        kept.push(ch);
    }
    let text = format!("{}…", kept.trim_end());
    let width = width(&text, style);
    Line { text, width }
}

fn paint_attrs(look: &Look, fill: Option<&str>, fill_opacity: f64) -> String {
    let mut out = format!(r#"fill="{}""#, fill.unwrap_or("none"));
    if fill.is_some() && fill_opacity < 1.0 {
        out.push_str(&format!(r#" fill-opacity="{}""#, num(fill_opacity)));
    }
    out.push_str(&stroke_attrs(look));
    out
}

fn stroke_attrs(look: &Look) -> String {
    let mut out = format!(r#" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#, look.stroke, num(look.width));
    if let Some(dash) = &look.dash {
        out.push_str(&format!(r#" stroke-dasharray="{dash}""#));
    }
    out
}

/// A hatch pattern for `fillStyle: pattern`, named after the element so fragments do not clash.
fn hatch(out: &mut String, element: &Element, fill: &str, stroke: &str) -> String {
    let id = format!("kb-hatch-{}", id_part(element.id.as_str()));
    out.push_str(&format!(
        r#"<defs><pattern id="{id}" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="8" height="8" fill="{fill}"/><line x1="0" y1="0" x2="0" y2="8" stroke="{stroke}" stroke-width="1.5" stroke-opacity="0.4"/></pattern></defs>"#
    ));
    format!("url(#{id})")
}

fn wrap_opacity(svg: String, opacity: f64) -> String {
    if opacity < 1.0 { format!(r#"<g opacity="{}">{svg}</g>"#, num(opacity)) } else { svg }
}

/// The fragment of `element` on `model`'s board.
pub fn fragment(model: &BoardModel, element: &Element, options: &Options<'_>) -> Fragment {
    match element.kind {
        Kind::Shape | Kind::Text | Kind::Image | Kind::Card | Kind::Frame => boxed(model, element, options),
        Kind::Stroke => stroke(element, options),
        Kind::Connector => connector(model, element, options),
        Kind::Group => Fragment {
            svg: String::new(),
            bounds: model.bounds(element).unwrap_or_default(),
            local: false,
            slot: None,
            size: None,
            text: None,
            letters: 0.0,
        },
    }
}

fn boxed(model: &BoardModel, element: &Element, options: &Options<'_>) -> Fragment {
    let Some(rect) = model.rect(element) else {
        return Fragment { svg: String::new(), bounds: Rect::default(), local: true, slot: None, size: None, text: None, letters: 0.0 };
    };
    let (w, h) = (rect.width(), rect.height());
    let look = style::look(element, options.colors);
    let low = options.lod == Lod::Low;
    let mut out = String::new();
    let mut local = Rect::new(0.0, 0.0, w, h);
    let mut slot = None;
    let mut text = None;
    let mut letters = 0.0;
    match element.kind {
        Kind::Shape => {
            let shape = text_of(element, "shapeKind").unwrap_or("rectangle");
            let fill = if shapes::supports_fill(shape) {
                match (look.fill.as_deref(), look.fill_style.as_str()) {
                    (Some(fill), "pattern") => Some(hatch(&mut out, element, fill, &look.stroke)),
                    (fill, _) => fill.map(str::to_owned),
                }
            } else {
                None
            };
            let fill_opacity = if look.fill_style == "semi" { 0.48 } else { 1.0 };
            let paint = paint_attrs(&look, fill.as_deref(), fill_opacity);
            let inner = format!(r#"fill="none"{}"#, stroke_attrs(&look));
            let sticky = text_of(element, "shapeStyle") == Some("sticky");
            shapes::outline(&mut out, shape, w, h, &shapes::Paint { body: &paint, inner: &inner, corner: number_of(element, "roundness"), sticky });
            if text_of(element, "shapeStyle") == Some("mindNode") && text_of(element, "mindMapDirection").is_some() {
                root_marker(&mut out, h, &look.stroke);
            }
            // The label is laid out in the part of the box its outline leaves free, centred there.
            let area = shapes::label_box(shape, w, h);
            let (lw, lh) = (area.width(), area.height());
            if shapes::supports_label(shape) {
                let style = font(element, LABEL_SIZE, label_weight(element));
                let pad = label_pad(lw);
                let x0 = area.x0 + pad;
                text = Some(TextFrame {
                    area: Rect::new(x0, area.y0, x0 + (lw - 2.0 * pad).max(style.size), area.y1),
                    style,
                    align: align_of(element, "center"),
                    middle: true,
                    wrap: true,
                    color: look.text.clone(),
                });
            }
            if shapes::supports_label(shape)
                && !element.text.is_empty()
                && let Some(paragraphs) = element.styled_text()
            {
                let style = font(element, LABEL_SIZE, label_weight(element));
                let lines = layout_rich(&paragraphs, style, Some((lw - 2.0 * label_pad(lw)).max(style.size)));
                let top = area.y0 + (lh - lines.iter().map(|line| line.height).sum::<f64>()) / 2.0;
                let placed: Vec<(f64, f64)> = place_rich(&lines, lw, label_pad(lw), top, text_of(element, "align").unwrap_or("center"))
                    .into_iter()
                    .map(|(x, baseline)| (area.x0 + x, baseline))
                    .collect();
                local = local.union(rich_bounds(&lines, &placed));
                letters = rich_letters(&lines);
                rich_text_block(&mut out, &lines, &placed, &look.text, low);
            } else if shapes::supports_label(shape) && !element.text.is_empty() {
                let (style, lines) = shape_label(element, lw);
                let top = area.y0 + (lh - lines.len() as f64 * style.line_height()) / 2.0;
                let mut placed = place(&lines, style, lw, label_pad(lw), top, text_of(element, "align").unwrap_or("center"));
                for placed in &mut placed {
                    placed.x += area.x0;
                }
                for placed in &placed {
                    local = local.union(Rect::new(
                        placed.x,
                        placed.baseline - style.size,
                        placed.x + placed.line.width,
                        placed.baseline + 0.3 * style.size,
                    ));
                }
                letters = plain_letters(&element.text, style);
                text_block(&mut out, &placed, style, &look.text, low);
            }
        }
        Kind::Text => {
            text = Some(TextFrame {
                area: Rect::new(0.0, 0.0, w, h),
                style: font(element, TEXT_SIZE, REGULAR),
                align: align_of(element, "left"),
                middle: false,
                wrap: element.size.is_some(),
                color: look.stroke.clone(),
            });
            // The whole box takes clicks, not only the glyphs.
            out.push_str(&format!(r#"<rect width="{}" height="{}" fill="transparent"/>"#, num(w), num(h)));
            if let Some(paragraphs) = element.styled_text() {
                let lines = layout_rich(&paragraphs, font(element, TEXT_SIZE, REGULAR), element.size.map(|size| size.w));
                let placed = place_rich(&lines, w, 0.0, 0.0, text_of(element, "align").unwrap_or("left"));
                local = local.union(rich_bounds(&lines, &placed));
                letters = rich_letters(&lines);
                rich_text_block(&mut out, &lines, &placed, &look.stroke, low);
            } else {
                let (style, lines) = text_lines(element);
                let placed = place(&lines, style, w, 0.0, 0.0, text_of(element, "align").unwrap_or("left"));
                letters = plain_letters(&element.text, style);
                text_block(&mut out, &placed, style, &look.stroke, low);
            }
        }
        Kind::Image => image(&mut out, element, w, h, &look, options),
        Kind::Card => {
            slot = card(&mut out, element, w, h, &look, options);
            let style = font(element, 13.0, REGULAR);
            letters = plain_letters(&element.text, style).max(CARD_HEADING);
            text = Some(TextFrame {
                area: Rect::new(0.0, h + 6.0, w.max(style.size), h + 6.0 + style.line_height()),
                style,
                align: "center".to_owned(),
                middle: false,
                wrap: true,
                color: style::named(MUTED, options.colors),
            });
            if !element.text.is_empty() {
                let lines = layout(&element.text, style, Some(w.max(style.size)));
                let placed = place(&lines, style, w, 0.0, h + 6.0, "center");
                local = local.union(Rect::new(0.0, h, w, h + 6.0 + lines.len() as f64 * style.line_height()));
                text_block(&mut out, &placed, style, &style::named(MUTED, options.colors), low);
            }
        }
        Kind::Frame => {
            let paint = paint_attrs(&look, look.fill.as_deref(), 1.0);
            out.push_str(&format!(r#"<rect width="{}" height="{}" rx="6" {paint}/>"#, num(w), num(h)));
            let style = title_style(element);
            text = Some(TextFrame {
                area: Rect::new(0.0, -style.line_height() - 4.0, w.max(style.size), -4.0),
                style,
                align: "left".to_owned(),
                middle: false,
                wrap: false,
                color: style::named(MUTED, options.colors),
            });
            if !element.text.is_empty() {
                let top = -style.line_height() - 4.0;
                let lines = [frame_title(element, w)];
                let placed = place(&lines, style, w, 0.0, top, "left");
                local = local.union(Rect::new(0.0, top, w, 0.0));
                letters = plain_letters(&element.text, style);
                text_block(&mut out, &placed, style, &style::named(MUTED, options.colors), low);
            }
        }
        Kind::Stroke | Kind::Connector | Kind::Group => {}
    }
    let pad = look.width / 2.0;
    let local = Rect::new(local.x0 - pad, local.y0 - pad, local.x1 + pad, local.y1 + pad);
    Fragment { svg: wrap_opacity(out, look.opacity), bounds: local, local: true, slot, size: Some((w, h)), text, letters }
}

/// The mind-map root marker (v1 `MindMapRootMarker`).
fn root_marker(out: &mut String, h: f64, color: &str) {
    let (x, y) = (17.0, h / 2.0);
    out.push_str(&format!(
        r#"<path d="M {} {} H {} M {} {} V {} M {} {} H {} M {} {} H {}" fill="none" stroke="{color}" stroke-width="1.5" stroke-linecap="round"/>"#,
        num(x - 4.0),
        num(y),
        num(x + 1.0),
        num(x + 1.0),
        num(y - 5.0),
        num(y + 5.0),
        num(x + 1.0),
        num(y - 5.0),
        num(x + 5.0),
        num(x + 1.0),
        num(y + 5.0),
        num(x + 5.0),
    ));
    for (cx, cy) in [(x - 5.0, y), (x + 6.0, y - 5.0), (x + 6.0, y + 5.0)] {
        out.push_str(&format!(r#"<circle cx="{}" cy="{}" r="2" fill="{color}"/>"#, num(cx), num(cy)));
    }
}

/// The type the bytes of a picture are of, which their first bytes tell; else the one it is stored
/// with. Two pictures can name the same bytes, one of them with another type.
pub(crate) fn picture_type<'a>(stored: &'a str, bytes: &[u8]) -> &'a str {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => stored,
    }
}

/// A picture: the asset it names, or a placeholder where it cannot show. In [`Pictures::Reference`]
/// the placeholder is drawn under a reference the editor resolves through the host; in
/// [`Pictures::Inline`] the bytes the engine holds, else the placeholder (a picture whose `image`
/// names no asset, or whose bytes the engine was not given: headless, nothing gives it them).
fn image(out: &mut String, element: &Element, w: f64, h: f64, look: &Look, options: &Options<'_>) {
    let surface = style::named(SURFACE, options.colors);
    let alt = text_of(element, "altText").unwrap_or_default();
    let picture = |source: String| {
        format!(
            r#"<image {source} width="{}" height="{}" preserveAspectRatio="xMidYMid meet" role="img" aria-label="{}"/>"#,
            num(w),
            num(h),
            esc(alt)
        )
    };
    let inline = element.image.as_ref().and_then(|image| options.blobs.get(&image.hash).map(|bytes| (image, bytes)));
    match (options.pictures, element.image.as_ref(), inline) {
        (Pictures::Reference, Some(image), _) => {
            out.push_str(r#"<g data-placeholder="">"#);
            placeholder(out, w, h, &surface, options);
            out.push_str("</g>");
            out.push_str(&picture(format!(r#"data-asset="{}""#, esc(&image.reference()))));
        }
        (Pictures::Inline, _, Some((image, bytes))) => {
            out.push_str(&format!(r#"<rect width="{}" height="{}" rx="8" fill="{surface}"/>"#, num(w), num(h)));
            out.push_str(&picture(format!(r#"href="data:{};base64,{}""#, esc(picture_type(&image.mime, &bytes)), base64(&bytes))));
        }
        _ => placeholder(out, w, h, &surface, options),
    }
    let _ = look;
}

/// The missing-picture placeholder: a dashed box with a small mountain and sun in the middle.
fn placeholder(out: &mut String, w: f64, h: f64, surface: &str, options: &Options<'_>) {
    let muted = style::named(MUTED, options.colors);
    out.push_str(&format!(
        r#"<rect width="{}" height="{}" rx="8" fill="{surface}" stroke="{muted}" stroke-width="1.5" stroke-dasharray="6 4"/>"#,
        num(w),
        num(h)
    ));
    let s = (w.min(h) * 0.3).clamp(8.0, 64.0);
    let (x, y) = ((w - s) / 2.0, (h - s) / 2.0);
    out.push_str(&format!(
        r#"<path d="M {} {} L {} {} L {} {} L {} {} L {} {} Z" fill="{muted}" fill-opacity="0.5"/><circle cx="{}" cy="{}" r="{}" fill="{muted}" fill-opacity="0.5"/>"#,
        num(x),
        num(y + s),
        num(x + s * 0.35),
        num(y + s * 0.45),
        num(x + s * 0.55),
        num(y + s * 0.7),
        num(x + s * 0.75),
        num(y + s * 0.5),
        num(x + s),
        num(y + s),
        num(x + s * 0.75),
        num(y + s * 0.2),
        num(s * 0.12),
    ));
}

/// The size of a card's heading.
const CARD_HEADING: f64 = 15.0;

/// What a card says besides its caption: its heading (its title, else the target's name or the link's
/// host) and the line under it (the target's path or the link's address).
fn card_words(element: &Element) -> (String, String) {
    let value = element.card.as_ref();
    let path = value.and_then(|card| card.get("target")).and_then(|target| target.get("path")).and_then(Value::as_str).unwrap_or_default();
    let url = value.and_then(|card| card.get("url")).and_then(Value::as_str).unwrap_or_default();
    let title = value.and_then(|card| card.get("title")).and_then(Value::as_str).filter(|title| !title.is_empty());
    if value.and_then(|card| card.get("kind")).and_then(Value::as_str) == Some("link") {
        let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
        (title.unwrap_or(host).to_owned(), url.to_owned())
    } else {
        let name = path.rsplit('/').next().unwrap_or(path);
        (title.unwrap_or(name).to_owned(), path.to_owned())
    }
}

/// The style of a card's heading and of the line under it.
fn card_styles() -> (Style, Style) {
    (Style::new(CARD_HEADING, SEMIBOLD, Family::Sans), Style::new(12.0, REGULAR, Family::Sans))
}

/// The two lines a card `w` by `h` draws in its box ([`card_words`]), each cut to its width; the second
/// only where there is one and the card is tall enough for it.
fn card_lines(element: &Element, w: f64, h: f64) -> (Line, Option<Line>) {
    let (heading, detail) = card_words(element);
    let (heading_style, detail_style) = card_styles();
    let max = (w - 52.0).max(8.0);
    let detail = (!detail.is_empty() && h >= 56.0).then(|| ellipsized(&detail, detail_style, max));
    (ellipsized(&heading, heading_style, max), detail)
}

/// The characters `element` draws that no font of the kit has ([`kition_board_text::missing_characters`]):
/// an empty box each in a picture or an export. What is cut off (the rest of a frame's title or of a card's
/// lines) is not drawn, so it is not among them.
pub fn missing_characters(model: &BoardModel, element: &Element) -> Vec<char> {
    let rect = model.rect(element).unwrap_or_default();
    let family = Family::parse(text_of(element, "fontFamily"));
    let words = match element.kind {
        Kind::Shape if !shapes::supports_label(text_of(element, "shapeKind").unwrap_or("rectangle")) => return Vec::new(),
        Kind::Shape | Kind::Text => match element.styled_text() {
            Some(paragraphs) => {
                paragraphs.into_iter().flatten().map(|run| (run.text, if run.mono { Family::Mono } else { family })).collect::<Vec<_>>()
            }
            None => vec![(element.text.clone(), family)],
        },
        Kind::Frame => vec![(frame_title(element, rect.width()).text, family)],
        Kind::Card => {
            let (heading, detail) = card_lines(element, rect.width(), rect.height());
            vec![([heading.text, detail.map(|line| line.text).unwrap_or_default(), element.text.clone()].concat(), family)]
        }
        Kind::Connector => vec![(element.text.clone(), family)],
        Kind::Image | Kind::Stroke | Kind::Group => return Vec::new(),
    };
    let mut missing = Vec::new();
    for (text, family) in &words {
        for ch in kition_board_text::missing_characters(text, *family) {
            if !missing.contains(&ch) {
                missing.push(ch);
            }
        }
    }
    missing
}

/// A card: its kind's badge, the target's name and path (or the link's title and address), and
/// for table and board cards the slot the editor fills with the host's preview (design note 3).
/// Answers the slot.
fn card(out: &mut String, element: &Element, w: f64, h: f64, look: &Look, options: &Options<'_>) -> Option<Rect> {
    let kind = element.card.as_ref().and_then(|card| card.get("kind")).and_then(Value::as_str).unwrap_or("file");
    let low = options.lod == Lod::Low;
    let paint = paint_attrs(look, look.fill.as_deref(), 1.0);
    out.push_str(&format!(r#"<rect width="{}" height="{}" rx="12" {paint}/>"#, num(w), num(h)));
    let accent = style::paint(
        Some(match kind {
            "note" => "purple",
            "table" => "green",
            "board" => "orange",
            "link" => "blue",
            _ => "gray",
        }),
        Role::Stroke,
        "gray",
        options.colors,
    );
    out.push_str(&format!(r#"<rect x="12" y="12" width="20" height="20" rx="5" fill="{accent}"/>"#));
    let glyph = match kind {
        "note" => "M 17 18 H 27 M 17 22 H 27 M 17 26 H 23",
        "table" => "M 16 17 H 28 V 27 H 16 Z M 16 22 H 28 M 22 17 V 27",
        "board" => "M 16 17 H 21 V 22 H 16 Z M 23 22 H 28 V 27 H 23 Z M 21 19.5 H 25.5 V 22",
        "link" => "M 19 25 L 25 19 M 18 21 L 16.5 22.5 A 2.5 2.5 0 0 0 21.5 27.5 L 23 26 M 21 18 L 22.5 16.5 A 2.5 2.5 0 0 1 27.5 21.5 L 26 23",
        _ => "M 17 16 H 24 L 27 19 V 28 H 17 Z M 24 16 V 19 H 27",
    };
    // The glyph is the paper's colour: white on the light scheme's badge, the dark paper on the dark
    // scheme's lightened one.
    let glyph_color = style::named(PAPER, options.colors);
    out.push_str(&format!(
        r#"<path d="{glyph}" fill="none" stroke="{glyph_color}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#
    ));
    let (heading_style, detail_style) = card_styles();
    let (heading, detail) = card_lines(element, w, h);
    let heading = [heading];
    text_block(out, &place(&heading, heading_style, w, 40.0, 13.0 - 0.1 * heading_style.size, "left"), heading_style, &look_text(options), low);
    if let Some(detail) = detail {
        let detail = [detail];
        text_block(out, &place(&detail, detail_style, w, 40.0, 33.0, "left"), detail_style, &style::named(MUTED, options.colors), low);
    }
    if h < 72.0 {
        return None;
    }
    let body = Rect::new(12.0, 56.0, (w - 12.0).max(12.0), (h - 12.0).max(56.0));
    let surface = style::named(SURFACE, options.colors);
    out.push_str(&format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="{surface}"/>"#,
        num(body.x0),
        num(body.y0),
        num(body.width()),
        num(body.height())
    ));
    match kind {
        "table" | "board" => Some(body),
        "note" => {
            // The note's text is drawn by the engine once linked reads land (design note 3.1);
            // until then, lines stand for it.
            let muted = style::named(MUTED, options.colors);
            let mut y = body.y0 + 14.0;
            let mut index = 0;
            while y + 6.0 < body.y1 && index < 8 {
                let fraction = [0.9, 0.75, 0.85, 0.6, 0.8, 0.7, 0.9, 0.5].get(index).copied().unwrap_or(0.7);
                out.push_str(&format!(
                    r#"<rect x="{}" y="{}" width="{}" height="6" rx="3" fill="{muted}" fill-opacity="0.25"/>"#,
                    num(body.x0 + 12.0),
                    num(y),
                    num((body.width() - 24.0).max(0.0) * fraction)
                ));
                y += 16.0;
                index += 1;
            }
            None
        }
        _ => None,
    }
}

fn look_text(options: &Options<'_>) -> String {
    style::paint(Some("ink"), Role::Stroke, "ink", options.colors)
}

fn stroke(element: &Element, options: &Options<'_>) -> Fragment {
    let look = style::look(element, options.colors);
    let Some(path) = route::smooth(&element.points) else {
        return Fragment { svg: String::new(), bounds: Rect::default(), local: false, slot: None, size: None, text: None, letters: 0.0 };
    };
    let d = path.d();
    let mut out = format!(
        r#"<path d="{d}" fill="none" stroke="transparent" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" class="kb-hit"/>"#,
        num(look.width.max(14.0))
    );
    out.push_str(&format!(r#"<path d="{d}" fill="none"{}/>"#, stroke_attrs(&look)));
    let bounds = grow(Rect::of_points(&path.hull()).unwrap_or_default(), look.width.max(14.0) / 2.0);
    Fragment { svg: wrap_opacity(out, look.opacity), bounds, local: false, slot: None, size: None, text: None, letters: 0.0 }
}

fn grow(rect: Rect, by: f64) -> Rect {
    Rect::new(rect.x0 - by, rect.y0 - by, rect.x1 + by, rect.y1 + by)
}

/// The length and half width of an arrowhead on a line `width` wide.
fn arrow_size(width: f64) -> (f64, f64) {
    let length = 8.0 + 2.0 * width;
    (length, length * 0.45)
}

/// The radius of a `dot` or `circleOpen` head on a line `width` wide.
fn circle_radius(width: f64) -> f64 {
    2.5 + width
}

/// How far back from the end the drawn line stops for `head`, so the line does not run into a
/// closed head's point or through an open head.
fn head_inset(head: &str, width: f64) -> f64 {
    let (length, _) = arrow_size(width);
    match head {
        "arrow" => length * 0.8,
        "triangle" | "triangleOpen" => length,
        "diamond" | "diamondOpen" => 2.0 * length,
        "circleOpen" => 2.0 * circle_radius(width),
        _ => 0.0,
    }
}

/// How far a head reaches from the end it is drawn on.
fn head_reach(head: &str, width: f64) -> f64 {
    let (length, _) = arrow_size(width);
    if head.starts_with("diamond") { 2.0 * length } else { length }
}

/// A closed outline through `points`, filled with `fill` and stroked with the line's colour.
fn head_polygon(out: &mut String, points: &[Point], fill: &str, look: &Look, stroke_width: f64) {
    let mut d = String::new();
    for (index, point) in points.iter().enumerate() {
        d.push_str(if index == 0 { "M " } else { " L " });
        d.push_str(&format!("{} {}", num(point.x), num(point.y)));
    }
    out.push_str(&format!(
        r#"<path d="{d} Z" fill="{fill}" stroke="{}" stroke-width="{}" stroke-linejoin="round"/>"#,
        look.stroke,
        num(stroke_width)
    ));
}

/// The arrowhead `kind` with its tip on `tip`; `direction` is the unit direction the line arrives
/// in (pointing toward the tip). Open heads are filled with `paper`, the colour behind labels, so
/// nothing under them shows through.
fn arrowhead(out: &mut String, kind: &str, tip: Point, direction: Point, look: &Look, paper: &str) {
    let (length, half) = arrow_size(look.width);
    let normal = Point::new(-direction.y, direction.x);
    // The point `back` behind the tip along the line and `side` off it.
    let at = |back: f64, side: f64| Point::new(tip.x - direction.x * back + normal.x * side, tip.y - direction.y * back + normal.y * side);
    // A closed head's outline only rounds its corners; an open head's outline is what it draws, at
    // most 3 wide so a heavy line's head stays open.
    let (closed, open) = (look.width.min(2.0), look.width.min(3.0));
    match kind {
        "arrow" => {
            let base = Point::new(tip.x - direction.x * length, tip.y - direction.y * length);
            out.push_str(&format!(
                r#"<path d="M {} {} L {} {} L {} {} Z" fill="{}" stroke="{}" stroke-width="{}" stroke-linejoin="round"/>"#,
                num(tip.x),
                num(tip.y),
                num(base.x + normal.x * half),
                num(base.y + normal.y * half),
                num(base.x - normal.x * half),
                num(base.y - normal.y * half),
                look.stroke,
                look.stroke,
                num(closed),
            ));
        }
        "dot" => out.push_str(&format!(
            r#"<circle cx="{}" cy="{}" r="{}" fill="{}"/>"#,
            num(tip.x),
            num(tip.y),
            num(circle_radius(look.width)),
            look.stroke
        )),
        "triangle" | "triangleOpen" => {
            // Wider than `arrow` (near equilateral), so the two read apart.
            let wide = length * 0.6;
            let points = [tip, at(length, wide), at(length, -wide)];
            match kind {
                "triangle" => head_polygon(out, &points, &look.stroke, look, closed),
                _ => head_polygon(out, &points, paper, look, open),
            }
        }
        "diamond" | "diamondOpen" => {
            let points = [tip, at(length, half), at(2.0 * length, 0.0), at(length, -half)];
            match kind {
                "diamond" => head_polygon(out, &points, &look.stroke, look, closed),
                _ => head_polygon(out, &points, paper, look, open),
            }
        }
        "circleOpen" => {
            let r = circle_radius(look.width);
            let centre = at(r, 0.0);
            out.push_str(&format!(
                r#"<circle cx="{}" cy="{}" r="{}" fill="{paper}" stroke="{}" stroke-width="{}"/>"#,
                num(centre.x),
                num(centre.y),
                num(r),
                look.stroke,
                num(open)
            ));
        }
        "bar" => {
            let (a, b) = (at(0.0, half * 1.2), at(0.0, -half * 1.2));
            out.push_str(&format!(
                r#"<path d="M {} {} L {} {}" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round"/>"#,
                num(a.x),
                num(a.y),
                num(b.x),
                num(b.y),
                look.stroke,
                num(look.width)
            ));
        }
        _ => {}
    }
}

fn connector(model: &BoardModel, element: &Element, options: &Options<'_>) -> Fragment {
    let route_points = model.route(element);
    let sides = [&element.start, &element.end].map(|end| end.as_ref().and_then(|end| model.end_side(&element.id, end)));
    connector_drawn(element, &route_points, sides, options).fragment
}

/// An arrowhead as a connector draws it: on which end, its kind, its tip, the unit direction the
/// line arrives in (toward the tip), and its length and half width.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    /// `start` or `end`.
    pub end: &'static str,
    pub kind: String,
    pub tip: Point,
    pub direction: Point,
    pub length: f64,
    pub half_width: f64,
}

/// A connector as drawn from its route: the fragment, the path it strokes, the corners it turns
/// at ([`route::corners`]) and its arrowheads (none drawn for `none`).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnConnector {
    pub fragment: Fragment,
    pub path: Option<Path>,
    pub corners: Vec<Point>,
    pub heads: Vec<Head>,
}

/// Draws the connector `element` along `route_points` (its start, bends and end, ends derived),
/// leaving and entering through `sides` (`BoardModel::end_side`). The board's fragment of a
/// connector and `connector.getRoute`'s preview of one both come from here, so a preview is what
/// the command that follows draws.
pub fn connector_drawn(element: &Element, route_points: &[Point], sides: [Option<Point>; 2], options: &Options<'_>) -> DrawnConnector {
    let look = style::look(element, options.colors);
    let kind = text_of(element, "connectorKind");
    let role = text_of(element, "connectorRole");
    let corners = route::corners(route_points, kind, role, sides);
    let path = route::connector_from(route_points, kind, role, text_of(element, "mindMapBranchAxis"), sides);
    let Some(path) = path else {
        let fragment = Fragment {
            svg: String::new(),
            bounds: Rect::of_points(route_points).unwrap_or_default(),
            local: false,
            slot: None,
            size: None,
            text: None,
            letters: 0.0,
        };
        return DrawnConnector { fragment, path: None, corners, heads: Vec::new() };
    };
    let start_head = text_of(element, "startArrowhead").unwrap_or("none");
    let end_head = text_of(element, "endArrowhead").unwrap_or("arrow");
    let (length, half_width) = arrow_size(look.width);
    let mut heads = Vec::new();
    let drawn: Path = path.trimmed(head_inset(start_head, look.width), head_inset(end_head, look.width));
    let mut out = format!(
        r#"<path d="{}" fill="none" stroke="transparent" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" class="kb-hit"/>"#,
        path.d(),
        num((look.width + 10.0).max(14.0))
    );
    out.push_str(&format!(r#"<path d="{}" fill="none"{}/>"#, drawn.d(), stroke_attrs(&look)));
    let solid = Look { dash: None, ..look.clone() };
    let paper = style::named(PAPER, options.colors);
    if let Some(direction) = path.end_direction() {
        arrowhead(&mut out, end_head, path.end(), direction, &solid, &paper);
        if end_head != "none" {
            heads.push(Head { end: "end", kind: end_head.to_owned(), tip: path.end(), direction, length, half_width });
        }
    }
    if let Some(direction) = path.start_direction() {
        arrowhead(&mut out, start_head, path.start, direction, &solid, &paper);
        if start_head != "none" {
            heads.push(Head { end: "start", kind: start_head.to_owned(), tip: path.start, direction, length, half_width });
        }
    }
    let reach = head_reach(start_head, look.width).max(head_reach(end_head, look.width));
    let mut bounds = grow(Rect::of_points(&path.hull()).unwrap_or_default(), reach.max(7.0));
    // The label: centred on its place along the route, wrapped at 200 units (world coordinates).
    let polyline: Vec<Point> = std::iter::once(path.start).chain(path.segs.iter().map(route::Seg::end)).collect();
    let at = route::along(&polyline, number_of(element, "labelPosition").unwrap_or(0.5)).unwrap_or(path.start);
    let style = font(element, 14.0, 500);
    let text = TextFrame {
        area: Rect::new(at.x - LABEL_WRAP / 2.0, at.y - style.line_height() / 2.0, at.x + LABEL_WRAP / 2.0, at.y + style.line_height() / 2.0),
        style,
        align: "center".to_owned(),
        middle: true,
        wrap: true,
        color: look.stroke.clone(),
    };
    if !element.text.is_empty() {
        let lines = layout(&element.text, style, Some(LABEL_WRAP));
        let widest = lines.iter().map(|line| line.width).fold(0.0, f64::max);
        let height = lines.len() as f64 * style.line_height();
        let rect = Rect::new(at.x - widest / 2.0 - 6.0, at.y - height / 2.0 - 3.0, at.x + widest / 2.0 + 6.0, at.y + height / 2.0 + 3.0);
        out.push_str(&format!(
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{paper}"/>"#,
            num(rect.x0),
            num(rect.y0),
            num(rect.width()),
            num(rect.height())
        ));
        let placed = place(&lines, style, widest, 0.0, at.y - height / 2.0, "center");
        let shifted: Vec<_> = placed
            .into_iter()
            .map(|mut placed| {
                placed.x += at.x - widest / 2.0;
                placed
            })
            .collect();
        text_block(&mut out, &shifted, style, &look.stroke, options.lod == Lod::Low);
        bounds = bounds.union(rect);
    }
    let letters = plain_letters(&element.text, style);
    let fragment = Fragment { svg: wrap_opacity(out, look.opacity), bounds, local: false, slot: None, size: None, text: Some(text), letters };
    DrawnConnector { fragment, path: Some(path), corners, heads }
}

/// Where a connector's label wraps.
const LABEL_WRAP: f64 = 200.0;
