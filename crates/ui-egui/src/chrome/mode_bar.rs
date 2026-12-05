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
    Sign,
    Pages,
    Scan,
    Convert,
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
    if !hidden.toolbar {
        show_ribbon(app, ui);
    }
    if app.palette_open {
        let ctx = ui.ctx().clone();
        let entries = palette_entries(app, &ctx);
        CommandPalette::new(tl!("Find tools and commands"), &entries, Bind::bound(&mut app.palette_open)).show(ui);
    }
}

fn quick_actions(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let wide = ui.available_width() >= 360.0;
    Bar::new(tl!("Toolbar"), BarKind::Tool)
        .trailing(|ui, _| {
            if wide {
                CommandSearch::new("view.palette", tl!("Find tools and commands")).show(ui);
            } else {
                IconButton::command(IconId::new("search"), "view.palette").label(tl!("Find tools and commands")).show(ui);
            }
            let (icon, label) = if app.ribbon.collapsed { ("chevron_down", tl!("Expand ribbon")) } else { ("chevron_up", tl!("Collapse ribbon")) };
            if IconButton::new(IconId::new(icon)).label(label).tooltip(label).show(ui).clicked() {
                app.ribbon.collapsed = !app.ribbon.collapsed;
            }
        })
        .show(ui, |ui, _| {
            if wide {
                IconButton::command(IconId::new("save"), "file.save").label(tl!("Save…")).show(ui);
                IconButton::command(IconId::new("printer"), "print.dialog").show(ui);
            }
        });
}

fn show_ribbon(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let tabs = [
        RibbonTab::new(Some(RibbonPage::Home), tl!("All tools")),
        RibbonTab::new(Some(RibbonPage::Edit), tl!("Edit")),
        RibbonTab::new(Some(RibbonPage::Convert), tl!("Convert")),
        RibbonTab::new(Some(RibbonPage::Sign), tl!("E-Sign")),
        RibbonTab::new(Some(RibbonPage::Pages), tl!("Pages")),
        RibbonTab::new(Some(RibbonPage::Scan), tl!("Scan & OCR")),
        RibbonTab::new(Some(RibbonPage::Print), tl!("Printing")),
    ];
    let page = app.ribbon.page;
    let selected = match page {
        RibbonPage::Pages | RibbonPage::Scan | RibbonPage::Print => Some(page),
        _ if app.left_open() => match app.mode {
            Mode::AllTools => Some(RibbonPage::Home),
            Mode::Edit => Some(RibbonPage::Edit),
            Mode::Convert => Some(RibbonPage::Convert),
            Mode::Sign => Some(RibbonPage::Sign),
            Mode::Read => None,
        },
        _ => None,
    };
    let out = Ribbon::new(tl!("Tools"), &tabs, Bind::given(selected))
        .look(RibbonLook::new(24, 16).tabs(2).body())
        .minimised(Bind::bound(&mut app.ribbon.collapsed))
        .show(ui, |row, tab| show_commands(row, &tab.unwrap_or(page)));

    let picked = out.picked.flatten().or(out.shown.flatten().filter(|tab| Some(*tab) != selected));
    if let Some(tab) = picked {
        app.ribbon.page = tab;
        let mode = match tab {
            RibbonPage::Home => Some(Mode::AllTools),
            RibbonPage::Edit => Some(Mode::Edit),
            RibbonPage::Convert => Some(Mode::Convert),
            RibbonPage::Sign => Some(Mode::Sign),
            RibbonPage::Pages | RibbonPage::Scan | RibbonPage::Print => None,
        };
        if let Some(mode) = mode {
            app.switch_mode(ui.ctx(), mode, true);
        }
        ui.ctx().request_repaint();
    }
}

