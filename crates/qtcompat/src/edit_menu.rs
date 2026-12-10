//! The standard context menu of Qt's text fields:
//! `QLineEdit::createStandardContextMenu` and
//! `QWidgetTextControl::createStandardContextMenu` (Qt 6.4), with Qt's
//! labels, shortcut texts and enabling rules, and what each entry does.
//!
//! The two differ: a line edit greys out Select All once everything is
//! selected, a text edit only when it is empty; a read-only line edit shows
//! Copy and Select All alone; a password field never offers Cut or Copy.

use crate::key_bindings::{shown, Scheme, StandardKey};
use crate::line_control::{EchoMode, LineControl};
use crate::text_control::TextControl;

/// An entry's action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditAction {
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Cut.
    Cut,
    /// Copy.
    Copy,
    /// Paste.
    Paste,
    /// Delete the selection.
    Delete,
    /// Select All.
    SelectAll,
}

impl EditAction {
    /// Qt's label, with the `&` mnemonic.
    pub fn label(self) -> &'static str {
        match self {
            EditAction::Undo => "&Undo",
            EditAction::Redo => "&Redo",
            EditAction::Cut => "Cu&t",
            EditAction::Copy => "&Copy",
            EditAction::Paste => "&Paste",
            EditAction::Delete => "Delete",
            EditAction::SelectAll => "Select All",
        }
    }

    fn standard(self) -> Option<StandardKey> {
        match self {
            EditAction::Undo => Some(StandardKey::Undo),
            EditAction::Redo => Some(StandardKey::Redo),
            EditAction::Cut => Some(StandardKey::Cut),
            EditAction::Copy => Some(StandardKey::Copy),
            EditAction::Paste => Some(StandardKey::Paste),
            EditAction::Delete => None,
            EditAction::SelectAll => Some(StandardKey::SelectAll),
        }
    }
}

/// One line of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItem {
    /// An action.
    Action {
        /// What it does.
        action: EditAction,
        /// The shortcut Qt shows after the label (`ACCEL_KEY`).
        shortcut: Option<String>,
        /// Whether it can be chosen.
        enabled: bool,
    },
    /// A separator line.
    Separator,
}

impl MenuItem {
    fn action(action: EditAction, scheme: Scheme, enabled: bool) -> Self {
        MenuItem::Action {
            action,
            shortcut: action.standard().and_then(|k| shown(scheme, k)),
            enabled,
        }
    }

    /// The oracle's way of printing it: `&Undo / Ctrl+Z (off)` or `|`.
    pub fn describe(&self) -> String {
        match self {
            MenuItem::Separator => "|".to_string(),
            MenuItem::Action {
                action,
                shortcut,
                enabled,
            } => {
                let mut s = action.label().to_string();
                if let Some(k) = shortcut {
                    s.push_str(" / ");
                    s.push_str(k);
                }
                if !enabled {
                    s.push_str(" (off)");
                }
                s
            }
        }
    }
}

/// What choosing an entry did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Triggered {
    /// Text to put on the clipboard.
    pub copied: Option<String>,
}

/// `QLineEdit::createStandardContextMenu`.
pub fn line_edit_menu(c: &LineControl, scheme: Scheme, clipboard_has_text: bool) -> Vec<MenuItem> {
    let ro = c.is_read_only();
    let normal = c.echo_mode() == EchoMode::Normal;
    let mut m = Vec::new();
    if !ro {
        m.push(MenuItem::action(
            EditAction::Undo,
            scheme,
            c.is_undo_available(),
        ));
        m.push(MenuItem::action(
            EditAction::Redo,
            scheme,
            c.is_redo_available(),
        ));
        m.push(MenuItem::Separator);
        m.push(MenuItem::action(
            EditAction::Cut,
            scheme,
            c.has_selected_text() && normal,
        ));
    }
    m.push(MenuItem::action(
        EditAction::Copy,
        scheme,
        c.has_selected_text() && normal,
    ));
    if !ro {
        m.push(MenuItem::action(
            EditAction::Paste,
            scheme,
            clipboard_has_text,
        ));
        m.push(MenuItem::action(
            EditAction::Delete,
            scheme,
            !c.chars().is_empty() && c.has_selected_text(),
        ));
    }
    m.push(MenuItem::Separator);
    m.push(MenuItem::action(
        EditAction::SelectAll,
        scheme,
        !c.chars().is_empty() && !c.all_selected(),
    ));
    m
}

/// Runs a line edit menu entry (`clipboard`: the clipboard's text, for Paste).
pub fn line_edit_trigger(
    c: &mut LineControl,
    action: EditAction,
    clipboard: Option<&str>,
) -> Triggered {
    let mut out = Triggered::default();
    match action {
        EditAction::Undo => c.undo(),
        EditAction::Redo => c.redo(),
        EditAction::Cut => out.copied = c.cut(),
        EditAction::Copy => out.copied = c.copy(),
        EditAction::Paste => {
            if !c.is_read_only() {
                c.paste(clipboard.unwrap_or(""));
            }
        }
        EditAction::Delete => c.delete_selected(),
        EditAction::SelectAll => c.select_all(),
    }
    out
}

/// `QWidgetTextControl::createStandardContextMenu` (`None` when the text
/// cannot even be selected with the mouse: Qt shows no menu).
pub fn text_edit_menu(
    c: &TextControl,
    scheme: Scheme,
    clipboard_has_text: bool,
    selectable: bool,
) -> Option<Vec<MenuItem>> {
    let editable = !c.is_read_only();
    if !editable && !selectable {
        return None;
    }
    let sel = c.has_selection();
    let mut m = Vec::new();
    if editable {
        m.push(MenuItem::action(
            EditAction::Undo,
            scheme,
            c.is_undo_available(),
        ));
        m.push(MenuItem::action(
            EditAction::Redo,
            scheme,
            c.is_redo_available(),
        ));
        m.push(MenuItem::Separator);
        m.push(MenuItem::action(EditAction::Cut, scheme, sel));
    }
    m.push(MenuItem::action(EditAction::Copy, scheme, sel));
    if editable {
        m.push(MenuItem::action(
            EditAction::Paste,
            scheme,
            clipboard_has_text,
        ));
        m.push(MenuItem::action(EditAction::Delete, scheme, sel));
    }
    m.push(MenuItem::Separator);
    m.push(MenuItem::action(
        EditAction::SelectAll,
        scheme,
        !c.text().is_empty(),
    ));
    Some(m)
}

/// Runs a text edit menu entry.
pub fn text_edit_trigger(
    c: &mut TextControl,
    action: EditAction,
    clipboard: Option<&str>,
) -> Triggered {
    let mut out = Triggered::default();
    match action {
        EditAction::Undo => c.undo(),
        EditAction::Redo => c.redo(),
        EditAction::Cut => out.copied = c.cut(),
        EditAction::Copy => out.copied = c.copy(),
        EditAction::Paste => c.paste(clipboard.unwrap_or("")),
        EditAction::Delete => c.remove_selected_text(),
        EditAction::SelectAll => c.select_all(),
    }
    out
}
