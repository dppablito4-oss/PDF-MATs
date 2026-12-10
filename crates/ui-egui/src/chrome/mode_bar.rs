//! The application menu, quick actions and the document ribbon.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ribbon::{Ribbon, RibbonGroup, RibbonLook, RibbonRow, RibbonTab};
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::{Arrangement, Button, CommandSearch, IconButton};
use craft::ui::contract::{Bind, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::layout_components::Row;
use craft::ui::menu::HelpEntry;
use craft::ui::patterns::panels::CommandPalette;
use pdfcraft_engine::catalog::{Availability, TOOL_GROUPS};

use crate::{Mode, PdfCraftApp};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
enum RibbonPage {
    #[default]
    Home,
    Edit,
    Pages,
    Comments,
    View,
    Convert,
    Forms,
    Protect,
    Sign,
    Scan,
    Accessibility,
    Print,
}

#[derive(Default)]
pub(crate) struct RibbonState {
    page: RibbonPage,
    collapsed: bool,
}

pub(super) fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let hidden = app.hidden_interface();
    if app.native_menu.is_none() && !hidden.menubar {
        Row::new().show(ui, |ui, _| {
            Row::new().pad(Pad::Control).show(ui, |ui, _| app.menu_bar_ui(ui));
            if !hidden.toolbar {
                quick_actions(app, ui);
            }
        });
    } else if !hidden.toolbar {
        quick_actions(app, ui);
    }
    if app.palette_open {
        let ctx = ui.ctx().clone();
        let entries = palette_entries(app, &ctx);
        CommandPalette::new(tl!("Find tools and commands"), &entries, Bind::bound(&mut app.palette_open)).show(ui);
    }
}

fn quick_actions(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    if app.compact_chrome {
        // A narrow window has space for the menu, ribbon toggle and command search.
        if !super::narrow_title_bar(ui) {
            IconButton::command(IconId::new("folder_open"), "file.open").show(ui);
            IconButton::command(IconId::new("save"), "file.save").show(ui);
            IconButton::command(IconId::new("printer"), "print.dialog").show(ui);
            IconButton::command(IconId::new("undo"), "edit.undo").show(ui);
            IconButton::command(IconId::new("redo"), "edit.redo").show(ui);
        }
        ribbon_toggle(app, ui);
        return;
    }
    let wide = ui.available_width() >= 360.0;
    Bar::new(tl!("Toolbars"), BarKind::Tool)
        .trailing(|ui, _| {
            command_search(ui, wide);
            ribbon_toggle(app, ui);
        })
        .show(ui, |ui, _| {
            if wide {
                IconButton::command(IconId::new("save"), "file.save").label(tl!("Save…")).show(ui);
                IconButton::command(IconId::new("printer"), "print.dialog").show(ui);
            }
        });
}

pub(super) fn command_search(ui: &mut egui::Ui, wide: bool) {
    if wide {
        CommandSearch::new("view.palette", tl!("Find tools and commands")).show(ui);
    } else {
        IconButton::command(IconId::new("search"), "view.palette").label(tl!("Find tools and commands")).show(ui);
    }
}

fn ribbon_toggle(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let (icon, label) = if app.ribbon.collapsed { ("chevron_down", tl!("Expand")) } else { ("chevron_up", tl!("Collapse")) };
    let label = format!("{label} · {}", tl!("Tools"));
    if IconButton::new(IconId::new(icon)).label(label.clone()).tooltip(label).show(ui).clicked() {
        app.ribbon.collapsed = !app.ribbon.collapsed;
    }
}

