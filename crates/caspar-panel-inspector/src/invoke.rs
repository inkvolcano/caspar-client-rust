//! `InspectorInvokeWidget`: the CG INVOKE rows of a template item.

use crate::host::{
    InspectorEvent, ItemId, ItemKind, LibraryItem, PlayoutType, TemplateScanRead, Value,
};
use crate::section::{self, Ctx, Section};
use crate::template::dir_file_path;
use crate::template_logic::discover_functions;
use caspar_common::tool_tip::QtToolTip;

/// One invoke row: the function, and the operator label Simple Mode shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InvokeRow {
    /// The template function.
    pub function: String,
    /// The label Simple Mode shows.
    pub label: String,
}

/// The rows and the F7 choice, without any drawing, so the rules can be tested.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InvokeRows {
    /// The rows, in order.
    pub rows: Vec<InvokeRow>,
    /// The checked F7 button; `None` only while there are no rows.
    pub hotkey: Option<usize>,
}

impl InvokeRows {
    /// `addInvokeRow`: the first row ever added is the F7 default.
    pub fn add(&mut self, function: &str, label: &str) {
        self.rows.push(InvokeRow {
            function: function.to_string(),
            label: label.to_string(),
        });
        if self.rows.len() == 1 {
            self.hotkey = Some(0);
        }
    }

    /// Removes every row.
    pub fn clear(&mut self) {
        self.rows.clear();
        self.hotkey = None;
    }

    /// `removeInvokeRow`: the last row goes, but never the only one. When it
    /// held F7, the first row takes it. `false` when nothing was removed.
    pub fn remove_last(&mut self) -> bool {
        if self.rows.len() <= 1 {
            return false;
        }
        let last = self.rows.len() - 1;
        self.rows.pop();
        if self.hotkey == Some(last) {
            self.hotkey = Some(0);
        }
        true
    }

    /// `moveInvokeRow`: the same row keeps F7 wherever it lands.
    pub fn move_row(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.rows.len() || to >= self.rows.len() {
            return false;
        }
        let row = self.rows.remove(from);
        self.rows.insert(to, row);
        if let Some(h) = self.hotkey {
            self.hotkey = Some(if h == from {
                to
            } else if from < h && h <= to {
                h - 1
            } else if to <= h && h < from {
                h + 1
            } else {
                h
            });
        }
        true
    }

    /// What `syncInvokesToCommand` writes: invokes, labels, hotkey index.
    pub fn to_command(&self) -> (Vec<String>, Vec<String>, i32) {
        (
            self.rows.iter().map(|r| r.function.clone()).collect(),
            self.rows.iter().map(|r| r.label.clone()).collect(),
            self.hotkey.map(|h| h as i32).unwrap_or(0),
        )
    }
}

/// `InspectorInvokeWidget`.
#[derive(Default)]
pub struct InvokeSection {
    item: Option<ItemId>,
    library: Option<LibraryItem>,
    lock: bool,
    discovered: Vec<String>,
    rows: InvokeRows,
    skipped_bytes: i64,
    dragging: Option<usize>,
}

impl InvokeSection {
    /// An empty section.
    pub fn new() -> Self {
        Self::default()
    }

    /// The rows and the F7 choice.
    pub fn rows(&self) -> &InvokeRows {
        &self.rows
    }

    /// Whether editing is locked.
    pub fn is_locked(&self) -> bool {
        self.lock
    }

    /// `scanTemplateFunctions`: the template's own function names, and the
    /// file they were looked for in (empty when the path could not be made).
    fn scan(&mut self, cx: &mut Ctx, force: bool) -> (Vec<String>, String) {
        self.skipped_bytes = 0;
        let (Some(item), Some(library)) = (cx.alive(self.item), self.library.clone()) else {
            return (Vec::new(), String::new());
        };
        if library.device_name.is_empty() {
            return (Vec::new(), String::new());
        }
        let template_path = cx
            .host
            .device(&library.device_name)
            .map(|d| d.template_path)
            .unwrap_or_default();
        if template_path.is_empty() {
            return (Vec::new(), String::new());
        }
        let template_name = cx.get(item, "templateName").as_text();
        if template_name.is_empty() {
            return (Vec::new(), String::new());
        }
        let file_path = dir_file_path(&template_path, &format!("{template_name}.html"));
        let functions = match cx.host.read_template_scannable(&file_path, force) {
            TemplateScanRead::Missing => Vec::new(),
            TemplateScanRead::Skipped(bytes) => {
                self.skipped_bytes = bytes;
                Vec::new()
            }
            TemplateScanRead::Cached(functions) => functions,
            TemplateScanRead::Text(content) => {
                let functions = discover_functions(&content);
                cx.host.remember_template_functions(&file_path, &functions);
                functions
            }
        };
        (functions, file_path)
    }

