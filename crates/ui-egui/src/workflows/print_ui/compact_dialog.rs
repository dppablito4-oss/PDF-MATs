//! Compact three-column desktop Print dialog (`PdfPrintDialog`) implementing `StackDialog`.
//!
//! Layout:
//! - Left area (~64%): top Printer/Copies bar, then a 2-column compact settings grid
//!   (Col 1: Pages to Print + Page Sizing & Handling; Col 2: Two-sided & Paper + Orientation +
//!   Comments & Forms + Output/Resolution). When Printer Properties… is open, driver options
//!   appear cleanly inside the left area.
//! - Right column (~36%): live sheet preview with top metadata (PDF scale, PDF page, Paper size),
//!   centered sheet canvas, bottom pager with `[<] [slider] [>] Sheet X of Y`, and compact notes.
//! - Footer: `Page Setup…` on the left; `Print` / `Save as PDF` and `Cancel` on the right.

use std::sync::mpsc::Receiver;

use craft::print::ui::{
    Destination, Duplex, PrintDialogWords, PrintSection, PrintSheet, PrintWords, Printer, Settings, SheetContent, SheetPage, State, shown_names,
};
use craft_ui::buttons::Button;
use craft_ui::choice::{Checkbox, Radio, RadioGroup};
use craft_ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _, clicked};
use craft_ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, FieldRefusal, HeldAnswer, HeldOk, StackDialog, dialog_id};
use craft_ui::patterns::form_dialogs::{DialogFields, HostRequests, PagerStep, PanePager, ParamKind};
use craft_ui::pickers::Select;
use craft_ui::runtime::env::{Env, Label};
use craft_ui::runtime::overlay::CloseReason;
use craft_ui::sections::{DialogRole, FooterButton};
use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use pdfcraft_engine::print::MAX_GRID;

use super::draft::{CUSTOM_SCALE, IMAGE_DPI};

/// Maximum copies allowed in one print job.
const MOST_COPIES: u32 = 999;

/// How wide a searchable printer list opens, in points.
const PRINTER_LIST_WIDTH: f32 = 420.0;

/// What a finished [`PdfPrintDialog`] gives the app.
#[derive(Clone, Debug)]
pub struct PdfPrintAnswer {
    /// The job settings.
    pub settings: Settings,
    /// The sections' field values.
    pub fields: DialogFields,
}

/// One printer driver option shown inside the Printer Properties… panel.
#[derive(Clone, Debug)]
pub(super) struct DriverOptionItem {
    pub field_key: String,
    pub label: String,
    pub choices: Vec<(String, String)>,
}

/// A named group of printer driver options.
#[derive(Clone, Debug)]
pub(super) struct DriverOptionGroup {
    pub group: String,
    pub options: Vec<DriverOptionItem>,
}

/// Read-only view metadata supplied by `dialog.rs` each pass from `PrintDraft` and the document.
#[derive(Clone, Debug, Default)]
pub(super) struct CompactPrintView {
    pub page_count: usize,
    pub source_page_label: Option<String>,
    pub has_area: bool,
    pub area_label: Option<String>,
    pub selected_count: usize,
    pub papers: Vec<(String, String)>,
    pub papers_separator: Option<usize>,
    pub papers_loading: bool,
    pub paper_is_custom: bool,
    pub custom_open: bool,
    pub custom_accepted: bool,
    pub paper_match_available: bool,
    pub paper_match_enabled: bool,
    pub page_setup_enabled: bool,
    pub page_setup_tip: String,
    pub driver_open: bool,
    pub driver_loading: bool,
    pub driver_has_choices: bool,
    pub driver_groups: Vec<DriverOptionGroup>,
    pub status_notes: Vec<String>,
    pub unit_suffix: String,
    pub unit_decimals: usize,
    pub unit_speed: f64,
    pub max_custom_side: f64,
}

/// The compact desktop Print dialog owned by `DialogHost`.
pub struct PdfPrintDialog {
    id: DialogId,
    state: State,
    fields: DialogFields,
    sections: Vec<PrintSection>,
    view: CompactPrintView,
    sheet: Option<PrintSheet>,
    preview_pager: Option<PanePager>,
    refresh: bool,
    settings_clicked: bool,
    paper_px: Option<[u32; 2]>,
    requests: HostRequests,
    edited: Vec<String>,
    sheet_jump: Option<usize>,
    duplex_by_layout: bool,
    printer_search: bool,
    printer_chosen: Option<Destination>,
    hold: bool,
    held: HeldAnswer<PdfPrintAnswer>,
    settings_valid: bool,
}

impl PdfPrintDialog {
    /// Creates a new compact Print dialog over `state`, `fields` and `sections`.
    pub fn new(state: State, fields: DialogFields, sections: Vec<PrintSection>) -> Self {
        Self {
            id: dialog_id("print"),
            state,
            fields,
            sections,
            view: CompactPrintView::default(),
            sheet: None,
            preview_pager: None,
            refresh: true,
            settings_clicked: false,
            paper_px: None,
            requests: HostRequests::new(),
            edited: Vec::new(),
            sheet_jump: None,
            duplex_by_layout: false,
            printer_search: false,
            printer_chosen: None,
            hold: false,
            held: HeldAnswer::new(),
            settings_valid: true,
        }
    }

    #[must_use]
    pub fn held_ok(mut self) -> Self {
        self.hold = true;
        self
    }

    pub fn set_settings_valid(&mut self, valid: bool) {
        self.settings_valid = valid;
    }

    pub fn take_refresh(&mut self) -> bool {
        std::mem::take(&mut self.refresh)
    }

    pub fn take_settings_clicked(&mut self) -> bool {
        std::mem::take(&mut self.settings_clicked)
    }

    pub fn take_paper_px(&mut self) -> Option<[u32; 2]> {
        self.paper_px.take()
    }

    pub fn request_refresh(&mut self) {
        self.refresh = true;
    }

    pub fn listen(&mut self, printers: Receiver<Vec<Printer>>) -> bool {
        self.state.listen(printers)
    }

    pub fn set_sheet(&mut self, sheet: PrintSheet) {
        self.sheet = Some(sheet);
    }

    pub(super) fn set_view(&mut self, view: CompactPrintView) {
        self.view = view;
    }

    pub fn fields_mut(&mut self) -> &mut DialogFields {
        &mut self.fields
    }

    pub fn requests_mut(&mut self) -> &mut HostRequests {
        &mut self.requests
    }

    pub fn take_edited(&mut self) -> Vec<String> {
        let mut out = self.requests.take_edited();
        out.append(&mut self.edited);
        out
    }

    pub fn take_sheet_jump(&mut self) -> Option<usize> {
        self.sheet_jump.take()
    }

