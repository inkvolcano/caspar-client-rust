//! The panel layout editor (Layout tab, and again on the Simple Mode tab with
//! the "Simple" key prefix), and the saved-layouts row above it.
//!
//! Source: src/Widgets/LayoutEditorWidget.{h,cpp}, LayoutPresetBar.{h,cpp}.

use caspar_common::cursor::QtCursor;
use caspar_common::tool_tip::QtToolTip;
use std::collections::BTreeMap;

use egui::Ui;

use crate::host::{
    LayoutPresetModel, LayoutRules, PanelCatalog, SettingsBackend, SettingsServices,
    DEFAULT_STATUS_TIMEOUT_MS,
};
use crate::modal::{Answer, Buttons, Prompt};

/// The layout columns, in order.
pub const ALL_COLUMNS: [&str; 5] = ["panel1", "panel2", "panel3", "panel4", "mainwindow"];
const PANEL_COLUMNS: [&str; 4] = ["panel1", "panel2", "panel3", "panel4"];

/// The name shown for a column id.
pub fn column_display_name(id: &str) -> String {
    match id {
        "panel1" => "Panel 1".into(),
        "panel2" => "Panel 2".into(),
        "panel3" => "Panel 3".into(),
        "panel4" => "Panel 4".into(),
        "mainwindow" => "Main Window".into(),
        other => other.into(),
    }
}

/// The arrangement being edited: the column order and the panels in each
/// column. Nothing is written until [`LayoutEditor::save`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutEditor {
    /// Prefix of the configuration keys edited.
    pub key_prefix: String,
    /// Column ids shown.
    pub columns: Vec<String>,
    /// Panel ids in each column, keyed by column id ("panel1".."panel4").
    pub panels: BTreeMap<String, Vec<String>>,
    /// The panels in no column: the "Hidden" list.
    pub hidden: Vec<String>,
}

impl LayoutEditor {
    /// An editor over keys with this prefix.
    pub fn new(key_prefix: &str) -> Self {
        LayoutEditor {
            key_prefix: key_prefix.to_string(),
            ..Default::default()
        }
    }

    fn panel_key(&self, column: &str) -> String {
        let n = &column["panel".len()..];
        format!("{}LayoutPanel{}", self.key_prefix, n)
    }

    /// `loadFromConfig`.
    pub fn load(&mut self, backend: &dyn SettingsBackend, catalog: &dyn PanelCatalog) {
        let mut order = backend.config(&format!("{}LayoutColumnOrder", self.key_prefix));
        if order.is_empty() {
            order = if self.key_prefix.is_empty() {
                "panel1,mainwindow,panel2".into()
            } else {
                "mainwindow".into()
            };
        }
        let mut columns: Vec<String> = order
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        for column in ALL_COLUMNS {
            if !columns.iter().any(|c| c == column) {
                columns.push(column.to_string());
            }
        }

        let mut assigned: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut used: Vec<String> = Vec::new();
        for column in PANEL_COLUMNS {
            let text = backend.config(&self.panel_key(column));
            let ids: Vec<String> = text
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            used.extend(ids.iter().cloned());
            assigned.insert(column.to_string(), ids);
        }

        // Only the columns in the order get a list. A column id the order
        // names that is not one of the four (a typo in the database) gets an
        // empty one, as in the original.
        self.panels = columns
            .iter()
            .filter(|c| c.as_str() != "mainwindow")
            .map(|c| (c.clone(), assigned.get(c).cloned().unwrap_or_default()))
            .collect();

        // A legacy panel is offered only when legacy panels are turned on; one
        // already placed stays where it is either way.
        let show_legacy = backend.config("ShowLegacyPanels") == "true";
        self.hidden = catalog
            .offered_ids(show_legacy)
            .into_iter()
            .filter(|id| !used.contains(id))
            .collect();
        self.columns = columns;
    }

    /// `saveToConfig`: empty columns are left out of the order so they do not
    /// show at runtime, but every column's list is written, empty or not.
    pub fn save(&self, backend: &mut dyn SettingsBackend) {
        let filtered: Vec<&str> = self
            .columns
            .iter()
            .filter(|c| {
                c.as_str() == "mainwindow" || self.panels.get(*c).is_some_and(|p| !p.is_empty())
            })
            .map(String::as_str)
            .collect();
        backend.set_config(
            &format!("{}LayoutColumnOrder", self.key_prefix),
            &filtered.join(","),
        );
        for column in PANEL_COLUMNS {
            let value = self
                .panels
                .get(column)
                .map(|p| p.join(","))
                .unwrap_or_default();
            backend.set_config(&self.panel_key(column), &value);
        }
    }

