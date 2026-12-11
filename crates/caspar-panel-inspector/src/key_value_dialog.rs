//! `KeyValueDialog` from src/Widgets/Inspector/KeyValueDialog.{h,cpp,ui}: the
//! small dialog that adds or edits one template data or HTTP data row.

/// The edit modes, as the combo box lists them: (text, data).
pub const MODES: [(&str, i32); 6] = [
    ("Text", 0),
    ("Integer", 1),
    ("Decimal", 2),
    ("Boolean", 3),
    ("Color", 4),
    ("Cycle", 5),
];

/// What the dialog was closed with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyValueResult {
    /// The key.
    pub key: String,
    /// The value.
    pub value: String,
    /// The edit mode (see `template_logic::mode`).
    pub mode: i32,
    /// The values a cycle goes through.
    pub cycle_values: String,
}

/// The dialog's state. Open it with [`KeyValueDialog::new`], draw it every frame
/// with [`KeyValueDialog::show`] until that returns something.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyValueDialog {
    title: String,
    key: String,
    value: String,
    /// Index into [`MODES`].
    mode_index: usize,
    cycle_values: String,
    /// Where it opens: [`crate::dialog_position::move_near_cursor`] at the press.
    position: Option<egui::Pos2>,
    focus_value: bool,
    /// `selectAll()` on the value box at the next draw.
    select_value: bool,
}

/// What a frame of the dialog came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogOutcome {
    /// Still open.
    Open,
    /// OK.
    Accepted(KeyValueResult),
    /// Cancel.
    Rejected,
}