    /// `importInvokes`: Discover Functions.
    pub fn import_invokes(&mut self, cx: &mut Ctx) {
        if cx.alive(self.item).is_none() || self.library.is_none() {
            return;
        }
        let (discovered, file_path) = self.scan(cx, true);
        if discovered.is_empty() {
            let text = if file_path.is_empty() {
                "Discover functions: no device/template path set for this item".to_string()
            } else {
                format!("No functions found in: {file_path}")
            };
            cx.fire(InspectorEvent::Statusbar(text, 3000));
            return;
        }
        let count = discovered.len();
        self.discovered = discovered;
        cx.fire(InspectorEvent::Statusbar(
            format!("Discovered {count} functions in: {file_path} \u{2014} pick them from the Function dropdowns"),
            3000,
        ));
    }

    fn sync(&self, cx: &mut Ctx) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let (invokes, labels, hotkey) = self.rows.to_command();
        cx.set(item, "invokes", Value::TextList(invokes));
        cx.set(item, "invokeLabels", Value::TextList(labels));
        cx.set(item, "invokeHotkeyIndex", Value::Int(hotkey));
    }

    /// The + button: an empty row. Not written to the item until a row's
    /// text changes, as in the C++.
    fn add_row(&mut self) {
        self.rows.add("", "");
    }

    fn small_button(
        ui: &mut egui::Ui,
        text: &str,
        size: egui::Vec2,
        selected: bool,
    ) -> egui::Response {
        let (fill, colour) = if selected {
            (
                egui::Color32::from_rgba_unmultiplied(100, 100, 100, 200),
                egui::Color32::WHITE,
            )
        } else {
            (
                egui::Color32::from_rgba_unmultiplied(50, 50, 50, 200),
                egui::Color32::from_rgb(140, 140, 140),
            )
        };
        let response = ui.add_sized(
            size,
            egui::Button::new(egui::RichText::new(text).size(11.0).strong().color(colour))
                .fill(fill),
        );
        crate::undo::probe(ui, &response);
        response
    }
}