    /// `resetDefaults`: every column shown, the default panels in panels 1
    /// and 2, and an empty Hidden list. Panels not in the defaults are not
    /// offered until the editor is loaded again, as in the original.
    pub fn reset_defaults(&mut self) {
        self.columns = ["panel1", "mainwindow", "panel2", "panel3", "panel4"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let defaults = |column: &str| -> Vec<String> {
            let ids: &[&str] = match column {
                "panel1" => &["AudioLevels", "Preview", "Library", "Duration", "StatusBar"],
                "panel2" => &[
                    "Clock",
                    "ServerStatus",
                    "Activity",
                    "TriggerBanks",
                    "NDI",
                    "Performance",
                    "HttpLog",
                    "Inspector",
                ],
                _ => &[],
            };
            ids.iter().map(|s| s.to_string()).collect()
        };
        self.panels = PANEL_COLUMNS
            .iter()
            .map(|c| (c.to_string(), defaults(c)))
            .collect();
        self.hidden.clear();
    }

    /// A column dragged to a new place in the order.
    pub fn move_column(&mut self, from: usize, to: usize) {
        if from >= self.columns.len() || to >= self.columns.len() || from == to {
            return;
        }
        let column = self.columns.remove(from);
        self.columns.insert(to, column);
    }

    /// A panel dragged into a column (`Some(column)`) or into Hidden (`None`),
    /// before the entry at `index`.
    pub fn move_panel(&mut self, id: &str, to: Option<&str>, index: usize) {
        let mut from_index = None;
        for (column, list) in self.panels.iter_mut() {
            if let Some(at) = list.iter().position(|p| p == id) {
                list.remove(at);
                from_index = Some((Some(column.clone()), at));
                break;
            }
        }
        if from_index.is_none() {
            if let Some(at) = self.hidden.iter().position(|p| p == id) {
                self.hidden.remove(at);
                from_index = Some((None, at));
            }
        }
        let Some((from, at)) = from_index else { return };
        let target = match to {
            Some(column) => match self.panels.get_mut(column) {
                Some(list) => list,
                None => return,
            },
            None => &mut self.hidden,
        };
        // Dropping below itself in the same list counts the gap it left.
        let mut index = index;
        if from.as_deref() == to && at < index {
            index -= 1;
        }
        let index = index.min(target.len());
        target.insert(index, id.to_string());
    }

    /// The lists a panel can be in, left to right as drawn: the panel columns
    /// in column order, then Hidden (`None`).
    pub fn lists(&self) -> Vec<Option<String>> {
        self.columns
            .iter()
            .filter(|c| c.as_str() != "mainwindow")
            .map(|c| Some(c.clone()))
            .chain(std::iter::once(None))
            .collect()
    }

    /// Where a panel is: its list and row.
    pub fn find_panel(&self, id: &str) -> Option<(Option<String>, usize)> {
        for (column, list) in &self.panels {
            if let Some(at) = list.iter().position(|p| p == id) {
                return Some((Some(column.clone()), at));
            }
        }
        self.hidden
            .iter()
            .position(|p| p == id)
            .map(|at| (None, at))
    }

    /// Alt+Left / Alt+Right on a focused column: one place along the order.
    /// Returns whether it moved.
    pub fn nudge_column(&mut self, column: &str, step: Nudge) -> bool {
        let Some(from) = self.columns.iter().position(|c| c == column) else {
            return false;
        };
        let to = match step {
            Nudge::Left | Nudge::Up => from.checked_sub(1),
            Nudge::Right | Nudge::Down => Some(from + 1).filter(|&t| t < self.columns.len()),
        };
        let Some(to) = to else { return false };
        self.move_column(from, to);
        true
    }

    /// Alt+arrows on a focused panel: Up and Down move it within its list,
    /// Left and Right into the list beside it (the last list is Hidden), at
    /// the same row or the end of a shorter list. Returns whether it moved.
    pub fn nudge_panel(&mut self, id: &str, step: Nudge) -> bool {
        let Some((list, at)) = self.find_panel(id) else {
            return false;
        };
        match step {
            Nudge::Up => {
                if at == 0 {
                    return false;
                }
                self.move_panel(id, list.as_deref(), at - 1);
            }
            Nudge::Down => {
                let len = self.list(list.as_deref()).len();
                if at + 1 >= len {
                    return false;
                }
                // Before the entry after the next one (the gap it leaves counts).
                self.move_panel(id, list.as_deref(), at + 2);
            }
            Nudge::Left | Nudge::Right => {
                let lists = self.lists();
                let Some(here) = lists.iter().position(|l| *l == list) else {
                    return false;
                };
                let there = match step {
                    Nudge::Left => here.checked_sub(1),
                    _ => Some(here + 1).filter(|&t| t < lists.len()),
                };
                let Some(there) = there else { return false };
                let target = lists[there].clone();
                self.move_panel(id, target.as_deref(), at);
            }
        }
        true
    }

    fn list(&self, column: Option<&str>) -> &[String] {
        match column {
            Some(c) => self.panels.get(c).map(Vec::as_slice).unwrap_or(&[]),
            None => &self.hidden,
        }
    }

    /// Draws the editor.
    pub fn ui(&mut self, ui: &mut Ui, catalog: &dyn PanelCatalog) {
        ui.label("Column Order (drag to reorder):");
        let mut column_move = None;
        let mut column_nudge = None;
        let mut keyboard_hint = false;
        let count = self.columns.len();
        ui.horizontal(|ui| {
            for (i, column) in self.columns.iter().enumerate() {
                // Keyed by the column, not its place, so focus follows a move.
                let id = egui::Id::unique(("layout-editor-column", &self.key_prefix, column));
                // `QListWidget::startDrag`: the column stays in the list and
                // its picture follows the cursor where it was grabbed.
                let response = caspar_common::drag_look::list_drag_source(
                    ui,
                    id,
                    || ColumnDrag(i),
                    |ui| {
                        ui.add(
                            egui::Button::new(column_display_name(column))
                                .sense(egui::Sense::hover()),
                        );
                    },
                );
                // The drag handle is read out as the column it carries.
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::ListItem,
                        true,
                        column_display_name(column),
                    )
                });
                movable_entry(ui, &response, i, count, "Alt+Left and Alt+Right move it.");
                if response.has_focus() {
                    keyboard_hint = true;
                    if let Some(step) = nudge_from_keys(ui, true) {
                        column_nudge = Some((column.clone(), step));
                    }
                }
                // A QListWidget row keeps the arrow (egui's drag source
                // shows a hand); a drag over the list moves
                // (setDefaultDropAction(Qt::MoveAction)).
                if response.hovered() && !response.dragged() {
                    QtCursor::Arrow.set(ui.ctx());
                }
                if response.dnd_hover_payload::<ColumnDrag>().is_some() {
                    caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragMove);
                }
                if let Some(payload) = response.dnd_release_payload::<ColumnDrag>() {
                    column_move = Some((payload.0, i));
                }
            }
        });
        if let Some((from, to)) = column_move {
            self.move_column(from, to);
        }
        if let Some((column, step)) = column_nudge {
            self.nudge_column(&column, step);
        }

        let mut panel_move: Option<(String, Option<String>, usize)> = None;
        let mut panel_nudge: Option<(String, Nudge)> = None;
        ui.horizontal_top(|ui| {
            let columns: Vec<String> = self
                .columns
                .iter()
                .filter(|c| c.as_str() != "mainwindow")
                .cloned()
                .collect();
            for column in &columns {
                let list = self.panels.get(column).cloned().unwrap_or_default();
                let out = panel_list(
                    ui,
                    &column_display_name(column),
                    &list,
                    catalog,
                    &self.key_prefix,
                );
                if let Some(drop) = out.dropped {
                    panel_move = Some((drop.0, Some(column.clone()), drop.1));
                }
                keyboard_hint |= out.focused;
                if out.nudge.is_some() {
                    panel_nudge = out.nudge;
                }
            }
            let out = panel_list(
                ui,
                "Hidden",
                &self.hidden.clone(),
                catalog,
                &self.key_prefix,
            );
            if let Some(drop) = out.dropped {
                panel_move = Some((drop.0, None, drop.1));
            }
            keyboard_hint |= out.focused;
            if out.nudge.is_some() {
                panel_nudge = out.nudge;
            }
        });
        if let Some((id, to, index)) = panel_move {
            self.move_panel(&id, to.as_deref(), index);
        }
        if let Some((id, step)) = panel_nudge {
            self.nudge_panel(&id, step);
        }

        ui.horizontal(|ui| {
            ui.label("Drag widgets between panels. Changes apply on restart.");
            if ui.button("Reset Default").clicked() {
                self.reset_defaults();
            }
        });
        // Only while an entry has focus, so the page looks as before otherwise.
        if keyboard_hint {
            ui.weak(KEYBOARD_HINT);
        }
    }
}

