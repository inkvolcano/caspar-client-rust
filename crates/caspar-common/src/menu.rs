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

/// A context menu opened by the Menu key, as Qt opens one: a keyboard
/// `QContextMenuEvent` on the focused widget shows the menu a right click
/// would, beside the widget's `response` (the current row of a tree), with
/// no entry highlighted; Down then highlights the first one. Draw the same
/// entries as the right-click menu (`response.context_menu`). `open`: the
/// Menu key was pressed this frame on this row. `focused` is the widget
/// that has the keyboard (a tree whose rows are not Tab stops); it lets go,
/// because egui's menus take the arrows only while nothing outside them has
/// the focus. Found by the keyboard-only show (work item 358).
pub fn key_context_menu<R>(
    ui: &Ui,
    response: &Response,
    open: bool,
    focused: egui::Id,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let id = response.id.with("key-context-menu");
    let back = id.with("return-focus");
    if open {
        ui.ctx().memory_mut(|m| {
            m.surrender_focus(focused);
            m.data.insert_temp(back, Some(focused));
        });
        egui::Popup::open_id(ui.ctx(), id);
    }
    let shown = egui::Popup::menu(response)
        .id(id)
        .open_memory(None)
        .align(egui::RectAlign::BOTTOM_START)
        .show(add_contents);
    // The menu closed (Esc, an entry chosen, a click away): the widget that
    // had the keyboard gets it back, as QApplication::closePopup does.
    if shown.is_none() && !egui::Popup::is_id_open(ui.ctx(), id) {
        ui.ctx().memory_mut(|m| {
            if let Some(Some(widget)) = m.data.remove_temp::<Option<egui::Id>>(back) {
                m.request_focus(widget);
            }
        });
    }
    shown
}
