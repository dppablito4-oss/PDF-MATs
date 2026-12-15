use craft::print::ui::{PrintSheet, SheetContent, SheetPage};
use craft_ui::runtime::env::Env;
use egui::{Align, Color32, CornerRadius, Key, Layout, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

use super::{MODE_TILE_FOCUS_FILTER, PosterOverview, token_color};

/// Paints the live print sheet preview inside a well and returns the drawn paper size in physical pixels.
fn paint_sheet_preview(ui: &mut Ui, sheet: &PrintSheet, grayscale: bool, height: f32, accessible_label: &str) -> Option<[u32; 2]> {
    let width = ui.available_width().max(180.0);
    let desired = vec2(width, height);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::hover());
    ui.ctx().accesskit_node_builder(response.id, |b| {
        b.set_role(egui::accesskit::Role::Image);
        b.set_label(accessible_label.to_owned());
    });

    let env = Env::of(ui);
    let colors = &env.tokens.color;
    let well_bg = token_color(colors.surface.canvas.0);
    let well_border = Stroke::new(env.tokens.stroke.thin.max(1.0), token_color(colors.line.control_edge.0));
    let text_color = token_color(colors.text.normal.0);
    let painter = ui.painter_at(rect);

    painter.rect(rect, CornerRadius::same(3), well_bg, well_border, StrokeKind::Inside);

    if let SheetContent::Message(message) = &sheet.content {
        let text = message.as_str();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(8.0)), |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(text).color(text_color));
            });
        });
        return None;
    }

    if !(sheet.paper.x > 0.0 && sheet.paper.y > 0.0) {
        return None;
    }

    let pad = 10.0;
    let inner = rect.shrink(pad);
    if !(inner.width() > 4.0 && inner.height() > 4.0) {
        return None;
    }
    let scale = (inner.width() / sheet.paper.x).min(inner.height() / sheet.paper.y);
    let paper_size = sheet.paper * scale;
    let paper_rect = Rect::from_center_size(inner.center(), paper_size);
    let to_screen = |p: Pos2| pos2(paper_rect.min.x + p.x * scale, paper_rect.min.y + p.y * scale);
    let rect_to_screen = |r: Rect| Rect::from_min_max(to_screen(r.min), to_screen(r.max));

    // Printed paper is white in every theme; content drawn on paper uses dark ink for >= 4.5:1 contrast.
    painter.rect_filled(paper_rect, 0.0, Color32::WHITE);

    let tint = if grayscale { Color32::from_gray(235) } else { Color32::WHITE };
    let paper_placeholder_ink = Color32::from_gray(35);
    if let SheetContent::Pages(pages) = &sheet.content {
        let clipped = ui.painter_at(paper_rect.intersect(rect));
        for page in pages {
            paint_sheet_page(&clipped, page, &to_screen, tint, paper_placeholder_ink);
        }
    }

    let border_stroke = Stroke::new(1.0, Color32::from_gray(60));
    for border in &sheet.borders {
        painter.rect_stroke(rect_to_screen(*border), 0.0, border_stroke, StrokeKind::Inside);
    }
    let cut_stroke = Stroke::new(0.75, Color32::from_gray(110));
    for [from, to] in &sheet.cuts {
        painter.line_segment([to_screen(*from), to_screen(*to)], cut_stroke);
    }
    painter.rect_stroke(paper_rect, 0.0, Stroke::new(1.0, Color32::from_gray(85)), StrokeKind::Outside);

    let ppp = ui.ctx().pixels_per_point();
    let px_w = (paper_rect.width() * ppp).round().max(1.0) as u32;
    let px_h = (paper_rect.height() * ppp).round().max(1.0) as u32;
    Some([px_w, px_h])
}

pub(super) fn paint_previews(
    ui: &mut Ui,
    sheet: &PrintSheet,
    overview: Option<&PosterOverview>,
    grayscale: bool,
    height: f32,
    accessible_name: &str,
) -> (Option<[u32; 2]>, Option<usize>) {
    let Some(overview) = overview else {
        return (paint_sheet_preview(ui, sheet, grayscale, height, accessible_name), None);
    };
    let overview_width = 180.0;
    let sheet_width = ui.available_width() - overview_width - ui.spacing().item_spacing.x;
    if sheet_width < 200.0 {
        let paper = paint_sheet_preview(ui, sheet, grayscale, (height - 112.0).clamp(185.0, 305.0), accessible_name);
        ui.add_space(5.0);
        return (paper, paint_poster_overview(ui, overview, grayscale));
    }
    ui.horizontal_top(|ui| {
        let paper = ui
            .allocate_ui_with_layout(vec2(sheet_width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(sheet_width);
                paint_sheet_preview(ui, sheet, grayscale, height, accessible_name)
            })
            .inner;
        let selected = ui
            .allocate_ui_with_layout(vec2(overview_width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(overview_width);
                paint_poster_overview(ui, overview, grayscale)
            })
            .inner;
        (paper, selected)
    })
    .inner
}

