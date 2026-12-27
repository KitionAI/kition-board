//! How the board looks to its editor and its previews (design note 4.2): the extras `elementSvg`
//! (fragments by appearance revision), `textMetrics` (the engine's line layout, for the editor's
//! text box and for checking it against the browser), `wantedPictures` and `addPicture` (the
//! editor hands the engine the bytes of the pictures it draws, read from the host's asset store),
//! and the raster behind `render`/`renderArea`.

use std::sync::Arc;

use kition_board_kdm::Kind;
use kition_board_model::fields::{SHAPE_GROUPS, STYLE_FIELDS, uses};
use kition_board_scene::export::Without;
use kition_board_scene::style::{PALETTE, Scheme, field_default};
use kition_board_scene::{Area, Raster, area};
use kition_board_text::{Family, LABEL_SIZE, REGULAR, Style, layout};
use kition_kit::kdm::{ObjectId, Origin};
use kition_kit::session::BlobSource;
use serde_json::{Value, json};

use crate::{BoardDocument, RasterKey};

/// The room `diagram.getPreview` draws around what the import would make, in board units.
const PREVIEW_MARGIN: f64 = 32.0;

/// The most texts one `textMetrics` request may measure.
pub const MAX_TEXTS: usize = 500;

/// Registers a font file's faces for the engine's text, for a process with its own (`kition-board`):
/// a Latin face first, then Droid Sans Fallback for Chinese and Japanese, then Nanum Gothic for
/// Korean. Answers how many faces were added.
pub fn add_font(bytes: &[u8]) -> usize {
    kition_board_text::add_font(bytes.to_vec())
}

impl BoardDocument {
    /// The document frame of the shown page.
    pub fn area(&self) -> Area {
        let key = self.raster_key();
        if let Ok(cache) = self.area.lock()
            && let Some((at, area)) = cache.as_ref()
            && *at == key
        {
            return *area;
        }
        let fresh = area(self.session.model(), self.active_page());
        if let Ok(mut cache) = self.area.lock() {
            *cache = Some((key, fresh));
        }
        fresh
    }

    /// What the shown page's raster and frame are drawn from.
    fn raster_key(&self) -> RasterKey {
        RasterKey {
            revision: self.revision,
            page: self.active_page().map(|page| page.id.clone()),
            fonts: kition_board_text::font_epoch(),
            blobs: self.blobs.len(),
        }
    }

    /// The raster of the shown page, cached until something it shows changes.
    pub(crate) fn raster(&self) -> Result<Arc<Raster>, String> {
        let key = self.raster_key();
        if let Ok(cache) = self.raster.lock()
            && let Some((at, raster)) = cache.as_ref()
            && *at == key
        {
            return Ok(raster.clone());
        }
        let raster = Arc::new(self.drawn_in(Scheme::Light)?);
        if let Ok(mut cache) = self.raster.lock() {
            *cache = Some((key, raster.clone()));
        }
        Ok(raster)
    }

    /// Draws the shown page in `scheme`, a picture whose data cannot be read as an empty box.
    fn drawn_in(&self, scheme: Scheme) -> Result<Raster, String> {
        let (model, page) = (self.session.model(), self.active_page());
        let readable = page.map(|page| Without::undrawn(model, page, &self.blobs, &|_| true, &self.tried));
        let blobs: &dyn BlobSource = match &readable {
            Some(readable) => readable,
            None => &self.blobs,
        };
        Raster::build_in(scheme, model, page, blobs)
    }

    /// The shown page's raster in `scheme`: the light one is [`Self::raster`]; the dark one is kept
    /// beside it, so the minimap and the previews do not draw each other's.
    fn raster_in(&self, scheme: Scheme) -> Result<Arc<Raster>, String> {
        if scheme == Scheme::Light {
            return self.raster();
        }
        let key = self.raster_key();
        if let Ok(cache) = self.dark_raster.lock()
            && let Some((at, raster)) = cache.as_ref()
            && *at == key
        {
            return Ok(raster.clone());
        }
        let raster = Arc::new(self.drawn_in(scheme)?);
        if let Ok(mut cache) = self.dark_raster.lock() {
            *cache = Some((key, raster.clone()));
        }
        Ok(raster)
    }

