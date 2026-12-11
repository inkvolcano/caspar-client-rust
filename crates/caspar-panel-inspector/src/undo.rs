//! `InspectorUndo` from src/Widgets/InspectorUndo.{h,cpp}: makes Inspector
//! edits undoable, one step per field.
//!
//! Undo in the rundown works on snapshots of the whole rundown taken around
//! each tree operation. An Inspector edit has no such operation around it: a
//! field is changed a keystroke or a click at a time. So this watches the
//! Inspector instead:
//!
//! - work on a field starts with a click on it, or with the first key that can
//!   change it ([`crate::host::inspector_undo_rules`]). The active rundown is
//!   captured then;
//! - it ends when work starts on another field, another item is selected, a
//!   rundown operation starts, or Undo or Redo is asked for. If the rundown
//!   changed in between, that is one undo step, `"Edit <item>"`.
//!
//! The C++ finds the field with an application-wide event filter. egui has no
//! such thing, so every input the panel draws reports itself through
//! [`probe`], and the panel hands what was reported to [`InspectorUndo`] once a
//! frame. Presses outside the Inspector are never reported, which is the C++'s
//! rule that a list's popup or a dialog opened from a field still counts as
//! that field.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use crate::host::inspector_undo_rules::{key_can_edit, Key};

/// A rundown the undo step belongs to. Stands in for `RundownTreeBaseWidget*`.
pub type TreeId = u64;

/// What the undo machinery needs from the rundown (caspar-rundown, by interface).
pub trait UndoTarget {
    /// The rundown being edited, if any.
    fn active_tree(&self) -> Option<TreeId>;
    /// True while an undo is rebuilding that rundown.
    fn is_undo_restoring(&self, tree: TreeId) -> bool;
    /// `serializeTree()` when work on a field starts: the target keeps the
    /// rundown as it is now until [`Self::commit_capture`].
    fn begin_capture(&mut self, tree: TreeId);
    /// The current item's library label and name, for the step's description.
    fn current_item_label(&self, tree: TreeId) -> Option<(String, String)>;
    /// `pushSnapshotStep`: records one step from the capture to the rundown as
    /// it is now, if they differ. Nothing when there is no capture (a rundown
    /// operation has recorded it already).
    fn commit_capture(&mut self, tree: TreeId, description: &str);
}

/// One input event on a field, as the panel saw it this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    /// A mouse press on a field. `popup_open` is true when a menu or a combo
    /// box's list was open, whose presses belong to the field that opened it.
    Press {
        /// The field.
        field: egui::Id,
        /// A menu or combo list was open.
        popup_open: bool,
    },
    /// A key pressed while a field had the focus.
    Key {
        /// The field.
        field: egui::Id,
        /// The key.
        key: Key,
    },
}

#[derive(Debug, Default)]
/// The Inspector's undo: one rundown snapshot step per field edit.
pub struct InspectorUndo {
    tree: Option<TreeId>,
    field: Option<egui::Id>,
    pending: bool,
}

impl InspectorUndo {
    /// Nothing pending.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether an edit step is waiting to be recorded.
    pub fn is_pending(&self) -> bool {
        self.pending
    }

    /// The field being edited.
    pub fn field(&self) -> Option<egui::Id> {
        self.field
    }

    fn begin(&mut self, field: egui::Id, target: &mut dyn UndoTarget) {
        let Some(tree) = target.active_tree() else {
            return;
        };
        if target.is_undo_restoring(tree) {
            return;
        }
        self.tree = Some(tree);
        self.field = Some(field);
        target.begin_capture(tree);
        self.pending = true;
    }

    /// Records the gesture in progress, if it changed anything. Called for a
    /// selection in the rundown or the library, an empty rundown, the start of
    /// a rundown operation (`s_beforeUndoStep`), and Undo/Redo.
    pub fn commit(&mut self, target: &mut dyn UndoTarget) {
        if !self.pending {
            return;
        }
        self.pending = false;
        self.field = None;
        let tree = self.tree.take();
        let Some(tree) = tree else {
            return;
        };

        let description = step_description(target.current_item_label(tree));
        target.commit_capture(tree, &description);
    }

    /// `s_beforeRestore`: an undo that rebuilds a rundown makes the capture in
    /// hand stale, so a gesture on that rundown is dropped.
    pub fn discard(&mut self, restored: TreeId) {
        if self.pending && self.tree == Some(restored) {
            self.pending = false;
            self.field = None;
            self.tree = None;
        }
    }

    /// The `ShortcutOverride` branch: undo and redo act on what has been
    /// recorded, so the gesture in progress is recorded first.
    pub fn undo_or_redo_shortcut(&mut self, target: &mut dyn UndoTarget) {
        self.commit(target);
    }

