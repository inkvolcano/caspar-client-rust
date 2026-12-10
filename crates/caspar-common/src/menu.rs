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
    let my_submenu = SubMenu::id_from_widget_id(my_id);
    let (open, menu) = MenuState::from_ui(ui, |state, stack| {
        (state.open_item == Some(my_submenu), stack.unique_id)
    });
    let inactive = ui.style().visuals.widgets.inactive;
    if open {
        ui.style_mut().visuals.widgets.inactive = ui.style().visuals.widgets.open;
    }
    let response = ui.add(button);
    ui.style_mut().visuals.widgets.inactive = inactive;

    let rest = rested_for(ui, &response);
    let rested = rest.map(|(t, _)| t);
    let delay = submenu_popup_delay(ui.ctx());
    let held_back =
        !open && rested.is_some_and(|s| s < delay) && !response.clicked() && !response.has_focus();
    // Every submenu entry of this menu, so an open sibling can tell that
    // the pointer went onto one of us (QMenuPrivate::setCurrentAction
    // leaves it up until our delay is over and we take its place).
    let entries_key = menu.with("qt-submenu-entries");
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| {
        let entries = d.get_temp_mut_or_default::<Vec<SubmenuEntry>>(entries_key);
        // Entries not drawn last pass are gone (another menu, other rows).
        entries.retain(|e| e.pass + 1 >= pass && e.id != response.id);
        entries.push(SubmenuEntry {
            id: response.id,
            rect: response.rect,
            pass,
        });
    });
    let inner = if held_back {
        if rest.is_some_and(|(_, counting)| counting) {
            let left = delay - rested.unwrap_or(0.0);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
        }
        None
    } else {
        // Our delay is over (or we were clicked): we replace the sibling's
        // submenu, which egui would otherwise keep while it is open.
        if !open && rested.is_some() {
            MenuState::from_id(ui.ctx(), menu, |state| {
                if state.open_item.is_some_and(|o| o != my_submenu) {
                    state.open_item = None;
                }
            });
        }
        let inner = sub_menu.show(ui, &response, add_contents);
        if open {
            keep_open_for_sibling_entry(ui, menu, my_submenu, entries_key, response.id);
        }
        inner
    };
    egui::InnerResponse::new(inner.map(|i| i.inner), response)
}

/// A submenu entry of a menu as last drawn.
#[derive(Clone, Copy, Debug)]
struct SubmenuEntry {
    id: egui::Id,
    rect: egui::Rect,
    pass: u64,
}

/// egui closes an open submenu as soon as the pointer is on another entry
/// of its menu. When that entry is another submenu entry, Qt keeps the open
/// one up until the other's delay is over (it then closes this one itself):
/// put it back.
fn keep_open_for_sibling_entry(
    ui: &Ui,
    menu: egui::Id,
    mine: egui::Id,
    entries_key: egui::Id,
    my_entry: egui::Id,
) {
    use egui::containers::menu::MenuState;
    let Some(pos) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    let pad = ui.spacing().item_spacing / 2.0;
    let pass = ui.ctx().cumulative_pass_nr();
    let on_sibling = ui.data(|d| {
        d.get_temp::<Vec<SubmenuEntry>>(entries_key)
            .is_some_and(|entries| {
                entries.iter().any(|e| {
                    e.id != my_entry && e.pass + 1 >= pass && e.rect.expand2(pad).contains(pos)
                })
            })
    });
    if !on_sibling || ui.input(|i| i.pointer.any_click()) {
        return;
    }
    MenuState::from_id(ui.ctx(), menu, |state| {
        if state.open_item.is_none() {
            state.open_item = Some(mine);
        }
    });
}

