//! Where the keyboard focus goes after a dialog, a menu or a playout key
//! (item 283), as Qt puts it.
//!
//! Qt keeps each window's focus widget. A dialog or message box takes the
//! focus while it is open; when it closes, the main window is active again
//! and its focus widget gets the focus back: the rundown, or the Inspector
//! field that had it. A menu never takes it (`QMenuBar` and `QMenu` are
//! `NoFocus`), and a shortcut (F2, F3, ...) leaves it where it is. Recorded
//! from Qt itself by `oracle/focus` into `tests/golden/focus.golden`.
//!
//! egui keeps one focused widget for the whole window. Clicking a menu title
//! surrenders it (a click elsewhere does), and a widget that is no longer
//! drawn, such as a closed dialog's field, simply loses it, so after a dialog
//! or a menu nothing had the focus and the arrow keys moved nothing.
//! [`FocusReturn`] remembers the main window's focus while nothing covers it,
//! takes it away while a dialog is open (as Qt's modal dialog does, so the
//! rundown under it does not take the keys) and gives it back when the
//! dialog or menu has gone.

use eframe::egui::{self, Id, Order};

/// Remembers and restores the main window's focus widget.
#[derive(Debug, Default)]
pub struct FocusReturn {
    /// The main window's focus widget: the last widget of the main window's
    /// own layer that had the focus.
    main: Option<Id>,
    /// A dialog or menu was open last frame.
    covered: bool,
    /// Frames left in which to give the focus back after a cover went (the
    /// closed dialog's widget keeps the focus until egui notices it is gone).
    pending: u8,
    /// What had the keys while the dialog or menu was open.
    cover_focus: Option<Id>,
    /// The windows (`Order::Middle` layers) drawn last pass.
    windows: Vec<egui::LayerId>,
}

/// Whether `id` is a widget drawn on the main window itself (not in a
/// dialog, a window or a popup).
fn in_main_window(ctx: &egui::Context, id: Id) -> bool {
    layer_order(ctx, id) == Some(Order::Background)
}

/// The layer order `id` was drawn on, this pass or the last. Not
/// `Context::read_response`: that one also surrenders the focus of a widget
/// the pointer just clicked beside.
fn layer_order(ctx: &egui::Context, id: Id) -> Option<Order> {
    ctx.viewport(|v| {
        v.this_pass
            .widgets
            .get(id)
            .or_else(|| v.prev_pass.widgets.get(id))
            .map(|w| w.layer_id.order)
    })
}

/// Marks the `Order::Middle` area `id` as part of the main window (a tab
/// bar's ≡ corner button), not a window that opens: its first control does
/// not take the keys when it appears.
pub fn not_a_window(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<egui::IdSet>(not_a_window_key())
            .insert(id);
    });
}

fn not_a_window_key() -> Id {
    Id::unique("caspar_ui::focus_return::not_a_window")
}

impl FocusReturn {
    /// The main window's focus widget as last seen.
    pub fn main_focus(&self) -> Option<Id> {
        self.main
    }