impl Section for InvokeSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        self.item = None;
        self.library = cx.selection.map(|s| s.library.clone());
        let Some(sel) = cx
            .selection
            .cloned()
            .filter(|s| s.kind == ItemKind::Template)
        else {
            return;
        };
        let item = sel.item;
        self.item = Some(item);
        // This item's functions only: nothing leaks from the one before.
        self.discovered = self.scan(cx, false).0;
        if self.skipped_bytes > 0 {
            let notice = cx.host.template_skipped_notice(self.skipped_bytes);
            cx.fire(InspectorEvent::Statusbar(notice, 3000));
        }
        self.rows.clear();
        let invokes = cx.get(item, "invokes").as_text_list();
        let labels = cx.get(item, "invokeLabels").as_text_list();
        for (i, invoke) in invokes.iter().enumerate() {
            self.rows
                .add(invoke, labels.get(i).map(String::as_str).unwrap_or(""));
        }
        if !self.rows.rows.is_empty() {
            let index = cx.get(item, "invokeHotkeyIndex").as_int();
            self.rows.hotkey =
                Some(qtcompat::q_bound(0, index, self.rows.rows.len() as i32 - 1) as usize);
        }
    }

    fn repository_rundown(&mut self, _cx: &mut Ctx, repository: bool) {
        self.lock = repository;
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if section::dark_image_button(ui, "Remove.png", "RemoveHover.png", "Remove last invoke row")
                    && self.rows.remove_last()
                {
                    changed = true;
                }
                if section::dark_image_button(ui, "Add.png", "AddHover.png", "Add invoke row") {
                    self.add_row();
                }
                let discover = Self::small_button(ui, "Discover Functions", egui::vec2(0.0, 20.0), false).qt_tooltip(
                    "Scan the template HTML for its functions and offer them as dropdown choices in the Function column",
                );
                if discover.clicked() {
                    self.import_invokes(cx);
                }
            });
        });
        if self.rows.rows.is_empty() {
            return;
        }

        let mut rects = Vec::with_capacity(self.rows.rows.len());
        let mut play = None;
        let mut hotkey = None;
        egui::Grid::new("inspector-invokes").num_columns(5).spacing([2.0, 2.0]).show(ui, |ui| {
            for header in ["", "Function", "Label", "Call", "Key"] {
                ui.label(egui::RichText::new(header).strong());
            }
            ui.end_row();
            for i in 0..self.rows.rows.len() {
                let handle = ui
                    .add(egui::Label::new(egui::RichText::new("\u{283f}").size(13.0).color(egui::Color32::from_rgb(130, 130, 130))).sense(egui::Sense::drag()))
                    .qt_tooltip("Drag to reorder this invoke")
                    .on_hover_cursor(caspar_common::cursor::QtCursor::OpenHand.egui());
                // mousePressEvent: Qt::ClosedHandCursor while it is held.
                if handle.dragged() {
                    caspar_common::cursor::QtCursor::ClosedHand.set(ui.ctx());
                }
                if handle.drag_started() {
                    self.dragging = Some(i);
                }
                if handle.drag_stopped() {
                    self.dragging = None;
                }
                let mut row_rect = handle.rect;
                ui.horizontal(|ui| {
                    let row = &mut self.rows.rows[i];
                    // The function is an editable list: a press in the text
                    // is the line edit's undo field, the keys and the arrow
                    // the box's (item 349).
                    let function_box = ui.make_persistent_id(("invoke-function-box", i));
                    let edit = ui.add(caspar_common::text_field::TextField::singleline(&mut row.function).desired_width(110.0));
                    crate::undo::probe_line_edit(ui, &edit, function_box);
                    changed |= edit.changed();
                    if !self.discovered.is_empty() {
                        let popup_id = ui.make_persistent_id(("invoke-functions", i));
                        let arrow = ui.small_button("\u{25be}").accessible_name("Functions the template offers");
                        crate::undo::probe_as(ui, &arrow, function_box);
                        let list = egui::Popup::menu(&arrow).id(popup_id).show(|ui| {
                            for function in &self.discovered {
                                if ui.selectable_label(*function == row.function, function).clicked() {
                                    row.function = function.clone();
                                    changed = true;
                                }
                            }
                        });
                        // A QComboBox per invoke row in the C++ (item 428).
                        if list.is_some() {
                            caspar_common::attention::combo_list(ui.ctx(), popup_id);
                        }
                    }
                    row_rect = row_rect.union(ui.min_rect());
                });
                let label = ui
                    .add(caspar_common::text_field::TextField::singleline(&mut self.rows.rows[i].label).hint_text("Label").desired_width(110.0))
                    .qt_tooltip("Operator label shown on Simple Mode buttons (invokes without a label are hidden there)");
                crate::undo::probe(ui, &label);
                changed |= label.changed();
                if Self::small_button(ui, "\u{25b6}", egui::vec2(33.0, 25.0), false).qt_tooltip("Invoke this label").clicked() {
                    play = Some(i);
                }
                let radio = Self::small_button(ui, "F7", egui::vec2(33.0, 25.0), self.rows.hotkey == Some(i))
                    .qt_tooltip("Set as default for F7 hotkey and OSC invoke");
                if radio.clicked() {
                    hotkey = Some(i);
                }
                row_rect = row_rect.union(radio.rect);
                rects.push(row_rect);
                ui.end_row();
            }
        });

        // Live reorder while a grip is dragged: rows swap as the cursor passes.
        if let (Some(from), Some(pointer)) = (self.dragging, ui.input(|i| i.pointer.interact_pos()))
        {
            let mut to = rects
                .iter()
                .position(|r| pointer.y >= r.top() && pointer.y < r.bottom());
            if to.is_none() {
                if rects.first().is_some_and(|r| pointer.y < r.top()) {
                    to = Some(0);
                } else if rects.last().is_some_and(|r| pointer.y >= r.bottom()) {
                    to = Some(rects.len() - 1);
                }
            }
            if let Some(to) = to {
                if self.rows.move_row(from, to) {
                    self.dragging = Some(to);
                    changed = true;
                }
            }
        }
        if !ui.input(|i| i.pointer.any_down()) {
            self.dragging = None;
        }

        if let Some(i) = hotkey {
            self.rows.hotkey = Some(i);
            if let Some(item) = cx.alive(self.item) {
                cx.set(item, "invokeHotkeyIndex", Value::Int(i as i32));
            }
        }
        if changed {
            self.sync(cx);
        }
        if let (Some(i), Some(item)) = (play, cx.alive(self.item)) {
            let function = self.rows.rows[i].function.clone();
            cx.set(item, "pendingInvokeOverride", Value::Text(function));
            cx.fire(InspectorEvent::ExecutePlayout(PlayoutType::Invoke));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> InvokeRows {
        let mut r = InvokeRows::default();
        for i in 0..n {
            r.add(&format!("fn{i}"), "");
        }
        r
    }

    #[test]
    fn the_first_row_holds_f7() {
        let r = rows(3);
        assert_eq!(r.hotkey, Some(0));
    }

    #[test]
    fn the_last_row_is_never_removed() {
        let mut r = rows(1);
        assert!(!r.remove_last());
        assert_eq!(r.rows.len(), 1);
    }

    #[test]
    fn removing_the_f7_row_gives_f7_to_the_first() {
        let mut r = rows(3);
        r.hotkey = Some(2);
        assert!(r.remove_last());
        assert_eq!(r.hotkey, Some(0));
        r.hotkey = Some(1);
        r.add("x", "");
        r.remove_last();
        assert_eq!(r.hotkey, Some(1));
    }

    #[test]
    fn a_moved_row_keeps_f7() {
        let mut r = rows(4);
        r.hotkey = Some(1);
        assert!(r.move_row(1, 3));
        assert_eq!(r.rows[3].function, "fn1");
        assert_eq!(r.hotkey, Some(3));
        r.hotkey = Some(2);
        r.move_row(0, 3);
        assert_eq!(r.hotkey, Some(1));
        r.move_row(3, 0);
        assert_eq!(r.hotkey, Some(2));
        assert!(!r.move_row(0, 4));
    }

    #[test]
    fn the_command_gets_all_three() {
        let mut r = InvokeRows::default();
        r.add("a", "A");
        r.add("b", "");
        r.hotkey = Some(1);
        assert_eq!(
            r.to_command(),
            (vec!["a".into(), "b".into()], vec!["A".into(), "".into()], 1)
        );
        assert_eq!(InvokeRows::default().to_command().2, 0);
    }

    fn selected(host: &mut crate::mock::MockHost) -> crate::section::Selection {
        let id = host.add_template();
        host.select(id)
    }

    // difference: panel-inspector/new-invoke-row-not-written-item
    #[test]
    fn a_new_row_is_written_only_when_a_rows_text_changes() {
        use crate::host::InspectorHost;
        let mut host = crate::mock::MockHost::new();
        let selection = selected(&mut host);
        let mut section = InvokeSection::new();
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        };
        section.rundown_item_selected(&mut cx);
        section.add_row();
        assert_eq!(section.rows().rows.len(), 2);
        assert_eq!(
            cx.get(selection.item, "invokes"),
            Value::TextList(vec!["show".into()])
        );
        // A row's text changes: everything is written, the new row too.
        section.rows.rows[1].function = "hide".into();
        section.sync(&mut cx);
        assert_eq!(
            host.get(selection.item, "invokes"),
            Value::TextList(vec!["show".into(), "hide".into()])
        );
    }

    // difference: panel-inspector/invoke-function-column-text-box-dropdown
    #[test]
    fn the_function_column_is_a_text_box_with_a_dropdown_arrow() {
        let mut host = crate::mock::MockHost::new();
        let selection = selected(&mut host);
        let mut section = InvokeSection::new();
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for frame in 0..2 {
            let mut out = Vec::new();
            let mut cx = Ctx {
                host: &mut host,
                selection: Some(&selection),
                out: &mut out,
            };
            if frame == 0 {
                section.rundown_item_selected(&mut cx);
                section.import_invokes(&mut cx);
                assert_eq!(section.discovered, ["show", "hide"]);
            }
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| section.ui(ui, &mut cx));
            output.textures_delta.clear();
            texts = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        // The function is free text, with the arrow beside it.
        assert!(texts.iter().any(|t| t == "show"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "\u{25be}"), "{texts:?}");
    }
}
