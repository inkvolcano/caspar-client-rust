//! A single-line text field with `QLineEdit::setClearButtonEnabled(true)`:
//! the clear button is drawn inside the field at its right edge, shows only
//! while there is text, and takes no keyboard focus (Tab skips it, as Qt's
//! `QLineEditIconButton` is `Qt::NoFocus`). The field is the shared
//! [`crate::text_field::TextField`], so it edits as `QLineEdit` does.

use egui::{Response, Ui};

use crate::text_field::TextField;

pub use crate::text_field::CLEAR_BUTTON_WIDTH;

/// What [`line_edit_with_clear`] reports.
pub struct LineEditResponse {
    /// The text field's response.
    pub response: Response,
    /// True when the clear button emptied the text this frame. Qt's button
    /// calls `clear()`, which emits `textChanged` (and `textEdited`), so
    /// callers usually treat this like `response.changed()`.
    pub cleared: bool,
    /// Return or Enter was pressed (`returnPressed`); the field keeps the
    /// focus, as a `QLineEdit` does.
    pub return_pressed: bool,
}

impl LineEditResponse {
    /// The text changed by typing or by the clear button.
    pub fn changed(&self) -> bool {
        self.response.changed() || self.cleared
    }
}

/// Adds a single-line field over `text`, set up by `configure` (hint text,
/// id, width), with a clear button inside its right edge. A click on the
/// button empties `text` and keeps the field's focus as it was.
pub fn line_edit_with_clear<'t>(
    ui: &mut Ui,
    text: &'t mut String,
    configure: impl FnOnce(TextField<'t>) -> TextField<'t>,
) -> LineEditResponse {
    let out = configure(TextField::singleline(text).clear_button(true)).show(ui);
    LineEditResponse {
        cleared: out.cleared,
        return_pressed: out.return_pressed,
        response: out.response,
    }
}