    /// Call once a frame, after the frame was drawn. `dialog`: a dialog or
    /// message box is open over the main window. `menu`: a menu or other
    /// popup is open.
    pub fn frame(&mut self, ctx: &egui::Context, dialog: bool, menu: bool) {
        self.focus_new_window(ctx, menu);
        let focused = ctx.memory(|m| m.focused());
        let was_covered = std::mem::replace(&mut self.covered, dialog || menu);
        // A widget of a dialog, a popup or another window of the client's
        // (Find and Replace) has the keys. Only a widget drawn on such a
        // layer counts: a panel's own focus id (the rundown's) need not be
        // a drawn widget.
        if let Some(id) = focused {
            if layer_order(ctx, id).is_some_and(|o| o != Order::Background) {
                self.cover_focus = Some(id);
            }
        }
        if was_covered && !(dialog || menu) {
            self.pending = 3;
        }
        let focused_main = focused.filter(|id| in_main_window(ctx, *id));
        if dialog {
            // `QDialog::exec` / `show`: the dialog has the keys, not the
            // rundown under it.
            if let Some(id) = focused_main {
                if !was_covered {
                    // The frame the dialog came: what the main window had.
                    self.main = Some(id);
                }
                // Later, egui's one Tab chain left the dialog for the
                // window's first widget; Qt's stays in the dialog.
                match self.cover_focus.filter(|c| drawn_this_pass(ctx, *c)) {
                    Some(back) if was_covered => ctx.memory_mut(|m| m.request_focus(back)),
                    _ => ctx.memory_mut(|m| m.surrender_focus(id)),
                }
            }
            return;
        }
        if let Some(id) = focused_main {
            self.main = Some(id);
            self.pending = 0;
            self.cover_focus = None;
            return;
        }
        if menu {
            return;
        }
        // egui reports a closed window's widget as focused until a pass
        // without it ends.
        let away_gone = self.cover_focus.filter(|c| !drawn_this_pass(ctx, *c));
        if focused.is_none() || (focused.is_some() && focused == away_gone) {
            if let Some(away) = self.cover_focus {
                // The keys were in another window. While it is drawn it
                // keeps them (Qt: it stays the active window, Enter in a
                // field drops egui's focus only); once it has closed, Qt's
                // main window is active again with its focus widget.
                if !drawn_this_pass(ctx, away) {
                    self.cover_focus = None;
                    self.pending = 0;
                    if let Some(main) = self.main {
                        ctx.memory_mut(|m| m.request_focus(main));
                    }
                }
                return;
            }
        }
        if self.pending == 0 {
            // Nothing covered the main window lately, so whatever left it
            // without focus was its own doing (Enter in a field, a click on
            // a bare area): there is nothing to give back later.
            if focused.is_none() {
                self.main = None;
            }
            return;
        }
        self.pending -= 1;
        // A dialog or menu has just gone. Until egui drops the closed
        // dialog's widget, that one still seems focused; a window of the
        // client's own that is still drawn (Simple Mode) keeps the keys.
        if focused.is_some() && focused != self.cover_focus {
            self.pending = 0;
            return;
        }
        // Nothing has the keys: Qt's main window still has its focus widget.
        if let Some(main) = self.main {
            ctx.memory_mut(|m| m.request_focus(main));
            self.pending = 0;
            self.cover_focus = None;
        }
    }
}

impl FocusReturn {
    /// A window of the client's that has just opened (Find and Replace,
    /// Rundown Versions, Client Log, ...) is the active window in Qt, with
    /// its first control focused: the keys go to it, not to the rundown
    /// under it (item 387). Its first enabled, focusable widget takes them.
    fn focus_new_window(&mut self, ctx: &egui::Context, menu: bool) {
        let furniture = ctx.data(|d| {
            d.get_temp::<egui::IdSet>(not_a_window_key())
                .unwrap_or_default()
        });
        let (windows, first) = ctx.viewport(|v| {
            let mut windows = Vec::new();
            let mut first = Vec::new();
            for (layer, widgets) in v.this_pass.widgets.layers() {
                if layer.order != Order::Middle || furniture.contains(&layer.id) {
                    continue;
                }
                // A window's first pass sizes it unseen: it opens on the
                // first pass it is seen.
                if !widgets.iter().any(|w| w.visible) {
                    continue;
                }
                windows.push(*layer);
                // Not egui's own window furniture: the area's move handle,
                // the title bar (its click area, collapse and close
                // buttons) and the thin resize strips along the edges.
                let title = widgets
                    .iter()
                    .find(|w| w.id == layer.id.with("__title_click"))
                    .map(|w| w.rect);
                let focusable = widgets.iter().find(|w| {
                    w.enabled
                        && w.visible
                        && w.sense.is_focusable()
                        && w.id != layer.id
                        && !title.is_some_and(|t| t.y_range().contains(w.rect.center().y))
                        && w.rect.width().min(w.rect.height()) >= 6.0
                });
                if let Some(w) = focusable {
                    first.push((*layer, w.id));
                }
            }
            (windows, first)
        });
        if !menu {
            let opened = first
                .iter()
                .rfind(|(layer, _)| !self.windows.contains(layer));
            let focused = ctx.memory(|m| m.focused());
            let in_window = focused
                .and_then(|id| layer_order(ctx, id))
                .is_some_and(|o| o != Order::Background);
            if let (Some((_, id)), false) = (opened, in_window) {
                ctx.memory_mut(|m| m.request_focus(*id));
            }
        }
        self.windows = windows;
    }
}

