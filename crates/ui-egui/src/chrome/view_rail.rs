//! Page navigation and zoom for the compact status bar and the extended view rail.
//!
//! The compact workspace follows the general pattern of a document status bar with page and view controls.
//! Reference: <https://www.foxit.com/resource-hub/user-guide/foxit-pdf-editor-for-windows/status-bar/>.

use craft::behavior::kurbo::Size;
use craft::behavior::{DockSide, IconId};
use craft::pages::PageDisplay;
use craft::theme::TypeRole;
use craft::ui::buttons::{IconButton, ToggleButton};
use craft::ui::contract::{Bind, PopupKind, Props as _, RowAlign, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::{Divider, Text};
use craft::ui::layout_components::Row;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::{env::Env, focus, measure};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;
use pdfcraft_render::PageInfo;

use crate::{DocView, PdfCraftApp};

/// Shows the rail's view cluster; nothing without an active document or a current page to view.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| controls(app, ui, false));
}

pub(super) fn show_status(app: &mut PdfCraftApp, ui: &mut Ui) {
    controls(app, ui, true);
}

fn controls(app: &mut PdfCraftApp, ui: &mut Ui, compact: bool) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let pages = &doc.info.pages;
    let rail_on_right = app.rail_side == DockSide::End;
    let Some(view) = app.views.get_mut(index) else { return };
    // Without a current page there is nothing to view or zoom.
    let Some(page) = pages.get(view.current()) else { return };
    let page_size = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));

    if compact {
        let control_width = Env::of(ui).tokens.size.control.md;
        let wide = ui.available_width() >= control_width * 17.0;
        let show_view_shortcuts = ui.available_width() >= control_width * 28.0;
        let has_previous = view.current() > 0;
        let has_next = view.current() + 1 < pages.len();
        Row::new().fill_width().align(RowAlign::SpaceBetween).show(ui, |ui, _| {
            Row::new().show(ui, |ui, _| {
                if wide {
                    IconButton::command(IconId::new("chevrons_left"), "view.first_page").enabled(has_previous).show(ui);
                }
                IconButton::command(IconId::new("chevron_left"), "view.previous_page").enabled(has_previous).show(ui);
                page_field(ui, view, pages, true);
                IconButton::command(IconId::new("chevron_right"), "view.next_page").enabled(has_next).show(ui);
                if wide {
                    IconButton::command(IconId::new("chevrons_right"), "view.last_page").enabled(has_next).show(ui);
                }
                if show_view_shortcuts {
                    Divider::vertical().show(ui);
                    IconButton::command(IconId::new("chevron_left"), "view.previous_view").show(ui);
                    IconButton::command(IconId::new("chevron_right"), "view.next_view").show(ui);
                }
            });
            Row::new().show(ui, |ui, _| {
                if show_view_shortcuts {
                    ToggleButton::command("view.layout.single").icon(IconId::new("file-text")).icon_only().show(ui);
                    ToggleButton::command("view.layout.two_up").icon(IconId::new("columns-2")).icon_only().show(ui);
                    ToggleButton::command("view.continuous").icon(IconId::new("swap_vertical")).icon_only().show(ui);
                    Divider::vertical().show(ui);
                }
                IconButton::command(IconId::new("zoom_out"), "view.zoom.out").show(ui);
                zoom_field(ui, view, page_size, true);
                IconButton::command(IconId::new("zoom_in"), "view.zoom.in").show(ui);
                fit_toggle(ui);
                display_menu(ui, view);
                if show_view_shortcuts {
                    ToggleButton::command("view.full_screen").icon(IconId::new("monitor")).icon_only().show(ui);
                }
            });
        });
        return;
    }

    page_field(ui, view, pages, false);
    IconButton::command(IconId::new("chevron_left"), "view.previous_view").show(ui);
    IconButton::command(IconId::new("chevron_right"), "view.next_view").show(ui);
    IconButton::command(IconId::new("chevron_up"), "view.previous_page").show(ui);
    IconButton::command(IconId::new("chevron_down"), "view.next_page").show(ui);
    zoom_field(ui, view, page_size, false);
    IconButton::command(IconId::new("zoom_in"), "view.zoom.in").show(ui);
    IconButton::command(IconId::new("zoom_out"), "view.zoom.out").show(ui);
    ToggleButton::command("view.full_screen").icon(IconId::new("monitor")).icon_only().show(ui);
    fit_toggle(ui);
    IconButton::command(IconId::new("rotate_cw"), "view.rotate.cw").show(ui);
    display_menu(ui, view);

    if rail_on_right {
        IconButton::command(IconId::new("panel_left"), "view.rail.left").show(ui);
    } else {
        IconButton::command(IconId::new("panel_right"), "view.rail.right").show(ui);
    }
}