pub(super) fn show_ribbon(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let tabs = [
        RibbonTab::new(Some(RibbonPage::Home), tl!("Home")),
        RibbonTab::new(Some(RibbonPage::Edit), tl!("Edit")),
        RibbonTab::new(Some(RibbonPage::Pages), tl!("Organize")),
        RibbonTab::new(Some(RibbonPage::Print), tl!("Printing")),
        RibbonTab::new(Some(RibbonPage::Comments), tl!("Comments")),
        RibbonTab::new(Some(RibbonPage::View), tl!("View")),
        RibbonTab::new(Some(RibbonPage::Convert), tl!("Convert")),
        RibbonTab::new(Some(RibbonPage::Forms), tl!("Forms")),
        RibbonTab::new(Some(RibbonPage::Protect), tl!("Protect")),
        RibbonTab::new(Some(RibbonPage::Sign), tl!("Sign")),
        RibbonTab::new(Some(RibbonPage::Scan), tl!("Scan & OCR")),
        RibbonTab::new(Some(RibbonPage::Accessibility), tl!("Accessibility")),
    ];
    let page = app.ribbon.page;
    let selected = match page {
        _ if app.compact_chrome => Some(page),
        RibbonPage::Home | RibbonPage::Edit | RibbonPage::Convert | RibbonPage::Sign if app.left_open() => match app.mode {
            Mode::AllTools => Some(RibbonPage::Home),
            Mode::Edit => Some(RibbonPage::Edit),
            Mode::Convert => Some(RibbonPage::Convert),
            Mode::Sign => Some(RibbonPage::Sign),
            Mode::Read => None,
        },
        RibbonPage::Home | RibbonPage::Edit | RibbonPage::Convert | RibbonPage::Sign => None,
        _ => Some(page),
    };
    let look = if app.compact_chrome { RibbonLook::new(18, 14).tabs(2).row(19).body() } else { RibbonLook::new(24, 16).tabs(2).body() };
    let out = Ribbon::new(tl!("Tools"), &tabs, Bind::given(selected))
        .look(look)
        .minimised(Bind::bound(&mut app.ribbon.collapsed))
        .show(ui, |row, tab| show_commands(row, tab.unwrap_or(page), app.compact_chrome));

    let picked = out.picked.flatten().or(out.shown.flatten().filter(|tab| Some(*tab) != selected));
    if let Some(tab) = picked {
        app.ribbon.page = tab;
        let mode = match tab {
            RibbonPage::Home => Some(Mode::AllTools),
            RibbonPage::Edit => Some(Mode::Edit),
            RibbonPage::Convert => Some(Mode::Convert),
            RibbonPage::Sign => Some(Mode::Sign),
            _ => None,
        };
        if let Some(mode) = mode {
            app.switch_mode(ui.ctx(), mode, true);
        }
        ui.ctx().request_repaint();
    }
}

