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
}

/// Whether `id` is a widget drawn last frame on the main window itself (not
/// in a dialog, a window or a popup).
fn in_main_window(ctx: &egui::Context, id: Id) -> bool {
    ctx.read_response(id)
        .is_some_and(|r| r.layer_id.order == Order::Background)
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
        let focused = ctx.memory(|m| m.focused());
        let focused_main = focused.filter(|id| in_main_window(ctx, *id));
        if dialog {
            // `QDialog::exec` / `show`: the dialog has the keys, not the
            // rundown under it.
            if let Some(id) = focused_main {
                self.main = Some(id);
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            return;
        }
        if let Some(id) = focused_main {
            self.main = Some(id);
            return;
        }
        if menu || focused.is_some_and(|id| ctx.read_response(id).is_some()) {
            // A menu is open, or a window of the client's own (not a
            // dialog: Simple Mode, a detached viewer) has the keys.
            return;
        }
        // Nothing has the keys: a dialog or menu has just gone, or a click
        // landed on nothing that takes the focus. Qt's main window still has
        // its focus widget.
        if let Some(main) = self.main.filter(|id| ctx.read_response(*id).is_some()) {
            ctx.memory_mut(|m| m.request_focus(main));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ctx: &egui::Context, f: impl FnMut(&mut egui::Ui)) {
        let mut out = ctx.run_ui(egui::RawInput::default(), f);
        out.textures_delta.clear();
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

    #[test]
    fn focus_comes_back_after_a_dialog_and_a_menu() {
        let ctx = egui::Context::default();
        let mut keeper = FocusReturn::default();
        let (rundown, field) = draw(&ctx, false);
        ctx.memory_mut(|m| m.request_focus(rundown));
        draw(&ctx, false);
        keeper.frame(&ctx, false, false);
        assert_eq!(keeper.main_focus(), Some(rundown));

        // A dialog opens: the rundown lets go, the dialog's field takes it.
        draw(&ctx, true);
        keeper.frame(&ctx, true, false);
        assert_ne!(ctx.memory(|m| m.focused()), Some(rundown));
        ctx.memory_mut(|m| m.request_focus(field));
        draw(&ctx, true);
        keeper.frame(&ctx, true, false);
        // Closed: its field is gone, the rundown has the keys again.
        draw(&ctx, false);
        draw(&ctx, false);
        keeper.frame(&ctx, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));

        // A menu's click took it; while the menu is open nothing changes,
        // once it is closed the rundown has it again.
        ctx.memory_mut(|m| m.surrender_focus(rundown));
        draw(&ctx, false);
        keeper.frame(&ctx, false, true);
        assert_eq!(ctx.memory(|m| m.focused()), None);
        keeper.frame(&ctx, false, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(rundown));
    }
}