    pub fn set_sections(&mut self, sections: Vec<PrintSection>) {
        self.sections = sections;
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    pub fn set_duplex_by_layout(&mut self, on: bool) {
        self.duplex_by_layout = on;
    }

    pub fn set_preview_pager(&mut self, pager: Option<PanePager>) {
        self.preview_pager = pager;
    }

    pub fn set_printer_search(&mut self, on: bool) {
        self.printer_search = on;
    }

    pub fn take_preview_step(&mut self) -> Option<PagerStep> {
        self.requests.take_preview_step()
    }

    pub fn take_action(&mut self) -> Option<String> {
        self.requests.take_action()
    }

    pub fn take_printer_chosen(&mut self) -> Option<Destination> {
        self.printer_chosen.take()
    }

    pub fn release_ok(&mut self) {
        self.held.withdraw();
    }

    pub fn take_ok(&mut self) -> Option<PdfPrintAnswer> {
        self.held.take()
    }

    pub fn answer_ok(&mut self, answer: Result<(), Label>) {
        self.held.answer(answer);
    }

    fn answer(&self) -> PdfPrintAnswer {
        PdfPrintAnswer { settings: self.state.settings.clone(), fields: self.fields.clone() }
    }

    fn set_field_text(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        if self.fields.text(key) != Some(value.as_str()) {
            self.fields.set(key, value);
            self.edited.push(key.to_owned());
        }
    }

    fn set_field_bool(&mut self, key: &str, value: bool) {
        if self.fields.bool(key) != Some(value) {
            self.fields.set(key, value);
            self.edited.push(key.to_owned());
        }
    }

    fn set_field_number(&mut self, key: &str, value: f64) {
        if self.fields.number(key).is_none_or(|prev| (prev - value).abs() > 1e-6) {
            self.fields.set(key, value);
            self.edited.push(key.to_owned());
        }
    }
}

fn duplex_json(duplex: Option<Duplex>) -> serde_json::Value {
    match duplex {
        None => serde_json::Value::Null,
        Some(Duplex::Off) => "off".into(),
        Some(Duplex::LongEdge) => "long_edge".into(),
        Some(Duplex::ShortEdge) => "short_edge".into(),
        Some(_) => "off".into(),
    }
}

fn duplex_from_json(value: &serde_json::Value) -> Option<Option<Duplex>> {
    match value {
        serde_json::Value::Null => Some(None),
        serde_json::Value::String(name) => match name.as_str() {
            "off" => Some(Some(Duplex::Off)),
            "long_edge" => Some(Some(Duplex::LongEdge)),
            "short_edge" => Some(Some(Duplex::ShortEdge)),
            _ => None,
        },
        _ => None,
    }
}

impl StackDialog for PdfPrintDialog {
    type Result = PdfPrintAnswer;

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<PdfPrintAnswer>> {
        self.state.poll(ui.ctx());
        let sheet = self.sheet.clone()?;
        let env = Env::of(ui);
        let dialog_words = env.words::<PrintDialogWords>();
        let panel_words = env.words::<PrintWords>();
        let finish_held = self.held.is_accepted();
        let ready = self.state.ready() && self.settings_valid && !self.held.is_waiting();
        let (busy, discovering) = (self.state.busy(), self.state.discovering());
        let to_file = matches!(self.state.settings.destination, Destination::File);
        let ok_label = if to_file { panel_words.save_as_pdf.clone() } else { dialog_words.print.clone() };
        let cancel_label = Label::from(tl!("Cancel").to_owned());
        let refusal_text = self
            .held
            .refusal()
            .filter(|(_, refused)| refused.settings == self.state.settings && refused.fields == self.fields)
            .map(|(reason, _)| reason.clone());

        let page_setup_enabled = self.view.page_setup_enabled && !busy;
        let page_setup_tip = self.view.page_setup_tip.clone();
        let mut page_setup_clicked = false;
        let mut body_paper_px = None;
        let mut body_preview_step = None;

        let ok_button = FooterButton::new(ok_label, DialogRole::Accept).enabled(ready && !busy).stays_open(self.hold);
        let cancel_button = FooterButton::new(cancel_label, DialogRole::Cancel);

        let mut dialog = Dialog::new(dialog_words.title_document.clone()).buttons([ok_button, cancel_button]).footer(|ui, _| {
            let button = Button::new(Label::from(tl!("Page Setup…").to_owned()))
                .enabled(page_setup_enabled)
                .tooltip(Label::from(page_setup_tip.clone()))
                .id_salt("paper.setup")
                .show(ui);
            if clicked(&button) {
                page_setup_clicked = true;
            }
        });

        if let Some(reason) = refusal_text {
            dialog = dialog.refusal(move || Some(reason.clone()));
        }

        let shown = dialog.show(ui, |ui, cx| {
            if finish_held && !craft_ui::runtime::measure::active(ui.ctx()) {
                cx.request_close_as(CloseReason::Activated);
            }
            let avail_w = ui.available_width().clamp(720.0, 960.0);
            ui.set_min_width(avail_w.min(920.0));
            ui.set_max_width(960.0);
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);

            let gap = 8.0;
            let preview_w = (avail_w * 0.34).clamp(245.0, 325.0);
            let left_w = (avail_w - preview_w - gap).max(460.0);

            ui.horizontal_top(|ui| {
                // Left area: Printer/Copies bar + 2-column settings grid (or driver properties).
                ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left_w);
                    self.show_printer_bar(ui, &panel_words, discovering, busy);
                    ui.add_space(4.0);
                    if self.view.driver_open {
                        self.show_driver_options(ui, busy);
                    } else {
                        let col_gap = 8.0;
                        let col_w = ((left_w - col_gap) * 0.5).max(210.0);
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(vec2(col_w, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.set_width(col_w);
                                self.show_pages_group(ui, busy);
                                ui.add_space(4.0);
                                self.show_sizing_group(ui, busy);
                            });
                            ui.add_space(col_gap);
                            ui.allocate_ui_with_layout(vec2(col_w, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.set_width(col_w);
                                self.show_duplex_and_paper_group(ui, &panel_words, busy);
                                ui.add_space(4.0);
                                self.show_orientation_group(ui, busy);
                                ui.add_space(4.0);
                                self.show_content_group(ui, busy);
                                ui.add_space(4.0);
                                self.show_output_group(ui, busy);
                            });
                        });
                    }
                });

                ui.add_space(gap);