impl KeyValueDialog {
    /// The window title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// A dialog titled `title`, empty.
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_string(),
            key: String::new(),
            value: String::new(),
            mode_index: 0,
            cycle_values: String::new(),
            position: None,
            focus_value: false,
            select_value: false,
        }
    }

    /// `setKey`: also moves the focus to the value, as the C++ does.
    pub fn set_key(&mut self, key: &str) {
        self.key = key.to_string();
        self.focus_value = true;
    }

    /// Sets the value field.
    pub fn set_value(&mut self, value: &str) {
        self.value = value.to_string();
        // `setPlainText(value)` then `selectAll()`.
        self.select_value = true;
    }

    /// `setMode`: an unknown mode leaves the current one.
    pub fn set_mode(&mut self, mode: i32) {
        if let Some(index) = MODES.iter().position(|(_, data)| *data == mode) {
            self.mode_index = index;
        }
    }

    /// Sets the cycle values field.
    pub fn set_cycle_values(&mut self, values: &str) {
        self.cycle_values = values.to_string();
    }

    /// The key field.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The value field.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The chosen mode.
    pub fn mode(&self) -> i32 {
        MODES[self.mode_index].1
    }

    /// The cycle values field.
    pub fn cycle_values(&self) -> &str {
        &self.cycle_values
    }

    /// The values field shows only for the Cycle mode.
    pub fn cycle_values_visible(&self) -> bool {
        self.mode() == 5
    }

    /// Opens near the cursor, the way `DialogPosition::moveNearCursor` places it.
    pub fn near_cursor(mut self, ctx: &egui::Context) -> Self {
        let cursor = ctx.input(|i| i.pointer.latest_pos()).unwrap_or_default();
        let screen = ctx.content_rect();
        let size = (360, 200);
        let rect = crate::dialog_position::ScreenRect {
            left: screen.left() as i32,
            top: screen.top() as i32,
            width: screen.width() as i32,
            height: screen.height() as i32,
        };
        let (x, y) = crate::dialog_position::move_near_cursor(
            (cursor.x as i32, cursor.y as i32),
            size,
            Some(rect),
        );
        self.position = Some(egui::pos2(x as f32, y as f32));
        self
    }

    /// `accept()`: refused while the key is empty.
    pub fn accept(&self) -> Option<KeyValueResult> {
        if self.key.is_empty() {
            return None;
        }
        Some(KeyValueResult {
            key: self.key.clone(),
            value: self.value.clone(),
            mode: self.mode(),
            cycle_values: self.cycle_values.clone(),
        })
    }

    /// Draws the dialog for one frame.
    pub fn show(&mut self, ctx: &egui::Context) -> DialogOutcome {
        // `exec()`'d in the original: the window's shortcuts stop behind it.
        caspar_common::dialog::mark_exec(ctx);
        let mut outcome = DialogOutcome::Open;
        let mut open = true;
        // KeyValueDialog.ui: 400x400, `exec()`ed.
        let window = caspar_common::os_window::OsWindow::new(self.title.clone())
            .id(egui::Id::unique(("key-value-dialog", self.title.as_str())))
            .behaviour(&caspar_common::dialog_behaviour::KEY_VALUE)
            .at(self.position.take());
        let window = window.show(ctx, |ui| {
            let mut value_focused = false;
            // KeyValueDialog.ui's QGridLayout: right-aligned labels, the
            // fields in the second column, the value box taking the height
            // the other rows leave (Qt's 6 px between rows).
            use caspar_common::qt_grid::{Col, QtGrid};
            let cycle = self.cycle_values_visible();
            let labels: &[&str] = if cycle {
                &["Key", "Value", "Mode", "Values"]
            } else {
                &["Key", "Value", "Mode"]
            };
            let bottom = ui.max_rect().bottom();
            let mut grid = QtGrid::new(ui, &[Col::Labels(labels), Col::Fill]);
            grid.row(ui, 22.0, |r| {
                r.label(0, "Key", egui::Align::Max);
                r.cell(1, 1, |ui| {
                    // The key has the focus when the dialog opens (the first
                    // field); setKey() gives it to the value instead.
                    let key = ui.add_sized(
                        ui.available_size(),
                        caspar_common::text_field::TextField::singleline(&mut self.key),
                    );
                    if !self.focus_value {
                        caspar_common::os_window::focus_on_open(key);
                    }
                });
            });
            // Below the value: Mode, Values when shown, the OK row.
            let button = caspar_common::dialog::push_button_metrics(ui.ctx())
                .map_or(23.0, |m| m.height.max(23.0));
            let below = 22.0 + 6.0 + if cycle { 28.0 } else { 0.0 } + button;
            let value_height = grid.stretch_height(bottom, below).max(22.0);
            grid.row(ui, value_height, |r| {
                // Qt::AlignRight|Qt::AlignTop.
                let rect = r.rect(0, 1);
                r.in_rect(rect, egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.label("Value")
                });
                r.cell(1, 1, |ui| {
                    // The .ui sets tabChangesFocus on this field.
                    let value = ui.add_sized(
                        ui.available_size(),
                        caspar_common::text_field::TextField::multiline(&mut self.value)
                            .tab_changes_focus(true)
                            .select_all(std::mem::take(&mut self.select_value))
                            .desired_rows(3),
                    );
                    if self.focus_value {
                        value.request_focus();
                        self.focus_value = false;
                    }
                    value_focused = value.has_focus();
                });
            });
            grid.row(ui, 22.0, |r| {
                r.label(0, "Mode", egui::Align::Max);
                r.cell(1, 1, |ui| {
                    caspar_widgets::ComboBox::from_id_salt("key-value-mode")
                        .width(ui.available_width())
                        .selected_text(MODES[self.mode_index].0)
                        .show_ui(ui, |ui| {
                            for (index, (text, _)) in MODES.iter().enumerate() {
                                ui.selectable_value(&mut self.mode_index, index, *text);
                            }
                        });
                });
            });
            if cycle {
                grid.row(ui, 22.0, |r| {
                    r.label(0, "Values", egui::Align::Max);
                    r.cell(1, 1, |ui| {
                        ui.add_sized(
                            ui.available_size(),
                            caspar_common::text_field::TextField::singleline(
                                &mut self.cycle_values,
                            )
                            .hint_text("option1|option2|option3"),
                        );
                    });
                });
            }
            grid.finish(ui);
            ui.add_space(caspar_common::dialog::QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);
            // "&OK" after a spacer, focusable: as the first auto-default
            // button after the fields it is the default, so Enter in a field
            // presses it; Alt+O too, and Esc rejects.
            // A QTextEdit takes Return itself (a new line), so the dialog never
            // sees it: the value box has already used this frame's Enter.
            if value_focused {
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            }
            let row = caspar_common::button_box::FixedRow::new()
                .stretch()
                .button("&OK");
            // KeyValueDialog.ui: pushButtonOK minimumSize 75x23.
            let r = caspar_common::dialog::fixed_row_sized(
                ui,
                &row,
                &|_| true,
                true,
                true,
                egui::vec2(75.0, 23.0),
            );
            if r.clicked.is_some() {
                if let Some(result) = self.accept() {
                    outcome = DialogOutcome::Accepted(result);
                }
            } else if r.rejected {
                outcome = DialogOutcome::Rejected;
            }
        });
        open &= !window.close_requested;
        if !open {
            outcome = DialogOutcome::Rejected;
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_are_listed_in_order() {
        let names: Vec<&str> = MODES.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            ["Text", "Integer", "Decimal", "Boolean", "Color", "Cycle"]
        );
    }

    #[test]
    fn an_empty_key_is_not_accepted() {
        let mut dialog = KeyValueDialog::new("New Template Data");
        dialog.set_value("x");
        assert_eq!(dialog.accept(), None);
        dialog.set_key("f0");
        assert_eq!(
            dialog.accept(),
            Some(KeyValueResult {
                key: "f0".into(),
                value: "x".into(),
                mode: 0,
                cycle_values: String::new()
            })
        );
    }

    #[test]
    fn cycle_values_show_only_in_cycle_mode() {
        let mut dialog = KeyValueDialog::new("t");
        assert!(!dialog.cycle_values_visible());
        dialog.set_mode(5);
        assert!(dialog.cycle_values_visible());
        dialog.set_mode(3);
        assert!(!dialog.cycle_values_visible());
    }

    #[test]
    fn an_unknown_mode_keeps_the_current_one() {
        let mut dialog = KeyValueDialog::new("t");
        dialog.set_mode(2);
        dialog.set_mode(42);
        assert_eq!(dialog.mode(), 2);
    }

    fn enter() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    // difference: panel-inspector/keypad-enter-does-not-accept-key
    #[test]
    fn enter_in_the_value_box_is_a_new_line_not_accept() {
        let ctx = egui::Context::default();
        let mut dialog = KeyValueDialog::new("New Template Data");
        dialog.set_key("f0");
        // Focuses the value box, as the C++ does.
        dialog.set_value("x");
        for frame in 0..4 {
            let events = if frame == 2 { vec![enter()] } else { vec![] };
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut outcome = DialogOutcome::Open;
            let mut output = ctx.run_ui(input, |ui| outcome = dialog.show(ui.ctx()));
            output.textures_delta.clear();
            // egui has one Enter for Return and keypad Enter: the C++'s
            // keypad-Enter accept (an event filter on textEditValue) is gone.
            assert_eq!(outcome, DialogOutcome::Open, "frame {frame}");
        }
        // `setValue` selected all of it (setPlainText, selectAll), so the
        // new line replaced it, as in the C++.
        assert_eq!(dialog.value(), "\n");
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::*;

    #[test]
    fn key_value_tab_order_is_qts() {
        // Key, value, mode, OK; Cancel is Qt::NoFocus (dialog_behaviour.golden).
        let mut dialog = KeyValueDialog::new("New Template Data");
        let ctx = egui::Context::default();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                dialog.show(ui.ctx());
            },
            20,
        );
        assert_eq!(chain, ["?", "?", "?", "OK"]);
    }
}
