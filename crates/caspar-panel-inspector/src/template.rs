//! `InspectorTemplateWidget`: the template data table, Import Fields, the
//! expected-result box, and the option rows the inspector mounts as a
//! separate "Template Settings" section.

use std::collections::HashMap;

use crate::host::{
    InspectorEvent, ItemId, ItemKind, KeyValue, LibraryItem, PlayoutType, SheetConnection,
    SheetRow, SheetRowsOrigin, Value,
};
use crate::key_value_dialog::{DialogOutcome, KeyValueDialog};
use crate::section::{self, Ctx, Section, DIM};
use crate::sections::{key_value_table, KeyValueTable, TableActions};
use crate::template_logic::{
    self, expected_base_row, merge_debug_data, parse_debug_data, step_value,
};

/// `Template::DEFAULT_AUTO_LOOP_DELAY`.
pub const DEFAULT_AUTO_LOOP_DELAY: i32 = 5;
/// `comboBoxNewlineBehavior`.
pub const NEWLINE_BEHAVIOURS: [&str; 3] = ["Ignore", "innerText", "innerHTML"];
/// `Ograf::Mode::Cycle`.
const OGRAF_CYCLE: i32 = template_logic::mode::CYCLE;
/// Past this a taller table stops helping and it scrolls within itself.
const MAXIMUM_VISIBLE_ROWS: usize = 20;
/// The data table's egui id salt.
pub const TABLE_ID: &str = "inspector-template-data";

/// `QDir(dir).filePath(name)`: a trailing slash on the folder is dropped
/// first, and an absolute name is returned as it is.
pub fn dir_file_path(dir: &str, name: &str) -> String {
    if name.starts_with('/') {
        return name.to_string();
    }
    let dir = if dir.len() > 1 {
        dir.strip_suffix('/').unwrap_or(dir)
    } else {
        dir
    };
    if dir.is_empty() || dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// The colour of a line in the expected-result box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// rgb(150, 180, 215): a heading.
    Blue,
    /// rgb(220, 130, 130): the value picks no row.
    Red,
    /// rgb(230, 180, 80): fewer lines than were asked for.
    Amber,
    /// rgb(140, 140, 140).
    Grey,
    /// The text colour.
    Normal,
}

impl Tone {
    /// The colour to draw in.
    pub fn colour(self, ui: &egui::Ui) -> egui::Color32 {
        match self {
            Tone::Blue => egui::Color32::from_rgb(150, 180, 215),
            Tone::Red => egui::Color32::from_rgb(220, 130, 130),
            Tone::Amber => egui::Color32::from_rgb(230, 180, 80),
            Tone::Grey => egui::Color32::from_rgb(140, 140, 140),
            Tone::Normal => ui.visuals().text_color(),
        }
    }
}

/// One line of `treeExpected`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedLine {
    /// A spanned header (`makeHeader`) or a spanned "line n (row m)" line.
    Spanned(String, Tone),
    /// A column and its value; an empty value is drawn grey.
    Cell(String, String),
}

/// What `renderExpectedRow` puts in the box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedRender {
    /// The lines.
    pub lines: Vec<ExpectedLine>,
    /// The status line under them.
    pub status: String,
    /// Some block got fewer lines than it asked for.
    pub any_short: bool,
}