fn show_commands(row: &mut RibbonRow<'_>, page: RibbonPage, compact: bool) {
    match page {
        RibbonPage::Home => {
            group(row, "file", "File", "folder_open", &[("file.open", "Open"), ("file.save", "Save"), ("print.dialog", "Print")]);
            group(
                row,
                "pointer",
                "Tools",
                "hand",
                &[("view.hand_tool", "Hand"), ("view.select_tool", "Select"), ("edit.snapshot", "Take a snapshot")],
            );
            group(
                row,
                "reading",
                "View",
                "book-open",
                &[
                    ("edit.find", "Find…"),
                    ("view.zoom.page_level", "Zoom to page level"),
                    ("view.zoom.fit_width", "Fit to width"),
                    ("view.rotate.cw", "Rotate view clockwise"),
                ],
            );
            group(
                row,
                "quick_edit",
                "Edit",
                "text-cursor-input",
                &[
                    ("edit.edit_text", "Edit text & images"),
                    ("edit.move_objects", "Move objects"),
                    ("edit.text", "Add text"),
                    ("comment.highlight", "Highlight text"),
                ],
            );
            group(row, "quick_pages", "Pages", "layout_grid", &[("page.rotate", "Rotate clockwise"), ("page.insert", "Insert pages")]);
            group(row, "quick_tools", "Tools", "scan-text", &[("ocr.recognize", "Recognize text…"), ("sign.fill.signature", "Sign")]);
        }
        RibbonPage::Edit => {
            group(
                row,
                "content",
                "Edit",
                "text-cursor-input",
                &[
                    ("edit.edit_text", "Edit text & images"),
                    ("edit.move_objects", "Move objects"),
                    ("edit.text", "Add text"),
                    ("edit.image", "Add image…"),
                    ("edit.link", "Add or edit links"),
                ],
            );
            group(
                row,
                "page_prep",
                "Format",
                "crop",
                &[("page.crop", "Crop pages"), ("page.boxes", "Set page boxes…"), ("page.rotate_dialog", "Rotate pages…")],
            );
            if compact {
                row.group(RibbonGroup::new("layers", tl!("Layers"), IconId::new("layers").into()), |ui| {
                    let command = CommandRef::with_params("view.panel", serde_json::json!({"panel":"layers"}));
                    Button::command(command).icon(IconId::new("layers")).label(tl!("Layers")).arrangement(Arrangement::Stacked).show(ui);
                });
            }
            if compact {
                group(row, "replace", "Edit", "search", &[("edit.replace", "Replace…")]);
            } else {
                group(row, "history", "History", "undo", &[("edit.undo", "Undo"), ("edit.redo", "Redo"), ("edit.replace", "Replace…")]);
            }
        }
        RibbonPage::Pages => {
            group(
                row,
                "order",
                "Pages",
                "layout_grid",
                &[
                    ("page.organize", "Organize pages"),
                    ("page.insert", "Insert pages"),
                    ("page.duplicate", "Duplicate pages"),
                    ("page.delete", "Delete pages"),
                ],
            );
            group(
                row,
                "assembly",
                "Combine",
                "files",
                &[
                    ("page.extract", "Extract pages…"),
                    ("page.split", "Split document…"),
                    ("page.replace", "Replace pages…"),
                    ("page.combine", "Combine files…"),
                ],
            );
            group(
                row,
                "format",
                "Format",
                "crop",
                &[("page.rotate_dialog", "Rotate pages…"), ("page.crop", "Crop pages"), ("page.boxes", "Set page boxes…")],
            );
            group(
                row,
                "marks",
                "Document",
                "heading",
                &[("edit.watermark", "Add watermark…"), ("edit.header_footer", "Add header & footer…"), ("page.number", "Number pages…")],
            );
        }
        RibbonPage::Comments => {
            group(
                row,
                "markup",
                "Text",
                "highlighter",
                &[("comment.highlight", "Highlight text"), ("comment.underline", "Underline text"), ("comment.strikeout", "Strikethrough text")],
            );
            group(
                row,
                "notes",
                "Comments",
                "sticky-note",
                &[("comment.note", "Add a sticky note"), ("comment.freetext", "Add a text box"), ("comment.ink", "Draw freehand")],
            );
            group(row, "review", "Review", "message-square-text", &[("comment.stamp", "Add a stamp"), ("comment.list", "Comments panel")]);
        }
        RibbonPage::View => {
            group(
                row,
                "display",
                "Page display",
                "columns-2",
                &[
                    ("view.layout.single", "Single page"),
                    ("view.layout.two_up", "Two-page view"),
                    ("view.continuous", "Continuous scrolling"),
                    ("view.rotate.cw", "Rotate view clockwise"),
                ],
            );
            group(
                row,
                "zoom",
                "Zoom",
                "scan",
                &[("view.zoom.actual_size", "Actual size"), ("view.zoom.page_level", "Zoom to page level"), ("view.zoom.fit_width", "Fit to width")],
            );
            group(
                row,
                "panels",
                "Tools",
                "panel-left",
                &[("view.tools_pane", "Tools"), ("view.side_panel", "Panels"), ("view.full_screen", "Full screen mode")],
            );
        }
        RibbonPage::Convert => {
            group(
                row,
                "create",
                "Create",
                "file-input",
                &[("create.images", "Create PDF from images…"), ("create.multiple", "Create PDF from multiple files…")],
            );
            group(
                row,
                "export",
                "Export",
                "file-output",
                &[("export.image", "Export to image…"), ("export.docx", "Export to Word…"), ("export.text", "Export to text…")],
            );
            group(row, "size", "File", "file-minus", &[("optimize.reduce", "Reduce file size")]);
        }
        RibbonPage::Forms => {
            group(
                row,
                "prepare",
                "Forms",
                "text-cursor-input",
                &[
                    ("form.prepare", "Prepare a form"),
                    ("form.detect", "Detect form fields"),
                    ("form.add.text", "Add a text field"),
                    ("form.add.checkbox", "Add a checkbox"),
                ],
            );
            group(
                row,
                "data",
                "Data",
                "file-output",
                &[("form.import_data", "Import form data…"), ("form.export_data", "Export form data…"), ("form.clear", "Clear form")],
            );
        }
        RibbonPage::Protect => {
            group(
                row,
                "security",
                "Security",
                "lock",
                &[
                    ("protect.password", "Protect using password…"),
                    ("protect.properties", "Security properties…"),
                    ("protect.remove", "Remove security"),
                ],
            );
            group(row, "privacy", "Privacy", "eye_off", &[("protect.remove_hidden", "Remove hidden information…")]);
        }
        RibbonPage::Sign => {
            group(row, "fill", "Fill & Sign", "signature", &[("sign.fill.signature", "Sign"), ("sign.fill.text", "Fill & Sign: add text")]);
            group(row, "certificate", "Certificates", "badge-check", &[("sign.digital", "Digitally sign"), ("sign.panel", "Signatures panel")]);
        }
        RibbonPage::Scan => {
            group(
                row,
                "scan",
                "Scan & OCR",
                "scan-text",
                &[
                    ("ocr.recognize", "Recognize text…"),
                    ("ocr.enhance", "Enhance scanned file"),
                    ("ocr.recognize_batch", "Recognize text in multiple files…"),
                ],
            );
        }
        RibbonPage::Accessibility => {
            group(
                row,
                "accessibility",
                "Accessibility",
                "accessibility",
                &[("a11y.check", "Check for accessibility…"), ("a11y.report", "Open accessibility report"), ("a11y.alt_text", "Add alternate text…")],
            );
        }
        RibbonPage::Print => {
            group(row, "print", "Output", "printer", &[("print.dialog", "Print"), ("file.properties", "Document properties…")]);
            group(row, "scale", "View", "scan", &[("view.zoom.actual_size", "Actual size"), ("view.zoom.page_level", "Zoom to page level")]);
        }
    }
}

