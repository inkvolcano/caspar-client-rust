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

/// `ui.menu_button` with Qt's submenu timing: inside a menu, a submenu opens
/// only after the pointer has rested on its entry for the style's
/// `SH_Menu_SubMenuPopupDelay` (225 ms with Fusion on Linux, the system's
/// menu show delay on Windows, 100 ms on macOS), as `QMenu` does. egui opens
/// it on the first hovered frame. A click, Enter or Right opens it at once,
/// as in Qt. Outside a menu this is `ui.menu_button` (a menu opens on click).
///
/// Every menu and context menu uses this (caspar-ui's
/// `tests/qt_menu_timing.rs` fails on a direct `ui.menu_button(` elsewhere).
pub fn menu_button<'a, R>(
    ui: &mut Ui,
    atoms: impl egui::IntoAtoms<'a>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    use egui::containers::menu::{MenuState, SubMenu, SubMenuButton};
    if !egui::containers::menu::is_in_menu(ui) {
        return ui.menu_button(atoms, add_contents);
    }
    let SubMenuButton { button, sub_menu } = SubMenuButton::new(atoms);
    // SubMenuButton::ui, with the popup held back until the delay is up.
    let my_id = ui.next_auto_id();
    let open = MenuState::from_ui(ui, |state, _| {
        state.open_item == Some(SubMenu::id_from_widget_id(my_id))
    });
    let inactive = ui.style().visuals.widgets.inactive;
    if open {
        ui.style_mut().visuals.widgets.inactive = ui.style().visuals.widgets.open;
    }
    let response = ui.add(button);
    ui.style_mut().visuals.widgets.inactive = inactive;

    let rested = rested_for(ui, &response);
    let delay = submenu_popup_delay(ui.ctx());
    let held_back =
        !open && rested.is_some_and(|s| s < delay) && !response.clicked() && !response.has_focus();
    let inner = if held_back {
        let left = delay - rested.unwrap_or(0.0);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
        None
    } else {
        sub_menu.show(ui, &response, add_contents)
    };
    egui::InnerResponse::new(inner.map(|i| i.inner), response)
}

/// How long the pointer has rested on `response` (since it came onto it),
/// or `None` if it is elsewhere.
fn rested_for(ui: &Ui, response: &Response) -> Option<f64> {
    let key = response.id.with("qt-submenu-hover-since");
    let now = ui.input(|i| i.time);
    if response.hovered() {
        let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now));
        Some(now - since)
    } else {
        ui.data_mut(|d| d.remove::<f64>(key));
        None
    }
}

fn delay_id() -> egui::Id {
    egui::Id::unique("caspar_common::menu::submenu_popup_delay")
}

/// Sets the submenu delay for every menu of `ctx`, in milliseconds (the
/// window reads the OS once: [`crate::qt_timing::submenu_popup_delay_ms`]).
pub fn set_submenu_popup_delay(ctx: &egui::Context, ms: u32) {
    ctx.data_mut(|d| d.insert_temp(delay_id(), f64::from(ms) / 1000.0));
}

/// The submenu delay in seconds; this OS's Qt default when none was set.
pub fn submenu_popup_delay(ctx: &egui::Context) -> f64 {
    ctx.data(|d| d.get_temp::<f64>(delay_id()))
        .unwrap_or_else(|| f64::from(crate::qt_timing::submenu_popup_delay_ms(None)) / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput};

    /// A context-menu-like popup with one submenu entry; returns whether the
    /// submenu was open on each frame and the entry's rect.
    struct Harness {
        ctx: egui::Context,
        time: f64,
        entry: Option<egui::Rect>,
    }

    impl Harness {
        fn frame(&mut self, events: Vec<Event>) -> bool {
            let input = RawInput {
                time: Some(self.time),
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..RawInput::default()
            };
            let mut sub_open = false;
            let mut entry = None;
            let mut out = self.ctx.run_ui(input, |ui| {
                egui::containers::menu::MenuButton::new("Menu").ui(ui, |ui| {
                    let r = menu_button(ui, "Sub", |ui| {
                        ui.label("inside");
                    });
                    sub_open = r.inner.is_some();
                    entry = Some(r.response.rect);
                });
            });
            out.textures_delta.clear();
            if entry.is_some() {
                self.entry = entry;
            }
            sub_open
        }
    }

    fn harness() -> Harness {
        let ctx = egui::Context::default();
        set_submenu_popup_delay(&ctx, 225);
        let mut h = Harness {
            ctx,
            time: 0.0,
            entry: None,
        };
        // Open the menu with a click on its button at (10, 10).
        let at = Pos2::new(15.0, 8.0);
        h.frame(vec![Event::PointerMoved(at)]);
        h.time += 0.05;
        h.frame(vec![click(at, true)]);
        h.time += 0.05;
        h.frame(vec![click(at, false)]);
        h.time += 0.05;
        h.frame(vec![]);
        h
    }

    fn click(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    // Qt: Qt's SH_Menu_SubMenuPopupDelay, item 388
    #[test]
    fn a_submenu_opens_after_the_qt_delay_not_on_the_first_hovered_frame() {
        let mut h = harness();
        let entry = h.entry.expect("the menu is open");
        let at = entry.center();
        h.time += 0.05;
        let start = h.time;
        assert!(!h.frame(vec![Event::PointerMoved(at)]));
        let mut opened = None;
        for _ in 0..60 {
            h.time += 1.0 / 120.0;
            if h.frame(vec![]) {
                opened = Some(h.time - start);
                break;
            }
        }
        let opened = opened.expect("the submenu opens");
        assert!(
            (0.225..0.225 + 1.0 / 120.0 + 1e-9).contains(&opened),
            "opened after {opened} s"
        );
    }

    #[test]
    fn a_click_on_the_entry_opens_it_at_once() {
        let mut h = harness();
        let at = h.entry.expect("open").center();
        h.time += 0.01;
        h.frame(vec![Event::PointerMoved(at), click(at, true)]);
        h.time += 0.01;
        assert!(h.frame(vec![click(at, false)]));
    }
}