/// Shown under the editor while one of its entries has keyboard focus.
pub const KEYBOARD_HINT: &str =
    "Keyboard: Alt+arrow keys move the focused column or widget (Alt+Left/Right between panels).";

/// Which way Alt+arrow moves a focused entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    /// Alt+Up.
    Up,
    /// Alt+Down.
    Down,
    /// Alt+Left.
    Left,
    /// Alt+Right.
    Right,
}

/// The Alt+arrow pressed this frame, consumed. Columns lie in a row, so only
/// Left and Right count for them.
fn nudge_from_keys(ui: &Ui, row: bool) -> Option<Nudge> {
    use egui::{Key, Modifiers};
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::ALT, Key::ArrowLeft) {
            Some(Nudge::Left)
        } else if i.consume_key(Modifiers::ALT, Key::ArrowRight) {
            Some(Nudge::Right)
        } else if row {
            None
        } else if i.consume_key(Modifiers::ALT, Key::ArrowUp) {
            Some(Nudge::Up)
        } else if i.consume_key(Modifiers::ALT, Key::ArrowDown) {
            Some(Nudge::Down)
        } else {
            None
        }
    })
}

/// A keyboard-movable entry: a focus ring, and its place and the keys for a
/// screen reader ("2 of 5", then the hint as its description).
fn movable_entry(ui: &Ui, response: &egui::Response, at: usize, of: usize, keys: &str) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(1.0),
            2.0,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Outside,
        );
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_position_in_set(at + 1);
        node.set_size_of_set(of);
        node.set_description(keys.to_string());
    });
}

#[derive(Clone, Copy)]
struct ColumnDrag(usize);

#[derive(Clone)]
struct PanelDrag(String);

/// What one column's list saw this frame.
#[derive(Default)]
struct ListOutput {
    /// `(panel, index)` dropped on it.
    dropped: Option<(String, usize)>,
    /// One of its entries has keyboard focus.
    focused: bool,
    /// The focused entry and the Alt+arrow pressed on it.
    nudge: Option<(String, Nudge)>,
}