                // Right column: Preview pane with metadata header, live sheet, slider pager & notes.
                ui.allocate_ui_with_layout(vec2(preview_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(preview_w);
                    let (px, step) = self.show_preview_column(ui, &sheet);
                    body_paper_px = px;
                    body_preview_step = step;
                });
            });
        });

        if page_setup_clicked {
            self.requests.request_action("paper.setup".to_owned());
        }
        if body_paper_px.is_some() {
            self.paper_px = body_paper_px;
        }
        if let Some(step) = body_preview_step {
            self.requests.request_preview_step(step);
        }
        if self.held.refusal().is_some_and(|(_, refused)| refused.settings != self.state.settings || refused.fields != self.fields) {
            self.held.clear_refusal();
        }
        let picked_ok = shown.picked == Some(0);
        if self.hold && picked_ok {
            self.held.file(self.answer());
        }
        match (picked_ok && !self.hold, shown.closed) {
            (true, _) => Some(DialogResult::Ok(self.answer())),
            (false, Some(CloseReason::Activated)) if finish_held => Some(self.held.finish().map_or(DialogResult::Cancel, DialogResult::Ok)),
            (false, Some(_)) => Some(DialogResult::Cancel),
            (false, None) => None,
        }
    }

    fn held_state(&self) -> Option<HeldOk> {
        self.held.state()
    }

    fn confirm(&mut self, _: &egui::Context) -> Option<PdfPrintAnswer> {
        if self.held.is_accepted() {
            return self.held.finish();
        }
        if self.held.is_waiting() || !self.settings_valid || !self.state.ready() {
            return None;
        }
        let answer = self.answer();
        if self.hold {
            self.held.file(answer);
            return None;
        }
        Some(answer)
    }

    fn json_fields(&self) -> Option<serde_json::Value> {
        let mut map = match serde_json::to_value(&self.fields).ok()? {
            serde_json::Value::Object(map) => map,
            _ => serde_json::Map::new(),
        };
        let settings = &self.state.settings;
        let printer = match &settings.destination {
            Destination::Printer(name) => name.clone().into(),
            Destination::File | _ => serde_json::Value::Null,
        };
        map.insert("printer".to_owned(), printer);
        map.insert("copies".to_owned(), settings.copies.into());
        map.insert("duplex".to_owned(), duplex_json(settings.duplex));
        map.insert("grayscale".to_owned(), settings.grayscale.into());
        map.insert("collate".to_owned(), settings.collate.into());
        if let Some(pager) = &self.preview_pager {
            map.insert("sheet".to_owned(), pager.shown.into());
            map.insert("sheets".to_owned(), pager.count.into());
        }
        let notes = self.sections.iter().flat_map(|section| &section.params);
        let notes = notes.filter(|param| matches!(param.kind, ParamKind::ReadOnlyText { .. }) && param.visible(&self.fields));
        map.insert("notes".to_owned(), notes.map(|param| serde_json::Value::from(param.key.clone())).collect());
        Some(serde_json::Value::Object(map))
    }

    fn set_json_field(&mut self, _: &egui::Context, field: &str, value: serde_json::Value) -> Result<(), String> {
        match field {
            "printer" => {
                let destination = match &value {
                    serde_json::Value::Null => Some(Destination::File),
                    serde_json::Value::String(name) if self.state.printers.iter().any(|printer| printer.name == *name) => {
                        Some(Destination::Printer(name.clone()))
                    }
                    _ => None,
                };
                let destination = destination.ok_or_else(|| FieldRefusal::Rejects(&value).message(field))?;
                self.state.settings.destination = destination.clone();
                self.printer_chosen = Some(destination);
            }
            "copies" => {
                let copies = value.as_u64().and_then(|c| u32::try_from(c).ok()).filter(|c| (1..=MOST_COPIES).contains(c));
                self.state.settings.copies = copies.ok_or_else(|| FieldRefusal::Rejects(&value).message(field))?;
            }
            "duplex" => self.state.settings.duplex = duplex_from_json(&value).ok_or_else(|| FieldRefusal::Rejects(&value).message(field))?,
            "grayscale" => self.state.settings.grayscale = value.as_bool().ok_or_else(|| FieldRefusal::Rejects(&value).message(field))?,
            "collate" => self.state.settings.collate = value.as_bool().ok_or_else(|| FieldRefusal::Rejects(&value).message(field))?,
            _ => {
                let section =
                    self.sections.iter().find(|section| section.params.iter().any(|param| param.key == field || param.unit_key() == Some(field)));
                let section = section.ok_or_else(|| FieldRefusal::Unknown.message(field))?;
                return self.requests.set_field(&section.params, &mut self.fields, field, value);
            }
        }
        Ok(())
    }
}

impl PdfPrintDialog {
    /// Whether the chosen printer's own dialog manages copies/collate/grayscale/duplex.
    fn own_dialog_note(&self) -> Option<String> {
        match &self.state.settings.destination {
            Destination::Printer(name) => self.state.printers.iter().find(|p| p.name == *name).and_then(|p| p.own_dialog.clone()),
            Destination::File | _ => None,
        }
    }

    fn show_printer_bar(&mut self, ui: &mut Ui, words: &PrintWords, discovering: bool, busy: bool) {
        group_box(ui, None, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                // Row 1: Printer selector + Properties…
                let mut queues: Vec<Entry<Destination>> = self
                    .state
                    .printers
                    .iter()
                    .zip(shown_names(&self.state.printers))
                    .map(|(printer, shown)| {
                        let shown = if printer.default { format!("{shown} {}", words.default_mark.as_str()) } else { shown };
                        Entry::new(Destination::Printer(printer.name.clone()), shown)
                    })
                    .collect();
                queues.push(Entry::separator());
                queues.push(Entry::new(Destination::File, words.save_as_pdf.clone()));
                let placeholder = if discovering && self.state.printers.is_empty() { &words.finding } else { &words.select_printer };

                ui.horizontal(|ui| {
                    ui.label(format!("{}:", words.printer.as_str()));
                    let select = Select::new(words.printer.clone(), Bind::given(self.state.settings.destination.clone()), &queues)
                        .placeholder(placeholder.clone())
                        .id_salt("queue");
                    let select = if self.printer_search {
                        select
                            .searchable()
                            .search_label(words.search_printers.clone())
                            .no_matches(words.no_printers_match.clone())
                            .search_kept(|destination: &Destination| *destination == Destination::File)
                            .list_width(PRINTER_LIST_WIDTH)
                    } else {
                        select
                    };
                    let picked = select.show(ui);
                    if let Some(destination) = picked.value() {
                        if *destination != self.state.settings.destination {
                            self.printer_chosen = Some(destination.clone());
                        }
                        self.state.settings.destination.clone_from(destination);
                    }
                    let has_queue = matches!(&self.state.settings.destination, Destination::Printer(name) if !name.is_empty());
                    let props = Button::new(words.properties.clone()).enabled(has_queue).id_salt("properties").show(ui);
                    if clicked(&props) {
                        self.settings_clicked = true;
                    }
                });

                // Row 2: Copies + Collate + Print in grayscale + Print as image
                let own_dialog = self.own_dialog_note();
                let free = own_dialog.is_none();
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(free, |ui| {
                        ui.label(format!("{}:", words.copies.as_str()));
                        let mut copies = self.state.settings.copies;
                        if ui.add(egui::DragValue::new(&mut copies).range(1..=MOST_COPIES).speed(0.1)).changed() {
                            self.state.settings.copies = copies.clamp(1, MOST_COPIES);
                        }
                        let collate = Checkbox::new(Bind::given(self.state.settings.collate))
                            .label(words.collate.clone())
                            .enabled(free)
                            .id_salt("collate")
                            .show(ui);
                        if let Some(on) = collate.value().copied() {
                            self.state.settings.collate = on;
                        }
                        let grayscale = Checkbox::new(Bind::given(self.state.settings.grayscale))
                            .label(words.print_in_grayscale.clone())
                            .enabled(free)
                            .id_salt("grayscale")
                            .show(ui);
                        if let Some(on) = grayscale.value().copied() {
                            self.state.settings.grayscale = on;
                        }
                    });
                    let as_image_on = self.fields.bool("as_image").unwrap_or(false);
                    let as_image =
                        Checkbox::new(Bind::given(as_image_on)).label(Label::from(tl!("Print as image").to_owned())).id_salt("as_image").show(ui);
                    if let Some(on) = as_image.value().copied() {
                        self.set_field_bool("as_image", on);
                    }
                });