/// `renderExpectedRow`. `value_of` reads a key's value from the table, trimmed
/// (`currentTemplateFieldValue`). `None` where the C++ leaves the box alone:
/// no connection, or no rows yet.
pub fn render_expected(
    connection: &SheetConnection,
    rows: &[SheetRow],
    columns: &[String],
    value_of: impl Fn(&str) -> String,
) -> Option<ExpectedRender> {
    if !connection.is_valid() || rows.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    if !connection.has_blocks() {
        return Some(ExpectedRender {
            lines,
            status: format!("{} rows", rows.len()),
            any_short: false,
        });
    }
    let count = rows.len() as i32;
    let mut summary: Vec<String> = Vec::new();
    let mut any_short = false;
    for (field_index, (field, wanted)) in connection.blocks.iter().enumerate() {
        let wanted = *wanted;
        // The named field, or the raw f-key standing in for it: the nth
        // declared field falls back to f(n-1).
        let mut raw_start = value_of(field);
        if raw_start.is_empty() {
            raw_start = value_of(&format!("f{field_index}"));
        }
        if raw_start.is_empty() {
            lines.push(ExpectedLine::Spanned(
                format!("{field}: not set"),
                Tone::Blue,
            ));
            summary.push(format!("{field} = ?"));
            continue;
        }
        let (start, how) = expected_base_row(connection, rows, &raw_start, wanted);
        if start < 0 || start >= count {
            lines.push(ExpectedLine::Spanned(
                format!("{field} = {raw_start}: {how}"),
                Tone::Red,
            ));
            summary.push(format!("{field} = {raw_start}!"));
            continue;
        }
        // A counted set is as long as its run; a declared block as declared.
        let mut length = wanted;
        if connection.counts_sets() {
            length = 1;
            while start + length < count
                && !rows[(start + length) as usize]
                    .get(&connection.sets_column)
                    .map(|v| v.trim().is_empty())
                    .unwrap_or(true)
            {
                length += 1;
            }
        }
        let available = length.min(count - start);
        let is_short = available < wanted && !connection.counts_sets();
        if is_short {
            any_short = true;
            lines.push(ExpectedLine::Spanned(
                format!("{field} = {raw_start} \u{b7} {how} \u{b7} {available} of {wanted} lines"),
                Tone::Amber,
            ));
        } else if available > 1 {
            lines.push(ExpectedLine::Spanned(
                format!("{field} = {raw_start} \u{b7} {how} \u{b7} {available} lines"),
                Tone::Blue,
            ));
        }
        summary.push(if is_short {
            format!("{field} = {raw_start} ({available}/{wanted})")
        } else {
            format!("{field} = {raw_start}")
        });
        for line in 0..available {
            let row = &rows[(start + line) as usize];
            if available > 1 {
                lines.push(ExpectedLine::Spanned(
                    format!("   line {}  (row {})", line + 1, start + line),
                    Tone::Grey,
                ));
            }
            // The sheet's own column order, then anything else the row has.
            let mut ordered: Vec<String> = columns.to_vec();
            for column in row.keys() {
                if !ordered.contains(column) {
                    ordered.push(column.clone());
                }
            }
            for column in &ordered {
                if let Some(value) = row.get(column) {
                    lines.push(ExpectedLine::Cell(format!("      {column}"), value.clone()));
                }
            }
        }
    }
    Some(ExpectedRender {
        lines,
        status: format!("{} rows \u{b7} {}", rows.len(), summary.join("  ")),
        any_short,
    })
}

/// The expected-result box under the table.
#[derive(Default)]
struct Expected {
    visible: bool,
    connection: SheetConnection,
    rows: Vec<SheetRow>,
    origin: SheetRowsOrigin,
    request: String,
    status: String,
    show_tree: bool,
    heading: String,
    heading_tooltip: String,
    /// The freshness label is cleared until rows arrive.
    has_origin: bool,
}

/// `InspectorTemplateWidget`.
pub struct TemplateSection {
    item: Option<ItemId>,
    library: Option<LibraryItem>,
    lock: bool,
    field_counter: usize,
    table: KeyValueTable,
    tooltips: HashMap<usize, String>,
    use_stored_data: bool,
    use_uppercase_data: bool,
    trigger_on_next: bool,
    send_as_json: bool,
    newline_behaviour: i32,
    auto_play: bool,
    auto_loop: bool,
    auto_loop_delay: i32,
    import_values: bool,
    dialog: Option<(KeyValueDialog, bool)>,
    /// A dialog closed: the keyboard focus goes back to the table, as Qt
    /// gives it back to the widget that had it before the dialog.
    refocus_table: bool,
    expected: Expected,
    /// Library stored data dropped on the table, for the host to add as
    /// `AddTemplateDataEvent(name, true)` (one undo step).
    dropped: Vec<String>,
}

impl Default for TemplateSection {
    fn default() -> Self {
        Self {
            item: None,
            library: None,
            lock: false,
            field_counter: 0,
            table: KeyValueTable::default(),
            tooltips: HashMap::new(),
            use_stored_data: false,
            use_uppercase_data: false,
            trigger_on_next: false,
            send_as_json: false,
            newline_behaviour: 0,
            auto_play: false,
            auto_loop: false,
            auto_loop_delay: DEFAULT_AUTO_LOOP_DELAY,
            import_values: false,
            dialog: None,
            refocus_table: false,
            expected: Expected::default(),
            dropped: Vec::new(),
        }
    }
}

impl TemplateSection {
    /// An empty section.
    pub fn new() -> Self {
        Self::default()
    }

    /// The template field rows.
    pub fn rows(&self) -> &[KeyValue] {
        &self.table.rows
    }

    /// The data table (rows, current row and its Qt view).
    pub fn table(&self) -> &KeyValueTable {
        &self.table
    }

    /// The title of the open add or edit dialog, if one is open.
    pub fn dialog_title(&self) -> Option<&str> {
        self.dialog.as_ref().map(|(d, _)| d.title())
    }

    /// Closes the open add or edit dialog as Cancel (Esc) does.
    pub fn reject_dialog(&mut self) {
        self.dialog = None;
        self.refocus_table = true;
    }

    /// The number the next new field is named with.
    pub fn field_counter(&self) -> usize {
        self.field_counter
    }

    fn update_models(&self, cx: &mut Ctx) {
        // The table can outlive the selected command; never touch a gone one.
        if let Some(item) = cx.alive(self.item) {
            cx.set(
                item,
                "templateDataModels",
                Value::KeyValues(self.table.rows.clone()),
            );
        }
    }