    /// `renderScheme(scheme, x, y, scale, width, height)`: the contract's `render` in the host's
    /// color scheme (`light` or `dark`), for the editor's minimap. The same pixels' coverage as
    /// `render`; the tokens and the paper in the scheme's colours (`kition_board_scene::style`).
    pub fn render_scheme(&self, scheme: &str, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let scheme = Scheme::parse(scheme).ok_or_else(|| format!("invalid-params: the scheme is light or dark, not `{scheme}`"))?;
        self.raster_in(scheme)?.render(x, y, scale, width, height)
    }

    /// `elementSvg(request)`: see `kition_board_scene::cache::Revisions::answer`.
    pub fn element_svg(&self, request: &str) -> Result<String, String> {
        let request: Value = serde_json::from_str(request).map_err(|error| format!("invalid-params: the request is not JSON: {error}"))?;
        let mut revisions = self.revisions.lock().map_err(|_| "the fragment revisions are unavailable".to_owned())?;
        let answer = revisions.answer(self.session.model(), &request, &self.blobs)?;
        Ok(answer.to_string())
    }

    /// `textMetrics({ texts: [{ text, size?, weight?, family?, maxWidth? }] })` →
    /// `{ results: [{ lines: [{ text, width }], width, height, lineHeight, css }], fontEpoch }`: the
    /// engine's layout, in board units; `css` is the `font-family` list text typed in that family
    /// is drawn with (the editor's box for a new text uses it).
    pub fn text_metrics(&self, request: &str) -> Result<String, String> {
        let request: Value = serde_json::from_str(request).map_err(|error| format!("invalid-params: the request is not JSON: {error}"))?;
        let texts = request.get("texts").and_then(Value::as_array).ok_or("invalid-params: `texts` must be a list")?;
        if texts.len() > MAX_TEXTS {
            return Err(format!("invalid-params: at most {MAX_TEXTS} texts per request"));
        }
        let mut results = Vec::with_capacity(texts.len());
        for item in texts {
            let text = item.get("text").and_then(Value::as_str).ok_or("invalid-params: every entry needs `text`")?;
            let weight = item.get("weight").and_then(Value::as_u64).map_or(REGULAR, |weight| weight.clamp(1, 1000) as u16);
            let style = Style::new(
                item.get("size").and_then(Value::as_f64).unwrap_or(LABEL_SIZE),
                weight,
                Family::parse(item.get("family").and_then(Value::as_str)),
            );
            let lines = layout(text, style, item.get("maxWidth").and_then(Value::as_f64));
            let width = lines.iter().map(|line| line.width).fold(0.0, f64::max);
            results.push(json!({
                "lines": lines.iter().map(|line| json!({ "text": line.text, "width": line.width })).collect::<Vec<_>>(),
                "width": width,
                "height": lines.len().max(1) as f64 * style.line_height(),
                "lineHeight": style.line_height(),
                "css": kition_board_text::css_family_to_type(style.family),
            }));
        }
        Ok(json!({ "results": results, "fontEpoch": kition_board_text::font_epoch() }).to_string())
    }