/// Paints the compact Poster overview showing all tiles from the exact same `PosterTile` geometry.
/// Returns `Some(sheet_index)` when the user selects another tile by click or keyboard arrows.
fn paint_poster_overview(ui: &mut Ui, overview: &PosterOverview, grayscale: bool) -> Option<usize> {
    let tile = overview.tile;
    let (mw, mh) = tile.mosaic_size;
    if !(mw.is_finite() && mh.is_finite() && mw > 0.0 && mh > 0.0 && tile.cols > 0 && tile.rows > 0) {
        return None;
    }

    let cols_s = tile.cols.to_string();
    let rows_s = tile.rows.to_string();
    let row_s = (tile.row + 1).to_string();
    let col_s = (tile.col + 1).to_string();
    let visible_label = crate::i18n::fmt(
        tl!("Poster overview ({cols} × {rows} — Row {row}, Col {col})"),
        &[("cols", &cols_s), ("rows", &rows_s), ("row", &row_s), ("col", &col_s)],
    );
    let env = Env::of(ui);
    let colors = &env.tokens.color;
    let normal_ink = token_color(colors.text.normal.0);
    let well_bg = token_color(colors.surface.canvas.0);
    let edge = token_color(colors.line.control_edge.0);
    let accent = token_color(colors.accent.solid.0);
    let on_accent = token_color(colors.text.on_accent.0);
    let thin = env.tokens.stroke.thin.max(1.0);

    ui.label(RichText::new(&visible_label).small().strong().color(normal_ink));

    let width = ui.available_width().max(180.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 86.0), Sense::click());
    let accessible_label = crate::i18n::fmt(tl!("{label}. Use arrow keys or click a tile to preview it."), &[("label", &visible_label)]);
    ui.ctx().accesskit_node_builder(response.id, |b| {
        b.set_role(egui::accesskit::Role::Group);
        b.set_label(accessible_label);
    });

    let painter = ui.painter_at(rect);
    painter.rect(rect, CornerRadius::same(3), well_bg, Stroke::new(thin, edge), StrokeKind::Inside);

    let inner = rect.shrink(6.0);
    if !(inner.width() > 4.0 && inner.height() > 4.0) {
        return None;
    }
    let scale = (inner.width() / mw as f32).min(inner.height() / mh as f32);
    let mosaic_size = vec2(mw as f32 * scale, mh as f32 * scale);
    let mosaic_rect = Rect::from_center_size(inner.center(), mosaic_size);
    // Mosaic coordinates run y-up; screen coordinates run y-down.
    let to_screen = |x: f64, y: f64| pos2(mosaic_rect.min.x + x as f32 * scale, mosaic_rect.max.y - y as f32 * scale);

    painter.rect_filled(mosaic_rect, 0.0, Color32::WHITE);

    // Draw the scaled poster content (identical `content_rect` and `rotated` state as output).
    let [cx0, cy0, cx1, cy1] = tile.content_rect;
    let content_rect = Rect::from_min_max(to_screen(cx0, cy1), to_screen(cx1, cy0));
    if let Some(tex_id) = overview.texture {
        let tint = if grayscale { Color32::from_gray(235) } else { Color32::WHITE };
        let corners = if tile.rotated {
            [content_rect.left_bottom(), content_rect.left_top(), content_rect.right_top(), content_rect.right_bottom()]
        } else {
            [content_rect.left_top(), content_rect.right_top(), content_rect.right_bottom(), content_rect.left_bottom()]
        };
        let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
        let mut mesh = Mesh::with_texture(tex_id);
        for (pos, uv) in corners.into_iter().zip(uvs) {
            mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: tint });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    } else {
        painter.rect_filled(content_rect, 0.0, Color32::from_gray(232));
        painter.rect_stroke(content_rect, 0.0, Stroke::new(0.75, Color32::from_gray(140)), StrokeKind::Inside);
    }

    let (tw, th) = tile.tile_size;
    let (stepx, stepy) = (tw - tile.overlap, th - tile.overlap);
    let mut jumped = None;
    let clicked_pos = response.clicked().then(|| response.interact_pointer_pos()).flatten();
    if response.clicked() || response.has_focus() {
        ui.ctx().memory_mut(|m| m.request_focus_with_filter(response.id, MODE_TILE_FOCUS_FILTER));
    }

    let mut active_rect = None;
    for r in 0..tile.rows {
        for c in 0..tile.cols {
            let mx0 = c as f64 * stepx;
            let my1 = mh - r as f64 * stepy;
            let tile_rect = Rect::from_min_max(to_screen(mx0, my1), to_screen(mx0 + tw, my1 - th));
            if let Some(pos) = clicked_pos
                && tile_rect.contains(pos)
            {
                jumped = Some(overview.first_sheet + r * tile.cols + c);
            }
            if c == tile.col && r == tile.row {
                active_rect = Some(tile_rect);
            } else {
                painter.rect_stroke(tile_rect, 0.0, Stroke::new(0.75, Color32::from_gray(110)), StrokeKind::Inside);
                if tile_rect.width() >= 14.0 && tile_rect.height() >= 12.0 {
                    let num = (r * tile.cols + c + 1).to_string();
                    painter.text(tile_rect.center(), egui::Align2::CENTER_CENTER, num, egui::FontId::proportional(8.5), Color32::from_gray(55));
                }
            }
        }
    }

    // Highlight active tile with colour + thick outer frame + contrasting inner frame + badge.
    if let Some(active) = active_rect {
        let tint = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44);
        painter.rect_filled(active, 0.0, tint);
        painter.rect_stroke(active, 0.0, Stroke::new(2.25, accent), StrokeKind::Inside);
        if active.width() >= 8.0 && active.height() >= 8.0 {
            painter.rect_stroke(active.shrink(2.25), 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        }
        let num = (tile.row * tile.cols + tile.col + 1).to_string();
        if active.width() >= 14.0 && active.height() >= 12.0 {
            let badge = Rect::from_center_size(active.center(), vec2(active.width().min(18.0), active.height().min(13.0)));
            painter.rect_filled(badge, CornerRadius::same(2), accent);
            painter.text(badge.center(), egui::Align2::CENTER_CENTER, num, egui::FontId::proportional(9.0), on_accent);
        } else {
            painter.circle_filled(active.center(), 2.5, accent);
        }
    }

    painter.rect_stroke(mosaic_rect, 0.0, Stroke::new(1.0, Color32::from_gray(85)), StrokeKind::Outside);

    if response.has_focus() {
        painter.rect_stroke(rect, CornerRadius::same(3), Stroke::new(2.0, accent), StrokeKind::Inside);
        let (dc, dr) = ui.input(|i| {
            if i.key_pressed(Key::ArrowLeft) {
                (-1isize, 0isize)
            } else if i.key_pressed(Key::ArrowRight) {
                (1, 0)
            } else if i.key_pressed(Key::ArrowUp) {
                (0, -1)
            } else if i.key_pressed(Key::ArrowDown) {
                (0, 1)
            } else {
                (0, 0)
            }
        });
        if dc != 0 || dr != 0 {
            let nc = (tile.col as isize + dc).clamp(0, tile.cols as isize - 1) as usize;
            let nr = (tile.row as isize + dr).clamp(0, tile.rows as isize - 1) as usize;
            if nc != tile.col || nr != tile.row {
                jumped = Some(overview.first_sheet + nr * tile.cols + nc);
            }
        }
    }

    jumped
}

fn paint_sheet_page(painter: &egui::Painter, page: &SheetPage, to_screen: &impl Fn(Pos2) -> Pos2, tint: Color32, fallback_ink: Color32) {
    let corners = page.corners.map(to_screen);
    if let Some(tex_id) = page.picture {
        let mut mesh = Mesh::with_texture(tex_id);
        let uvs = [page.uv.left_top(), page.uv.right_top(), page.uv.right_bottom(), page.uv.left_bottom()];
        for (pos, uv) in corners.into_iter().zip(uvs) {
            mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: tint });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    } else {
        let rect = Rect::from_points(&corners);
        painter.rect_filled(rect, 0.0, Color32::from_gray(236));
        painter.rect_stroke(rect, 0.0, Stroke::new(0.75, Color32::from_gray(140)), StrokeKind::Inside);
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, &page.number, egui::FontId::proportional(11.0), fallback_ink);
    }
}
