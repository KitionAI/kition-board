//! Exports (design note 5.1 `file.export`, and `file.print`): a page, or one frame and what is in
//! it, as PNG, SVG or PDF, or several pages as one PDF, drawn from the same scene the editor shows
//! (`raster::scene_svg`). SVG is written with the text as outlines, so it shows the same anywhere;
//! PDF is vector (krilla-svg), with the text embedded, one PDF page per board page; PNG is the
//! raster at a scale.
//!
//! An export covers the page's content with a margin, or a frame and its descendants. A picture whose
//! bytes are not here, or that what writes the format cannot read, is drawn as its placeholder and named
//! in [`Exported::left_out`].

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use kition_board_kdm::asset::ImageRef;
use kition_board_kdm::pictures::PictureCache;
use kition_board_kdm::{BoardModel, Element, Kind, PageView, Point, Rect};
use kition_kit::kdm::ObjectId;
use kition_kit::session::BlobSource;
use resvg::{tiny_skia, usvg};

use crate::fragment::{Lod, Options, Pictures, fragment, picture_type};
use crate::raster::{MARGIN, MIN_HEIGHT, MIN_WIDTH, reading, scene_svg};
use crate::style::Colors;
use crate::svg::{base64, esc};

/// The formats `file.export` writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Svg,
    Pdf,
}

impl Format {
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "png" => Some(Format::Png),
            "svg" => Some(Format::Svg),
            "pdf" => Some(Format::Pdf),
            _ => None,
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Format::Png => "image/png",
            Format::Svg => "image/svg+xml",
            Format::Pdf => "application/pdf",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Svg => "svg",
            Format::Pdf => "pdf",
        }
    }
}

/// The most pixels a PNG export may have, and its longest side.
pub const MAX_PIXELS: f64 = 64.0 * 1024.0 * 1024.0;
pub const MAX_SIDE: f64 = 16384.0;
/// PDF points per board unit (one unit is one CSS pixel).
const POINTS_PER_UNIT: f64 = 0.75;
/// The least room around what is drawn past the content's margin (a card's long caption).
const EDGE: f64 = 8.0;

/// An exported file.
#[derive(Clone, Debug)]
pub struct Exported {
    pub bytes: Vec<u8>,
    /// In pixels for PNG, in board units otherwise.
    pub width: f64,
    pub height: f64,
    /// The pictures drawn as placeholders, in the board's order.
    pub left_out: Vec<ObjectId>,
}

/// What to export.
pub struct Request<'a> {
    pub format: Format,
    /// One frame and its descendants instead of the whole page.
    pub frame: Option<&'a Element>,
    /// PNG pixels per board unit.
    pub scale: f64,
    /// The colour behind the elements (`#rrggbb`), or none (transparent); PDF pages are always white.
    pub background: Option<&'a str>,
    /// A PNG too large at `scale` is drawn at the largest scale that fits (v1's
    /// `getWhiteboardPngRasterSize`) instead of refused.
    pub fit: bool,
}

/// The part of the board an export covers: the frame's box, or the page's content with a margin,
/// grown where something is drawn past it, such as a card's long caption (a 1920 × 1080 view at the
/// origin for an empty page).
pub fn covered(model: &BoardModel, page: &PageView, frame: Option<&Element>) -> Rect {
    if let Some(rect) = frame.and_then(|frame| model.rect(frame)) {
        return rect;
    }
    // Measure the same elements we draw. A folded branch may reach far beyond the visible map.
    let hidden = kition_board_kdm::mindmap::hidden(model, page);
    let visible = || model.elements_of(page).filter(|element| element.kind != Kind::Group && !hidden.contains(&element.id));
    let bounds = visible().filter_map(|element| model.bounds(element)).reduce(Rect::union);
    match bounds.filter(|r| [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())) {
        Some(content) => {
            let content = grown(content, MARGIN);
            drawn(model, visible()).map_or(content, |drawn| content.union(grown(drawn, EDGE)))
        }
        None => Rect::new(0.0, 0.0, MIN_WIDTH, MIN_HEIGHT),
    }
}

fn grown(rect: Rect, by: f64) -> Rect {
    Rect::new(rect.x0 - by, rect.y0 - by, rect.x1 + by, rect.y1 + by)
}