/// Draws one column's list.
fn panel_list(
    ui: &mut Ui,
    title: &str,
    ids: &[String],
    catalog: &dyn PanelCatalog,
    salt: &str,
) -> ListOutput {
    let mut out = ListOutput::default();
    let keys = format!(
        "In {title}. Alt+Up and Alt+Down move it, Alt+Left and Alt+Right to the next list."
    );
    ui.group(|ui| {
        ui.set_min_width(120.0);
        ui.vertical(|ui| {
            ui.strong(title);
            // The list box (a framed `QListWidget`), drawn as egui's drop
            // zone draws itself at rest; it takes drops without changing
            // colour.
            let rest = ui.visuals().widgets.inactive;
            let zone = egui::Frame::default()
                .inner_margin(4.0)
                .fill(rest.bg_fill)
                .stroke(rest.bg_stroke)
                .show(ui, |ui| {
                    ui.set_min_height(120.0);
                    for (i, id) in ids.iter().enumerate() {
                        // Keyed by the panel alone, so focus follows it to
                        // another list.
                        let response = caspar_common::drag_look::list_drag_source(
                            ui,
                            egui::Id::unique(("layout-editor-panel", salt, id)),
                            || PanelDrag(id.clone()),
                            |ui| {
                                ui.label(catalog.display_name(id));
                            },
                        );
                        // The drag handle is read out as the panel it carries.
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::accesskit::Role::ListItem,
                                true,
                                catalog.display_name(id),
                            )
                        });
                        if response.hovered() && !response.dragged() {
                            QtCursor::Arrow.set(ui.ctx());
                        }
                        movable_entry(ui, &response, i, ids.len(), &keys);
                        if response.has_focus() {
                            out.focused = true;
                            if let Some(step) = nudge_from_keys(ui, false) {
                                out.nudge = Some((id.clone(), step));
                            }
                        }
                        if let Some(payload) = response.dnd_release_payload::<PanelDrag>() {
                            out.dropped = Some((payload.0.clone(), i));
                        }
                    }
                });
            let payload = zone.response.dnd_release_payload::<PanelDrag>();
            if zone.response.dnd_hover_payload::<PanelDrag>().is_some() {
                caspar_common::cursor::drop_here(ui.ctx(), QtCursor::DragMove);
            }
            if let (Some(payload), None) = (payload, &out.dropped) {
                out.dropped = Some((payload.0.clone(), ids.len()));
            }
        });
    });
    out
}

// ── Saved layouts ───────────────────────────────────────────

/// What the bar is waiting for an answer to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Waiting {
    SaveName,
    Replace(String),
    RenameName,
    Delete,
    Info,
}

/// The saved-layouts row: one widget for both scopes.
pub struct LayoutPresetBar {
    /// The preset scope.
    pub scope: String,
    /// The presets in the scope.
    pub presets: Vec<LayoutPresetModel>,
    /// The id of the selected preset, -1 for "(none saved yet)".
    pub selected: i32,
    prompt: Option<(Prompt, Waiting)>,
}

/// What a bar action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarOutcome {
    /// Nothing happened.
    Nothing,
    /// Saved, renamed or deleted: the list changed.
    Changed,
    /// A preset was applied: every key the scope owns was just rewritten.
    Applied,
    /// The user has to answer first.
    Ask(Prompt),
}

impl LayoutPresetBar {
    /// A bar for a scope, loaded from the backend.
    pub fn new(scope: &str, backend: &dyn SettingsBackend) -> Self {
        let mut bar = LayoutPresetBar {
            scope: scope.to_string(),
            presets: Vec::new(),
            selected: -1,
            prompt: None,
        };
        bar.refresh(backend);
        bar
    }

    /// Re-reads the list, keeping the selection where it was.
    pub fn refresh(&mut self, backend: &dyn SettingsBackend) {
        self.presets = backend.layout_presets(&self.scope);
        if !self.presets.iter().any(|p| p.id == self.selected) {
            // findData fails: the combo stays on its first entry.
            self.selected = self.presets.first().map(|p| p.id).unwrap_or(-1);
        }
    }

    /// Whether a preset is selected.
    pub fn has_selection(&self) -> bool {
        self.selected > 0
    }

    /// The selected preset's name ("" for none).
    pub fn selected_name(&self) -> String {
        if !self.has_selection() {
            return String::new();
        }
        self.presets
            .iter()
            .find(|p| p.id == self.selected)
            .map(|p| p.name.clone())
            .unwrap_or_default()
    }

