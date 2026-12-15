//! Set Page Boxes (Acrobat: Organize pages ▸ Set page boxes / Crop pages ▸ double-click), M4.4.
//!
//! Choose a box (crop, trim, bleed, art, media), margins from the media box in points, inches,
//! millimetres or centimetres, and the pages. A preview shows the current page's media box and the new box.

use craft::pages::ui::{PageRangeChoices, PageRangeOptions};
use craft::pages::{PageRange, PageScope};
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Outcome as _, Show as _, ShowContainer as _};
use craft::ui::dialog::dialog_id;
use craft::ui::display::{Picture, PictureSize};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, NumberUnit, Param, ParamDialog, ParamKind};
use craft::ui::primitives::StrokeWidth;
use craft::ui::primitives::textures::{
    CachedTexture, LoadFailure, LoadedPicture, Revision, TextureState, ThumbRender, ThumbRequest, ThumbSource, ThumbnailOptions, Thumbnails,
};
use craft::ui::runtime::env::{Env, UnitKind, WordsOverride, with_env};
use egui::{CornerRadius, Rect, Stroke, pos2, vec2};
use pdfcraft_engine::{BoxSpec, DocId, Edit, PageBox};
use std::sync::Arc;

use crate::PdfCraftApp;
use crate::units::Unit;

/// The dialog's key.
const KEY: &str = "page.boxes";

/// The margin rows' keys, in the draft's order: left, bottom, right, top.
const MARGIN_KEYS: [&str; 4] = ["left", "bottom", "right", "top"];

/// The boxes the dialog offers, with the id of each in the choice row and its name.
const BOXES: [(PageBox, &str, &str); 5] = [
    (PageBox::Crop, "crop", "CropBox"),
    (PageBox::Trim, "trim", "TrimBox"),
    (PageBox::Bleed, "bleed", "BleedBox"),
    (PageBox::Art, "art", "ArtBox"),
    (PageBox::Media, "media", "MediaBox"),
];

/// The framework's unit of a length unit of the app.
pub(crate) fn unit_kind(unit: Unit) -> UnitKind {
    match unit {
        Unit::Inches => UnitKind::Inches,
        Unit::Millimetres => UnitKind::Millimetres,
        Unit::Centimetres => UnitKind::Centimetres,
        Unit::Points => UnitKind::Points,
    }
}

/// The unit's id in the unit choice row.
fn unit_id(unit: Unit) -> &'static str {
    match unit {
        Unit::Inches => "in",
        Unit::Millimetres => "mm",
        Unit::Centimetres => "cm",
        Unit::Points => "pt",
    }
}

/// Dialog state. Margins are kept in physical points (1/72 in): left, bottom, right, top. A page with
/// `/UserUnit` counts each user-space unit as that many points, so they are converted per page.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxesDraft {
    pub which: PageBox,
    pub unit: Unit,
    pub margins: [f64; 4],
    pub range: PageRange,
    /// The page and box the margins were seeded from when the dialog opened.
    pub seeded: Option<(usize, PageBox)>,
    /// The crop rectangle the dialog was opened from, if it was (#5695). `None` when it was opened from the menu or by a
    /// double-click, which are for the current page.
    pub drawn: Option<DrawnCrop>,
}

/// Where a crop rectangle was drawn: the dialog it opens is for that page of that document as it was then. Its margins
/// are measured on that page, so another document coming forward, or any edit to this one (pages moved, deleted or
/// inserted, the page's boxes changed), closes the dialog: OK never crops a different page to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawnCrop {
    pub doc: DocId,
    /// The page (0-based) the rectangle was drawn on.
    pub page: usize,
    /// The document's edit generation when it was drawn.
    pub generation: u64,
}

impl Default for BoxesDraft {
    fn default() -> Self {
        Self { which: PageBox::Crop, unit: Unit::Inches, margins: [0.0; 4], range: PageRange::default(), seeded: None, drawn: None }
    }
}

impl BoxesDraft {
    /// Seeds the draft from a rectangle drawn on `page` with the Crop tool: the crop box of that page alone, its margins
    /// measured in from `media` (both in user space) and kept in physical points by the page's `user_unit`, as
    /// [`page_margins`] does, so they can be fine-tuned before anything is cropped (#5695). An edge of the rectangle past
    /// the media box gives a zero margin, as the crop box can't reach past it, and a coordinate that is not a number
    /// gives zero too, never a margin the engine refuses.
    pub fn seed_crop_rect(&mut self, page: usize, media: [f64; 4], rect: [f64; 4], user_unit: f64, unit: Unit) {
        let user_unit = if user_unit.is_finite() && user_unit > 0.0 { user_unit } else { 1.0 };
        let m = [media[0].min(media[2]), media[1].min(media[3]), media[0].max(media[2]), media[1].max(media[3])];
        let r = [rect[0].min(rect[2]), rect[1].min(rect[3]), rect[0].max(rect[2]), rect[1].max(rect[3])];
        self.which = PageBox::Crop;
        self.unit = unit;
        self.range.scope = PageScope::Current;
        self.margins = [r[0] - m[0], r[1] - m[1], m[2] - r[2], m[3] - r[3]]
            .map(|v| if v.is_finite() { (v.max(0.0) * user_unit * 100.0).round() / 100.0 } else { 0.0 });
        self.seeded = Some((page, PageBox::Crop));
    }