/// The box around everything the visible fragments draw: captions, titles and labels beside the
/// elements' own boxes.
fn drawn<'a>(model: &BoardModel, visible: impl Iterator<Item = &'a Element>) -> Option<Rect> {
    // The boxes are the same without the pictures' bytes.
    let options = Options { colors: Colors::Literal, lod: Lod::Low, pictures: Pictures::Reference, blobs: &PictureCache::default() };
    visible
        .filter_map(|element| {
            let piece = fragment(model, element, &options);
            if piece.svg.is_empty() {
                return None;
            }
            if !piece.local {
                return Some(piece.bounds);
            }
            // A local fragment turns with its element, about the centre of the element's box.
            let rect = model.rect(element)?;
            let corners =
                piece.bounds.corners().map(|corner| Point::new(corner.x + rect.x0, corner.y + rect.y0).rotate(rect.center(), element.rotation));
            Rect::of_points(&corners)
        })
        .filter(|rect| [rect.x0, rect.y0, rect.x1, rect.y1].iter().all(|side| side.is_finite()))
        .reduce(Rect::union)
}

/// The pictures of `page` among those `include` takes that are drawn as placeholders, in the board's
/// order: `blobs` has no bytes of them, or they name none. What a collapsed mind-map node hides is
/// not drawn at all.
pub fn pictures_without(model: &BoardModel, page: &PageView, blobs: &dyn BlobSource, include: &dyn Fn(&Element) -> bool) -> Vec<ObjectId> {
    let hidden = kition_board_kdm::mindmap::hidden(model, page);
    model
        .elements_of(page)
        .filter(|element| element.kind == Kind::Image && element.image.as_ref().is_none_or(|image| blobs.get(&image.hash).is_none()))
        .filter(|element| !hidden.contains(&element.id) && include(element))
        .map(|element| element.id.clone())
        .collect()
}

/// `page` (or a frame on it) as a file.
pub fn export(model: &BoardModel, page: &PageView, request: &Request<'_>, blobs: &dyn BlobSource) -> Result<Exported, String> {
    let view = covered(model, page, request.frame);
    let (w, h) = (view.width().max(1.0), view.height().max(1.0));
    let inside: Option<HashSet<ObjectId>> = request.frame.map(|frame| model.with_descendants(&frame.id).into_iter().collect());
    let include = |element: &Element| inside.as_ref().is_none_or(|ids| ids.contains(&element.id));
    let background = if request.format == Format::Pdf { Some("#ffffff") } else { request.background };
    let takes = match request.format {
        Format::Png => raster_takes,
        Format::Svg => viewer_takes,
        Format::Pdf => writer_takes,
    };
    let readable = Without::unreadable(model, &[page], blobs, &include, |image, bytes| takes(&image.mime, bytes));
    let tree = || parsed(scene_svg(model, page, view, (w, h), background, &readable, &include).as_bytes());
    let left_out = pictures_without(model, page, &readable, &include);
    match request.format {
        Format::Svg => Ok(Exported { bytes: tree()?.to_string(&usvg::WriteOptions::default()).into_bytes(), width: w, height: h, left_out }),
        Format::Png => {
            let scale = if request.scale.is_finite() && request.scale > 0.0 { request.scale } else { 1.0 };
            let (pw, ph, scale) = if request.fit { fitted(w, h, scale) } else { ((w * scale).ceil(), (h * scale).ceil(), scale) };
            if too_large(pw, ph) {
                return Err(format!(
                    "invalid-params: a {pw} × {ph} picture is larger than an export may be ({MAX_SIDE} on a side, {} megapixels); give a smaller scale or a frame",
                    MAX_PIXELS / 1_048_576.0
                ));
            }
            let mut pixmap = tiny_skia::Pixmap::new(pw as u32, ph as u32).ok_or("the picture is too large to draw")?;
            resvg::render(&tree()?, tiny_skia::Transform::from_scale(scale as f32, scale as f32), &mut pixmap.as_mut());
            let bytes = pixmap.encode_png().map_err(|error| format!("the picture was not encoded: {error}"))?;
            Ok(Exported { bytes, width: pw, height: ph, left_out })
        }
        Format::Pdf => {
            let bytes = pdf_pages(&[(tree()?, pdf_size(w, h)?)])?;
            Ok(Exported { bytes, width: w, height: h, left_out })
        }
    }
}

fn too_large(width: f64, height: f64) -> bool {
    width > MAX_SIDE || height > MAX_SIDE || width * height > MAX_PIXELS
}

/// The largest picture of `w` × `h` units at `scale` or less that an export may be: its sides in
/// whole pixels, and its scale.
fn fitted(w: f64, h: f64, scale: f64) -> (f64, f64, f64) {
    let mut scale = scale.min(MAX_SIDE / w).min(MAX_SIDE / h).min((MAX_PIXELS / (w * h)).sqrt());
    let sides = |scale: f64| ((w * scale).ceil(), (h * scale).ceil());
    let (mut pw, mut ph) = sides(scale);
    // Each side is rounded up, which can take the picture past the limit again: a pixel less on one
    // side at a time.
    for _ in 0..64 {
        if !too_large(pw, ph) {
            break;
        }
        scale = ((pw - 1.0) / w).max((ph - 1.0) / h) * (1.0 - f64::EPSILON * 4.0);
        (pw, ph) = sides(scale);
    }
    (pw, ph, scale)
}