    /// Save As, with the name typed. `confirmed` is the answer to "already
    /// exists, replace it?" when that was asked.
    pub fn save_as(
        &mut self,
        typed: &str,
        confirmed: bool,
        backend: &mut dyn SettingsBackend,
        rules: &dyn LayoutRules,
        services: &mut dyn SettingsServices,
    ) -> BarOutcome {
        let name = rules.sanitise_name(typed);
        if name.is_empty() {
            return BarOutcome::Ask(Prompt::info(
                "Save Layout",
                "That name cannot be used. Try a different one.",
            ));
        }
        if !confirmed {
            if let Some(existing) = backend
                .layout_presets(&self.scope)
                .into_iter()
                .find(|p| rules.same_name(&p.name, &name))
            {
                return BarOutcome::Ask(
                    Prompt::question(
                        "Save Layout",
                        format!(
                            "\"{}\" already exists. Replace it with the current arrangement?",
                            existing.name
                        ),
                    )
                    .with_buttons(Buttons::YesNo)
                    .with_default(Answer::No),
                );
            }
        }

        // A key never set is skipped rather than saved empty, so applying the
        // preset later leaves it at its default instead of blanking it.
        let mut values = BTreeMap::new();
        for key in rules.keys_for(&self.scope) {
            let value = backend.config(&key);
            if !value.is_empty() {
                values.insert(key, value);
            }
        }
        backend.save_layout_preset(&name, &self.scope, &rules.serialise(&values));
        self.refresh(backend);
        if let Some(preset) = self.presets.iter().find(|p| p.name == name) {
            self.selected = preset.id;
        }
        services.status(
            &format!("Saved layout \"{}\" ({} settings)", name, values.len()),
            DEFAULT_STATUS_TIMEOUT_MS,
            false,
        );
        BarOutcome::Changed
    }

    /// Apply: every key the scope owns is written, cleared where the preset
    /// has nothing for it.
    pub fn apply(
        &mut self,
        backend: &mut dyn SettingsBackend,
        rules: &dyn LayoutRules,
        services: &mut dyn SettingsServices,
    ) -> BarOutcome {
        if !self.has_selection() {
            return BarOutcome::Nothing;
        }
        let Some(selected) = backend
            .layout_presets(&self.scope)
            .into_iter()
            .find(|p| p.id == self.selected)
        else {
            self.refresh(backend);
            return BarOutcome::Nothing;
        };
        let values = rules.deserialise(&selected.data, &self.scope);
        if values.is_empty() {
            return BarOutcome::Ask(Prompt::info(
                "Apply Layout",
                format!(
                    "\"{}\" holds nothing this version understands, so nothing was changed.",
                    selected.name
                ),
            ));
        }
        for key in rules.keys_for(&self.scope) {
            backend.set_config(&key, values.get(&key).map(String::as_str).unwrap_or(""));
        }
        services.status(
            &format!("Applied layout \"{}\"", selected.name),
            DEFAULT_STATUS_TIMEOUT_MS,
            false,
        );
        BarOutcome::Applied
    }

    /// Renames the selected preset.
    pub fn rename(
        &mut self,
        typed: &str,
        backend: &mut dyn SettingsBackend,
        rules: &dyn LayoutRules,
    ) -> BarOutcome {
        if !self.has_selection() {
            return BarOutcome::Nothing;
        }
        let current = self.selected_name();
        let name = rules.sanitise_name(typed);
        if name.is_empty() || rules.same_name(&name, &current) {
            return BarOutcome::Nothing;
        }
        if let Some(other) = backend
            .layout_presets(&self.scope)
            .into_iter()
            .find(|p| p.id != self.selected && rules.same_name(&p.name, &name))
        {
            return BarOutcome::Ask(Prompt::info(
                "Rename Layout",
                format!("There is already a layout called \"{}\".", other.name),
            ));
        }
        backend.rename_layout_preset(self.selected, &name);
        self.refresh(backend);
        BarOutcome::Changed
    }

    /// The question asked before deleting.
    pub fn delete_question(&self) -> Prompt {
        Prompt::question(
            "Delete Layout",
            format!(
                "Delete the layout \"{}\"? The arrangement on screen is not changed.",
                self.selected_name()
            ),
        )
        .with_default(Answer::No)
    }

    /// Deletes the selected preset.
    pub fn delete(&mut self, backend: &mut dyn SettingsBackend) -> BarOutcome {
        if !self.has_selection() {
            return BarOutcome::Nothing;
        }
        backend.delete_layout_preset(self.selected);
        self.refresh(backend);
        BarOutcome::Changed
    }