    /// The edit setting the box on `pages` (0-based). `user_units` is each page's `/UserUnit` (points
    /// per user-space unit): the margins are physical, the page box is written in user space, so pages
    /// with different units get their own margins in one undo step.
    pub fn edit(&self, pages: Vec<usize>, user_units: &[f64]) -> Edit {
        if self.margins.iter().all(|m| *m == 0.0) && self.which != PageBox::Media {
            return Edit::SetPageBox { pages, which: self.which, spec: BoxSpec::Remove };
        }
        let unit_of = |p: usize| user_units.get(p).copied().filter(|u| *u > 0.0).unwrap_or(1.0);
        let mut groups: Vec<(f64, Vec<usize>)> = Vec::new();
        for p in pages {
            let u = unit_of(p);
            match groups.iter_mut().find(|(g, _)| *g == u) {
                Some((_, v)) => v.push(p),
                None => groups.push((u, vec![p])),
            }
        }
        let mut edits: Vec<Edit> = groups
            .into_iter()
            .map(|(u, pages)| Edit::SetPageBox { pages, which: self.which, spec: BoxSpec::Margins(self.margins.map(|m| m / u)) })
            .collect();
        if edits.len() == 1 {
            return edits.remove(0);
        }
        // Worded as the single edit is (`Edit::label`), so one undo step reads the same either way.
        let label = if self.which == PageBox::Crop { "Crop pages" } else { "Set page boxes" };
        Edit::Batch { label: label.into(), edits }
    }
}

/// The margins (left, bottom, right, top) of `which` inside the media box, in physical points: the
/// page's user-space differences times its `/UserUnit`, so the dialog shows what is written back.
fn page_margins(b: &[[f64; 4]; 5], which: PageBox, user_unit: f64) -> [f64; 4] {
    let (m, x) = (b[0], b[box_index(which)]);
    if which == PageBox::Media {
        return [0.0; 4];
    }
    [x[0] - m[0], x[1] - m[1], m[2] - x[2], m[3] - x[3]].map(|v| (v.max(0.0) * user_unit * 100.0).round() / 100.0)
}

fn box_index(b: PageBox) -> usize {
    match b {
        PageBox::Media => 0,
        PageBox::Crop => 1,
        PageBox::Bleed => 2,
        PageBox::Trim => 3,
        PageBox::Art => 4,
    }
}

/// The margins the rows of `f` hold, in points.
fn margins_of(f: &DialogFields) -> [f64; 4] {
    MARGIN_KEYS.map(|k| f.number(k).unwrap_or(0.0).max(0.0))
}

fn fitted_page(rect: Rect, media: [f64; 4]) -> (Rect, f32) {
    let (w, h) = ((media[2] - media[0]).max(1.0), (media[3] - media[1]).max(1.0));
    let s = (rect.width() / w as f32).min(rect.height() / h as f32);
    (Rect::from_center_size(rect.center(), vec2(w as f32 * s, h as f32 * s)), s)
}

fn crop_frame(page: Rect, margins: [f64; 4], points_per_pixel: f64) -> Rect {
    let [l, bo, ri, to] = margins.map(|v| (v / points_per_pixel) as f32);
    Rect::from_min_max(pos2(page.left() + l, page.top() + to), pos2(page.right() - ri, page.bottom() - bo))
}

/// Render the full sheet so the preview can also reveal content outside an old crop.
#[derive(Clone)]
struct CropPicture {
    key: (DocId, u64, usize),
    bytes: Arc<Vec<u8>>,
    config: pdfcraft_render::RenderConfig,
    media: [f64; 4],
    unit: f64,
    needs_uncrop: bool,
}

fn uncropped_page(bytes: Arc<Vec<u8>>, page: usize, media: [f64; 4], config: &mut pdfcraft_render::RenderConfig) -> Result<Arc<Vec<u8>>, String> {
    use pdfcraft_cos::{Document, Object};
    let src = Document::open_with_password(bytes, config.password.as_deref()).map_err(|e| e.to_string())?;
    let (mut out, objects) = pdfcraft_engine::preview_page(&src, page).map_err(|e| e.to_string())?;
    let object = pdfcraft_model::pages(&out).first().ok_or("Missing preview page")?.obj;
    // Full saves renumber the imported objects a second time. Carry only requested
    // display references through that save in a private dictionary on the temporary page.
    let mut refs = pdfcraft_cos::Dict::new();
    let mut remember = |n: i32, g: i32| {
        if let (Ok(num), Ok(generation)) = (n.try_into(), g.try_into())
            && let Some(&copy) = objects.get(&pdfcraft_cos::ObjRef { num, generation })
        {
            refs.set(format!("{n}_{g}").into_bytes(), Object::Ref(copy));
        }
    };
    for &(n, g, _) in config.layers.iter().chain(config.annotations.iter()) {
        remember(n, g);
    }
    for &(a, b, c, d) in config.appearances.iter() {
        remember(a, b);
        remember(c, d);
    }
    let has_refs = refs.iter().next().is_some();
    const IDS: &[u8] = b"PDFMATsPreviewRefs";
    out.update_dict(object, |dict| {
        dict.set(b"CropBox".to_vec(), Object::Array(media.into_iter().map(Object::Real).collect()));
        dict.set(b"Rotate".to_vec(), 0);
        if has_refs {
            dict.set(IDS.to_vec(), Object::Dict(refs));
        }
    })
    .map_err(|e| e.to_string())?;
    let bytes = Arc::new(pdfcraft_cos::write_full(&out, &Default::default()).map_err(|e| e.to_string())?);
    config.password = None;
    if !has_refs {
        config.layers = Default::default();
        config.annotations = Default::default();
        config.appearances = Default::default();
        return Ok(bytes);
    }
    let saved = Document::open(bytes.clone()).map_err(|e| e.to_string())?;
    let page = pdfcraft_model::pages(&saved).first().ok_or("Missing preview page")?.obj;
    let obj = saved.get(page);
    let ids = obj.as_dict().and_then(|d| d.get(IDS)).and_then(Object::as_dict).ok_or("Missing preview references")?;
    let remap = |n: i32, g: i32| {
        let id = ids.reference(format!("{n}_{g}").as_bytes())?;
        Some((i32::try_from(id.num).ok()?, i32::from(id.generation)))
    };
    let visibility = |&(n, g, visible): &(i32, i32, bool)| remap(n, g).map(|(n, g)| (n, g, visible));
    config.layers = Arc::new(config.layers.iter().filter_map(visibility).collect());
    config.annotations = Arc::new(config.annotations.iter().filter_map(visibility).collect());
    config.appearances = Arc::new(
        config
            .appearances
            .iter()
            .filter_map(|&(a, b, c, d)| {
                let (a, b) = remap(a, b)?;
                let (c, d) = remap(c, d)?;
                Some((a, b, c, d))
            })
            .collect(),
    );
    Ok(bytes)
}