    /// `element.getStyle { ids } | { kind, shapeStyle? }` → `{ fields, style, palette }`: the style
    /// fields the elements (or a new element of `kind`) use, in `element.style` order; each one's
    /// value, the kind's default where it is not set, `null` where the elements differ; and the
    /// colour tokens with the colours they stand for (the style panel's swatches).
    pub fn style_of(&self, params: &Value) -> Result<Value, String> {
        let model = self.session.model();
        let described: Vec<(Kind, Option<String>, Option<&kition_board_kdm::Element>)> = match (params.get("ids"), params.get("kind")) {
            (Some(ids), None) => {
                if params.get("shapeStyle").is_some_and(|style| !style.is_null()) {
                    return Err("invalid-params: `shapeStyle` goes with `kind` (a new element's role): with `ids` the elements' own is read".into());
                }
                let ids = ids.as_array().filter(|ids| !ids.is_empty()).ok_or("invalid-params: `ids` must be a non-empty list")?;
                let mut out = Vec::with_capacity(ids.len());
                for id in ids {
                    let id = id.as_str().ok_or("invalid-params: `ids` must hold ids (strings)")?;
                    let element = model.element(&ObjectId::from_string(id)).ok_or_else(|| format!("not-found: no element {id}"))?;
                    let shape_style = element.register("shapeStyle").and_then(Value::as_str).map(str::to_owned);
                    out.push((element.kind, shape_style, Some(element)));
                }
                out
            }
            (None, Some(kind)) => {
                let name = kind.as_str().ok_or("invalid-params: `kind` must be a kind")?;
                let kind = Kind::parse(name).ok_or_else(|| format!("invalid-params: unknown kind `{name}`"))?;
                let shape_style = match params.get("shapeStyle") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(style)) if kition_board_model::fields::SHAPE_STYLES.contains(&style.as_str()) => Some(style.clone()),
                    Some(other) => {
                        return Err(format!(
                            "invalid-params: `shapeStyle` is {other}: one of {}",
                            kition_board_model::fields::SHAPE_STYLES.join(", ")
                        ));
                    }
                };
                vec![(kind, shape_style, None)]
            }
            _ => return Err("invalid-params: give exactly one of `ids` and `kind`".into()),
        };
        let mut fields = Vec::new();
        let mut style = serde_json::Map::new();
        for field in STYLE_FIELDS.iter().copied().filter(|field| *field != "roundness") {
            let mut common: Option<Value> = None;
            let mut mixed = false;
            for (kind, shape_style, element) in &described {
                if !uses(*kind, field) {
                    continue;
                }
                let value = element
                    .and_then(|element| element.register(field).filter(|value| !value.is_null()).cloned())
                    .or_else(|| field_default(*kind, shape_style.as_deref(), field));
                match &common {
                    None => common = Some(value.unwrap_or(Value::Null)),
                    Some(seen) if Some(seen) != value.as_ref() => mixed = true,
                    Some(_) => {}
                }
            }
            if let Some(value) = common {
                fields.push(field);
                style.insert(field.to_owned(), if mixed { Value::Null } else { value });
            }
        }
        let color = kition_board_kdm::color::color_json;
        let palette: Vec<Value> =
            PALETTE.iter().map(|(token, stroke, fill)| json!({ "color": color(token), "stroke": color(stroke), "fill": color(fill) })).collect();
        Ok(json!({ "fields": fields, "style": style, "palette": palette }))
    }

    /// `shape.previews { size? }` → `{ groups: [{ id, shapes: [{ shape, svg, outline? }] }] }`: the
    /// shape library's groups (`SHAPE_GROUPS`), each shape drawn by the renderer's own
    /// `shapes::outline` as a small SVG document, `size` × `size * 0.75` pixels (28 by default, 8 to
    /// 128), stroked in `currentColor` and not filled: the editor's library panel shows these
    /// pictures in its text colour, so it has no shape drawing of its own. `outline` is what a bound
    /// connector end meets ([`outline_json`]), so the page derives ends as the engine does (design
    /// note 1.4). A reading command: the board does not change.
    pub fn shape_previews(&self, params: &Value) -> Result<Value, String> {
        use kition_board_model::spec::{PREVIEW_SIZE, PREVIEW_SIZES};
        use kition_board_scene::shapes::{Paint, outline};
        use kition_board_scene::svg::num;
        let w = match params.get("size") {
            None => PREVIEW_SIZE,
            Some(size) => size
                .as_f64()
                .filter(|size| size.is_finite() && (PREVIEW_SIZES.0..=PREVIEW_SIZES.1).contains(size))
                .ok_or_else(|| format!("invalid-params: `size` must be a number from {} to {}", PREVIEW_SIZES.0, PREVIEW_SIZES.1))?,
        };
        let h = w * 0.75;
        // Room for half the stroke on every side.
        let pad = 1.0;
        let body = r#"fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round""#;
        let inner = r#"fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round""#;
        let look = Paint { body, inner, corner: None, sticky: false };
        let groups: Vec<Value> = SHAPE_GROUPS
            .iter()
            .map(|(group, shapes)| {
                let shapes: Vec<Value> = shapes
                    .iter()
                    .map(|shape| {
                        let mut svg = format!(
                            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {} {}" aria-hidden="true">"#,
                            num(w),
                            num(h),
                            num(-pad),
                            num(-pad),
                            num(w + 2.0 * pad),
                            num(h + 2.0 * pad)
                        );
                        outline(&mut svg, shape, w, h, &look);
                        svg.push_str("</svg>");
                        let mut entry = serde_json::Map::new();
                        entry.insert("shape".into(), json!(shape));
                        entry.insert("svg".into(), json!(svg));
                        if let Some(outline) = outline_json(shape) {
                            entry.insert("outline".into(), outline);
                        }
                        Value::Object(entry)
                    })
                    .collect();
                json!({ "id": group, "shapes": shapes })
            })
            .collect();
        Ok(json!({ "groups": groups }))
    }

    /// `connector.getRoute { connectors, move? }` → `{ connectors: [{ id?, points, path, start?,
    /// end?, heads, svg, box, text? }] }`: each connector as the board would draw it after the
    /// command the entry stands for (`kition_board_model::connectors::plan`), drawn by the scene's
    /// own connector drawing, so the editor's preview of a connector being drawn, re-attached or
    /// carried by a move is the line the command then leaves. A reading command: the board does not
    /// change.
    pub fn connector_route(&self, params: &Value) -> Result<Value, String> {
        use kition_board_scene::fragment::{Lod, Options, Pictures, connector_drawn};
        let planned = kition_board_model::connectors::plan(self.session.model(), params)?;
        let options = Options { colors: kition_board_scene::Colors::Css, lod: Lod::Full, pictures: Pictures::Reference, blobs: &self.blobs };
        let pair = |point: kition_board_kdm::Point| json!([point.x, point.y]);
        let answers: Vec<Value> = planned
            .iter()
            .map(|plan| {
                let drawn = connector_drawn(&plan.element, &plan.route, plan.sides, &options);
                let bounds = drawn.fragment.bounds;
                let mut entry = serde_json::Map::new();
                if let Some(id) = &plan.id {
                    entry.insert("id".into(), json!(id.as_str()));
                }
                entry.insert("points".into(), Value::Array(drawn.corners.iter().copied().map(pair).collect()));
                entry.insert("path".into(), json!(drawn.path.as_ref().map(kition_board_scene::route::Path::d).unwrap_or_default()));
                for (name, end) in [("start", &plan.start), ("end", &plan.end)] {
                    if let Some(end) = end {
                        entry.insert(name.into(), end.to_json());
                    }
                }
                let heads: Vec<Value> = drawn
                    .heads
                    .iter()
                    .map(|head| {
                        json!({ "end": head.end, "kind": head.kind, "tip": pair(head.tip), "direction": pair(head.direction), "length": head.length, "halfWidth": head.half_width })
                    })
                    .collect();
                entry.insert("heads".into(), Value::Array(heads));
                entry.insert("svg".into(), json!(drawn.fragment.svg));
                entry.insert("area".into(), bounds.to_area());
                if let Some(text) = &drawn.fragment.text {
                    entry.insert("text".into(), text.to_json());
                }
                Value::Object(entry)
            })
            .collect();
        Ok(json!({ "connectors": answers }))
    }

    /// `file.export { format: png | svg | pdf, pages?, frame?, scale?, background?, fit? }` →
    /// `{ format, mime, extension, base64, width, height, note? }`: the shown page (or the pages `pages`
    /// names, counted from 1; several only for PDF), or one frame and what is in it, drawn from the
    /// editor's scene. A parameter that does not apply to the format is refused (KitCommon CM-F3).
    /// A reading command: the board does not change. It is the command `board_export` runs
    /// (`kit.json` `agent.export`, whose `data` is `base64`); it names no file, the host writes it.
    /// `note` names the pictures drawn as placeholders ([`Self::left_out_note`]), for `origin`.
    pub(crate) fn export_file(&self, params: &Value, origin: &Origin) -> Result<Value, String> {
        let (format, exported) = self.export_bytes(params)?;
        Ok(self.file_answer(format, &exported, origin))
    }

    /// What a file or a picture says of the pictures drawn as placeholders (`note` of
    /// `file.export`, `file.print` and `file.render`): how many, why, and which, by name and, for a
    /// caller of the tools, by the id the reads give. `None` when every picture is drawn.
    pub(crate) fn left_out_note(&self, pictures: &[ObjectId], origin: &Origin) -> Option<String> {
        const NAMED: usize = 10;
        const LETTERS: usize = 80;
        let tools = kition_kit::dispatch::role().is_some() || kition_kit::dispatch::takes_listed_form(origin.kind);
        let named = |id: &ObjectId| {
            let element = self.session.model().element(id);
            let name = element
                .and_then(|element| element.image.as_ref()?.name.as_deref().or_else(|| element.register("altText")?.as_str()))
                .filter(|name| !name.is_empty())
                // A picture's description can be a page long.
                .map(|name| {
                    let shown: String = name.chars().take(LETTERS).collect();
                    let more = if shown.len() < name.len() { "…" } else { "" };
                    format!("\"{shown}{more}\"")
                });
            let shape = kition_board_model::ids::shape(id.as_str());
            match (name, tools) {
                (Some(name), true) => format!("{name} ({shape})"),
                (Some(name), false) => name,
                (None, true) => shape,
                (None, false) => "one without a name".to_owned(),
            }
        };
        let more = pictures.len().saturating_sub(NAMED);
        let list = pictures.iter().take(NAMED).map(named).collect::<Vec<_>>().join(", ");
        let list = if more > 0 { format!("{list} and {more} more") } else { list };
        match pictures.len() {
            0 => None,
            1 => Some(format!("1 picture is drawn as an empty box, because its data is not here or cannot be read: {list}.")),
            count => Some(format!("{count} pictures are drawn as empty boxes, because their data is not here or cannot be read: {list}.")),
        }
    }

    /// A written file as `file.export` and `file.print` answer it.
    fn file_answer(&self, format: kition_board_scene::export::Format, exported: &kition_board_scene::export::Exported, origin: &Origin) -> Value {
        use base64::Engine as _;
        let mut answer = json!({
            "format": format.extension(),
            "mime": format.mime(),
            "extension": format.extension(),
            "base64": base64::engine::general_purpose::STANDARD.encode(&exported.bytes),
            "width": exported.width,
            "height": exported.height,
        });
        if let (Some(answer), Some(note)) = (answer.as_object_mut(), self.left_out_note(&exported.left_out, origin)) {
            answer.insert("note".into(), json!(note));
        }
        answer
    }

    /// What `file.export` draws for `params`, as the file's bytes.
    pub(crate) fn export_bytes(&self, params: &Value) -> Result<(kition_board_scene::export::Format, kition_board_scene::export::Exported), String> {
        use kition_board_scene::export::{Format, Request, export, export_pdf};
        let model = self.session.model();
        let name = params.get("format").and_then(Value::as_str).ok_or("invalid-params: `format` must be png, svg or pdf")?;
        let format = Format::parse(name).ok_or_else(|| format!("invalid-params: `format` must be png, svg or pdf, not {name}"))?;
        // CM-F3: a parameter that does not apply to the format is refused, not ignored.
        let applies: &[&str] = match format {
            Format::Png => &["scale", "fit", "background"],
            Format::Svg => &["background"],
            Format::Pdf => &[],
        };
        if let Some(other) =
            ["scale", "fit", "background"].into_iter().find(|key| params.get(*key).is_some_and(|value| !value.is_null()) && !applies.contains(key))
        {
            return Err(format!("invalid-params: `{other}` does not apply to {name}"));
        }
        let pages = match params.get("pages") {
            None | Some(Value::Null) => vec![self.active_page().ok_or("not-found: the board has no page")?],
            Some(Value::String(range)) => self.pages_in(range)?,
            Some(_) => return Err("invalid-params: `pages` must be a string such as \"2\" or \"1-3,5\"".into()),
        };
        // The one page a PNG, an SVG or a frame is drawn from; several only make a PDF.
        let single = match pages.as_slice() {
            [one] => Some(*one),
            _ if format != Format::Pdf => return Err(format!("invalid-params: {name} writes one page, and `pages` names {}", pages.len())),
            _ => None,
        };
        let frame = match params.get("frame") {
            None | Some(Value::Null) => None,
            Some(Value::String(id)) => {
                let element = model.element(&ObjectId::from_string(id)).ok_or_else(|| format!("not-found: no element {id}"))?;
                if element.kind != Kind::Frame {
                    return Err(format!("invalid-params: {id} is a {}, not a frame", element.kind.as_str()));
                }
                if single.is_none() || model.page_of(&element.id).map(|found| &found.id) != single.map(|page| &page.id) {
                    return Err("invalid-params: the frame is on another page".into());
                }
                Some(element)
            }
            Some(other) => return Err(format!("invalid-params: `frame` is {other}: a frame's id")),
        };
        let scale = match params.get("scale") {
            None | Some(Value::Null) => 2.0,
            Some(value) => value
                .as_f64()
                .filter(|scale| scale.is_finite() && (0.1..=8.0).contains(scale))
                .ok_or("invalid-params: `scale` must be between 0.1 and 8")?,
        };
        // A kdm.Color with an `rgb` base (`{ "rgb": "#RRGGBB" }`), or "transparent"; a bare
        // "#rrggbb" is no colour. A named colour is the theme's, so it is not a page's background.
        let background = match params.get("background") {
            None | Some(Value::Null) => Some("#ffffff".to_owned()),
            Some(Value::String(value)) if value == "transparent" => None,
            Some(value) => Some(kition_board_kdm::color::color_name(value).filter(|name| name.starts_with('#')).ok_or_else(|| {
                format!("invalid-params: `background` must be a colour object, {{ \"rgb\": \"#RRGGBB\" }}, or \"transparent\", not {value}")
            })?),
        };
        let fit = match params.get("fit") {
            None | Some(Value::Null) => false,
            Some(value) => value.as_bool().ok_or("invalid-params: `fit` must be true or false")?,
        };
        let exported = match single {
            Some(page) => export(model, page, &Request { format, frame, scale, background: background.as_deref(), fit }, &self.blobs)?,
            None => export_pdf(model, &pages, &self.blobs)?,
        };
        Ok((format, exported))
    }

    /// What `command` (`file.export`, `file.print`, `file.render`) with `params` draws, which the
    /// editor asks before it waits for the pictures: `{ pages, pictures }`. `pages` are the ids of
    /// the pages an export or a `pages` parameter means now, `null` when the command names none;
    /// `pictures` are the references of those it draws whose bytes the engine was not given.
    pub fn drawn_by(&self, command: &str, params: &Value) -> Result<Value, String> {
        let model = self.session.model();
        let pages = match (command, params.get("pages")) {
            ("file.export" | "file.print", Some(Value::String(range))) => Some(self.pages_in(range)?),
            ("file.export", _) => Some(vec![self.active_page().ok_or("not-found: the board has no page")?]),
            _ => None,
        };
        let Some(pages) = pages else {
            return Ok(json!({ "pages": null, "pictures": self.wanted_pictures() }));
        };
        let frame = params.get("frame").and_then(Value::as_str).map(ObjectId::from_string).filter(|id| model.element(id).is_some());
        let inside: Option<std::collections::HashSet<ObjectId>> = frame.map(|frame| model.with_descendants(&frame).into_iter().collect());
        let mut pictures = std::collections::BTreeSet::new();
        for page in &pages {
            for element in model.elements_of(page) {
                if let Some(image) = &element.image
                    && inside.as_ref().is_none_or(|ids| ids.contains(&element.id))
                    && !self.blobs.contains(&image.hash)
                {
                    pictures.insert(image.reference());
                }
            }
        }
        Ok(json!({ "pages": pages.iter().map(|page| page.id.as_str()).collect::<Vec<_>>(), "pictures": pictures }))
    }

    /// The pages `ids` name as the `pages` parameter writes them (`"1,3"`), as the board has them
    /// now.
    pub fn page_range(&self, ids: &[String]) -> Result<String, String> {
        let all = self.session.model().pages();
        let numbers: Result<Vec<String>, String> = ids
            .iter()
            .map(|id| {
                let at = all.iter().position(|page| page.id.as_str() == id);
                at.map(|at| (at + 1).to_string()).ok_or_else(|| "not-found: a page to draw was deleted meanwhile".to_owned())
            })
            .collect();
        Ok(numbers?.join(","))
    }

    /// `file.print { pages?, copies? }` → the pages (every page when `pages` is absent) as one PDF,
    /// answered as `file.export` answers a file; the host's print dialog prints it (KitCommon
    /// CM-F15). `copies` repeats the pages that many times. The board does not change.
    pub(crate) fn print_file(&self, params: &Value, origin: &Origin) -> Result<Value, String> {
        use kition_board_scene::export::{Format, export_pdf};
        let model = self.session.model();
        let pages = match params.get("pages") {
            None | Some(Value::Null) => model.pages().iter().collect(),
            Some(Value::String(range)) => self.pages_in(range)?,
            Some(_) => return Err("invalid-params: `pages` must be a string such as \"2\" or \"1-3,5\"".into()),
        };
        let copies = match params.get("copies") {
            None | Some(Value::Null) => 1,
            Some(value) => value
                .as_u64()
                .filter(|copies| (1..=MAX_COPIES).contains(copies))
                .ok_or_else(|| format!("invalid-params: `copies` must be a whole number from 1 to {MAX_COPIES}"))?,
        };
        let mut printed = Vec::new();
        for _ in 0..copies {
            printed.extend(pages.iter().copied());
        }
        Ok(self.file_answer(Format::Pdf, &export_pdf(model, &printed, &self.blobs)?, origin))
    }

    /// The pages a range names (`"2"`, `"1-3,5"`), counted from 1 in the board's order, in order.
    fn pages_in(&self, range: &str) -> Result<Vec<&kition_board_kdm::PageView>, String> {
        let all = self.session.model().pages();
        let count = all.len();
        let bad = || format!("invalid-params: `pages` is \"{range}\": give page numbers from 1 such as \"2\" or \"1-3,5\"");
        let number = |text: &str| text.trim().parse::<usize>().ok().filter(|n| *n >= 1);
        let mut picked: Vec<usize> = Vec::new();
        for part in range.split(',') {
            let (from, to) = match part.split_once('-') {
                Some((from, to)) => (number(from).ok_or_else(bad)?, number(to).ok_or_else(bad)?),
                None => {
                    let one = number(part).ok_or_else(bad)?;
                    (one, one)
                }
            };
            if from > to {
                return Err(bad());
            }
            if to > count {
                return Err(format!("not-found: `pages` names page {to}, and the board has {count}"));
            }
            for n in from..=to {
                if !picked.contains(&n) {
                    picked.push(n);
                }
            }
        }
        picked.sort_unstable();
        Ok(picked.into_iter().filter_map(|n| all.get(n - 1)).collect())
    }

    /// `diagram.getPreview { format, text }`: what
    /// `diagram.import` would make of the text, drawn by the engine, without touching this board.
    /// The import's own reader and writer ([`kition_board_model::import::read`] and
    /// [`kition_board_model::import::place`]) run on a scratch board of their own, centred on the
    /// origin; the answer is that board's page as the editor's fragments draw it (in the editor's
    /// colours, with a margin of 32 units), its box, its size, what it holds and how many lines of
    /// styling the import leaves out (`ignored`). A text the import refuses is refused with the same
    /// error. Nothing of this board is read or written.
    pub fn diagram_preview(&self, params: &Value) -> Result<Value, String> {
        use kition_board_kdm::{Point, Rect};
        let parsed = kition_board_model::import::read(params)?;
        let origin = kition_kit::kdm::Origin::system("preview");
        let kdm_state = kition_board_kdm::create_kdm_state("Preview", None, kition_kit::kdm::ActorId::random(), &origin)?;
        let scratch = kition_board_kdm::pictures::PictureCache::default();
        let mut session: kition_kit::session::KitSession<kition_board_kdm::BoardModel> =
            kition_kit::session::KitSession::from_kdm_state(kdm_state, Box::new(scratch.clone()))?;
        let (answer, _) = session.execute(&origin, |model, tx| {
            let page = model.pages().first().ok_or_else(|| kition_board_model::params::invalid("the preview board has no page"))?;
            kition_board_model::import::place(model, tx, page, &parsed, Some(Point::new(0.0, 0.0)))
        })?;
        let model = session.model();
        let page = model.pages().first().ok_or("the preview board has no page")?;
        let made = model.content_bounds(page).filter(|r| [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())).unwrap_or_default();
        let view = Rect::new(made.x0 - PREVIEW_MARGIN, made.y0 - PREVIEW_MARGIN, made.x1 + PREVIEW_MARGIN, made.y1 + PREVIEW_MARGIN);
        let svg = kition_board_scene::raster::scene_svg_css(model, page, view, (view.width(), view.height()), &scratch);
        let count = |kind: Kind| model.elements_of(page).filter(|element| element.kind == kind).count();
        Ok(json!({
            "format": answer.get("format").cloned().unwrap_or(Value::Null),
            "svg": svg,
            "area": made.to_area(),
            "width": view.width(),
            "height": view.height(),
            "nodes": count(Kind::Shape),
            "edges": count(Kind::Connector),
            "frames": count(Kind::Frame),
            "ignored": answer.get("ignored").and_then(Value::as_u64).unwrap_or(0),
        }))
    }
}