fn page_field(ui: &mut Ui, view: &mut DocView, pages: &[PageInfo], compact: bool) {
    let current = view.current();
    let page_count = pages.len();
    let (field_size, caption_size) = {
        let env = Env::of(ui);
        let height = env.tokens.size.control.md;
        let width = if compact { height * 2.0 } else { ui.available_width() };
        (egui::vec2(width, height), env.tokens.typography.caption.size)
    };
    // Keep a pending selection through the status row's measuring passes.
    let measuring = measure::active(ui.ctx());
    let reselect = view.page_input_reselect;
    let input_id = view.page_input_id();
    let (field_rect, _) = ui.allocate_exact_size(field_size, egui::Sense::hover());
    let edit = TextField::new(tl!("Current page"), Bind::bound(&mut view.page_input))
        .id(input_id)
        .centred()
        .select_on_focus()
        .select_all(reselect)
        .submits()
        .show_at(ui, field_rect);
    if !measuring {
        view.page_input_reselect = false;
        if !edit.events.is_empty() {
            view.page_input_draft = true;
        }
        if edit.submitted {
            let typed = view.page_input.clone();
            let labels: Vec<String> = pages.iter().map(|page| page.label.clone()).collect();
            view.go_to_typed(&typed, &labels);
        }
        // Navigation updates the box while keeping any draft that still has focus.
        if edit.submitted || edit.escaped || !view.page_input_draft || !focus::is_focused(ui.ctx(), edit.response.id) {
            view.page_input_draft = false;
            view.page_input = view.current_page_label(pages.get(view.current()).map(|page| page.label.as_str()));
        }
    }

    let label = pages.get(current).map_or("", |page| page.label.as_str());
    // Out of range (an empty document) reads "Page 0 of 0", never past the end.
    let shown = if current < page_count { current + 1 } else { page_count };
    let of = crate::i18n::fmt(crate::i18n::t("Page {p} of {n}"), &[("p", &shown.to_string()), ("n", &page_count.to_string())]);
    let position = super::page_position(current, page_count, label);
    if compact {
        Text::new(format!("/ {position}")).role(TypeRole::Caption).tooltip(of).show(ui);
    } else {
        // "1488/1500" has no space to wrap at and is wider than the rail: break after the slash.
        let one_line = ui
            .fonts_mut(|fonts| fonts.layout_no_wrap(position.clone(), egui::FontId::proportional(caption_size), egui::Color32::PLACEHOLDER).size().x);
        let position = if one_line > ui.available_width() { position.replacen('/', "/\n", 1) } else { position };
        ui.vertical_centered(|ui| Text::new(position).role(TypeRole::Caption).tooltip(of).show(ui));
    }
}

fn zoom_field(ui: &mut Ui, view: &mut DocView, page_size: Size, compact: bool) {
    let height = Env::of(ui).tokens.size.control.md;
    let width = if compact { height * 2.5 } else { ui.available_width() };
    let (zoom_rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let field = ZoomField::new(tl!("Zoom"), view.canvas_view(), page_size).scale(ZoomScale::Points).show_at(ui, zoom_rect);
    if let Some(edited) = field.view.committed() {
        view.apply_canvas_view(edited);
    }
}

fn fit_toggle(ui: &mut Ui) {
    IconButton::command(IconId::new("maximize_2"), "view.fit_toggle").label(crate::commands::control_label("view.fit_toggle")).show(ui);
}

fn display_menu(ui: &mut Ui, view: &DocView) {
    let single_page = view.view.display == PageDisplay::Single;
    let display_icon = if single_page { "file-text" } else { "columns-2" };
    let display = IconButton::new(IconId::new(display_icon)).label(tl!("Page display")).popup(PopupKind::Menu).show(ui);
    Menu::new(tl!("Page display")).opened_by(&display.response, Trigger::Press).show(ui, |ui, _| {
        MenuItem::command("view.layout.single").radio_mark(single_page).show(ui);
        MenuItem::command("view.layout.two_up").radio_mark(!single_page).show(ui);
        for command in [
            "view.continuous",
            "view.page_gaps",
            "view.layout.cover",
            "view.fit_width_scrolling",
            "view.fit_one_page",
            "view.zoom.actual_size",
            "view.zoom.page_level",
            "view.fit_visible",
            "view.read_mode",
            "view.full_screen",
        ] {
            MenuItem::command(command).show(ui);
        }
    });
}