impl ThumbSource<usize> for CropPicture {
    fn revision(&self, _: &usize, request: &ThumbRequest) -> Revision {
        Revision::of(&(self.key, request.side, &*self.config.layers, self.config.hide_comments, &*self.config.annotations, &*self.config.appearances))
    }

    fn render(&self, page: &usize, request: &ThumbRequest) -> ThumbRender {
        let (source, page, side) = (self.clone(), *page, request.side);
        ThumbRender::Later(Box::new(move |cancel| {
            if cancel.is_cancelled() {
                return Err(LoadFailure::Missing);
            }
            let mut config = source.config.on_screen();
            let (render_bytes, page) = if source.needs_uncrop {
                let bytes = uncropped_page(source.bytes, page, source.media, &mut config).map_err(LoadFailure::Message)?;
                (bytes, 0)
            } else {
                (source.bytes, page)
            };
            if cancel.is_cancelled() {
                return Err(LoadFailure::Missing);
            }
            let [x0, y0, x1, y1] = source.media;
            let scale = f64::from(side) / ((x1 - x0).max(y1 - y0) * source.unit).max(1.0);
            let mut renderer = pdfcraft_render::PageRenderer::new(render_bytes, config);
            let out = renderer.render(pdfcraft_render::RenderRequest { page, scale: scale as f32, preview: true, ..Default::default() });
            if let Some(error) = out.error {
                return Err(LoadFailure::Message(error));
            }
            if out.width == 0 || out.height == 0 {
                return Err(LoadFailure::Unreadable);
            }
            Ok(LoadedPicture::Image(crate::canvas::texture_image([out.width as usize, out.height as usize], out.rgba)))
        }))
    }
}

fn paint_preview(cx: &craft::ui::primitives::ContentPainterCx<'_>, page: Rect, inner: Rect, texture: Option<&CachedTexture>) {
    cx.painter.rect_filled(page, CornerRadius::ZERO, egui::Color32::WHITE);
    if let Some(texture) = texture {
        cx.painter.image(texture.id, page, texture.uv(), egui::Color32::WHITE);
    }
    cx.painter.rect_stroke(
        page,
        CornerRadius::ZERO,
        Stroke::new(cx.stroke_width(StrokeWidth::Thin), egui::Color32::from_gray(120)),
        egui::StrokeKind::Outside,
    );
    if inner.is_positive() {
        for outside in [
            Rect::from_min_max(page.min, pos2(page.right(), inner.top())),
            Rect::from_min_max(pos2(page.left(), inner.bottom()), page.max),
            Rect::from_min_max(pos2(page.left(), inner.top()), pos2(inner.left(), inner.bottom())),
            Rect::from_min_max(pos2(inner.right(), inner.top()), pos2(page.right(), inner.bottom())),
        ] {
            cx.painter.rect_filled(outside.intersect(page), CornerRadius::ZERO, egui::Color32::from_black_alpha(100));
        }
        cx.painter.rect_stroke(
            inner,
            CornerRadius::ZERO,
            Stroke::new(cx.stroke_width(StrokeWidth::Medium), egui::Color32::from_rgb(38, 115, 230)),
            egui::StrokeKind::Middle,
        );
    }
}

fn drag_preview(ui: &mut egui::Ui, response: &egui::Response, fields: &mut DialogFields, page: Rect, inner: Rect, points_per_pixel: f64) {
    if !inner.is_positive() || !points_per_pixel.is_finite() || points_per_pixel <= 0.0 {
        return;
    }
    let hit = Env::of(ui).hit_reach().max(4.0);
    let edges = [
        Rect::from_min_max(inner.left_top(), inner.left_bottom()),
        Rect::from_min_max(inner.left_bottom(), inner.right_bottom()),
        Rect::from_min_max(inner.right_top(), inner.right_bottom()),
        Rect::from_min_max(inner.left_top(), inner.right_top()),
    ];
    let margins = margins_of(fields);
    for (index, edge) in edges.into_iter().enumerate() {
        let horizontal = index % 2 == 1;
        let cursor = if horizontal { egui::CursorIcon::ResizeVertical } else { egui::CursorIcon::ResizeHorizontal };
        let drag =
            ui.interact(edge.expand(hit).intersect(response.rect), response.id.with(index), egui::Sense::drag()).on_hover_and_drag_cursor(cursor);
        if drag.dragged()
            && let Some(pointer) = drag.interact_pointer_pos()
        {
            let distance = match index {
                0 => pointer.x - page.left(),
                1 => page.bottom() - pointer.y,
                2 => page.right() - pointer.x,
                _ => pointer.y - page.top(),
            };
            let span = if horizontal { page.height() } else { page.width() };
            let limit = (f64::from(span) * points_per_pixel - margins[(index + 2) % 4] - 1.0).clamp(0.0, 10_000.0);
            fields.set(MARGIN_KEYS[index], (f64::from(distance) * points_per_pixel).clamp(0.0, limit));
        }
    }
}