    /// The press and key branches of the event filter.
    pub fn field_event(&mut self, event: FieldEvent, target: &mut dyn UndoTarget) {
        let field = match event {
            FieldEvent::Press {
                popup_open: true, ..
            } => return,
            FieldEvent::Press { field, .. } => field,
            FieldEvent::Key { key, .. } if !key_can_edit(key) => return,
            FieldEvent::Key { field, .. } => field,
        };

        if self.pending && self.field != Some(field) {
            self.commit(target);
        }
        if !self.pending {
            self.begin(field, target);
        }
    }
}

/// The undo step's text: `"Edit <label>"`, the library name when the label
/// is empty, plain `"Edit"` when both are (or there is no current item).
pub fn step_description(label_and_name: Option<(String, String)>) -> String {
    match label_and_name {
        Some((label, name)) => {
            let label = if label.is_empty() { name } else { label };
            if label.is_empty() {
                "Edit".to_string()
            } else {
                format!("Edit {label}")
            }
        }
        None => "Edit".to_string(),
    }
}

/// Reports an input the panel drew. Call it with the response of every field.
///
/// A spin box is two fields here, as it is to the C++'s event filter: a
/// press on its text part lands on `QAbstractSpinBox`'s line edit, while the
/// arrows and every key (the line edit's focus proxy is the box) land on the
/// box. So clicking into a spin box ends the gesture its keys began, and
/// editing the same spin box twice is two undo steps (item 349).
pub fn probe(ui: &egui::Ui, response: &egui::Response) {
    let on_line_edit = caspar_widgets::line_edit_rect(ui.ctx(), response.id).is_some_and(|r| {
        ui.input(|i| i.pointer.press_origin())
            .is_some_and(|p| r.contains(p))
    });
    let press = if on_line_edit {
        response.id.with("qt_spinbox_lineedit")
    } else {
        response.id
    };
    probe_fields(ui, response, press, response.id);
}

/// [`probe`] for the line edit of an editable combo box: a press on it is
/// the line edit's, the keys typed in it go to the combo box (`box_id`, the
/// id its drop-down button reports), its focus proxy in Qt.
pub fn probe_line_edit(ui: &egui::Ui, edit: &egui::Response, box_id: egui::Id) {
    probe_fields(ui, edit, edit.id, box_id);
}

/// [`probe`] for a part of a field that Qt draws inside another widget: a
/// press on it (and a key, if it takes the focus) is reported as `field`. For
/// an editable list's drop-down button, which belongs to the `QComboBox`.
pub fn probe_as(ui: &egui::Ui, response: &egui::Response, field: egui::Id) {
    probe_fields(ui, response, field, field);
}

fn probe_fields(ui: &egui::Ui, response: &egui::Response, press: egui::Id, keys: egui::Id) {
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let popup_open = egui::Popup::is_any_open(ui.ctx());
    // A disabled field takes no press, but the C++'s filter on the whole
    // application sees the press on it before QWidget::event drops it, so a
    // click on a greyed-out field still ends the gesture (item 349).
    let on_disabled = !response.enabled()
        && ui.input(|i| i.pointer.press_origin()).is_some_and(|p| {
            response.interact_rect.contains(p)
                    && ui.clip_rect().contains(p)
                    // Not through a window floating over the Inspector.
                    && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
        });
    let mut events = Vec::new();
    // A press released in the same frame (a tap) is not down on the field
    // any more, but it clicked it: Qt saw the press all the same.
    if pressed && (response.is_pointer_button_down_on() || response.clicked() || on_disabled) {
        events.push(FieldEvent::Press {
            field: press,
            popup_open,
        });
    }
    if response.has_focus() {
        ui.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    events.push(FieldEvent::Key {
                        field: keys,
                        key: Key::from_egui(*key, modifiers.shift),
                    });
                } else if let egui::Event::Text(_) = event {
                    events.push(FieldEvent::Key {
                        field: keys,
                        key: Key::OTHER,
                    });
                }
            }
        });
    }
    if events.is_empty() {
        return;
    }
    ui.ctx().data_mut(|d| {
        let list = d.get_temp_mut_or_default::<Vec<FieldEvent>>(probe_id());
        list.extend(events);
    });
}

/// Takes what [`probe`] collected this frame.
pub fn take_probed(ctx: &egui::Context) -> Vec<FieldEvent> {
    ctx.data_mut(|d| {
        d.remove_temp::<Vec<FieldEvent>>(probe_id())
            .unwrap_or_default()
    })
}

fn probe_id() -> egui::Id {
    egui::Id::unique("caspar-inspector-undo-probe")
}

/// Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y: the shortcuts that commit first.
pub fn is_undo_or_redo(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        let command = i.modifiers.command;
        command
            && (i.key_pressed(egui::Key::Z) || (i.key_pressed(egui::Key::Y) && !i.modifiers.shift))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::inspector_undo_rules::key;

    #[derive(Default)]
    struct Rundown {
        tree: Option<TreeId>,
        restoring: bool,
        text: String,
        captured: Option<String>,
        label: Option<(String, String)>,
        steps: Vec<(TreeId, String, String)>,
    }

    impl UndoTarget for Rundown {
        fn active_tree(&self) -> Option<TreeId> {
            self.tree
        }
        fn is_undo_restoring(&self, _tree: TreeId) -> bool {
            self.restoring
        }
        fn begin_capture(&mut self, _tree: TreeId) {
            self.captured = Some(self.text.clone());
        }
        fn current_item_label(&self, _tree: TreeId) -> Option<(String, String)> {
            self.label.clone()
        }
        fn commit_capture(&mut self, tree: TreeId, description: &str) {
            if let Some(before) = self.captured.take() {
                self.steps.push((tree, description.to_string(), before));
            }
        }
    }

    fn rundown() -> Rundown {
        Rundown {
            tree: Some(1),
            text: "v1".into(),
            label: Some(("Lower third".into(), "LT".into())),
            ..Default::default()
        }
    }

    fn id(n: u64) -> egui::Id {
        egui::Id::unique(n)
    }

    fn press(n: u64) -> FieldEvent {
        FieldEvent::Press {
            field: id(n),
            popup_open: false,
        }
    }

    // difference: panel-inspector/undo-finds-field-probes-not-event
    #[test]
    fn one_step_per_field() {
        let mut target = rundown();
        let mut undo = InspectorUndo::new();
        undo.field_event(press(1), &mut target);
        target.text = "v2".into();
        undo.field_event(
            FieldEvent::Key {
                field: id(1),
                key: Key::OTHER,
            },
            &mut target,
        );
        assert!(
            target.steps.is_empty(),
            "more work on the same field is the same step"
        );
        undo.field_event(press(2), &mut target);
        assert_eq!(
            target.steps,
            vec![(1, "Edit Lower third".to_string(), "v1".to_string())]
        );
        assert!(undo.is_pending(), "work on the second field has started");
    }

    #[test]
    fn keys_that_cannot_edit_start_nothing() {
        let mut target = rundown();
        let mut undo = InspectorUndo::new();
        for key in [
            Key::function(1),
            Key::function(12),
            Key(key::ESCAPE),
            Key(key::TAB),
            Key(key::BACKTAB),
        ] {
            undo.field_event(FieldEvent::Key { field: id(1), key }, &mut target);
        }
        assert!(!undo.is_pending());
    }

    // difference: panel-inspector/undo-finds-field-probes-not-event
    #[test]
    fn presses_in_an_open_popup_belong_to_the_field_that_opened_it() {
        let mut target = rundown();
        let mut undo = InspectorUndo::new();
        undo.field_event(press(1), &mut target);
        undo.field_event(
            FieldEvent::Press {
                field: id(9),
                popup_open: true,
            },
            &mut target,
        );
        assert_eq!(undo.field(), Some(id(1)));
        assert!(target.steps.is_empty());
    }

    // difference: panel-inspector/rundown-keeps-undo-capture-not-watcher
    #[test]
    fn undo_records_the_gesture_first() {
        let mut target = rundown();
        let mut undo = InspectorUndo::new();
        undo.field_event(press(1), &mut target);
        undo.undo_or_redo_shortcut(&mut target);
        assert_eq!(target.steps.len(), 1);
        assert!(!undo.is_pending());
        undo.commit(&mut target);
        assert_eq!(target.steps.len(), 1, "nothing pending, nothing recorded");
    }

    #[test]
    fn a_restore_of_the_same_rundown_drops_the_gesture() {
        let mut target = rundown();
        let mut undo = InspectorUndo::new();
        undo.field_event(press(1), &mut target);
        undo.discard(2);
        assert!(undo.is_pending(), "another rundown's restore leaves it");
        undo.discard(1);
        assert!(!undo.is_pending());
        undo.commit(&mut target);
        assert!(target.steps.is_empty());
    }

    #[test]
    fn nothing_starts_without_a_rundown_or_while_restoring() {
        let mut target = Rundown::default();
        let mut undo = InspectorUndo::new();
        undo.field_event(press(1), &mut target);
        assert!(!undo.is_pending());

        let mut target = rundown();
        target.restoring = true;
        undo.field_event(press(1), &mut target);
        assert!(!undo.is_pending());
    }

    #[test]
    fn the_description_falls_back_to_name_then_to_edit() {
        let mut target = rundown();
        target.label = Some((String::new(), "CLIP".into()));
        let mut undo = InspectorUndo::new();
        undo.field_event(press(1), &mut target);
        undo.commit(&mut target);
        target.label = Some((String::new(), String::new()));
        undo.field_event(press(1), &mut target);
        undo.commit(&mut target);
        target.label = None;
        undo.field_event(press(1), &mut target);
        undo.commit(&mut target);
        let descriptions: Vec<&str> = target.steps.iter().map(|s| s.1.as_str()).collect();
        assert_eq!(descriptions, ["Edit CLIP", "Edit", "Edit"]);
    }
}