/// Whether `id` was drawn in the pass that is ending (its window is open).
fn drawn_this_pass(ctx: &egui::Context, id: Id) -> bool {
    ctx.viewport(|v| v.this_pass.widgets.get(id).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ctx: &egui::Context, f: impl FnMut(&mut egui::Ui)) {
        let mut out = ctx.run_ui(egui::RawInput::default(), f);
        out.textures_delta.clear();
    }

    /// One frame: draws the rundown (and the dialog), then lets `keeper`
    /// look, inside the pass as the window does.
    fn step(ctx: &egui::Context, keeper: &mut FocusReturn, drawn: bool, dialog: bool, menu: bool) {
        let rundown = Id::NULL.with("rundown");
        let field = Id::NULL.with("dialog field");
        run(ctx, |ui| {
            let _ = ui.interact(ui.max_rect(), rundown, egui::Sense::click());
            if drawn {
                egui::Window::new("Settings").show(ui.ctx(), |ui| {
                    let _ = ui.interact(ui.max_rect(), field, egui::Sense::click());
                });
            }
            keeper.frame(ui.ctx(), dialog, menu);
        });
    }

    fn draw(ctx: &egui::Context, dialog: bool) -> (Id, Id) {
        let rundown = Id::NULL.with("rundown");
        let field = Id::NULL.with("dialog field");
        run(ctx, |ui| {
            let _ = ui.interact(ui.max_rect(), rundown, egui::Sense::click());
            if dialog {
                egui::Window::new("Settings").show(ui.ctx(), |ui| {
                    let _ = ui.interact(ui.max_rect(), field, egui::Sense::click());
                });
            }
        });
        (rundown, field)
    }

    /// A window of the client's that opens (Find and Replace, Client Log)
    /// takes the keys with its first control, as Qt activates it; when it
    /// closes the rundown has them again (item 387).
    #[test]
    fn a_window_that_opens_takes_the_keys() {
        let ctx = egui::Context::default();
        let mut keeper = FocusReturn::default();
        let (rundown, field) = draw(&ctx, false);
        ctx.memory_mut(|m| m.request_focus(rundown));
        step(&ctx, &mut keeper, false, false, false);
        // Two passes: egui sizes a new window unseen first.
        step(&ctx, &mut keeper, true, false, false);
        step(&ctx, &mut keeper, true, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(field));
        // Still open: it keeps them.
        step(&ctx, &mut keeper, true, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(field));
        draw(&ctx, false);
        step(&ctx, &mut keeper, false, false, false);
        step(&ctx, &mut keeper, false, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));
    }

    /// A tab bar's ≡ corner button is an `Order::Middle` area of the main
    /// window, not a window that opens: at start it must not take the keys
    /// from the rundown (deep review batch 17, Trigger Banks ≡).
    #[test]
    fn a_tab_bar_corner_button_does_not_take_the_keys() {
        let ctx = egui::Context::default();
        let mut keeper = FocusReturn::default();
        let rundown = Id::NULL.with("rundown");
        let corner = Id::NULL.with("corner");
        for _ in 0..3 {
            run(&ctx, |ui| {
                let _ = ui.interact(ui.max_rect(), rundown, egui::Sense::click());
                not_a_window(ui.ctx(), corner);
                egui::Area::new(corner)
                    .order(Order::Middle)
                    .show(ui.ctx(), |ui| {
                        let _ = ui.button("\u{2261}");
                    });
                if ui.ctx().memory(|m| m.focused()).is_none() {
                    ui.ctx().memory_mut(|m| m.request_focus(rundown));
                }
                keeper.frame(ui.ctx(), false, false);
            });
        }
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));
    }

    #[test]
    fn focus_comes_back_after_a_dialog_and_a_menu() {
        let ctx = egui::Context::default();
        let mut keeper = FocusReturn::default();
        let (rundown, field) = draw(&ctx, false);
        ctx.memory_mut(|m| m.request_focus(rundown));
        step(&ctx, &mut keeper, false, false, false);
        assert_eq!(keeper.main_focus(), Some(rundown));

        // A dialog opens: the rundown lets go, the dialog's field takes it.
        step(&ctx, &mut keeper, true, true, false);
        assert_ne!(ctx.memory(|m| m.focused()), Some(rundown));
        ctx.memory_mut(|m| m.request_focus(field));
        step(&ctx, &mut keeper, true, true, false);
        // Closed: its field is gone, the rundown has the keys again.
        draw(&ctx, false);
        step(&ctx, &mut keeper, false, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));

        // A menu's click took it; while the menu is open nothing changes,
        // once it is closed the rundown has it again.
        ctx.memory_mut(|m| m.surrender_focus(rundown));
        step(&ctx, &mut keeper, false, false, true);
        assert_eq!(ctx.memory(|m| m.focused()), None);
        step(&ctx, &mut keeper, false, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));
    }

    /// egui's one Tab chain leaves a dialog for the window's first widget;
    /// the dialog keeps the keys and the main window's widget is not
    /// changed, as Qt keeps Tab in the dialog's own chain.
    #[test]
    fn tab_out_of_a_dialog_stays_in_it() {
        let ctx = egui::Context::default();
        let mut keeper = FocusReturn::default();
        let (rundown, field) = draw(&ctx, false);
        let menu_title = Id::NULL.with("menu title");
        ctx.memory_mut(|m| m.request_focus(rundown));
        step(&ctx, &mut keeper, false, false, false);
        step(&ctx, &mut keeper, true, true, false);
        ctx.memory_mut(|m| m.request_focus(field));
        step(&ctx, &mut keeper, true, true, false);
        // Tab on the last control: egui hands the focus to a main-window
        // widget drawn first.
        run(&ctx, |ui| {
            let _ = ui.interact(ui.max_rect(), menu_title, egui::Sense::click());
            let _ = ui.interact(ui.max_rect(), rundown, egui::Sense::click());
            egui::Window::new("Settings").show(ui.ctx(), |ui| {
                let _ = ui.interact(ui.max_rect(), field, egui::Sense::click());
            });
        });
        ctx.memory_mut(|m| m.request_focus(menu_title));
        run(&ctx, |ui| {
            let _ = ui.interact(ui.max_rect(), menu_title, egui::Sense::click());
            let _ = ui.interact(ui.max_rect(), rundown, egui::Sense::click());
            egui::Window::new("Settings").show(ui.ctx(), |ui| {
                let _ = ui.interact(ui.max_rect(), field, egui::Sense::click());
            });
            assert_eq!(ui.ctx().memory(|m| m.focused()), Some(menu_title));
            keeper.frame(ui.ctx(), true, false);
        });
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(field),
            "back in the dialog"
        );
        assert_eq!(keeper.main_focus(), Some(rundown));
        // Closed: the rundown, not the menu title.
        step(&ctx, &mut keeper, false, false, false);
        step(&ctx, &mut keeper, false, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));
    }

    /// A modeless window (Find and Replace) that had the keys: when it
    /// closes the main window's widget has them again; while it is open,
    /// Enter dropping egui's focus in its field does not move them.
    #[test]
    fn a_closed_modeless_window_gives_the_keys_back() {
        let ctx = egui::Context::default();
        let mut keeper = FocusReturn::default();
        let (rundown, field) = draw(&ctx, false);
        ctx.memory_mut(|m| m.request_focus(rundown));
        step(&ctx, &mut keeper, false, false, false);
        draw(&ctx, true);
        ctx.memory_mut(|m| m.request_focus(field));
        step(&ctx, &mut keeper, true, false, false);
        ctx.memory_mut(|m| m.surrender_focus(field));
        step(&ctx, &mut keeper, true, false, false);
        assert_eq!(
            ctx.memory(|m| m.focused()),
            None,
            "still in the open window"
        );
        step(&ctx, &mut keeper, false, false, false);
        draw(&ctx, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));
    }
}