/// Board's additions to the exported module, for its embedded editor.
#[cfg(target_arch = "wasm32")]
mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;

    #[wasm_bindgen(js_class = "BoardDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        #[wasm_bindgen(js_name = elementSvg)]
        pub fn element_svg(&self, request: &str) -> Result<String, JsError> {
            self.0.element_svg(request).map_err(|error| JsError::new(&error))
        }

        #[wasm_bindgen(js_name = renderScheme)]
        pub fn render_scheme(&self, scheme: &str, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, JsError> {
            self.0.render_scheme(scheme, x, y, scale, width, height).map_err(|error| JsError::new(&error))
        }

        #[wasm_bindgen(js_name = textMetrics)]
        pub fn text_metrics(&self, request: &str) -> Result<String, JsError> {
            self.0.text_metrics(request).map_err(|error| JsError::new(&error))
        }

        /// The asset references of the shown pictures whose bytes the engine was not given, as JSON.
        #[wasm_bindgen(js_name = wantedPictures)]
        pub fn wanted_pictures(&self) -> String {
            serde_json::Value::from(self.0.wanted_pictures()).to_string()
        }

        /// What a drawing command with `params` (JSON) draws: its pages and the pictures it lacks, as JSON.
        #[wasm_bindgen(js_name = drawnBy)]
        pub fn drawn_by(&self, command: &str, params: &str) -> Result<String, JsError> {
            let params = serde_json::from_str(params).map_err(|error| JsError::new(&error.to_string()))?;
            self.0.drawn_by(command, &params).map(|drawn| drawn.to_string()).map_err(|error| JsError::new(&error))
        }

        /// The pages with these ids as a `pages` parameter writes them now.
        #[wasm_bindgen(js_name = pageRange)]
        pub fn page_range(&self, ids: Vec<String>) -> Result<String, JsError> {
            self.0.page_range(&ids).map_err(|error| JsError::new(&error))
        }

        /// Gives the engine a picture's bytes from the host's asset store; not an edit.
        #[wasm_bindgen(js_name = addPicture)]
        pub fn add_picture(&mut self, reference: &str, bytes: &[u8]) -> Result<bool, JsError> {
            self.0.add_picture(reference, bytes).map_err(|error| JsError::new(&error))
        }
    }
}

/// What a bound end of `shape` meets, for the page's mirror of `outline::outline_point`
/// (`web/src/board/outline.ts`): `"ellipse"`, the polygon's corners as `[fx, fy]` fractions of the
/// box, or `{ "slant": [fx, fy] }` for the parallelogram (inset `min(w * fx, h * fy)`); `None` when
/// it is the box.
fn outline_json(shape: &str) -> Option<Value> {
    use kition_board_kdm::outline::{Outline, outline_of};
    match outline_of(Some(shape)) {
        Outline::Box => None,
        Outline::Ellipse => Some(json!("ellipse")),
        Outline::Polygon(list) => Some(Value::Array(list.iter().map(|(fx, fy)| json!([fx, fy])).collect())),
        Outline::Slant(fx, fy) => Some(json!({ "slant": [fx, fy] })),
    }
}

/// The most copies `file.print` writes.
const MAX_COPIES: u64 = 99;