    fn template_name(&self, cx: &Ctx) -> String {
        cx.alive(self.item)
            .map(|item| cx.get(item, "templateName").as_text())
            .unwrap_or_default()
    }

    fn value_of(&self, key: &str) -> String {
        self.table
            .rows
            .iter()
            .find(|r| r.key == key)
            .map(|r| r.value.trim().to_string())
            .unwrap_or_default()
    }

    fn new_row_dialog(&self, ctx: Option<&egui::Context>) -> KeyValueDialog {
        let mut dialog = KeyValueDialog::new("New Template Data");
        if let Some(ctx) = ctx {
            dialog = dialog.near_cursor(ctx);
        }
        dialog.set_key(&format!("f{}", self.field_counter));
        dialog
    }

    /// `showAddTemplateDataDialog`: the rundown's request to add a row. The
    /// row goes after the last one; nothing while the rundown is locked.
    pub fn show_add_dialog(&mut self) {
        if self.lock {
            return;
        }
        self.table.current = self.table.rows.len().checked_sub(1);
        self.dialog = Some((self.new_row_dialog(None), false));
    }

    /// Library stored data dropped on the table since the last call, oldest
    /// first.
    pub fn take_dropped(&mut self) -> Vec<String> {
        std::mem::take(&mut self.dropped)
    }