                if let Some(note) = own_dialog {
                    muted_caption(ui, &note);
                }
            });
        });
    }

    fn show_driver_options(&mut self, ui: &mut Ui, busy: bool) {
        group_box(ui, Some(tl!("Printer properties")), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    let done = Button::new(Label::from(tl!("Done").to_owned())).id_salt("driver.done").show(ui);
                    if clicked(&done) {
                        self.requests.request_action("driver.done".to_owned());
                    }
                    let reset = Button::new(Label::from(tl!("Reset to printer defaults").to_owned()))
                        .enabled(self.view.driver_has_choices)
                        .id_salt("driver.reset")
                        .show(ui);
                    if clicked(&reset) {
                        self.requests.request_action("driver.reset".to_owned());
                    }
                });
                ui.add_space(4.0);
                if self.view.driver_loading {
                    ui.label(tl!("Reading the printer's settings…"));
                    return;
                }
                if self.view.driver_groups.is_empty() {
                    ui.label(tl!("This printer offers no settings of its own."));
                    return;
                }
                let groups = self.view.driver_groups.clone();
                egui::ScrollArea::vertical().max_height(320.0).id_salt("driver_options_scroll").show(ui, |ui| {
                    for DriverOptionGroup { group, options } in &groups {
                        if !group.is_empty() {
                            ui.add_space(2.0);
                            let heading = ui.label(RichText::new(group).strong());
                            heading.widget_info(|| {
                                let mut info = egui::WidgetInfo::labeled(egui::Role::Label, true, group.clone());
                                info.label = Some(group.clone());
                                info
                            });
                            // Expose as Heading in accesskit so tests and screen readers find option groups.
                            ui.ctx().accesskit_node_builder(heading.id, |builder| {
                                builder.set_role(egui::accesskit::Role::Heading);
                                builder.set_label(group.clone());
                            });
                        }
                        for DriverOptionItem { field_key, label, choices } in options {
                            let current = self.fields.text(field_key).unwrap_or_default().to_owned();
                            let entries: Vec<Entry<String>> = choices.iter().map(|(k, l)| Entry::new(k.clone(), l.clone())).collect();
                            ui.horizontal(|ui| {
                                ui.label(format!("{label}:"));
                                let picked =
                                    Select::new(Label::from(label.clone()), Bind::given(current), &entries).id_salt(field_key.as_str()).show(ui);
                                if let Some(val) = picked.value() {
                                    self.set_field_text(field_key, val.clone());
                                }
                            });
                        }
                    }
                });
            });
        });
    }

    fn show_pages_group(&mut self, ui: &mut Ui, busy: bool) {
        group_box(ui, Some(tl!("Pages to Print")), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let mut which = self.fields.text("which").unwrap_or("all").to_owned();
                let before_which = which.clone();
                let mut range = self.fields.text("range").unwrap_or_default().to_owned();
                let mut range_changed = false;
                let page_count = self.view.page_count;
                let has_area = self.view.has_area;
                let area_label = self.view.area_label.clone();
                let selected_count = self.view.selected_count;

                RadioGroup::new(Label::from(tl!("Range").to_owned()), Bind::bound(&mut which)).id_salt("which_group").show(ui, |ui, _| {
                    Radio::new("current".to_owned()).label(Label::from(tl!("Current page").to_owned())).show(ui);
                    Radio::new("all".to_owned()).label(Label::from(tl!("All").to_owned())).show(ui);
                    ui.horizontal(|ui| {
                        Radio::new("range".to_owned()).label(Label::from(tl!("Pages").to_owned())).show(ui);
                        let hint = format!("1-{}", page_count.max(1));
                        let resp =
                            ui.add_sized(vec2(96.0, 22.0), egui::TextEdit::singleline(&mut range).hint_text(hint).id_salt("print_range_input"));
                        if resp.changed() {
                            range_changed = true;
                        }
                        ui.label(format!("/ {page_count}"));
                    });
                    if has_area && let Some(area_label) = &area_label {
                        Radio::new("area".to_owned()).label(Label::from(area_label.clone())).show(ui);
                    }
                    if selected_count > 0 {
                        let sel_label = format!("{} ({})", tl!("Selected pages"), selected_count);
                        Radio::new("selected".to_owned()).label(Label::from(sel_label)).show(ui);
                    }
                });
                if which != before_which {
                    self.set_field_text("which", which);
                }
                if range_changed {
                    self.set_field_text("range", range);
                    self.set_field_text("which", "range");
                }

                ui.add_space(2.0);
                let subset = self.fields.text("subset").unwrap_or("all").to_owned();
                let subset_entries = [
                    Entry::new("all".to_owned(), tl!("All pages in range")),
                    Entry::new("odd".to_owned(), tl!("Odd pages only")),
                    Entry::new("even".to_owned(), tl!("Even pages only")),
                ];
                ui.horizontal(|ui| {
                    ui.label(tl!("More options:"));
                    let picked =
                        Select::new(Label::from(tl!("More options:").trim_end_matches(':').to_owned()), Bind::given(subset), &subset_entries)
                            .id_salt("subset")
                            .show(ui);
                    if let Some(val) = picked.value() {
                        self.set_field_text("subset", val.clone());
                    }
                });

                let reverse = self.fields.bool("reverse").unwrap_or(false);
                let rev = Checkbox::new(Bind::given(reverse)).label(Label::from(tl!("Reverse pages").to_owned())).id_salt("reverse").show(ui);
                if let Some(on) = rev.value().copied() {
                    self.set_field_bool("reverse", on);
                }
            });
        });
    }

    fn show_sizing_group(&mut self, ui: &mut Ui, busy: bool) {
        group_box(ui, Some(tl!("Page Sizing & Handling")), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let area_only = self.fields.text("which") == Some("area");
                let handling = if area_only { "size".to_owned() } else { self.fields.text("handling").unwrap_or("size").to_owned() };

                // Row 1: Primary 4 modes matching classic compact print dialogs.
                let primary_modes = [
                    ("size", tl!("Single page")),
                    ("poster", tl!("Poster")),
                    ("multiple", tl!("Pages per sheet:").trim_end_matches(':')),
                    ("booklet", tl!("Booklet")),
                ];
                ui.horizontal_wrapped(|ui| {
                    for (id, label) in primary_modes {
                        let enabled = !area_only || id == "size";
                        if mode_tile(ui, label, handling == id, enabled) {
                            self.set_field_text("handling", id);
                        }
                    }
                });

                // Row 2: PdfCraft specialized modes.
                if !area_only {
                    let extra_modes = [("label", tl!("Label")), ("id_card", tl!("ID card (DNI)")), ("repeat", tl!("Repeat at fixed size"))];
                    ui.horizontal_wrapped(|ui| {
                        for (id, label) in extra_modes {
                            if mode_tile(ui, label, handling == id, true) {
                                self.set_field_text("handling", id);
                            }
                        }
                    });
                }

                ui.add_space(3.0);
                match handling.as_str() {
                    "size" => self.show_size_mode(ui),
                    "poster" => self.show_poster_mode(ui),
                    "multiple" => self.show_multiple_mode(ui),
                    "booklet" => self.show_booklet_mode(ui),
                    "label" => self.show_label_mode(ui),
                    "id_card" => self.show_id_card_mode(ui),
                    "repeat" => self.show_repeat_mode(ui),
                    _ => self.show_size_mode(ui),
                }
            });
        });
    }

    fn show_size_mode(&mut self, ui: &mut Ui) {
        let mut size = self.fields.text("size").unwrap_or("fit").to_owned();
        let before_size = size.clone();
        let mut scale = self.fields.number("custom_scale").unwrap_or(100.0);
        let mut scale_changed = false;
        let custom_enabled = size == "custom";

        RadioGroup::new(Label::from(tl!("Scale").to_owned()), Bind::bound(&mut size)).id_salt("size_group").show(ui, |ui, _| {
            Radio::new("actual".to_owned()).label(Label::from(tl!("Actual size").to_owned())).show(ui);
            Radio::new("fit".to_owned()).label(Label::from(tl!("Fit").to_owned())).show(ui);
            Radio::new("shrink".to_owned()).label(Label::from(tl!("Shrink oversized pages").to_owned())).show(ui);
            ui.horizontal(|ui| {
                Radio::new("custom".to_owned()).label(Label::from(tl!("Custom scale:").to_owned())).show(ui);
                ui.add_enabled_ui(custom_enabled, |ui| {
                    if ui.add(egui::DragValue::new(&mut scale).range(*CUSTOM_SCALE.start()..=*CUSTOM_SCALE.end()).speed(1.0).suffix("%")).changed() {
                        scale_changed = true;
                    }
                });
            });
        });
        if size != before_size {
            self.set_field_text("size", size);
        }
        if scale_changed {
            self.set_field_number("custom_scale", scale);
        }
    }

    fn show_poster_mode(&mut self, ui: &mut Ui) {
        let mut scale = self.fields.number("poster_scale").unwrap_or(200.0);
        ui.horizontal(|ui| {
            ui.label(tl!("Tile scale:"));
            if ui.add(egui::DragValue::new(&mut scale).range(10.0..=1000.0).speed(1.0).suffix("%")).changed() {
                self.set_field_number("poster_scale", scale);
            }
        });
        let mut overlap = self.fields.number("overlap").unwrap_or(18.0);
        ui.horizontal(|ui| {
            ui.label(tl!("Overlap:"));
            if ui.add(egui::DragValue::new(&mut overlap).range(0.0..=144.0).speed(1.0).suffix(" pt")).changed() {
                self.set_field_number("overlap", overlap);
            }
        });
        let cut = self.fields.bool("cut_marks").unwrap_or(true);
        let cb = Checkbox::new(Bind::given(cut)).label(Label::from(tl!("Cut marks").to_owned())).id_salt("cut_marks").show(ui);
        if let Some(on) = cb.value().copied() {
            self.set_field_bool("cut_marks", on);
        }
    }

    fn show_multiple_mode(&mut self, ui: &mut Ui) {
        let per = self.fields.text("per_sheet").unwrap_or("2").to_owned();
        let per_entries = [
            Entry::new("2".to_owned(), "2"),
            Entry::new("4".to_owned(), "4"),
            Entry::new("6".to_owned(), "6"),
            Entry::new("9".to_owned(), "9"),
            Entry::new("16".to_owned(), "16"),
            Entry::new("custom".to_owned(), tl!("Custom")),
        ];
        ui.horizontal(|ui| {
            ui.label(tl!("Pages per sheet:"));
            let picked = Select::new(Label::from(tl!("Pages per sheet:").trim_end_matches(':').to_owned()), Bind::given(per.clone()), &per_entries)
                .id_salt("per_sheet")
                .show(ui);
            if let Some(val) = picked.value() {
                self.set_field_text("per_sheet", val.clone());
            }
        });
        if per == "custom" {
            let mut cols = self.fields.number("cols").unwrap_or(2.0);
            let mut rows = self.fields.number("rows").unwrap_or(1.0);
            ui.horizontal(|ui| {
                ui.label(tl!("Columns"));
                if ui.add(egui::DragValue::new(&mut cols).range(1.0..=MAX_GRID as f64).speed(0.1)).changed() {
                    self.set_field_number("cols", cols.round());
                }
                ui.label(tl!("Rows"));
                if ui.add(egui::DragValue::new(&mut rows).range(1.0..=MAX_GRID as f64).speed(0.1)).changed() {
                    self.set_field_number("rows", rows.round());
                }
            });
        }
        let order = self.fields.text("order").unwrap_or("horizontal").to_owned();
        let order_entries = [
            Entry::new("horizontal".to_owned(), tl!("Horizontal")),
            Entry::new("horizontal_reversed".to_owned(), tl!("Horizontal reversed")),
            Entry::new("vertical".to_owned(), tl!("Vertical")),
            Entry::new("vertical_reversed".to_owned(), tl!("Vertical reversed")),
            Entry::new("cut_stack".to_owned(), tl!("Cut and stack")),
        ];
        ui.horizontal(|ui| {
            ui.label(tl!("Page order:"));
            let picked = Select::new(Label::from(tl!("Page order:").trim_end_matches(':').to_owned()), Bind::given(order.clone()), &order_entries)
                .id_salt("order")
                .show(ui);
            if let Some(val) = picked.value() {
                self.set_field_text("order", val.clone());
            }
        });
        let border = self.fields.bool("border").unwrap_or(false);
        let b = Checkbox::new(Bind::given(border)).label(Label::from(tl!("Print page border").to_owned())).id_salt("border").show(ui);
        if let Some(on) = b.value().copied() {
            self.set_field_bool("border", on);
        }
        let auto_rot = self.fields.bool("auto_rotate").unwrap_or(true);
        let r = Checkbox::new(Bind::given(auto_rot)).label(Label::from(tl!("Auto-rotate pages").to_owned())).id_salt("auto_rotate").show(ui);
        if let Some(on) = r.value().copied() {
            self.set_field_bool("auto_rotate", on);
        }
        if order == "cut_stack" {
            muted_caption(
                ui,
                tl!("Print single-sided. Keep the sheets in order, cut at the marks, then stack the piles left to right, top to bottom."),
            );
        }
    }

    fn show_booklet_mode(&mut self, ui: &mut Ui) {
        let subset = self.fields.text("booklet_subset").unwrap_or("both").to_owned();
        let subset_entries = [
            Entry::new("both".to_owned(), tl!("Both sides")),
            Entry::new("front".to_owned(), tl!("Front side only")),
            Entry::new("back".to_owned(), tl!("Back side only")),
        ];
        ui.horizontal(|ui| {
            ui.label(tl!("Booklet subset:"));
            let picked = Select::new(Label::from(tl!("Booklet subset:").trim_end_matches(':').to_owned()), Bind::given(subset), &subset_entries)
                .id_salt("booklet_subset")
                .show(ui);
            if let Some(val) = picked.value() {
                self.set_field_text("booklet_subset", val.clone());
            }
        });
        let binding = self.fields.text("binding").unwrap_or("left").to_owned();
        let binding_entries = [Entry::new("left".to_owned(), tl!("Left")), Entry::new("right".to_owned(), tl!("Right"))];
        ui.horizontal(|ui| {
            ui.label(tl!("Binding:"));
            let picked = Select::new(Label::from(tl!("Binding:").trim_end_matches(':').to_owned()), Bind::given(binding), &binding_entries)
                .id_salt("binding")
                .show(ui);
            if let Some(val) = picked.value() {
                self.set_field_text("binding", val.clone());
            }
        });
        let mut creep = self.fields.number("creep").unwrap_or(0.0);
        ui.horizontal(|ui| {
            ui.label(tl!("Creep:").trim_end_matches(':'));
            if ui.add(egui::DragValue::new(&mut creep).range(0.0..=pdfcraft_engine::print::MAX_CREEP).speed(0.05).suffix(" pt")).changed() {
                self.set_field_number("creep", creep);
            }
        });
    }

    fn show_label_mode(&mut self, ui: &mut Ui) {
        let flip = self.fields.bool("label_flip").unwrap_or(false);
        let cb = Checkbox::new(Bind::given(flip)).label(Label::from(tl!("Turn upside down (180°)").to_owned())).id_salt("label_flip").show(ui);
        if let Some(on) = cb.value().copied() {
            self.set_field_bool("label_flip", on);
        }
        muted_caption(
            ui,
            tl!("Cuts each page to its printed area, turns it upright and fits it to the sheet without stretching. One label per sheet."),
        );
    }

    fn show_id_card_mode(&mut self, ui: &mut Ui) {
        let scale = self.fields.text("id_card_scale").unwrap_or("100").to_owned();
        let entries = [Entry::new("100".to_owned(), "100%"), Entry::new("195".to_owned(), "195%")];
        ui.horizontal(|ui| {
            ui.label(tl!("Card scale"));
            let picked = Select::new(Label::from(tl!("Card scale").to_owned()), Bind::given(scale), &entries).id_salt("id_card_scale").show(ui);
            if let Some(val) = picked.value() {
                self.set_field_text("id_card_scale", val.clone());
            }
        });
        let swap = self.fields.bool("id_card_swap").unwrap_or(false);
        let cb = Checkbox::new(Bind::given(swap)).label(Label::from(tl!("Swap front and back").to_owned())).id_salt("id_card_swap").show(ui);
        if let Some(on) = cb.value().copied() {
            self.set_field_bool("id_card_swap", on);
        }
        muted_caption(ui, tl!("Select each card's front and back as consecutive pages. Crop away any surrounding page before printing."));
    }

    fn show_repeat_mode(&mut self, ui: &mut Ui) {
        let mut w = self.fields.number("repeat_width_mm").unwrap_or(50.0);
        let mut h = self.fields.number("repeat_height_mm").unwrap_or(50.0);
        let mut copies = self.fields.number("repeat_copies").unwrap_or(0.0);
        ui.horizontal(|ui| {
            ui.label(tl!("Piece width"));
            if ui.add(egui::DragValue::new(&mut w).range(1.0..=5080.0).speed(0.5).suffix(" mm")).changed() {
                self.set_field_number("repeat_width_mm", w);
            }
        });
        ui.horizontal(|ui| {
            ui.label(tl!("Piece height"));
            if ui.add(egui::DragValue::new(&mut h).range(1.0..=5080.0).speed(0.5).suffix(" mm")).changed() {
                self.set_field_number("repeat_height_mm", h);
            }
        });
        ui.horizontal(|ui| {
            ui.label(tl!("Copies per source page"));
            if ui.add(egui::DragValue::new(&mut copies).range(0.0..=10_000.0).speed(1.0)).changed() {
                self.set_field_number("repeat_copies", copies.round());
            }
        });
        muted_caption(ui, tl!("Each page fits proportionally inside the specified dimensions. Set copies to 0 to fill one sheet per source page."));
    }

    fn show_duplex_and_paper_group(&mut self, ui: &mut Ui, words: &PrintWords, busy: bool) {
        group_box(ui, Some(tl!("Paper")), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let free = self.own_dialog_note().is_none();
                if !self.duplex_by_layout {
                    let duplexes: [Entry<Option<Duplex>>; 4] = [
                        Entry::new(None, words.printer_default.clone()),
                        Entry::new(Some(Duplex::Off), words.one_sided.clone()),
                        Entry::new(Some(Duplex::LongEdge), words.long_edge.clone()),
                        Entry::new(Some(Duplex::ShortEdge), words.short_edge.clone()),
                    ];
                    ui.horizontal(|ui| {
                        ui.label(format!("{}:", words.duplex.as_str()));
                        let picked = Select::new(words.duplex.clone(), Bind::given(self.state.settings.duplex), &duplexes)
                            .enabled(free)
                            .id_salt("duplex")
                            .show(ui);
                        if let Some(duplex) = picked.value().copied() {
                            self.state.settings.duplex = duplex;
                        }
                    });
                }

                // Paper selector
                let current_paper = self.fields.text("paper").unwrap_or_default().to_owned();
                let mut entries: Vec<Entry<String>> = Vec::with_capacity(self.view.papers.len() + 2);
                if self.view.papers_loading {
                    entries.push(Entry::new("detecting".to_owned(), tl!("Detecting paper…")).enabled(false));
                }
                for (i, (key, label)) in self.view.papers.iter().enumerate() {
                    if self.view.papers_separator == Some(i) {
                        entries.push(Entry::separator());
                    }
                    entries.push(Entry::new(key.clone(), label.clone()));
                }
                ui.horizontal(|ui| {
                    ui.label(tl!("Paper:"));
                    let picked = Select::new(Label::from(tl!("Paper:").trim_end_matches(':').to_owned()), Bind::given(current_paper), &entries)
                        .id_salt("paper")
                        .show(ui);
                    if let Some(val) = picked.value()
                        && val != "detecting"
                    {
                        self.set_field_text("paper", val.clone());
                    }
                });

                // Compact paper action buttons
                ui.horizontal_wrapped(|ui| {
                    let custom = Button::new(Label::from(tl!("Custom…").to_owned()))
                        .tooltip(Label::from(tl!("Add a paper size of your own to the list").to_owned()))
                        .id_salt("custom")
                        .show(ui);
                    if clicked(&custom) {
                        self.requests.request_action("custom".to_owned());
                    }
                    if self.view.paper_is_custom {
                        let remove = Button::new(Label::from(tl!("Remove").to_owned()))
                            .tooltip(Label::from(tl!("Take this paper size off the list").to_owned()))
                            .id_salt("paper.remove")
                            .show(ui);
                        if clicked(&remove) {
                            self.requests.request_action("paper.remove".to_owned());
                        }
                    }
                    if self.view.paper_match_available {
                        let m = Button::new(Label::from(tl!("Match page at 100%").to_owned()))
                            .enabled(self.view.paper_match_enabled)
                            .id_salt("paper.match")
                            .show(ui);
                        if clicked(&m) {
                            self.requests.request_action("paper.match".to_owned());
                        }
                    }
                });

                if self.view.custom_open {
                    ui.add_space(3.0);
                    let mut name = self.fields.text("custom_name").unwrap_or_default().to_owned();
                    ui.horizontal(|ui| {
                        ui.label(tl!("Name"));
                        if ui.add_sized(vec2(120.0, 22.0), egui::TextEdit::singleline(&mut name).id_salt("custom_name")).changed() {
                            self.set_field_text("custom_name", name);
                        }
                    });
                    let mut w = self.fields.number("custom_width").unwrap_or(0.0);
                    let mut h = self.fields.number("custom_height").unwrap_or(0.0);
                    let suffix = format!(" {}", self.view.unit_suffix);
                    ui.horizontal(|ui| {
                        ui.label(tl!("Width"));
                        if ui
                            .add(
                                egui::DragValue::new(&mut w)
                                    .range(0.0..=self.view.max_custom_side)
                                    .speed(self.view.unit_speed)
                                    .fixed_decimals(self.view.unit_decimals)
                                    .suffix(suffix.clone()),
                            )
                            .changed()
                        {
                            self.set_field_number("custom_width", w);
                        }
                        ui.label(tl!("Height"));
                        if ui
                            .add(
                                egui::DragValue::new(&mut h)
                                    .range(0.0..=self.view.max_custom_side)
                                    .speed(self.view.unit_speed)
                                    .fixed_decimals(self.view.unit_decimals)
                                    .suffix(suffix),
                            )
                            .changed()
                        {
                            self.set_field_number("custom_height", h);
                        }
                    });
                    ui.horizontal(|ui| {
                        let add = Button::new(Label::from(tl!("Add").to_owned())).enabled(self.view.custom_accepted).id_salt("custom.add").show(ui);
                        if clicked(&add) {
                            self.requests.request_action("custom.add".to_owned());
                        }
                        let cancel = Button::new(Label::from(tl!("Cancel").to_owned())).id_salt("custom.cancel").show(ui);
                        if clicked(&cancel) {
                            self.requests.request_action("custom.cancel".to_owned());
                        }
                    });
                }
            });
        });
    }

    fn show_orientation_group(&mut self, ui: &mut Ui, busy: bool) {
        group_box(ui, Some(tl!("Orientation:").trim_end_matches(':')), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let current = self.fields.text("orientation").unwrap_or("auto").to_owned();
                let entries = [
                    Entry::new("auto".to_owned(), tl!("Auto portrait/landscape")),
                    Entry::new("portrait".to_owned(), tl!("Portrait")),
                    Entry::new("landscape".to_owned(), tl!("Landscape")),
                ];
                let picked = Select::new(Label::from(tl!("Orientation:").trim_end_matches(':').to_owned()), Bind::given(current), &entries)
                    .id_salt("orientation")
                    .show(ui);
                if let Some(val) = picked.value() {
                    self.set_field_text("orientation", val.clone());
                }
            });
        });
    }

    fn show_content_group(&mut self, ui: &mut Ui, busy: bool) {
        group_box(ui, Some(tl!("Comments & Forms")), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let current = self.fields.text("content").unwrap_or("document_and_markups").to_owned();
                let entries = [
                    Entry::new("document".to_owned(), tl!("Document")),
                    Entry::new("document_and_markups".to_owned(), tl!("Document and markups")),
                    Entry::new("document_and_stamps".to_owned(), tl!("Document and stamps")),
                    Entry::new("form_fields_only".to_owned(), tl!("Form fields only")),
                ];
                let picked = Select::new(Label::from(tl!("Comments & Forms").to_owned()), Bind::given(current), &entries).id_salt("content").show(ui);
                if let Some(val) = picked.value() {
                    self.set_field_text("content", val.clone());
                }
            });
        });
    }

    fn show_output_group(&mut self, ui: &mut Ui, busy: bool) {
        group_box(ui, Some(tl!("Advanced")), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let as_image = self.fields.bool("as_image").unwrap_or(false);
                let current = self.fields.text("dpi").unwrap_or("300").to_owned();
                let entries: Vec<Entry<String>> = IMAGE_DPI.iter().map(|v| Entry::new((*v as u32).to_string(), format!("{} dpi", *v as u32))).collect();
                ui.horizontal(|ui| {
                    ui.label(tl!("Resolution:"));
                    let picked = Select::new(Label::from(tl!("Resolution:").trim_end_matches(':').to_owned()), Bind::given(current), &entries)
                        .enabled(as_image)
                        .id_salt("dpi")
                        .show(ui);
                    if let Some(val) = picked.value() {
                        self.set_field_text("dpi", val.clone());
                    }
                });
                if as_image {
                    muted_caption(
                        ui,
                        tl!("Use it when a printer skips text, shading or transparency. The print is no longer searchable text; with Print in grayscale, the pictures are grey."),
                    );
                }
                for note in &self.view.status_notes {
                    muted_caption(ui, note);
                }
            });
        });
    }

    fn show_preview_column(&mut self, ui: &mut Ui, sheet: &PrintSheet) -> (Option<[u32; 2]>, Option<PagerStep>) {
        let mut paper_px = None;
        let mut step = None;
        let mut jumped = None;

        group_box(ui, Some(tl!("Preview")), |ui| {
            // Top metadata block (matching the classic Zoom / Document / Paper header).
            let scale_prefix = tl!("PDF scale: {scale}%").split('{').next().unwrap_or("PDF scale:");
            let mut scale_line = None;
            let mut other_notes = Vec::new();
            for note in &sheet.notes {
                let text = note.as_str();
                if scale_line.is_none() && text.starts_with(scale_prefix) {
                    scale_line = Some(text.to_owned());
                } else {
                    other_notes.push(text.to_owned());
                }
            }
            if let Some(scale) = scale_line {
                ui.label(RichText::new(scale).small());
            }
            if let Some(pdf_page) = &self.view.source_page_label {
                ui.label(RichText::new(pdf_page).small());
            }
            if !sheet.readout.as_str().is_empty() {
                ui.label(RichText::new(sheet.readout.as_str()).small());
            }

            ui.add_space(4.0);
            paper_px = paint_sheet_preview(ui, sheet, self.state.settings.grayscale);
            ui.add_space(4.0);

            // Bottom pager bar: [<] [slider] [>] Sheet X of Y
            if let Some(pager) = &self.preview_pager {
                ui.horizontal(|ui| {
                    let prev = ui.add_enabled(pager.back, egui::Button::new("◀").small());
                    ui.ctx().accesskit_node_builder(prev.id, |b| {
                        b.set_label(tl!("Previous").to_owned());
                    });
                    if prev.clicked() {
                        step = Some(PagerStep::Back);
                    }

                    if pager.count > 1 {
                        let mut page_num = pager.shown.clamp(1, pager.count);
                        let slider = egui::Slider::new(&mut page_num, 1..=pager.count).show_value(false).trailing_fill(true);
                        if ui.add_sized(vec2(72.0, 18.0), slider).changed() {
                            jumped = Some(page_num.saturating_sub(1));
                        }
                    }

                    let next = ui.add_enabled(pager.next, egui::Button::new("▶").small());
                    ui.ctx().accesskit_node_builder(next.id, |b| {
                        b.set_label(tl!("Next").to_owned());
                    });
                    if next.clicked() {
                        step = Some(PagerStep::Next);
                    }

                    let shown_str = pager.shown.to_string();
                    let count_str = pager.count.to_string();
                    let sheet_label = crate::i18n::fmt(tl!("Sheet {shown} of {count}"), &[("shown", &shown_str), ("count", &count_str)]);
                    ui.label(RichText::new(sheet_label).small());
                });
            }

            if !other_notes.is_empty() {
                ui.add_space(2.0);
                for note in other_notes {
                    muted_caption(ui, &note);
                }
            }
        });

        if let Some(target) = jumped {
            self.sheet_jump = Some(target);
        }
        (paper_px, step)
    }
}

