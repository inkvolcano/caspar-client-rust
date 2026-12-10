//! A single-line text field with `QLineEdit::setClearButtonEnabled(true)`:
//! the clear button is drawn inside the field at its right edge, shows only
//! while there is text, and takes no keyboard focus (Tab skips it, as Qt's
//! `QLineEditIconButton` is `Qt::NoFocus`).

use egui::{Response, TextEdit, Ui};

/// Width kept free inside the field for the clear button.
pub const CLEAR_BUTTON_WIDTH: f32 = 18.0;

/// What [`line_edit_with_clear`] reports.
pub struct LineEditResponse {
    /// The text field's response.
    pub response: Response,
    /// True when the clear button emptied the text this frame. Qt's button
    /// calls `clear()`, which emits `textChanged` (and `textEdited`), so
    /// callers usually treat this like `response.changed()`.
    pub cleared: bool,
}

impl LineEditResponse {
    /// The text changed by typing or by the clear button.
    pub fn changed(&self) -> bool {
        self.response.changed() || self.cleared
    }
}

/// Adds a single-line field over `text`, set up by `configure` (hint text,
/// id, width), with a clear button inside its right edge. The right margin is
/// widened to leave room for the button. A click on the button empties
/// `text` and keeps the field's focus as it was.
pub fn line_edit_with_clear(
    ui: &mut Ui,
    text: &mut String,
    configure: impl FnOnce(TextEdit<'_>) -> TextEdit<'_>,
) -> LineEditResponse {
    let margin = ui.spacing().button_padding;
    let empty = text.is_empty();
    let edit = configure(TextEdit::singleline(text)).margin(egui::Margin {
        left: margin.x as i8,
        right: (margin.x + CLEAR_BUTTON_WIDTH) as i8,
        top: margin.y as i8,
        bottom: margin.y as i8,
    });
    let output = edit.show(ui);
    let response = output.response.response;
    let mut cleared = false;
    if !empty {
        let rect = response.rect;
        let button = egui::Rect::from_center_size(
            egui::pos2(
                rect.right() - margin.x - CLEAR_BUTTON_WIDTH / 2.0,
                rect.center().y,
            ),
            egui::vec2(CLEAR_BUTTON_WIDTH, CLEAR_BUTTON_WIDTH.min(rect.height())),
        );
        // CLICK without FOCUSABLE: not in the Tab order.
        let hit = ui.interact(button, response.id.with("clear"), egui::Sense::CLICK);
        let visuals = ui.style().interact(&hit);
        let r = 3.5;
        let c = button.center();
        let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
        ui.painter()
            .line_segment([c + egui::vec2(-r, -r), c + egui::vec2(r, r)], stroke);
        ui.painter()
            .line_segment([c + egui::vec2(-r, r), c + egui::vec2(r, -r)], stroke);
        // Qt's button is Qt::NoFocus: a click leaves the field focused if
        // it was. egui gives a text field's focus up on a click that lands
        // on another widget, so the focus the field had when the button went
        // down is put back.
        let had_focus = hit.id.with("had-focus");
        if hit.is_pointer_button_down_on() && !hit.clicked() {
            let focused = response.has_focus();
            ui.data_mut(|d| d.insert_temp(had_focus, focused));
        }
        if hit.clicked() {
            text.clear();
            cleared = true;
            if ui.data_mut(|d| d.remove_temp::<bool>(had_focus)) == Some(true) {
                response.request_focus();
            }
        }
    }
    LineEditResponse { response, cleared }
}