/// `pages` as one PDF, a PDF page for each board page (its content with a margin), on white.
pub fn export_pdf(model: &BoardModel, pages: &[&PageView], blobs: &dyn BlobSource) -> Result<Exported, String> {
    if pages.is_empty() {
        return Err("invalid-params: no page to write".to_owned());
    }
    let readable = Without::unreadable(model, pages, blobs, &|_: &Element| true, |image, bytes| writer_takes(&image.mime, bytes));
    let mut trees = Vec::with_capacity(pages.len());
    let (mut left_out, mut named) = (Vec::new(), HashSet::new());
    let mut size = None;
    for page in pages {
        let view = covered(model, page, None);
        let (w, h) = (view.width().max(1.0), view.height().max(1.0));
        size = size.or(Some((w, h)));
        let svg = scene_svg(model, page, view, (w, h), Some("#ffffff"), &readable, &|_: &Element| true);
        trees.push((parsed(svg.as_bytes())?, pdf_size(w, h)?));
        // A page printed several times names its pictures once.
        for id in pictures_without(model, page, &readable, &|_: &Element| true) {
            if named.insert(id.clone()) {
                left_out.push(id);
            }
        }
    }
    let (width, height) = size.unwrap_or_default();
    Ok(Exported { bytes: pdf_pages(&trees)?, width, height, left_out })
}

/// An SVG document as resvg draws it, with the engine's faces.
fn parsed(svg: &[u8]) -> Result<usvg::Tree, String> {
    usvg::Tree::from_data(svg, &reading()).map_err(|error| format!("the board scene did not parse: {error}"))
}

/// A PDF page's size in points for `w` × `h` board units.
fn pdf_size(w: f64, h: f64) -> Result<krilla::geom::Size, String> {
    krilla::geom::Size::from_wh((w * POINTS_PER_UNIT) as f32, (h * POINTS_PER_UNIT) as f32)
        .ok_or_else(|| "the page is too small for a PDF".to_owned())
}

/// Vector PDF with a page for each `(tree, size)` (points).
fn pdf_pages(trees: &[(usvg::Tree, krilla::geom::Size)]) -> Result<Vec<u8>, String> {
    let mut document = krilla::Document::new();
    for (tree, size) in trees {
        let mut pdf_page = document.start_page_with(krilla::page::PageSettings::new(*size));
        let mut surface = pdf_page.surface();
        krilla_svg::SurfaceExt::draw_svg(&mut surface, tree, *size, krilla_svg::SvgSettings::default())
            .ok_or("the board did not draw into the PDF")?;
        surface.finish();
        pdf_page.finish();
    }
    document.finish().map_err(|error| format!("the PDF was not written: {error:?}"))
}

/// Whether the PDF writer takes the picture: it decodes each one itself when it writes the file,
/// which one picture it cannot read would fail. A JPEG's data it copies as it is, read or not, and a
/// broken one would be blank in the file ([`jpeg_reads`]).
fn writer_takes(mime: &str, bytes: &[u8]) -> bool {
    use krilla::image::Image;
    let Some(size) = krilla::geom::Size::from_wh(1.0, 1.0) else { return false };
    let data = || krilla::Data::from(bytes.to_vec());
    let image = match picture_type(mime, bytes) {
        "image/png" => Image::from_png(data(), false),
        "image/jpeg" if !jpeg_reads(bytes) => return false,
        "image/jpeg" => Image::from_jpeg(data(), false),
        "image/gif" => Image::from_gif(data(), false),
        "image/webp" => Image::from_webp(data(), false),
        _ => return parsed(bytes).is_ok_and(|tree| pdf_pages(&[(tree, size)]).is_ok()),
    };
    let Ok(image) = image else { return false };
    let mut document = krilla::Document::new();
    let mut page = document.start_page_with(krilla::page::PageSettings::new(size));
    let mut surface = page.surface();
    surface.draw_image(image, size);
    surface.finish();
    page.finish();
    document.finish().is_ok()
}

/// Whether a JPEG's pixels can be read. The decoder gives RGBA for the colours of every JPEG but those
/// stored as RGB, which it gives as they are.
fn jpeg_reads(bytes: &[u8]) -> bool {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
    [ColorSpace::RGBA, ColorSpace::RGB].into_iter().any(|colors| {
        let options = DecoderOptions::default().jpeg_set_out_colorspace(colors);
        JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options).decode().is_ok()
    })
}