fn group(row: &mut RibbonRow<'_>, key: &str, label: &'static str, icon: &'static str, commands: &[(&'static str, &'static str)]) {
    row.group(RibbonGroup::new(key, tl!(label), IconId::new(icon).into()), |ui| {
        for &(id, label) in commands {
            if let Some(command) = pdfcraft_engine::commands::command(id) {
                Button::command(id).icon(IconId::new(command.icon)).label(tl!(label)).arrangement(Arrangement::Stacked).show(ui);
            }
        }
    });
}

/// What the palette searches: the menus' commands, each ready tool group, and the catalogue items
/// that are not commands of their own.
fn palette_entries(app: &PdfCraftApp, ctx: &egui::Context) -> Vec<HelpEntry> {
    let mut entries = app.menu_bar(ctx).help_entries(crate::menus::shell_target(ctx), &crate::menus::layout_options());
    for group in TOOL_GROUPS {
        if group.availability == Availability::Ready {
            let select = CommandRef::with_params("tool.group", serde_json::json!({ "group": group.id }));
            entries.push(HelpEntry::new(select, tl!(group.label)).with_path([tl!("Tool")]));
        }
        for section in group.sections {
            for item in section.items {
                if item.availability == Availability::Ready && pdfcraft_engine::commands::command(item.command).is_none() {
                    entries.push(HelpEntry::new(item.command, tl!(item.label)).with_path([tl!(group.label)]));
                }
            }
        }
    }
    entries
}