/// The dialog's size when it first opens, and the least it can be resized to; the window may make it smaller, and
/// then the body scrolls. At 420 wide the title and fields take 445 above the preview and the footer 58 below it, so
/// 640 leaves the preview its least height with a little to spare.
const DIALOG_SIZE: egui::Vec2 = vec2(560.0, 860.0);
const DIALOG_LEAST: egui::Vec2 = vec2(420.0, 640.0);

/// The least height of the preview: under it the dialog's body scrolls instead.
const PREVIEW_LEAST: f32 = 120.0;

/// Where the dialog's body ends on screen, as the footer of the last pass found it: the top of the footer's content
/// less the section gap the dialog keeps above it. Kept in the context's memory under the dialog's layer, so the
/// preview, which is laid out before the footer, reads it in the next pass; until then the preview takes its least
/// height.
fn body_end_id(layer: egui::LayerId) -> egui::Id {
    layer.id.with("page.boxes.body_end")
}

/// The footer step of the dialog: records where its body ends for the preview's next pass, and asks for that pass
/// when the end moved, so the preview takes the room on first open and after a resize without waiting for input.
fn note_body_end(ui: &egui::Ui, footer_top: f32) {
    if ui.is_sizing_pass() || !footer_top.is_finite() {
        return;
    }
    let end = footer_top - Env::of(ui).tokens.space.gap.section;
    let id = body_end_id(ui.layer_id());
    let before = ui.ctx().data_mut(|d| {
        let before = d.get_temp::<f32>(id);
        d.insert_temp(id, end);
        before
    });
    if body_end_moved(before, end) {
        ui.ctx().request_repaint();
    }
}

/// Whether the body's end moved from `before` by enough to change the preview's slot, which is in whole points.
fn body_end_moved(before: Option<f32>, end: f32) -> bool {
    before.is_none_or(|before| (before - end).abs() >= 0.5)
}

/// The preview's slot: `width` wide and as tall as the body has `left` under the fields, at least `PREVIEW_LEAST`.
/// The painter fits the page inside it.
fn preview_slot(width: f32, left: f32) -> ThumbAspect {
    let height = if left.is_finite() { left.max(PREVIEW_LEAST) } else { PREVIEW_LEAST };
    // Down to whole points, so a slot that starts between pixels doesn't run past the body's end and scroll it.
    let side = |v: f32| if v.is_finite() { v.floor().clamp(1.0, 65535.0) as u16 } else { 1 };
    ThumbAspect::new(side(width), side(height))
}