/// Whether the raster takes the picture. One that is clear all over draws nothing, as a broken one: the
/// PDF writer's readers tell them apart, and no JPEG is clear.
fn raster_takes(mime: &str, bytes: &[u8]) -> bool {
    draws(mime, bytes) || (picture_type(mime, bytes) != "image/jpeg" && writer_takes(mime, bytes))
}

/// Whether what shows an SVG takes the picture, whose data the file holds as it is.
fn viewer_takes(mime: &str, bytes: &[u8]) -> bool {
    writer_takes(mime, bytes) || draws(mime, bytes)
}

/// Whether the raster draws anything of the picture: it leaves one it cannot read out without a word.
fn draws(mime: &str, bytes: &[u8]) -> bool {
    const SIDE: u32 = 16;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}"><image width="{SIDE}" height="{SIDE}" preserveAspectRatio="none" href="data:{};base64,{}"/></svg>"#,
        esc(picture_type(mime, bytes)),
        base64(bytes)
    );
    let (Ok(tree), Some(mut pixmap)) = (parsed(svg.as_bytes()), tiny_skia::Pixmap::new(SIDE, SIDE)) else { return false };
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    pixmap.data().iter().any(|byte| *byte != 0)
}

/// Which pictures the raster takes ([`raster_takes`]), by their hash, each tried once: trying one decodes
/// it, and the minimap is drawn again after every edit.
#[derive(Debug, Default)]
pub struct Tried(Mutex<HashMap<String, bool>>);

impl Tried {
    fn takes(&self, image: &ImageRef, bytes: &[u8]) -> bool {
        let mut tried = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(takes) = tried.get(&image.hash) {
            return *takes;
        }
        let takes = raster_takes(&image.mime, bytes);
        tried.insert(image.hash.clone(), takes);
        takes
    }
}

/// A blob store without the `refused` blobs.
pub struct Without<'a> {
    inner: &'a dyn BlobSource,
    refused: HashSet<String>,
}

impl<'a> Without<'a> {
    /// `blobs` without the pictures of `page` among those `include` takes that a PNG of the board
    /// would leave blank: they are drawn as placeholders, and [`pictures_without`] names them.
    pub fn undrawn(model: &BoardModel, page: &PageView, blobs: &'a dyn BlobSource, include: &dyn Fn(&Element) -> bool, tried: &Tried) -> Self {
        Self::unreadable(model, &[page], blobs, include, |image, bytes| tried.takes(image, bytes))
    }

    /// `blobs` without the pictures of `pages` among those `include` takes that `takes` refuses
    /// ([`writer_takes`], [`raster_takes`], [`viewer_takes`]). One picture's bytes are read alike wherever they are named
    /// ([`picture_type`]).
    fn unreadable(
        model: &BoardModel,
        pages: &[&PageView],
        blobs: &'a dyn BlobSource,
        include: &dyn Fn(&Element) -> bool,
        takes: impl Fn(&ImageRef, &[u8]) -> bool,
    ) -> Self {
        let mut seen: HashSet<&str> = HashSet::new();
        let refused = pages
            .iter()
            .flat_map(|page| model.elements_of(page))
            .filter(|element| include(element))
            .filter_map(|element| element.image.as_ref())
            .filter(|image| seen.insert(image.hash.as_str()))
            .filter(|image| blobs.get(&image.hash).is_some_and(|bytes| !takes(image, &bytes)))
            .map(|image| image.hash.clone())
            .collect();
        Self { inner: blobs, refused }
    }
}

impl BlobSource for Without<'_> {
    fn get(&self, hash: &str) -> Option<Arc<[u8]>> {
        if self.refused.contains(hash) { None } else { self.inner.get(hash) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both sides are rounded up to whole pixels, so the scale that fits exactly can come to more.
    #[test]
    fn a_fitted_picture_is_within_the_limits_once_its_sides_are_whole() {
        for (w, h, scale) in
            [(4096.0, 4096.0, 2.0), (4096.0, 4103.25, 2.0), (4016.3, 8033.7, 8.0), (1.0, 900_000.0, 8.0), (16_384.1, 4096.1, 1.0), (3.0, 7.0, 8.0)]
        {
            let (pw, ph, fitted) = fitted(w, h, scale);
            assert!(!too_large(pw, ph), "{w} × {h}: {pw} × {ph}");
            assert_eq!((pw, ph), ((w * fitted).ceil(), (h * fitted).ceil()));
            assert!(fitted <= scale);
            let wanted = (w * scale).min(MAX_SIDE).min((MAX_PIXELS * w / h).sqrt()).min(MAX_SIDE * w / h);
            assert!(pw >= wanted - 4.0, "{w} × {h}: {pw} pixels wide of {wanted}");
        }
    }
}