    /// `addTemplateData`: a value dropped from elsewhere replaces the table
    /// with a single `f0` row.
    pub fn add_template_data(&mut self, cx: &mut Ctx, value: &str, stored_data: bool) {
        if self.library.as_ref().map(|l| l.r#type.as_str())
            != Some(crate::host::rundown_type::TEMPLATE)
        {
            return;
        }
        self.table.rows.clear();
        self.tooltips.clear();
        self.field_counter = 0;
        self.table
            .rows
            .push(KeyValue::new(format!("f{}", self.field_counter), value));
        self.table.current = Some(0);
        self.field_counter += 1;
        if self.use_stored_data != stored_data {
            self.use_stored_data = stored_data;
            self.apply_bool(cx, "useStoredData", stored_data);
        }
        // currentItemChanged writes the table.
        self.update_models(cx);
    }

    fn apply_bool(&self, cx: &mut Ctx, property: &str, value: bool) {
        if let Some(item) = cx.alive(self.item) {
            cx.apply(item, property, Value::Bool(value));
        }
    }

    fn apply_int(&self, cx: &mut Ctx, property: &str, value: i32) {
        if let Some(item) = cx.alive(self.item) {
            cx.apply(item, property, Value::Int(value));
        }
    }

    /// `loadDebugData`: Import Fields.
    pub fn load_debug_data(&mut self, cx: &mut Ctx) {
        let status = |cx: &mut Ctx, text: String| cx.fire(InspectorEvent::Statusbar(text, 3000));
        let (Some(_), Some(library)) = (cx.alive(self.item), self.library.clone()) else {
            return;
        };
        let device_name = library.device_name.clone();
        if device_name.is_empty() {
            status(
                cx,
                "Load debug data: no device assigned to this item".into(),
            );
            return;
        }
        let template_path = cx
            .host
            .device(&device_name)
            .map(|d| d.template_path)
            .unwrap_or_default();
        if template_path.is_empty() {
            status(
                cx,
                format!("No template path configured for device: {device_name}"),
            );
            return;
        }
        let template_name = self.template_name(cx);
        if template_name.is_empty() {
            status(cx, "Load debug data: no template name set".into());
            return;
        }
        // An OGraf graphic says the same in a standard way, so it goes first.
        if let Some(manifest) = cx.host.ograf_manifest(&template_path, &template_name) {
            self.load_ograf_fields(cx, &manifest);
            return;
        }
        let file_path = dir_file_path(&template_path, &format!("{template_name}.html"));
        let Some(content) = cx.host.read_template_text(&file_path) else {
            status(cx, format!("Could not open template file: {file_path}"));
            return;
        };
        let Some(data) = parse_debug_data(&content) else {
            status(cx, format!("No window.debugData found in: {file_path}"));
            return;
        };
        let added = merge_debug_data(&mut self.table.rows, &data, self.import_values);
        self.field_counter = self.table.rows.len();
        if data.fields.is_empty() {
            status(
                cx,
                format!("window.debugData found but no key-value pairs parsed in: {file_path}"),
            );
            return;
        }
        self.update_models(cx);
        status(
            cx,
            format!(
                "Imported {} fields ({} new) from: {}",
                data.fields.len(),
                added,
                file_path
            ),
        );
    }

    /// `loadOgrafFields`.
    fn load_ograf_fields(&mut self, cx: &mut Ctx, manifest: &crate::host::OgrafManifest) {
        if !manifest.valid {
            cx.fire(InspectorEvent::Statusbar(
                format!("OGraf manifest could not be read: {}", manifest.error),
                3000,
            ));
            return;
        }
        if manifest.fields.is_empty() {
            cx.fire(InspectorEvent::Statusbar(
                format!("\"{}\" declares no editable fields.", manifest.name),
                3000,
            ));
            return;
        }
        let mut added = 0;
        for field in &manifest.fields {
            let index = match self.table.rows.iter().rposition(|r| r.key == field.key) {
                Some(i) => i,
                None => {
                    let value = if self.import_values {
                        field.value.as_str()
                    } else {
                        ""
                    };
                    self.table.rows.push(KeyValue::new(&field.key, value));
                    added += 1;
                    self.table.rows.len() - 1
                }
            };
            let row = &mut self.table.rows[index];
            row.mode = field.mode;
            if field.mode == OGRAF_CYCLE && !field.cycle_values.is_empty() {
                row.cycle_values = field.cycle_values.clone();
            }
            if !field.label.is_empty() && field.label != field.key {
                self.tooltips.insert(index, field.label.clone());
            }
        }
        self.field_counter = self.table.rows.len();
        self.update_models(cx);
        cx.fire(InspectorEvent::Statusbar(
            format!(
                "Imported {} fields ({} new) from OGraf graphic \"{}\"",
                manifest.fields.len(),
                added,
                manifest.name
            ),
            3000,
        ));
    }

    // ---- expected result ----

    /// `refreshExpectedBinding`: show or hide the box for the selected item.
    fn refresh_expected_binding(&mut self, cx: &mut Ctx, force_reload: bool) {
        let e = &mut self.expected;
        e.connection = SheetConnection::default();
        e.rows.clear();
        let template = cx
            .alive(self.item)
            .map(|item| cx.get(item, "templateName").as_text());
        if let (Some(template), Some(library)) = (&template, &self.library) {
            e.connection = cx.host.sheet_connection(&library.device_name, template);
        }
        // Declared but unusable is shown, not hidden.
        if e.connection.declared && !e.connection.is_valid() {
            e.visible = true;
            e.heading = "sheetConnection".into();
            e.heading_tooltip.clear();
            e.show_tree = false;
            e.has_origin = false;
            e.status = "declared without a \"tab\" \u{2014} nothing can be read".into();
            return;
        }
        let connected = e.connection.is_valid();
        e.visible = connected;
        if !connected {
            return;
        }
        e.show_tree = e.connection.has_blocks();
        e.heading = if e.connection.has_blocks() {
            format!(
                "{} \u{2192} {}",
                e.connection.tab,
                e.connection.fields().join(", ")
            )
        } else {
            e.connection.tab.clone()
        };
        e.heading_tooltip = if e.connection.counts_sets() {
            "Sets are found by counting runs of member rows, the way the template's own findTeams() does.".into()
        } else {
            "One line: the row whose ID equals the value, else that position. Several lines: base row (value - 1) x lines, the way the template's own getNumberForRow() does.".into()
        };
        e.status = "reading...".into();
        e.origin = SheetRowsOrigin::default();
        e.has_origin = false;
        self.request_expected_rows(cx, force_reload);
    }

    fn request_expected_rows(&mut self, cx: &mut Ctx, force_reload: bool) {
        if cx.alive(self.item).is_none()
            || self.library.is_none()
            || !self.expected.connection.is_valid()
        {
            return;
        }
        let template = self.template_name(cx);
        // The projects already found answer first; the folders are walked
        // again only when this one is unknown, or Refresh asks.
        let mut known = cx.host.sheet_project_for(&template, false);
        if force_reload || !known {
            known = cx.host.sheet_project_for(&template, true);
        }
        if !known {
            self.expected.status = "no sheet project for this template".into();
            return;
        }
        self.expected.request = format!(
            "expected|{}|{}|{}",
            template,
            self.expected.connection.tab,
            cx.host.now_millis()
        );
        self.expected.status = "reading...".into();
        let tab = self.expected.connection.tab.clone();
        let request = self.expected.request.clone();
        cx.host
            .fetch_sheet_rows(&template, &tab, &request, force_reload);
    }

    /// `sheetRowsReady` / `sheetRowsFailed`, polled.
    fn poll_expected(&mut self, cx: &mut Ctx) {
        if self.expected.request.is_empty() {
            return;
        }
        match cx.host.sheet_rows(&self.expected.request) {
            None => {}
            Some(Ok((rows, origin))) => {
                self.expected.rows = rows;
                self.expected.origin = origin;
                self.expected.has_origin = true;
            }
            Some(Err(reason)) => self.expected.status = reason,
        }
    }

    fn expected_ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        if !self.expected.visible {
            return;
        }
        let rendered = render_expected(
            &self.expected.connection,
            &self.expected.rows,
            &self.expected.origin.columns,
            |k| self.value_of(k),
        );
        let (status, status_tone) = match &rendered {
            Some(r) => (
                r.status.clone(),
                if r.any_short { Tone::Amber } else { Tone::Grey },
            ),
            None => (self.expected.status.clone(), Tone::Grey),
        };
        let small =
            |text: &str, colour: egui::Color32| egui::RichText::new(text).size(10.0).color(colour);
        let mut refresh = false;
        ui.horizontal(|ui| {
            ui.label(small(&self.expected.heading, Tone::Blue.colour(ui)).strong())
                .on_hover_text(&self.expected.heading_tooltip);
            ui.label(small(&status, status_tone.colour(ui)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                refresh = ui
                    .button(small("Refresh", egui::Color32::WHITE))
                    .on_hover_text("Read the tab again now")
                    .clicked();
                if self.expected.has_origin {
                    let (text, tone) = template_logic::freshness(&self.expected.origin);
                    let colour = match tone {
                        2 => egui::Color32::from_rgb(200, 90, 80),
                        1 => egui::Color32::from_rgb(200, 160, 60),
                        _ => Tone::Grey.colour(ui),
                    };
                    let tooltip = if self.expected.origin.age_seconds.is_some() {
                        format!("Stored {}", self.expected.origin.cached_at_text)
                    } else if self.expected.origin.is_cached() {
                        "This cache does not report when it stored these rows".to_string()
                    } else {
                        "Read from the sheet just now".to_string()
                    };
                    ui.label(small(&text, colour)).on_hover_text(tooltip);
                }
            });
        });
        if self.expected.show_tree {
            if let Some(r) = &rendered {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("inspector-template-expected")
                        .max_height(18.0 * 18.0)
                        .show(ui, |ui| {
                            egui::Grid::new("inspector-template-expected-grid")
                                .num_columns(2)
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new("Column").strong());
                                    ui.label(egui::RichText::new("Value").strong());
                                    ui.end_row();
                                    for line in &r.lines {
                                        match line {
                                            ExpectedLine::Spanned(text, tone) => {
                                                ui.label(
                                                    egui::RichText::new(text)
                                                        .color(tone.colour(ui)),
                                                );
                                                ui.label("");
                                            }
                                            ExpectedLine::Cell(column, value) => {
                                                ui.label(column);
                                                if value.is_empty() {
                                                    ui.label(
                                                        egui::RichText::new(value)
                                                            .color(Tone::Grey.colour(ui)),
                                                    );
                                                } else {
                                                    ui.label(value);
                                                }
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                });
            }
        }
        if refresh {
            // Re-read the declaration as well as the rows.
            if let (Some(_), Some(library)) = (cx.alive(self.item), self.library.clone()) {
                let template = self.template_name(cx);
                cx.host
                    .forget_sheet_connection(&library.device_name, &template);
            }
            self.refresh_expected_binding(cx, true);
        }
    }

    /// The option rows: the inspector's "Template Settings" section.
    pub fn settings_ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let layout = section::FormLayout::new(
            ui,
            [
                "Use stored data",
                "Use uppercase data",
                "Trigger on next",
                "Send as JSON",
                "Newline behavior",
                "Auto-play",
                "Auto-Loop",
            ],
            0.0,
        );
        ui.horizontal(|ui| {
            layout.label(ui, "Use stored data", true);
            if section::check(ui, &mut self.use_stored_data, "", true) {
                self.apply_bool(cx, "useStoredData", self.use_stored_data);
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Use uppercase data", true);
            if section::check(ui, &mut self.use_uppercase_data, "", true) {
                self.apply_bool(cx, "useUppercaseData", self.use_uppercase_data);
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Trigger on next", true);
            if section::check(ui, &mut self.trigger_on_next, "", true) {
                self.apply_bool(cx, "triggerOnNext", self.trigger_on_next);
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Send as JSON", true);
            if section::check(ui, &mut self.send_as_json, "", true) {
                self.apply_bool(cx, "sendAsJson", self.send_as_json);
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Newline behavior", true);
            let items: Vec<String> = NEWLINE_BEHAVIOURS.iter().map(|s| s.to_string()).collect();
            if let Some(index) = layout.field(ui, |ui| {
                section::combo(
                    ui,
                    "inspector-template-newline",
                    &items,
                    &mut self.newline_behaviour,
                    true,
                )
            }) {
                self.apply_int(cx, "newlineBehavior", index);
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Auto-play", true);
            if section::check(ui, &mut self.auto_play, "", true) {
                self.apply_bool(cx, "autoPlay", self.auto_play);
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Auto-Loop", true);
            if section::check(ui, &mut self.auto_loop, "", true) {
                self.apply_bool(cx, "autoLoop", self.auto_loop);
            }
            let rest = layout.field_w - ui.spacing().icon_width - ui.spacing().item_spacing.x;
            if section::field_of_width(ui, rest, |ui| {
                section::spin(ui, &mut self.auto_loop_delay, 1, 3600, " sec", true)
            }) {
                self.apply_int(cx, "autoLoopDelay", self.auto_loop_delay);
            }
        });
    }

    fn handle_table(&mut self, ui: &egui::Ui, cx: &mut Ctx, actions: TableActions) {
        if actions.current_changed && self.table.current.is_some() {
            self.update_models(cx);
        }
        if actions.add {
            self.dialog = Some((self.new_row_dialog(Some(ui.ctx())), false));
        }
        if actions.edit {
            if let Some(row) = self
                .table
                .current
                .and_then(|i| self.table.rows.get(i))
                .cloned()
            {
                let mut dialog = KeyValueDialog::new("Edit Template Data").near_cursor(ui.ctx());
                dialog.set_key(&row.key);
                dialog.set_value(&row.value);
                dialog.set_mode(row.mode);
                dialog.set_cycle_values(&row.cycle_values);
                self.dialog = Some((dialog, true));
            }
        }
        if actions.remove && self.table.remove_current() {
            self.tooltips.clear();
            self.update_models(cx);
            if self.table.rows.is_empty() {
                self.field_counter = 0;
            }
        }
        if actions.copy || actions.duplicate {
            if let Some(text) = self.table.copy_text(true) {
                cx.host.set_clipboard_text(&text);
            }
        }
        if actions.paste || actions.duplicate {
            let text = cx.host.clipboard_text();
            // Not written until the current row changes, as in the C++.
            self.table.paste(&text, true);
        }
        if let Some((i, up)) = actions.step {
            if let Some(row) = self.table.rows.get_mut(i) {
                if let Some(value) = step_value(row.mode, &row.value, &row.cycle_values, up) {
                    row.value = value;
                    if !self.lock {
                        self.update_models(cx);
                    }
                }
            }
        }
        if let Some((i, colour)) = actions.colour {
            if let Some(row) = self.table.rows.get_mut(i) {
                row.value = colour;
                if !self.lock {
                    self.update_models(cx);
                }
            }
        }
    }

    fn dialog_ui(&mut self, ctx: &egui::Context, cx: &mut Ctx) {
        let Some((dialog, editing)) = &mut self.dialog else {
            return;
        };
        match dialog.show(ctx) {
            DialogOutcome::Open => {}
            DialogOutcome::Rejected => {
                self.dialog = None;
                self.refocus_table = true;
            }
            DialogOutcome::Accepted(result) => {
                let editing = *editing;
                self.dialog = None;
                self.refocus_table = true;
                if editing {
                    if let Some(row) = self.table.current.and_then(|i| self.table.rows.get_mut(i)) {
                        row.key = result.key;
                        row.value = result.value;
                        row.mode = result.mode;
                        row.cycle_values = result.cycle_values;
                    }
                    self.update_models(cx);
                } else {
                    let row = KeyValue {
                        key: result.key,
                        value: result.value,
                        mode: result.mode,
                        cycle_values: result.cycle_values,
                    };
                    let at = self.table.insert_after_current(row);
                    self.tooltips.clear();
                    self.table.current = Some(at);
                    self.field_counter += 1;
                    // setCurrentItem moves the current row, which writes the table.
                    self.update_models(cx);
                }
            }
        }
    }
}

impl Section for TemplateSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        self.item = None;
        self.library = cx.selection.map(|s| s.library.clone());
        if let Some(sel) = cx
            .selection
            .cloned()
            .filter(|s| s.kind == ItemKind::Template)
        {
            let item = sel.item;
            self.item = Some(item);
            self.use_stored_data = cx.get(item, "useStoredData").as_bool();
            self.use_uppercase_data = cx.get(item, "useUppercaseData").as_bool();
            self.trigger_on_next = cx.get(item, "triggerOnNext").as_bool();
            self.auto_play = cx.get(item, "autoPlay").as_bool();
            self.auto_loop = cx.get(item, "autoLoop").as_bool();
            self.auto_loop_delay = cx.get(item, "autoLoopDelay").as_int().clamp(1, 3600);
            self.send_as_json = cx.get(item, "sendAsJson").as_bool();
            let newline = cx.get(item, "newlineBehavior").as_int();
            // QComboBox::setCurrentIndex ignores an index it does not have.
            if (0..NEWLINE_BEHAVIOURS.len() as i32).contains(&newline) {
                self.newline_behaviour = newline;
            }
            self.table =
                KeyValueTable::with_rows(cx.get(item, "templateDataModels").as_key_values());
            self.tooltips.clear();
            self.field_counter = self.table.rows.len();
        }
        self.expected.request.clear();
        self.refresh_expected_binding(cx, false);
    }

    fn repository_rundown(&mut self, _cx: &mut Ctx, repository: bool) {
        self.lock = repository;
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        self.poll_expected(cx);
        let mut actions = TableActions::default();
        // InspectorTemplateWidget.ui: add and remove above the table on the
        // right, the table, then Update on the left and Import Fields with
        // "+ values" on the right.
        let row = egui::vec2(ui.available_width(), section::FIELD_HEIGHT);
        ui.allocate_ui_with_layout(
            row,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.add_space(6.0);
                // `toolButtonRemoveTemplateData`/`...AddTemplateData`: the
                // app style sheet's Remove.png/Add.png on the .ui's dark box.
                if section::dark_image_button(ui, "Remove.png", "RemoveHover.png", "Remove field") {
                    actions.remove = true;
                }
                if section::dark_image_button(ui, "Add.png", "AddHover.png", "Add new field") {
                    actions.add = true;
                }
            },
        );
        if std::mem::take(&mut self.refocus_table) {
            ui.memory_mut(|m| m.request_focus(egui::Id::unique(TABLE_ID)));
        }
        let table = key_value_table(ui, TABLE_ID, &mut self.table, true, MAXIMUM_VISIBLE_ROWS);
        actions = TableActions {
            add: actions.add || table.add,
            remove: actions.remove || table.remove,
            ..table
        };
        // `dropMimeData` fires `AddTemplateDataEvent`, which comes back to
        // `addTemplateData`: the host applies it as one undo step.
        if let Some(name) = actions.library_data.take() {
            self.dropped.push(name);
            ui.ctx().request_repaint();
        }
        ui.horizontal(|ui| {
            let update = egui::Button::new(egui::RichText::new("Update").size(10.0).strong().color(egui::Color32::WHITE))
                .fill(egui::Color32::from_rgba_unmultiplied(50, 80, 120, 220));
            let response = ui.add(update).on_hover_text("Send the template data below to the on-air template");
            crate::undo::probe(ui, &response);
            if response.clicked() && cx.alive(self.item).is_some() {
                self.update_models(cx);
                cx.fire(InspectorEvent::ExecutePlayout(PlayoutType::Update));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                let import_tip = "When checked, import both keys and values. When unchecked, import only field names with empty values.";
                section::check(ui, &mut self.import_values, "+ values", true);
                ui.label("").on_hover_text(import_tip);
                let import = ui
                    .button("Import Fields")
                    .on_hover_text("Import field names (and optionally values) from window.debugData in the HTML template");
                crate::undo::probe(ui, &import);
                if import.clicked() {
                    self.load_debug_data(cx);
                }
            });
        });
        if let Some(tip) = self.table.current.and_then(|i| self.tooltips.get(&i)) {
            ui.label(egui::RichText::new(tip).size(10.0).color(DIM));
        }
        self.handle_table(ui, cx, actions);
        self.expected_ui(ui, cx);
        self.dialog_ui(&ui.ctx().clone(), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pairs: &[(&str, &str)]) -> SheetRow {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn file_paths_join_like_qdir() {
        assert_eq!(dir_file_path("/t", "a.html"), "/t/a.html");
        assert_eq!(dir_file_path("/t/", "a.html"), "/t/a.html");
        assert_eq!(dir_file_path("/", "a.html"), "/a.html");
        assert_eq!(dir_file_path("/t", "/abs/a.html"), "/abs/a.html");
        assert_eq!(dir_file_path("", "a.html"), "a.html");
    }

    #[test]
    fn no_blocks_is_a_row_count() {
        let connection = SheetConnection {
            tab: "Lineups".into(),
            ..Default::default()
        };
        let rows = vec![row(&[("ID", "1")]), row(&[("ID", "2")])];
        let r = render_expected(&connection, &rows, &[], |_| String::new()).unwrap();
        assert_eq!(r.status, "2 rows");
        assert!(r.lines.is_empty());
    }

    #[test]
    fn nothing_without_rows() {
        let connection = SheetConnection {
            tab: "Lineups".into(),
            blocks: vec![("row".into(), 1)],
            ..Default::default()
        };
        assert_eq!(
            render_expected(&connection, &[], &[], |_| String::new()),
            None
        );
    }

    #[test]
    fn a_single_line_by_id_has_no_header() {
        let connection = SheetConnection {
            tab: "T".into(),
            blocks: vec![("row".into(), 1)],
            ..Default::default()
        };
        let rows = vec![
            row(&[("ID", "7"), ("Name", "A")]),
            row(&[("ID", "9"), ("Name", "")]),
        ];
        let columns = vec!["Name".to_string(), "ID".to_string()];
        let r = render_expected(&connection, &rows, &columns, |k| {
            if k == "row" {
                "9".into()
            } else {
                String::new()
            }
        })
        .unwrap();
        assert_eq!(
            r.lines,
            vec![
                ExpectedLine::Cell("      Name".into(), "".into()),
                ExpectedLine::Cell("      ID".into(), "9".into())
            ]
        );
        assert_eq!(r.status, "2 rows \u{b7} row = 9");
        assert!(!r.any_short);
    }

    #[test]
    fn the_nth_field_falls_back_to_its_f_key() {
        let connection = SheetConnection {
            tab: "T".into(),
            blocks: vec![("home".into(), 1), ("away".into(), 1)],
            ..Default::default()
        };
        let rows = vec![row(&[("ID", "1")]), row(&[("ID", "2")])];
        let r = render_expected(&connection, &rows, &[], |k| match k {
            "f1" => "2".into(),
            _ => String::new(),
        })
        .unwrap();
        assert_eq!(
            r.lines[0],
            ExpectedLine::Spanned("home: not set".into(), Tone::Blue)
        );
        assert_eq!(r.status, "2 rows \u{b7} home = ?  away = 2");
    }

    #[test]
    fn a_short_block_is_amber() {
        let connection = SheetConnection {
            tab: "T".into(),
            blocks: vec![("set".into(), 3)],
            ..Default::default()
        };
        let rows: Vec<SheetRow> = (0..4).map(|i| row(&[("N", &i.to_string())])).collect();
        let r = render_expected(&connection, &rows, &[], |_| "2".into()).unwrap();
        assert!(r.any_short);
        assert_eq!(
            r.lines[0],
            ExpectedLine::Spanned(
                "set = 2 \u{b7} set 2, stride 3 \u{b7} 1 of 3 lines".into(),
                Tone::Amber
            )
        );
        // One line available: no "line n" rows.
        assert_eq!(r.lines[1], ExpectedLine::Cell("      N".into(), "3".into()));
        assert_eq!(r.status, "4 rows \u{b7} set = 2 (1/3)");
    }

    #[test]
    fn a_value_that_picks_nothing_is_red() {
        let connection = SheetConnection {
            tab: "T".into(),
            blocks: vec![("row".into(), 1)],
            ..Default::default()
        };
        let rows = vec![row(&[("ID", "1")])];
        let r = render_expected(&connection, &rows, &[], |_| "x".into()).unwrap();
        assert_eq!(
            r.lines,
            vec![ExpectedLine::Spanned(
                "row = x: no row with ID x".into(),
                Tone::Red
            )]
        );
        assert_eq!(r.status, "1 rows \u{b7} row = x!");
    }

    // difference: panel-inspector/template-s-expected-result-box
    #[test]
    fn a_column_twice_answers_with_the_later_and_percent_n_stays() {
        let connection = SheetConnection {
            tab: "T".into(),
            blocks: vec![("pick%1".into(), 1)],
            ..Default::default()
        };
        // A QMap row: the later "ID" replaces the earlier.
        let rows = vec![row(&[("ID", "1"), ("ID", "7"), ("Name", "50%2 off")])];
        let columns = vec!["Name".to_string()];
        let r = render_expected(&connection, &rows, &columns, |_| "7".into()).unwrap();
        assert_eq!(r.status, "1 rows \u{b7} pick%1 = 7");
        assert_eq!(
            r.lines,
            vec![
                ExpectedLine::Cell("      Name".into(), "50%2 off".into()),
                ExpectedLine::Cell("      ID".into(), "7".into())
            ]
        );
    }

    // difference: panel-inspector/pasted-http-or-template-row-not
    #[test]
    fn a_pasted_row_is_written_when_the_current_row_changes() {
        use crate::host::InspectorHost;
        use crate::section::Section;
        use crate::sections::TableActions;
        let mut host = crate::mock::MockHost::new();
        let id = host.add_template();
        let selection = host.select(id);
        host.clipboard = "f9#pasted#0#".into();
        let mut section = TemplateSection::new();
        let ctx = egui::Context::default();
        let run = |section: &mut TemplateSection,
                   host: &mut crate::mock::MockHost,
                   actions: TableActions| {
            let mut out = Vec::new();
            let mut cx = Ctx {
                host,
                selection: Some(&selection),
                out: &mut out,
            };
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                section.handle_table(ui, &mut cx, actions.clone())
            });
            output.textures_delta.clear();
        };
        {
            let mut out = Vec::new();
            let mut cx = Ctx {
                host: &mut host,
                selection: Some(&selection),
                out: &mut out,
            };
            section.rundown_item_selected(&mut cx);
        }
        section.table.current = Some(0);
        run(
            &mut section,
            &mut host,
            TableActions {
                paste: true,
                ..Default::default()
            },
        );
        assert_eq!(section.rows().len(), 3);
        assert_eq!(host.get(id, "templateDataModels").as_key_values().len(), 2);

        section.table.current = Some(1);
        run(
            &mut section,
            &mut host,
            TableActions {
                current_changed: true,
                ..Default::default()
            },
        );
        let written = host.get(id, "templateDataModels").as_key_values();
        assert_eq!(written.len(), 3);
        assert_eq!(written[1].key, "f9");
    }
}
