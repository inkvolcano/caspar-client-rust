//! Menu entries drawn as `QMenu` draws `QAction`s, for the context menus.
//!
//! A checkable action (`setCheckable(true)`) shows a check mark in a column
//! at the left while it is checked and nothing there while it is not; the
//! text stays in the same place either way. egui's `radio`, `checkbox` and
//! `selectable_label` each look different, so every context menu uses
//! [`check_entry`] for checkable actions instead.

use egui::{Response, Stroke, Ui, Vec2};

/// Width of the check column.
pub const CHECK_COLUMN: f32 = 16.0;

/// A checkable menu action: a check mark when `checked`, then `text`.
/// Returns the click response; the caller toggles or sets what it stands for
/// and closes the menu.
pub fn check_entry(ui: &mut Ui, enabled: bool, checked: bool, text: &str) -> Response {
    let button = egui::Button::new(text)
        .frame(false)
        .min_size(Vec2::new(ui.available_width(), 0.0));
    let padding = ui.spacing().button_padding;
    // Room for the check column on the left of the text.
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding.x = padding.x + CHECK_COLUMN;
            ui.add_enabled(enabled, button.selected(false))
        })
        .inner;
    if checked {
        let rect = response.rect;
        let c = egui::pos2(
            rect.left() + padding.x + CHECK_COLUMN / 2.0 - 1.0,
            rect.center().y,
        );
        let colour = if enabled {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        ui.painter().line(
            vec![
                c + Vec2::new(-4.0, 0.0),
                c + Vec2::new(-1.0, 3.5),
                c + Vec2::new(5.0, -4.0),
            ],
            Stroke::new(1.6, colour),
        );
    }
    response
}

/// A plain menu action whose text lines up with [`check_entry`]s in the same
/// menu (Qt keeps the check column for every action of a menu that has a
/// checkable one).
pub fn entry_in_checked_menu(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    check_entry(ui, enabled, false, text)
}