/// How long the pointer has rested on `response` since it moved onto it
/// (and whether that clock has started), or `None` if it is elsewhere. A pointer that is over the entry but has not
/// moved since it got there (a menu or submenu opened from the keyboard
/// under a resting pointer) has rested for no time at all, however long it
/// stays: QMenu acts on the mouse only once it moves (`hasMouseMoved`,
/// and the delayed popup is started by `mouseMoveEvent` only). A key press
/// (keyboard navigation) stops the clock until the pointer moves again.
fn rested_for(ui: &Ui, response: &Response) -> Option<(f64, bool)> {
    let key = response.id.with("qt-submenu-hover-since");
    let (now, moved, key_pressed) = ui.input(|i| {
        (
            i.time,
            i.pointer.delta() != egui::Vec2::ZERO,
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. })),
        )
    });
    if response.hovered() {
        let since = ui.data_mut(|d| {
            let since = d.get_temp_mut_or_default::<Option<f64>>(key);
            if key_pressed {
                *since = None;
            }
            if since.is_none() && moved {
                *since = Some(now);
            }
            *since
        });
        Some(since.map_or((0.0, false), |since| (now - since, true)))
    } else {
        ui.data_mut(|d| d.remove::<Option<f64>>(key));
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
        /// A second submenu entry below the first, when `Some`: its rect.
        second: Option<egui::Rect>,
        two: bool,
        second_open: bool,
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
            let mut second = None;
            let two = self.two;
            let mut out = self.ctx.run_ui(input, |ui| {
                egui::containers::menu::MenuButton::new("Menu").ui(ui, |ui| {
                    let r = menu_button(ui, "Sub", |ui| {
                        ui.label("inside");
                    });
                    sub_open = r.inner.is_some();
                    entry = Some(r.response.rect);
                    if two {
                        let r = menu_button(ui, "Other", |ui| {
                            ui.label("other inside");
                        });
                        second = Some((r.inner.is_some(), r.response.rect));
                    }
                });
            });
            out.textures_delta.clear();
            if entry.is_some() {
                self.entry = entry;
            }
            if let Some((open, rect)) = second {
                self.second = Some(rect);
                self.second_open = open;
            }
            sub_open
        }
    }

    fn harness() -> Harness {
        harness_with(false)
    }

    fn harness_with(two: bool) -> Harness {
        let ctx = egui::Context::default();
        set_submenu_popup_delay(&ctx, 225);
        let mut h = Harness {
            ctx,
            time: 0.0,
            entry: None,
            second: None,
            two,
            second_open: false,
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

    // Qt: QMenuPrivate::setCurrentAction keeps the open submenu until the
    // next one's delay is over (QMenu::internalDelayedPopup swaps them).
    #[test]
    fn moving_to_another_submenu_entry_keeps_the_open_one_until_the_swap() {
        let mut h = harness_with(true);
        let a = h.entry.expect("open").center();
        h.time += 0.01;
        h.frame(vec![Event::PointerMoved(a), click(a, true)]);
        h.time += 0.01;
        assert!(h.frame(vec![click(a, false)]), "A opens on a click");
        let b = h.second.expect("two entries").center();
        h.time += 0.01;
        let start = h.time;
        h.frame(vec![Event::PointerMoved(b)]);
        let mut swapped = None;
        for _ in 0..60 {
            h.time += 1.0 / 120.0;
            let a_open = h.frame(vec![]);
            if h.second_open {
                swapped = Some(h.time - start);
                break;
            }
            assert!(a_open, "A stays up while B waits ({} s)", h.time - start);
        }
        let swapped = swapped.expect("B opens");
        assert!(
            (0.225..0.225 + 2.0 / 120.0 + 1e-9).contains(&swapped),
            "after {swapped} s"
        );
        h.time += 1.0 / 120.0;
        assert!(!h.frame(vec![]), "B replaced A");
        assert!(h.second_open);
    }

    fn key(key: egui::Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    // Qt: QMenu::mouseMoveEvent starts the delayed popup; a pointer that
    // rests (after keyboard navigation, or under a menu that opened beneath
    // it) does nothing until it moves (hasMouseMoved).
    #[test]
    fn a_resting_pointer_opens_nothing_until_it_moves() {
        let mut h = harness_with(true);
        let b = h.second.expect("two entries").center();
        h.time += 0.01;
        h.frame(vec![Event::PointerMoved(b)]);
        // Keyboard navigation before B's delay is over stops its clock.
        h.time += 0.05;
        h.frame(vec![key(egui::Key::ArrowLeft)]);
        for _ in 0..120 {
            h.time += 1.0 / 120.0;
            h.frame(vec![]);
            assert!(!h.second_open, "a still pointer opened B");
        }
        // A move starts it again: B opens after the delay.
        h.time += 1.0 / 120.0;
        let start = h.time;
        h.frame(vec![Event::PointerMoved(b + egui::vec2(1.0, 0.0))]);
        let mut opened = None;
        for _ in 0..60 {
            h.time += 1.0 / 120.0;
            h.frame(vec![]);
            if h.second_open {
                opened = Some(h.time - start);
                break;
            }
        }
        let opened = opened.expect("B opens after a move");
        assert!(
            (0.225..0.225 + 2.0 / 120.0 + 1e-9).contains(&opened),
            "after {opened} s"
        );
    }
}