/// Subtle bordered group box matching the compact desktop dialog style, using theme colors.
fn group_box(ui: &mut Ui, title: Option<&str>, add_contents: impl FnOnce(&mut Ui)) {
    let visuals = ui.visuals();
    let frame = Frame::NONE
        .fill(visuals.faint_bg_color)
        .stroke(visuals.widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(8, 6));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        if let Some(title) = title {
            ui.label(RichText::new(title).strong().small());
            ui.add_space(2.0);
        }
        add_contents(ui);
    });
}

/// Compact toggle button for Page Sizing & Handling modes.
fn mode_tile(ui: &mut Ui, label: &str, active: bool, enabled: bool) -> bool {
    let visuals = ui.visuals();
    let fill = if active { visuals.selection.bg_fill } else { visuals.widgets.inactive.weak_bg_fill };
    let stroke = if active { visuals.selection.stroke } else { visuals.widgets.inactive.bg_stroke };
    let text_color = if active { visuals.selection.stroke.color } else { visuals.text_color() };
    let button = egui::Button::new(RichText::new(label).small().color(text_color)).fill(fill).stroke(stroke).corner_radius(CornerRadius::same(2));
    ui.add_enabled(enabled, button).clicked()
}

fn muted_caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(ui.visuals().weak_text_color()));
}