fn show_commands(row: &mut RibbonRow<'_>, page: &RibbonPage) {
    match page {
        RibbonPage::Home => {
            group(
                row,
                "file",
                tl!("File"),
                "folder_open",
                &[("file.open", "folder_open", tl!("Open")), ("file.save", "save", tl!("Save")), ("print.dialog", "printer", tl!("Print"))],
            );
            group(
                row,
                "reading",
                tl!("View"),
                "book-open",
                &[
                    ("edit.find", "search", tl!("Find…")),
                    ("view.zoom.page_level", "maximize_2", tl!("Fit to page")),
                    ("view.zoom.fit_width", "move-horizontal", tl!("Fit to width")),
                ],
            );
            group(
                row,
                "panels",
                tl!("Workspace"),
                "panel-left",
                &[("view.tools_pane", "panel-left", tl!("Tools")), ("view.side_panel", "panel-right", tl!("Panels"))],
            );
        }
        RibbonPage::Edit => {
            group(
                row,
                "editing",
                tl!("Edit"),
                "type",
                &[("edit.text", "type", tl!("Add text")), ("edit.undo", "undo", tl!("Undo")), ("edit.redo", "redo", tl!("Redo"))],
            );
            group(
                row,
                "review",
                tl!("Comments"),
                "message-square-text",
                &[("comment.highlight", "highlighter", tl!("Highlight text")), ("comment.note", "sticky-note", tl!("Add a sticky note"))],
            );
        }
        RibbonPage::Sign => {
            group(
                row,
                "fill",
                tl!("Fill & Sign"),
                "signature",
                &[("sign.fill.signature", "signature", tl!("Sign")), ("sign.fill.text", "type", tl!("Fill & Sign: add text"))],
            );
            group(
                row,
                "certificate",
                tl!("Certificates"),
                "badge-check",
                &[("sign.digital", "badge-check", tl!("Digitally sign")), ("sign.panel", "signature", tl!("Signatures panel"))],
            );
        }
        RibbonPage::Pages => {
            group(
                row,
                "organize",
                tl!("Organize pages"),
                "layout_grid",
                &[
                    ("page.organize", "layout_grid", tl!("Organize pages")),
                    ("page.rotate_dialog", "rotate_cw", tl!("Rotate pages…")),
                    ("page.extract", "file-output", tl!("Extract pages…")),
                ],
            );
            group(
                row,
                "assembly",
                tl!("Combine"),
                "files",
                &[("page.insert", "file-input", tl!("Insert pages")), ("page.combine", "files", tl!("Combine files…"))],
            );
        }
        RibbonPage::Scan => {
            group(
                row,
                "scan",
                tl!("Scan & OCR"),
                "scan-text",
                &[("ocr.recognize", "scan-text", tl!("Recognize text…")), ("ocr.enhance", "sparkles", tl!("Enhance scanned file"))],
            );
        }
        RibbonPage::Convert => {
            group(
                row,
                "convert",
                tl!("Convert"),
                "file-output",
                &[
                    ("create.images", "file-input", tl!("Create PDF from images…")),
                    ("export.image", "image", tl!("Export to image…")),
                    ("optimize.reduce", "file-minus", tl!("Reduce file size")),
                ],
            );
        }
        RibbonPage::Print => {
            group(
                row,
                "print",
                tl!("Output"),
                "printer",
                &[("print.dialog", "printer", tl!("Print")), ("file.properties", "info", tl!("Document properties…"))],
            );
            group(
                row,
                "scale",
                tl!("View"),
                "scan",
                &[("view.zoom.actual_size", "scan", tl!("Actual size")), ("view.zoom.page_level", "maximize_2", tl!("Fit to page"))],
            );
        }
    }
}

fn group(row: &mut RibbonRow<'_>, key: &str, label: &'static str, icon: &'static str, commands: &[(&'static str, &'static str, &'static str)]) {
    row.group(RibbonGroup::new(key, label, IconId::new(icon).into()), |ui| {
        for &(command, icon, label) in commands {
            Button::command(command).icon(IconId::new(icon)).label(label).arrangement(Arrangement::Stacked).show(ui);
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