/// The rows of the dialog for a document of `count` pages with `current` on screen; `media` is the current page's
/// media box and `page_unit` its `/UserUnit`.
fn params(count: usize, current: usize, picture: Option<CropPicture>) -> Vec<Param> {
    let boxes = BOXES.iter().map(|(_, id, name)| (id.to_string(), (*name).into())).collect();
    let units: Vec<NumberUnit> = Unit::ALL.iter().map(|u| NumberUnit::new(unit_id(*u), unit_kind(*u), u.label(), 1.0 / u.per_point())).collect();
    let unit_choices = Unit::ALL.iter().map(|u| (unit_id(*u).to_string(), u.label().into())).collect();
    let mut rows = vec![
        Param::new("box", tl!("Box"), ParamKind::choice(boxes, Some("crop".to_string()))),
        Param::new("unit", tl!("Units"), ParamKind::choice(unit_choices, Some(unit_id(Unit::Inches).to_string()))),
    ];
    for (label, key) in [(tl!("Top"), "top"), (tl!("Bottom"), "bottom"), (tl!("Left"), "left"), (tl!("Right"), "right")] {
        rows.push(Param::number_in_units(key, label, 0.0, 1.0, 3, "unit", units.clone()).bounds(Some(0.0), Some(10_000.0)));
    }
    rows.push(
        Param::custom("zero", "", |ui, fields, _| {
            let out = Button::new(tl!("Set to zero")).show(ui);
            if out.clicked() {
                for key in MARGIN_KEYS {
                    fields.set(key, 0.0);
                }
            }
            out.response.clone()
        })
        .full_width()
        .companions(MARGIN_KEYS),
    );
    rows.push(
        Param::custom("range", tl!("Pages"), move |ui, fields, _| {
            use craft_i18n::{Word, WordRows};
            // The catalog's page-range templates predate the library's placeholder names.
            let rows = WordRows::new()
                .row(Word::keyed("pageRangeOptions.currentPage", "Current page ({page})"), tl!("Current page ({n})").replace("{n}", "{page}"))
                .row(Word::keyed("pageRangeOptions.ofCount", "of {count}"), tl!("of {pages}").replace("{pages}", "{count}"));
            let range = PageRangeOptions::value(fields, "range").unwrap_or_default();
            let shown = with_env(
                ui,
                |scope| scope.words = Some(WordsOverride::Overlay(rows)),
                |ui| PageRangeOptions::new(tl!("Pages"), range, count).choices(PageRangeChoices::CurrentFromTo).current(current).show(ui),
            );
            if let Some(range) = shown.changed {
                fields.set("range", PageRangeOptions::field_value(&range));
            }
            shown.response
        })
        .opens_with(PageRangeOptions::field_value(&PageRange::default())),
    );
    if let Some(picture) = picture {
        let label = crate::i18n::fmt(tl!("Page {label}"), &[("label", &(current + 1).to_string())]);
        rows.push(
            Param::custom("preview", "", move |ui, fields, _| {
                // The row gives a picture no width to fill; a stack across the row does.
                let label = label.clone();
                Stack::new()
                    .fill_width()
                    .show(ui, |ui, _| {
                        // A row is laid out at the size it measured, so the room left is read from where the footer
                        // of the last pass found the body's end.
                        let end = ui.ctx().data(|d| d.get_temp::<f32>(body_end_id(ui.layer_id())));
                        let left = end.map_or(f32::INFINITY, |end| end - ui.cursor().top());
                        let aspect = preview_slot(ui.available_width(), left);
                        let request = ThumbRequest::for_cell(800.0, ui.ctx().pixels_per_point());
                        let store = Thumbnails::<usize>::in_context(ui.ctx(), "crop-preview", ThumbnailOptions::new().max_side(request.side));
                        let state = store.state(ui.ctx(), &picture, &current, &request, craft::host::queue::Priority::VISIBLE);
                        let texture = state.shown();
                        let margins = margins_of(fields);
                        let preview = Picture::painter(label.clone(), aspect, |cx, rect| {
                            let (page, s) = fitted_page(rect, picture.media);
                            let inner = crop_frame(page, margins, picture.unit / f64::from(s));
                            paint_preview(cx, page, inner, texture.as_ref());
                        })
                        .extent(PictureSize::Fill)
                        .show(ui);
                        let response = preview.response();
                        let (page, s) = fitted_page(response.rect, picture.media);
                        let points_per_pixel = picture.unit / f64::from(s);
                        drag_preview(ui, response, fields, page, crop_frame(page, margins, points_per_pixel), points_per_pixel);
                        if texture.is_none() {
                            let message = match state {
                                TextureState::Failed { .. } => crate::i18n::fmt(tl!("Preview unavailable: {e}"), &[("e", label.as_str())]),
                                _ => tl!("Loading…").to_owned(),
                            };
                            craft::ui::display::Text::new(message).show_at(ui, page.shrink(8.0));
                        }
                    })
                    .output
            })
            .full_width()
            .companions(MARGIN_KEYS),
        );
    }
    rows
}

impl PdfCraftApp {
    /// Opens Set Page Boxes over the active document; `current_only` starts on the current page alone.
    pub(crate) fn open_page_boxes(&mut self, ctx: &egui::Context, current_only: bool) {
        let Some((i, id)) = self.active_ids() else { return };
        let current = self.views[i].current();
        let Some(doc) = self.session.get(id) else { return };
        let page = doc.page_boxes().get(current).copied();
        let page_unit = doc.page_user_unit(current);
        let d = &mut self.boxes_draft;
        // For the current page, not a rectangle drawn before.
        d.drawn = None;
        // Opening the dialog starts in the unit chosen in Preferences.
        d.unit = self.units;
        if let Some(b) = page {
            d.margins = page_margins(&b, d.which, page_unit);
        }
        d.seeded = Some((current, d.which));
        if current_only {
            d.range.scope = PageScope::Current;
        }
        self.show_page_boxes(ctx, id, current);
    }

    /// Opens Set Page Boxes on a rectangle drawn with the Crop tool on `page` of `doc` (`rect` in that page's user
    /// space): the crop box of that page, with the margins the rectangle makes, to adjust before OK crops it (#5695).
    /// The dialog is for that page of that document as it is now; [`page_boxes_pass`](Self::page_boxes_pass) closes it
    /// once either changes. Nothing opens when the page is not there.
    pub(crate) fn open_page_boxes_for_rect(&mut self, ctx: &egui::Context, doc: DocId, page: usize, rect: [f64; 4]) {
        let Some(d) = self.session.get(doc) else { return };
        let Some(media) = d.page_boxes().get(page).map(|b| b[0]) else { return };
        let (user_unit, generation) = (d.page_user_unit(page), d.edit_generation());
        let units = self.units;
        self.boxes_draft.seed_crop_rect(page, media, rect, user_unit, units);
        self.boxes_draft.drawn = Some(DrawnCrop { doc, page, generation });
        self.show_page_boxes(ctx, doc, page);
    }

    /// Whether a crop rectangle's dialog still has its page: its document is the active one and unedited since.
    fn drawn_crop_holds(&self, drawn: DrawnCrop) -> bool {
        self.active_ids().map(|(_, id)| id) == Some(drawn.doc)
            && self.session.get(drawn.doc).is_some_and(|d| d.edit_generation() == drawn.generation && drawn.page < d.info.pages.len())
    }