/// Paints the live print sheet preview inside a well and returns the drawn paper size in physical pixels.
fn paint_sheet_preview(ui: &mut Ui, sheet: &PrintSheet, grayscale: bool) -> Option<[u32; 2]> {
    let width = ui.available_width().max(180.0);
    let desired = vec2(width, 250.0);
    let (rect, _response) = ui.allocate_exact_size(desired, Sense::hover());
    let (extreme_bg, border_stroke, text_color, weak_text) = {
        let v = ui.visuals();
        (v.extreme_bg_color, v.widgets.noninteractive.bg_stroke, v.text_color(), v.weak_text_color())
    };
    let painter = ui.painter_at(rect);

    painter.rect(rect, CornerRadius::same(2), extreme_bg, border_stroke, StrokeKind::Inside);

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

    // Printed paper is white in every theme.
    painter.rect_filled(paper_rect, 0.0, Color32::WHITE);

    let tint = if grayscale { Color32::from_gray(235) } else { Color32::WHITE };
    if let SheetContent::Pages(pages) = &sheet.content {
        let clipped = ui.painter_at(paper_rect.intersect(rect));
        for page in pages {
            paint_sheet_page(&clipped, page, &to_screen, tint, weak_text);
        }
    }

    let border_stroke = Stroke::new(1.0, Color32::from_gray(90));
    for border in &sheet.borders {
        painter.rect_stroke(rect_to_screen(*border), 0.0, border_stroke, StrokeKind::Inside);
    }
    let cut_stroke = Stroke::new(0.75, Color32::from_gray(140));
    for [from, to] in &sheet.cuts {
        painter.line_segment([to_screen(*from), to_screen(*to)], cut_stroke);
    }
    painter.rect_stroke(paper_rect, 0.0, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Outside);

    let ppp = ui.ctx().pixels_per_point();
    let px_w = (paper_rect.width() * ppp).round().max(1.0) as u32;
    let px_h = (paper_rect.height() * ppp).round().max(1.0) as u32;
    Some([px_w, px_h])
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
        painter.rect_filled(rect, 0.0, Color32::from_gray(242));
        painter.rect_stroke(rect, 0.0, Stroke::new(0.75, Color32::from_gray(190)), StrokeKind::Inside);
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, &page.number, egui::FontId::proportional(11.0), fallback_ink);
    }
}