    /// Draws the row. Returns true when a preset was applied.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        backend: &mut dyn SettingsBackend,
        rules: &dyn LayoutRules,
        services: &mut dyn SettingsServices,
    ) -> bool {
        let mut applied = false;
        if let Some((prompt, waiting)) = self.prompt.as_mut() {
            if let Some(answer) =
                prompt.show(ui.ctx(), ui.scope_id().with(("preset prompt", &self.scope)))
            {
                let waiting = waiting.clone();
                self.prompt = None;
                match (waiting, answer) {
                    (Waiting::SaveName, Answer::Text(typed)) => {
                        let outcome = self.save_as(&typed, false, backend, rules, services);
                        self.follow(outcome, Some(typed));
                    }
                    (Waiting::Replace(typed), Answer::Yes) => {
                        let outcome = self.save_as(&typed, true, backend, rules, services);
                        self.follow(outcome, None);
                    }
                    (Waiting::RenameName, Answer::Text(typed)) => {
                        let outcome = self.rename(&typed, backend, rules);
                        self.follow(outcome, None);
                    }
                    (Waiting::Delete, Answer::Yes) => {
                        let outcome = self.delete(backend);
                        self.follow(outcome, None);
                    }
                    _ => {}
                }
            }
        }

        ui.group(|ui| {
            ui.strong("Saved Layouts");
            ui.horizontal(|ui| {
                let shown = if self.presets.is_empty() {
                    "(none saved yet)".to_string()
                } else {
                    self.selected_name()
                };
                caspar_widgets::ComboBox::from_id_salt(("presets", &self.scope))
                    .selected_text(shown)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        if self.presets.is_empty() {
                            ui.selectable_value(&mut self.selected, -1, "(none saved yet)");
                        }
                        for preset in &self.presets {
                            ui.selectable_value(&mut self.selected, preset.id, &preset.name);
                        }
                    })
                    .response
                    .qt_tooltip("Layouts you have saved for this mode.");
                let has = self.has_selection();
                if ui
                    .add_enabled(has, egui::Button::new("Apply"))
                    .qt_tooltip("Put the selected layout back.")
                    .clicked()
                {
                    let outcome = self.apply(backend, rules, services);
                    applied = outcome == BarOutcome::Applied;
                    self.follow(outcome, None);
                }
                if ui
                    .button("Save As...")
                    .qt_tooltip("Save the current arrangement under a name.")
                    .clicked()
                {
                    self.prompt = Some((
                        Prompt::input("Save Layout", "Name this layout:", self.selected_name()),
                        Waiting::SaveName,
                    ));
                }
                if ui
                    .add_enabled(has, egui::Button::new("Rename..."))
                    .qt_tooltip("Rename the selected layout.")
                    .clicked()
                {
                    self.prompt = Some((
                        Prompt::input("Rename Layout", "New name:", self.selected_name()),
                        Waiting::RenameName,
                    ));
                }
                if ui
                    .add_enabled(has, egui::Button::new("Delete"))
                    .qt_tooltip("Delete the selected layout.")
                    .clicked()
                {
                    self.prompt = Some((self.delete_question(), Waiting::Delete));
                }
            });
        });
        applied
    }

    fn follow(&mut self, outcome: BarOutcome, typed: Option<String>) {
        if let BarOutcome::Ask(prompt) = outcome {
            // The replace question keeps the name typed, so Yes can save it.
            let waiting = match typed {
                Some(typed) if prompt.buttons == Buttons::YesNo => Waiting::Replace(typed),
                _ => Waiting::Info,
            };
            self.prompt = Some((prompt, waiting));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{SCOPE_PANEL, SCOPE_SIMPLE};
    use crate::mock::{MemoryBackend, RecordingServices};
    use crate::rules::{CommonLayoutRules, CommonPanels};

    #[test]
    fn an_empty_database_gets_the_default_order() {
        let backend = MemoryBackend::new();
        let mut editor = LayoutEditor::new("");
        editor.load(&backend, &CommonPanels);
        assert_eq!(
            editor.columns,
            vec!["panel1", "mainwindow", "panel2", "panel3", "panel4"]
        );
        // Every panel but the legacy ones is offered as hidden.
        let offered = caspar_common::panel_registry::offered_ids(false).len();
        assert_eq!(editor.hidden.len(), offered);
        assert!(!editor.hidden.contains(&"Duration".to_string()));

        let mut simple = LayoutEditor::new("Simple");
        simple.load(&backend, &CommonPanels);
        assert_eq!(
            simple.columns,
            vec!["mainwindow", "panel1", "panel2", "panel3", "panel4"]
        );
    }

    #[test]
    fn placed_panels_are_not_offered_and_legacy_follows_the_setting() {
        let backend = MemoryBackend::new()
            .with("LayoutColumnOrder", "panel2,mainwindow")
            .with("LayoutPanel2", "Library, Preview,,Duration")
            .with("ShowLegacyPanels", "true");
        let mut editor = LayoutEditor::new("");
        editor.load(&backend, &CommonPanels);
        assert_eq!(
            editor.columns,
            vec!["panel2", "mainwindow", "panel1", "panel3", "panel4"]
        );
        assert_eq!(
            editor.panels["panel2"],
            vec!["Library", "Preview", "Duration"]
        );
        assert!(!editor.hidden.contains(&"Library".to_string()));
        assert!(!editor.hidden.contains(&"Duration".to_string()));
        let every = caspar_common::panel_registry::offered_ids(true).len();
        assert_eq!(editor.hidden.len(), every - 3);
    }

    #[test]
    fn save_leaves_empty_columns_out_of_the_order() {
        let mut backend = MemoryBackend::new().with("SimpleLayoutPanel3", "Clock");
        let mut editor = LayoutEditor::new("Simple");
        editor.load(&backend, &CommonPanels);
        editor.move_panel("Library", Some("panel1"), 0);
        editor.save(&mut backend);
        assert_eq!(
            backend.config("SimpleLayoutColumnOrder"),
            "mainwindow,panel1,panel3"
        );
        assert_eq!(backend.config("SimpleLayoutPanel1"), "Library");
        assert_eq!(backend.config("SimpleLayoutPanel2"), "");
        assert_eq!(backend.config("SimpleLayoutPanel3"), "Clock");
        assert!(backend
            .writes
            .iter()
            .any(|(k, v)| k == "SimpleLayoutPanel4" && v.is_empty()));
    }

    #[test]
    fn reset_puts_the_default_panels_back() {
        let backend = MemoryBackend::new();
        let mut editor = LayoutEditor::new("");
        editor.load(&backend, &CommonPanels);
        editor.reset_defaults();
        assert_eq!(
            editor.columns,
            vec!["panel1", "mainwindow", "panel2", "panel3", "panel4"]
        );
        assert_eq!(
            editor.panels["panel1"],
            vec!["AudioLevels", "Preview", "Library", "Duration", "StatusBar"]
        );
        assert_eq!(editor.panels["panel2"].len(), 8);
        assert!(editor.panels["panel3"].is_empty());
        assert!(editor.hidden.is_empty());
    }

    #[test]
    fn panels_move_between_lists() {
        let mut editor = LayoutEditor::new("");
        editor.reset_defaults();
        editor.move_panel("Clock", Some("panel1"), 1);
        assert_eq!(editor.panels["panel1"][1], "Clock");
        editor.move_panel("AudioLevels", Some("panel1"), 3);
        assert_eq!(
            editor.panels["panel1"],
            vec![
                "Clock",
                "Preview",
                "AudioLevels",
                "Library",
                "Duration",
                "StatusBar"
            ]
        );
        editor.move_panel("Preview", None, 0);
        assert_eq!(editor.hidden, vec!["Preview"]);
        editor.move_column(0, 4);
        assert_eq!(editor.columns.last().map(String::as_str), Some("panel1"));
    }

    #[test]
    fn alt_arrows_move_panels_within_and_between_lists() {
        let mut editor = LayoutEditor::new("");
        editor.reset_defaults();
        // Lists left to right: panel1, panel2, panel3, panel4, Hidden.
        assert!(editor.nudge_panel("Clock", Nudge::Down));
        assert_eq!(editor.panels["panel2"][..2], ["ServerStatus", "Clock"]);
        assert!(editor.nudge_panel("Clock", Nudge::Up));
        assert!(!editor.nudge_panel("Clock", Nudge::Up), "already first");
        // Sideways keeps the row, or goes to the end of a shorter list.
        assert!(editor.nudge_panel("Inspector", Nudge::Left));
        assert_eq!(editor.panels["panel1"].last().unwrap(), "Inspector");
        assert!(editor.nudge_panel("Preview", Nudge::Right));
        assert_eq!(editor.panels["panel2"][1], "Preview");
        for _ in 0..3 {
            assert!(editor.nudge_panel("Preview", Nudge::Right));
        }
        assert_eq!(editor.hidden, vec!["Preview"]);
        assert!(
            !editor.nudge_panel("Preview", Nudge::Right),
            "Hidden is last"
        );
        let last = editor.panels["panel1"].last().cloned().unwrap();
        assert!(!editor.nudge_panel(&last, Nudge::Down), "already last");
        assert!(!editor.nudge_panel("Nope", Nudge::Down));
    }

    #[test]
    fn alt_arrows_move_columns() {
        let mut editor = LayoutEditor::new("");
        editor.reset_defaults();
        assert!(editor.nudge_column("mainwindow", Nudge::Left));
        assert_eq!(editor.columns[..2], ["mainwindow", "panel1"]);
        assert!(!editor.nudge_column("mainwindow", Nudge::Left));
        assert!(editor.nudge_column("panel4", Nudge::Left));
        assert_eq!(editor.columns[3..], ["panel4", "panel3"]);
        assert!(!editor.nudge_column("panel3", Nudge::Right));
    }

    /// Draws the editor for a few frames with these events in the first.
    fn run_editor(
        ctx: &egui::Context,
        editor: &mut LayoutEditor,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        let mut events = Some(events);
        let mut tree = None;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| editor.ui(ui, &CommonPanels));
            output.textures_delta.clear();
            tree = output.platform_output.accesskit_update;
        }
        tree.expect("AccessKit is on")
    }

    fn alt(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT,
        }
    }

    // difference: panel-settings/layout-editor-keyboard-moves
    #[test]
    fn the_editor_moves_the_focused_entry_from_the_keyboard() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = LayoutEditor::new("Simple");
        editor.reset_defaults();
        run_editor(&ctx, &mut editor, vec![]);

        let clock = egui::Id::unique(("layout-editor-panel", "Simple", "Clock"));
        ctx.memory_mut(|m| m.request_focus(clock));
        run_editor(&ctx, &mut editor, vec![]);
        let tree = run_editor(&ctx, &mut editor, vec![alt(egui::Key::ArrowDown)]);
        assert_eq!(editor.panels["panel2"][1], "Clock");
        // Focus stays on the entry it moved, which reads its new place.
        assert_eq!(ctx.memory(|m| m.focused()), Some(clock));
        let node = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == clock.accesskit_id())
            .map(|(_, n)| n.clone())
            .expect("the entry is in the tree");
        assert_eq!(node.label(), Some("Clock"));
        assert_eq!(node.position_in_set(), Some(2));
        assert_eq!(node.size_of_set(), Some(8));
        assert!(node.description().unwrap().contains("In Panel 2"));

        run_editor(&ctx, &mut editor, vec![alt(egui::Key::ArrowRight)]);
        assert_eq!(editor.panels["panel3"], vec!["Clock"]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(clock));

        let column = egui::Id::unique(("layout-editor-column", "Simple", "panel1"));
        ctx.memory_mut(|m| m.request_focus(column));
        run_editor(&ctx, &mut editor, vec![]);
        run_editor(&ctx, &mut editor, vec![alt(egui::Key::ArrowRight)]);
        assert_eq!(editor.columns[..2], ["mainwindow", "panel1"]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(column));
        // Up and Down do nothing on a column.
        run_editor(&ctx, &mut editor, vec![alt(egui::Key::ArrowDown)]);
        assert_eq!(editor.columns[..2], ["mainwindow", "panel1"]);
    }

    #[test]
    fn tab_reaches_the_editor_entries() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = LayoutEditor::new("");
        editor.reset_defaults();
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run_editor(&ctx, &mut editor, vec![]);
        run_editor(&ctx, &mut editor, vec![tab.clone()]);
        let first = egui::Id::unique(("layout-editor-column", "", "panel1"));
        assert_eq!(ctx.memory(|m| m.focused()), Some(first));
    }

    fn setup() -> (MemoryBackend, RecordingServices) {
        let backend = MemoryBackend::new()
            .with("LayoutColumnOrder", "panel1,mainwindow")
            .with("LayoutPanel1", "Library");
        (backend, RecordingServices::default())
    }

    // difference: panel-settings/saved-layouts-written-layoutpreset-s-json
    #[test]
    fn saving_a_layout_keeps_only_set_keys() {
        let (mut backend, mut services) = setup();
        let rules = CommonLayoutRules;
        let mut bar = LayoutPresetBar::new(SCOPE_PANEL, &backend);
        assert!(!bar.has_selection());
        assert_eq!(
            bar.save_as("  ", false, &mut backend, &rules, &mut services),
            BarOutcome::Ask(Prompt::info(
                "Save Layout",
                "That name cannot be used. Try a different one."
            ))
        );
        assert_eq!(
            bar.save_as(" Show  A ", false, &mut backend, &rules, &mut services),
            BarOutcome::Changed
        );
        assert_eq!(bar.selected_name(), "Show A");
        assert_eq!(
            backend.presets[0].data,
            r#"{"LayoutColumnOrder":"panel1,mainwindow","LayoutPanel1":"Library"}"#
        );
        assert_eq!(
            services.calls.last().unwrap(),
            "status Saved layout \"Show A\" (2 settings)"
        );
        // `StatusbarEvent(text)`: the three-second default, not "until replaced".
        assert_eq!(services.status_timeouts.last(), Some(&3000));

        // The same name again asks first.
        match bar.save_as("show a", false, &mut backend, &rules, &mut services) {
            BarOutcome::Ask(prompt) => assert_eq!(
                prompt.text,
                "\"Show A\" already exists. Replace it with the current arrangement?"
            ),
            other => panic!("{other:?}"),
        }
        let simple = LayoutPresetBar::new(SCOPE_SIMPLE, &backend);
        assert!(simple.presets.is_empty());
    }

    #[test]
    fn applying_writes_every_key_of_the_scope() {
        let (mut backend, mut services) = setup();
        let rules = CommonLayoutRules;
        let mut bar = LayoutPresetBar::new(SCOPE_PANEL, &backend);
        bar.save_as("A", false, &mut backend, &rules, &mut services);
        backend.set_config("LayoutPanel2", "Clock");
        backend.set_config("ShowEmptyPanels", "true");
        assert_eq!(
            bar.apply(&mut backend, &rules, &mut services),
            BarOutcome::Applied
        );
        assert_eq!(backend.config("LayoutPanel1"), "Library");
        assert_eq!(backend.config("LayoutPanel2"), "");
        assert_eq!(backend.config("ShowEmptyPanels"), "");
        assert_eq!(
            services.calls.last().unwrap(),
            "status Applied layout \"A\""
        );
        assert_eq!(services.status_timeouts.last(), Some(&3000));

        backend.presets[0].data = "Unknown=1".into();
        match bar.apply(&mut backend, &rules, &mut services) {
            BarOutcome::Ask(p) => assert_eq!(
                p.text,
                "\"A\" holds nothing this version understands, so nothing was changed."
            ),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rename_refuses_a_name_in_use_and_delete_removes() {
        let (mut backend, mut services) = setup();
        let rules = CommonLayoutRules;
        let mut bar = LayoutPresetBar::new(SCOPE_PANEL, &backend);
        bar.save_as("A", false, &mut backend, &rules, &mut services);
        bar.save_as("B", false, &mut backend, &rules, &mut services);
        assert_eq!(bar.selected_name(), "B");
        assert_eq!(bar.rename("b", &mut backend, &rules), BarOutcome::Nothing);
        match bar.rename("a", &mut backend, &rules) {
            BarOutcome::Ask(p) => assert_eq!(p.text, "There is already a layout called \"A\"."),
            other => panic!("{other:?}"),
        }
        assert_eq!(bar.rename("C", &mut backend, &rules), BarOutcome::Changed);
        assert_eq!(bar.selected_name(), "C");
        assert_eq!(
            bar.delete_question().text,
            "Delete the layout \"C\"? The arrangement on screen is not changed."
        );
        assert_eq!(bar.delete(&mut backend), BarOutcome::Changed);
        assert_eq!(bar.presets.len(), 1);
    }
}