    /// Shows the dialog for `page` of `doc` from the draft as it stands.
    fn show_page_boxes(&mut self, ctx: &egui::Context, id: DocId, current: usize) {
        let Some(doc) = self.session.get(id) else { return };
        let boxes = doc.page_boxes();
        let count = boxes.len().max(1);
        let page = boxes.get(current).copied();
        let page_unit = doc.page_user_unit(current);
        let d = &self.boxes_draft;
        let mut fields = DialogFields::new();
        fields.set("box", BOXES.iter().find(|(b, ..)| *b == d.which).map_or("crop", |(_, id, _)| *id));
        fields.set("unit", unit_id(d.unit));
        for (key, v) in MARGIN_KEYS.iter().zip(d.margins) {
            fields.set(*key, v);
        }
        fields.set("range", PageRangeOptions::field_value(&d.range));
        let rotated = doc.info.pages.get(current).is_some_and(|p| p.rotation != 0);
        let picture = page.map(|b| CropPicture {
            key: (id, doc.edit_generation(), current),
            bytes: doc.display.clone(),
            config: self.session.render_config(id).unwrap_or_default(),
            media: b[0],
            unit: page_unit,
            needs_uncrop: b[1] != b[0] || rotated,
        });
        let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
            // Resizable, so the preview, which fills the room under the fields, grows with it.
            ParamDialog::new(KEY, tl!("Set Page Boxes"), params(count, current, picture.clone())).values(Bind::bound(fields)).shaped(|dialog| {
                dialog
                    .resizable(true)
                    .overlay(|overlay| overlay.size(DIALOG_SIZE).min_size(DIALOG_LEAST))
                    .footer(|ui, footer| note_body_end(ui, footer.dialog().rect.top()))
            })
        });
        crate::dialogs::host::open(self, dialog);
    }

    /// Sets the boxes when the dialog was answered with OK. A dialog opened from a crop rectangle closes, setting
    /// nothing, once its page may no longer be the one drawn on (see [`DrawnCrop`]); it is never moved to another page.
    pub(crate) fn page_boxes_pass(&mut self, ctx: &egui::Context) {
        let key = dialog_id(KEY);
        if let Some(drawn) = self.boxes_draft.drawn
            && !self.drawn_crop_holds(drawn)
        {
            self.boxes_draft.drawn = None;
            self.boxes_draft.seeded = None;
            self.dialogs.cancel_by_id(ctx, key);
            // An OK given in this very pass is for a page that is no longer there as it was drawn.
            let _ = self.dialogs.take_by_id::<HostedParamDialog>(key);
            return;
        }
        let Some(answer) = self.dialogs.take_by_id::<HostedParamDialog>(key) else {
            if self.dialogs.get_by_id::<HostedParamDialog>(key).is_none() {
                // Closed without an answer: opened again by any route, it is for the current page.
                self.boxes_draft.drawn = None;
            }
            return;
        };
        // However it closed, the rectangle is used up.
        let drawn = self.boxes_draft.drawn.take();
        let Some(result) = answer.ok() else { return };
        let Some((i, id)) = self.active_ids() else { return };
        let (count, user_units) = self.session.get(id).map_or((0, Vec::new()), |d| (d.info.pages.len(), d.page_user_units()));
        // The page the dialog was for: the one the rectangle was drawn on (checked above), else the current one.
        let current = drawn.map_or_else(|| self.views[i].current(), |d| d.page);
        let f = &result.fields;
        let d = &mut self.boxes_draft;
        if let Some((b, ..)) = BOXES.iter().find(|(_, id, _)| Some(*id) == f.text("box")) {
            d.which = *b;
        }
        if let Some(u) = Unit::ALL.iter().find(|u| Some(unit_id(**u)) == f.text("unit")) {
            d.unit = *u;
        }
        d.margins = margins_of(f);
        if let Some(range) = PageRangeOptions::value(f, "range") {
            d.range = range;
        }
        let pages = d.range.pages(count, current, &[]);
        let edit = d.edit(pages, &user_units);
        d.seeded = None;
        self.apply_edit(ctx, edit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One pass that runs the footer step with the footer at `footer_top`; whether that pass asked for another at once.
    fn footer_pass(ctx: &egui::Context, footer_top: f32) -> bool {
        pass(ctx, |ui| note_body_end(ui, footer_top))
    }

    /// One pass of `ui_fn` on a bare context; whether that pass asked for another at once.
    fn pass(ctx: &egui::Context, ui_fn: impl FnMut(&mut egui::Ui)) -> bool {
        let mut out = ctx.run_ui(egui::RawInput::default(), ui_fn);
        // No painter takes the font atlas here; a delta left in the output fails egui's drop check.
        out.textures_delta.clear();
        out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero())
    }

    /// #9076: the preview reads the body end a pass late, so storing a new one must ask for that pass; with no input
    /// after a first open, nothing else may.
    #[test]
    fn a_new_body_end_asks_for_the_pass_that_reads_it() {
        let ctx = egui::Context::default();
        for _ in 0..3 {
            footer_pass(&ctx, 500.0);
        }
        assert!(!footer_pass(&ctx, 500.0), "an unchanged end asks for nothing");
        pass(&ctx, |ui| ui.ctx().data_mut(|d| d.remove::<f32>(body_end_id(ui.layer_id()))));
        assert!(footer_pass(&ctx, 500.0), "the first end, as on first open, asks for the pass that reads it");
        // egui carries a request into the pass after it as well; the one after that is quiet again.
        footer_pass(&ctx, 500.0);
        assert!(!footer_pass(&ctx, 500.0), "the end read, nothing more is asked for");
        assert!(footer_pass(&ctx, 400.0), "a moved end, as after a resize, asks again");
        footer_pass(&ctx, 400.0);
        assert!(!footer_pass(&ctx, 400.2), "a fraction of a point does not");
    }

    #[test]
    fn zero_margins_remove_the_box_except_for_the_media_box() {
        let mut d = BoxesDraft::default();
        assert!(matches!(d.edit(vec![0, 1], &[]), Edit::SetPageBox { spec: BoxSpec::Remove, .. }));
        d.margins = [72.0, 0.0, 0.0, 0.0];
        assert!(matches!(d.edit(vec![0], &[]), Edit::SetPageBox { spec: BoxSpec::Margins(_), which: PageBox::Crop, .. }));
        d.margins = [0.0; 4];
        d.which = PageBox::Media;
        assert!(matches!(d.edit(vec![0], &[]), Edit::SetPageBox { spec: BoxSpec::Margins(_), which: PageBox::Media, .. }));
    }

    /// Two pages of 432 x 360 points, the first with `/UserUnit` 1 and the second with 2, opened in a session.
    #[test]
    fn uncrop_isolates_the_second_page_and_keeps_its_units() {
        let (session, id) = session_with_user_units();
        let doc = session.get(id).unwrap();
        let bytes = uncropped_page(doc.display.clone(), 1, [0.0, 0.0, 432.0, 360.0], &mut Default::default()).unwrap();
        let cos = pdfcraft_cos::Document::open(bytes).unwrap();
        let pages = pdfcraft_model::pages(&cos);
        assert_eq!(pages.len(), 1);
        let object = cos.get(pages[0].obj);
        let dict = object.as_dict().unwrap();
        assert_eq!(dict.int(b"UserUnit"), Some(2));
        assert_eq!(dict.int(b"Rotate"), Some(0));
        assert_eq!(pdfcraft_model::pages(&pdfcraft_cos::Document::open(doc.display.clone()).unwrap()).len(), 2);
    }

    #[test]
    fn preview_omits_other_pages_and_resets_rotation_and_crop() {
        use pdfcraft_cos::{Document, Object};
        let blank = pdfcraft_engine::Session::new().create_blank(612.0, 792.0, 2).unwrap();
        let mut cos = Document::open(blank).unwrap();
        let pages = pdfcraft_model::pages(&cos);
        let first = pages[0].obj;
        let last = pages[1].obj;
        // A repeated integer array compresses into a few bytes in an object stream.
        // Give page one a real, distinct content stream that survives compression.
        let mut body = String::new();
        for i in 0..2048 {
            use std::fmt::Write as _;
            writeln!(body, "{} {} 1 1 re f", i % 512, i / 512).unwrap();
        }
        let drawing = cos.add(Object::Stream(pdfcraft_cos::Stream::flate(pdfcraft_cos::Dict::new(), body.as_bytes())));
        cos.update_dict(first, |d| d.set(b"Contents".to_vec(), Object::Ref(drawing))).unwrap();
        cos.update_dict(last, |d| {
            d.set(b"Rotate".to_vec(), 90);
            d.set(b"CropBox".to_vec(), Object::Array(vec![Object::Int(10), Object::Int(10), Object::Int(500), Object::Int(700)]));
        })
        .unwrap();
        let original = Arc::new(pdfcraft_cos::write_full(&cos, &Default::default()).unwrap());
        let preview = uncropped_page(original.clone(), 1, [0.0, 0.0, 612.0, 792.0], &mut Default::default()).unwrap();
        assert!(preview.len() < original.len() / 2);
        let one = Document::open(preview).unwrap();
        let retained = pdfcraft_model::pages(&one);
        assert_eq!(retained.len(), 1);
        let page = one.get(retained[0].obj);
        let dict = page.as_dict().unwrap();
        assert_eq!(dict.int(b"Rotate"), Some(0));
        assert_eq!(dict.get(b"CropBox").unwrap().as_array().unwrap()[2].as_f64(), Some(612.0));
    }

    /// Generated by docs/audit/fixtures.py. Run one file per process to measure peak RSS.
    #[test]
    #[ignore = "requires PDFMATS_SCAN pointing to a synthetic scan"]
    fn measure_single_page_preview() {
        let path = std::env::var_os("PDFMATS_SCAN").expect("set PDFMATS_SCAN");
        let input = Arc::new(std::fs::read(path).unwrap());
        let src = pdfcraft_cos::Document::open(input.clone()).unwrap();
        let count = pdfcraft_model::pages(&src).len();
        drop(src);
        let start = std::time::Instant::now();
        let mut config = pdfcraft_render::RenderConfig::default();
        let preview = uncropped_page(input.clone(), count - 1, [0.0, 0.0, 612.0, 792.0], &mut config).unwrap();
        eprintln!("pages={count} input={} preview={} extraction={:?}", input.len(), preview.len(), start.elapsed());
        assert!(preview.len() < 2 * 1024 * 1024, "the preview must not contain other scans");
        let mut renderer = pdfcraft_render::PageRenderer::new(preview, config);
        let out = renderer.render(pdfcraft_render::RenderRequest { page: 0, scale: 1.0, ..Default::default() });
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!((out.width, out.height), (612, 792));
        // The source has a black square below the old crop, in the bottom left.
        let offset = (786 * 612 + 6) * 4;
        assert!(out.rgba[offset..offset + 3].iter().all(|&v| v < 32));
    }

    fn session_with_user_units() -> (pdfcraft_engine::Session, pdfcraft_engine::DocId) {
        use pdfcraft_cos::{Document as Cos, Object, SaveOptions, write_full};
        let mut session = pdfcraft_engine::Session::new();
        let blank = session.create_blank(432.0, 360.0, 2).unwrap();
        let mut cos = Cos::open(blank).unwrap();
        let second = pdfcraft_model::pages(&cos)[1].obj;
        cos.update_dict(second, |d| d.set(b"UserUnit".to_vec(), Object::Int(2))).unwrap();
        let bytes = write_full(&cos, &SaveOptions::default()).unwrap();
        let id = session.open_new("units.pdf", std::sync::Arc::new(bytes)).unwrap();
        (session, id)
    }

    /// #7414: half an inch is 36 physical points, whatever the page's `/UserUnit`.
    #[test]
    fn physical_margins_are_converted_by_each_pages_user_unit() {
        let (mut session, id) = session_with_user_units();
        let units = session.get(id).unwrap().page_user_units();
        assert_eq!(units, [1.0, 2.0]);
        let d = BoxesDraft { which: PageBox::Crop, margins: [36.0; 4], ..Default::default() };
        session.apply(id, d.edit(vec![1], &units)).unwrap();
        let b = session.get(id).unwrap().page_boxes();
        assert_eq!(b[1][1], [18.0, 18.0, 414.0, 342.0], "UserUnit 2: 36 points are 18 user units");
        assert_eq!(b[0][1], [0.0, 0.0, 432.0, 360.0], "the page outside the range is untouched");
        session.apply(id, d.edit(vec![0], &units)).unwrap();
        assert_eq!(session.get(id).unwrap().page_boxes()[0][1], [36.0, 36.0, 396.0, 324.0], "UserUnit 1 keeps the margin as typed");
    }

    #[test]
    fn pages_with_different_user_units_get_their_own_margins_in_one_step() {
        let (mut session, id) = session_with_user_units();
        let units = session.get(id).unwrap().page_user_units();
        let d = BoxesDraft { which: PageBox::Crop, margins: [36.0; 4], ..Default::default() };
        session.apply(id, d.edit(vec![0, 1], &units)).unwrap();
        let doc = session.get(id).unwrap();
        let b = doc.page_boxes();
        assert_eq!(b[0][1], [36.0, 36.0, 396.0, 324.0]);
        assert_eq!(b[1][1], [18.0, 18.0, 414.0, 342.0]);
        assert_eq!(doc.can_undo(), Some("Crop pages"));
        session.undo(id).unwrap();
        let b = session.get(id).unwrap().page_boxes();
        assert_eq!(b[0][1], [0.0, 0.0, 432.0, 360.0], "one undo restores page 1");
        assert_eq!(b[1][1], [0.0, 0.0, 432.0, 360.0], "and page 2");
    }

    #[test]
    fn the_dialog_shows_the_saved_margins_in_physical_points() {
        let (session, id) = session_with_user_units();
        let doc = session.get(id).unwrap();
        let mut boxes = doc.page_boxes()[1];
        boxes[1] = [18.0, 18.0, 414.0, 342.0];
        assert_eq!(page_margins(&boxes, PageBox::Crop, 2.0), [36.0; 4], "18 user units on a UserUnit 2 page are half an inch");
        assert_eq!(page_margins(&boxes, PageBox::Media, 2.0), [0.0; 4]);
    }

    #[test]
    fn a_drawn_crop_rectangle_seeds_margins_for_its_page_alone() {
        let mut d = BoxesDraft { which: PageBox::Trim, ..Default::default() };
        d.range.scope = PageScope::All;
        // A rectangle drawn backwards, past the media box's left edge, on an off-origin page.
        d.seed_crop_rect(3, [10.0, 20.0, 310.0, 420.0], [250.333, 380.0, -5.0, 60.0], 1.0, Unit::Millimetres);
        assert_eq!(d.which, PageBox::Crop);
        assert_eq!(d.unit, Unit::Millimetres);
        assert_eq!(d.range.scope, PageScope::Current);
        assert_eq!(d.range.pages(5, 3, &[]), [3], "the page drawn on alone");
        assert_eq!(d.margins, [0.0, 40.0, 59.67, 40.0]);
        assert_eq!(d.seeded, Some((3, PageBox::Crop)));
        assert_eq!(d.edit(vec![3], &[]), Edit::SetPageBox { pages: vec![3], which: PageBox::Crop, spec: BoxSpec::Margins([0.0, 40.0, 59.67, 40.0]) });
        // A coordinate that is not a number never gives a margin the engine refuses.
        d.seed_crop_rect(0, [0.0, 0.0, 300.0, 400.0], [f64::NAN, 10.0, 290.0, f64::INFINITY], f64::NAN, Unit::Points);
        assert!(d.margins.iter().all(|m| m.is_finite() && *m >= 0.0), "{:?}", d.margins);
        // On a `/UserUnit` 2 page the margins are physical points, and the edit writes the rectangle back.
        d.seed_crop_rect(1, [0.0, 0.0, 432.0, 360.0], [18.0, 18.0, 414.0, 342.0], 2.0, Unit::Points);
        assert_eq!(d.margins, [36.0; 4]);
        assert_eq!(d.edit(vec![1], &[1.0, 2.0]), Edit::SetPageBox { pages: vec![1], which: PageBox::Crop, spec: BoxSpec::Margins([18.0; 4]) });
    }
}
