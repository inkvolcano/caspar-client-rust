//! A dialog in its own system window, as every Qt dialog of the C++ client
//! is: the operating system's title bar and frame, its own entry in the
//! window list, movable off the main window, and the dialog's background
//! from the stylesheet with nothing of egui's window chrome around it.
//!
//! [`OsWindow`] shows the dialog as an immediate egui viewport. Where egui
//! cannot open a second native window (`Context::embed_viewports`, as in
//! `egui_kittest` tests or a backend without viewports) it draws the same
//! dialog as an `egui::Window` with the id an `egui::Window` of that title
//! has always had, so tests that look windows up by id keep working.
//!
//! What Qt does and this follows:
//! - a new dialog opens centred over the window that opened it
//!   (`QDialog::adjustPosition`), at its `.ui` size; a fixed-size dialog
//!   (`setFixedSize`, `QLayout::SetFixedSize`) cannot be resized;
//! - the title bar's close button is the dialog's reject: the caller sees
//!   [`OsWindowResponse::close_requested`] and decides; a dialog that must
//!   not close that way (a download running) keeps its window by not
//!   closing (the request is cancelled for it);
//! - a modal dialog (`exec()`) blocks the window behind it: clicks there do
//!   nothing but bring the dialog to the front, and that window's shortcuts
//!   stand aside ([`crate::dialog::exec_open`]).
//!
//! The operating system side (the dialog's owner window, the opener really
//! disabled while a modal dialog is up) is done by the window that hosts
//! the dialogs: [`set_owner_hook`] names each dialog's owner before its
//! window is created, and [`ModalWindows`] says, once a pass, which windows
//! to mark as dialogs and which to block (`caspar_ui::native_dialogs`,
//! `caspar_screens::modal`).

use std::collections::BTreeSet;
use std::sync::OnceLock;

use egui::{Context, Id, Pos2, Rect, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportId};

/// The size Qt gives a `QInputDialog` with one short field (label, field,
/// OK and Cancel), in points.
pub const INPUT_DIALOG_SIZE: Vec2 = Vec2::new(260.0, 110.0);

/// The margin Qt's style gives a top-level window's layout
/// (`PM_DefaultTopLevelMargin`, 11 px), which the client's dialogs keep.
pub const TOP_LEVEL_MARGIN: i8 = 11;

/// The widest a [`OsWindow::fit_content`] window lays its contents out.
pub const FIT_MAX_WIDTH: f32 = 1000.0;

/// The main window's frame from which dialog windows are made (see
/// [`OsWindow::show`]).
pub const FIRST_WINDOW_FRAME: u64 = 3;

/// One dialog window; build it every pass the dialog is open.
#[must_use = "call show()"]
pub struct OsWindow {
    title: String,
    id: Option<Id>,
    size: Option<Vec2>,
    min_size: Option<Vec2>,
    resizable: bool,
    modal: bool,
    keep_on_close: bool,
    at: Option<Pos2>,
    margin: i8,
    fit: bool,
}

/// What [`OsWindow::show`] gives back.
pub struct OsWindowResponse<R> {
    /// What the dialog's contents returned.
    pub inner: R,
    /// The title bar's close button (or Alt+F4, or the window list's close)
    /// was pressed this pass: Qt's `reject()` / `closeEvent`.
    pub close_requested: bool,
    /// The dialog is in a system window of its own (false when embedded).
    pub native: bool,
}

impl OsWindow {
    /// A dialog with this window title. The title also identifies the
    /// window, as `egui::Window::new(title)` does; use [`Self::id`] when two
    /// can be open with the same title.
    pub fn new(title: impl Into<String>) -> Self {
        OsWindow {
            title: title.into(),
            id: None,
            size: None,
            min_size: None,
            resizable: true,
            modal: false,
            keep_on_close: false,
            at: None,
            margin: TOP_LEVEL_MARGIN,
            fit: false,
        }
    }

    /// Identifies the window by `id` instead of its title.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// The size the dialog opens at (its `.ui` geometry or `resize()`), in
    /// points.
    pub fn default_size(mut self, size: impl Into<Vec2>) -> Self {
        self.size = Some(size.into());
        self
    }

    /// The smallest size the window can be made.
    pub fn min_size(mut self, size: impl Into<Vec2>) -> Self {
        self.min_size = Some(size.into());
        self
    }

    /// Whether the frame can be dragged to another size (`false` for a
    /// `setFixedSize` dialog or a message box).
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// The original `exec()`s it: the window behind is blocked while it is
    /// open.
    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    /// The title bar's close button does not close the window by itself: the
    /// caller still sees `close_requested`, but the window stays unless the
    /// caller stops showing it (a running download, `closeEvent` ignored).
    pub fn keep_on_close(mut self, keep: bool) -> Self {
        self.keep_on_close = keep;
        self
    }

    /// Opens with its top-left corner at `at` in the opening window's
    /// content (points), instead of centred: a dialog placed beside what it
    /// edits (`DialogPosition`).
    pub fn at(mut self, at: Option<Pos2>) -> Self {
        self.at = at;
        self
    }

    /// The margin around the contents (default [`TOP_LEVEL_MARGIN`]); 0 for a
    /// dialog that draws its own frame.
    pub fn margin(mut self, margin: i8) -> Self {
        self.margin = margin;
        self
    }

    /// The window takes the size of what it shows, as a Qt dialog with a
    /// `SetFixedSize`/size-hint layout does (`QMessageBox`, `QInputDialog`):
    /// [`Self::default_size`] is only the first guess.
    pub fn fit_content(mut self, fit: bool) -> Self {
        self.fit = fit;
        self
    }

    fn egui_id(&self) -> Id {
        // `egui::Window::new(title)`'s own id.
        self.id
            .unwrap_or_else(|| Id::unique(Some(self.title.as_str())))
    }

    /// The viewport id of the dialog's system window.
    pub fn viewport_id(&self) -> ViewportId {
        viewport_id(self.egui_id())
    }

    /// Shows the dialog this pass and draws its contents with `add_contents`.
    pub fn show<R>(
        self,
        ctx: &Context,
        mut add_contents: impl FnMut(&mut Ui) -> R,
    ) -> OsWindowResponse<R> {
        let id = self.egui_id();
        if self.modal {
            crate::dialog::mark_exec(ctx);
        }
        if ctx.embed_viewports() {
            return self.show_embedded(ctx, id, add_contents);
        }
        if ctx.cumulative_frame_nr_for(ViewportId::ROOT) < FIRST_WINDOW_FRAME {
            // eframe shows the main window after its first frame; a window
            // made before that stays black for good (X11 at least). Wait,
            // with the contents run unseen so the caller's state moves on.
            ctx.request_repaint();
            let inner = egui::Area::new(id.with("os-window-waiting"))
                .fixed_pos(Pos2::ZERO)
                .show(ctx, |ui| {
                    ui.set_invisible();
                    add_contents(ui)
                })
                .inner;
            return OsWindowResponse {
                inner,
                close_requested: false,
                native: false,
            };
        }
        let viewport = viewport_id(id);
        register_shown(ctx, viewport, self.modal);
        let fitted_key = id.with("os-window-fitted");
        let fitted = if self.fit {
            ctx.data(|d| d.get_temp::<Vec2>(fitted_key))
        } else {
            None
        };
        let size = fitted.or(self.size).unwrap_or(Vec2::new(400.0, 300.0));
        // Centred over the window that opened it, once: after that the
        // operator may move it, and the builder must stay the same for egui
        // not to move it back.
        let position_key = id.with("os-window-position");
        let position = match ctx.data(|d| d.get_temp::<Pos2>(position_key)) {
            Some(position) => position,
            None => {
                let position = match (self.at, ctx.input(|i| i.viewport().inner_rect)) {
                    (Some(at), Some(inner)) => inner.min + at.to_vec2(),
                    _ => centred(ctx.input(|i| i.viewport().outer_rect), size),
                };
                ctx.data_mut(|d| d.insert_temp(position_key, position));
                position
            }
        };
        let mut builder = ViewportBuilder::default()
            .with_title(self.title.clone())
            .with_inner_size(size)
            .with_position(position)
            .with_resizable(self.resizable)
            .with_minimize_button(false)
            .with_maximize_button(self.resizable);
        if let Some(min) = self.min_size {
            builder = builder.with_min_inner_size(min);
        } else if !self.resizable && !self.fit {
            builder = builder.with_min_inner_size(size).with_max_inner_size(size);
        }
        let keep_on_close = self.keep_on_close;
        let margin = self.margin;
        let fit = self.fit;
        let modal = self.modal;
        // A fitted window with a minimum width (`setMinimumWidth`) lays out
        // at that width and takes the height it needs.
        let fit_width = self
            .min_size
            .map_or(FIT_MAX_WIDTH, |min| min.x - 2.0 * f32::from(margin));
        // One pass a frame in the dialog's window: a second (discarded) pass
        // runs without the frame's input, so a click seen in the first would
        // be overwritten by the second before the caller sees it.
        let passes = ctx.options(|o| o.max_passes);
        ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
        // A panic in the contents is caught inside the dialog's own pass and
        // raised again once egui has finished that pass: unwinding through
        // egui's immediate-viewport pass would leave the dialog's root Ui
        // borrowed, and every later pass of the client would panic in egui,
        // outside the window's panic guard.
        let shown = ctx.show_viewport_immediate(viewport, builder, |ui, class| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let close = ui.input(|i| i.viewport().close_requested());
                if close && keep_on_close {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                let native = class != ViewportClass::EmbeddedWindow;
                let inner = egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(ui.visuals().window_fill)
                            .inner_margin(egui::Margin::same(margin)),
                    )
                    .show(ui, |ui| {
                        if !fit {
                            let inner = add_contents(ui);
                            return (inner, ui.min_rect().size());
                        }
                        // Lay out at the contents' own size, not the
                        // window's, so the window can grow or shrink to it.
                        let room = Rect::from_min_size(
                            ui.min_rect().min,
                            Vec2::new(fit_width, f32::INFINITY),
                        );
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(room)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        let inner = add_contents(&mut child);
                        (inner, child.min_rect().size())
                    })
                    .inner;
                let (inner, used) = inner;
                if native && !modal {
                    forward_keys(ui.ctx());
                }
                if fit {
                    let want = (used + Vec2::splat(2.0 * f32::from(margin))).round();
                    if (want - size).abs().max_elem() >= 1.0 {
                        // Centred again at the size it settles at.
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(fitted_key, want);
                            d.remove::<Pos2>(position_key);
                        });
                        ui.ctx().request_repaint();
                    }
                }
                (inner, close, native)
            }))
        });
        ctx.options_mut(|o| o.max_passes = passes);
        let (inner, close_requested, native) = match shown {
            Ok(shown) => shown,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        if self.modal && native {
            block_parent(ctx, id, viewport);
        }
        if close_requested && !keep_on_close {
            forget(ctx, id);
        }
        OsWindowResponse {
            inner,
            close_requested,
            native,
        }
    }

    fn show_embedded<R>(
        self,
        ctx: &Context,
        id: Id,
        mut add_contents: impl FnMut(&mut Ui) -> R,
    ) -> OsWindowResponse<R> {
        if self.fit && self.modal {
            // A message box or input box: a modal over the window, its title
            // in bold at the top, no close button (the box answers Esc).
            let title = self.title;
            let inner = egui::Modal::new(id)
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new(title).strong());
                    ui.add_space(6.0);
                    add_contents(ui)
                })
                .inner;
            return OsWindowResponse {
                inner,
                close_requested: false,
                native: false,
            };
        }
        let mut open = true;
        let mut window = egui::Window::new(self.title.as_str())
            .id(id)
            .collapsible(false)
            .resizable(self.resizable)
            .open(&mut open);
        if let Some(size) = self.size {
            window = window.default_size(size);
        }
        if let Some(min) = self.min_size {
            window = window.min_size(min);
        }
        if let Some(at) = self.at {
            window = window.current_pos(at);
        }
        let inner = window.show(ctx, add_contents).and_then(|r| r.inner);
        OsWindowResponse {
            inner: inner.expect("an open window draws its contents"),
            close_requested: !open,
            native: false,
        }
    }
}

/// The viewport id of the dialog window identified by `id`.
pub fn viewport_id(id: Id) -> ViewportId {
    ViewportId::from_hash_of(("caspar-os-window", id))
}

/// Forgets where a dialog was, so it opens centred again next time (Qt
/// creates a new dialog each time). Called when the dialog closes.
pub fn forget(ctx: &Context, id: Id) {
    ctx.data_mut(|d| {
        d.remove::<Pos2>(id.with("os-window-position"));
        d.remove::<Vec2>(id.with("os-window-fitted"));
    });
}

/// Where a window of `size` sits centred over `parent` (the outer rect of
/// the window that opens it); the top-left of the screen when that is not
/// known.
pub fn centred(parent: Option<Rect>, size: Vec2) -> Pos2 {
    match parent {
        Some(parent) => {
            let at = parent.center() - size / 2.0;
            Pos2::new(
                at.x.max(parent.min.x).round(),
                at.y.max(parent.min.y).round(),
            )
        }
        None => Pos2::new(100.0, 100.0),
    }
}

/// While a modal dialog is open, the window behind it takes no clicks: a
/// click there raises the dialog, as Qt's application-modal block does.
fn block_parent(ctx: &Context, id: Id, viewport: ViewportId) {
    let screen = ctx.content_rect();
    let clicked = egui::Area::new(id.with("os-window-block"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, response) =
                ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            response.clicked() || response.drag_started()
        })
        .inner;
    if clicked {
        ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
    }
}

/// A dialog shown in a system window of its own this pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownDialog {
    /// The dialog's viewport.
    pub dialog: ViewportId,
    /// The viewport it was shown from: the window that owns it, as a Qt
    /// dialog's parent.
    pub owner: ViewportId,
    /// Opened with `exec()`: every other window of the client is blocked.
    pub modal: bool,
}

#[derive(Clone, Default)]
struct ShownThisPass {
    pass: u64,
    dialogs: Vec<ShownDialog>,
}

static OWNER_HOOK: OnceLock<fn(ViewportId, ViewportId)> = OnceLock::new();

/// Called with (dialog, owner) each pass a dialog is shown, before egui
/// creates its window, so the host can name the owner at creation (eframe's
/// `viewport_owner::set_owner`). Set once at start-up; later calls are
/// ignored.
pub fn set_owner_hook(hook: fn(ViewportId, ViewportId)) {
    let _ = OWNER_HOOK.set(hook);
}

fn shown_key() -> Id {
    Id::unique(Some("caspar-os-window-shown"))
}

/// The main window's pass: a dialog shown from inside another dialog runs
/// in that dialog's viewport, whose own pass counter differs, but all of
/// them happen within one pass of the main window.
fn root_pass(ctx: &Context) -> u64 {
    ctx.cumulative_pass_nr_for(ViewportId::ROOT)
}

fn register_shown(ctx: &Context, dialog: ViewportId, modal: bool) {
    let owner = ctx.viewport_id();
    if let Some(hook) = OWNER_HOOK.get() {
        hook(dialog, owner);
    }
    let pass = root_pass(ctx);
    ctx.data_mut(|d| {
        let shown = d.get_temp_mut_or_default::<ShownThisPass>(shown_key());
        if shown.pass != pass {
            shown.pass = pass;
            shown.dialogs.clear();
        }
        if !shown.dialogs.iter().any(|s| s.dialog == dialog) {
            shown.dialogs.push(ShownDialog {
                dialog,
                owner,
                modal,
            });
        }
    });
}

/// The dialogs shown in system windows of their own in the current pass.
pub fn shown_this_pass(ctx: &Context) -> Vec<ShownDialog> {
    let pass = root_pass(ctx);
    ctx.data(|d| d.get_temp::<ShownThisPass>(shown_key()))
        .filter(|shown| shown.pass == pass)
        .map(|shown| shown.dialogs)
        .unwrap_or_default()
}

/// What the operating system must be told after a pass, from
/// [`ModalWindows::update`]. Apply `enable` before `disable`, and all of it
/// before the pass ends (a window must be enabled again before the dialog
/// that blocked it closes, or Windows activates another application).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModalChanges {
    /// Dialogs whose window now exists: mark them as dialogs of their owner.
    pub mark: Vec<ShownDialog>,
    /// Windows to take input again.
    pub enable: Vec<ViewportId>,
    /// Windows to block.
    pub disable: Vec<ViewportId>,
    /// Dialogs that closed: forget their owner.
    pub closed: Vec<ViewportId>,
}

/// Qt's application modality over the client's system windows: while a
/// modal dialog is open, every other window is blocked except dialogs opened
/// after it (a message box from Settings, say). Keeps the dialogs in the
/// order they opened.
#[derive(Debug, Default)]
pub struct ModalWindows {
    open: Vec<ShownDialog>,
    marked: BTreeSet<ViewportId>,
    disabled: BTreeSet<ViewportId>,
}

impl ModalWindows {
    /// Takes the dialogs shown this pass and the viewports that have a
    /// system window now (the root included), and says what changed.
    pub fn update(&mut self, shown: &[ShownDialog], windows: &[ViewportId]) -> ModalChanges {
        let mut changes = ModalChanges::default();
        self.open.retain(|open| {
            let still = shown.iter().any(|s| s.dialog == open.dialog);
            if !still {
                changes.closed.push(open.dialog);
            }
            still
        });
        for closed in &changes.closed {
            self.marked.remove(closed);
        }
        for s in shown {
            match self.open.iter_mut().find(|o| o.dialog == s.dialog) {
                Some(open) => open.modal = s.modal,
                None => self.open.push(*s),
            }
        }
        for open in &self.open {
            if windows.contains(&open.dialog) && self.marked.insert(open.dialog) {
                changes.mark.push(*open);
            }
        }
        let blocked: BTreeSet<ViewportId> = match self.open.iter().rposition(|o| o.modal) {
            Some(top) => {
                let above: BTreeSet<ViewportId> =
                    self.open[top..].iter().map(|o| o.dialog).collect();
                windows
                    .iter()
                    .copied()
                    // A dialog that closed this pass keeps its window until
                    // the pass ends: leave it alone.
                    .filter(|w| !above.contains(w) && !changes.closed.contains(w))
                    .collect()
            }
            None => BTreeSet::new(),
        };
        changes.enable = self.disabled.difference(&blocked).copied().collect();
        changes.disable = blocked.difference(&self.disabled).copied().collect();
        self.disabled = blocked;
        changes
    }

    /// Windows blocked now.
    pub fn blocked(&self) -> impl Iterator<Item = ViewportId> + '_ {
        self.disabled.iter().copied()
    }
}

/// Where a modeless window leaves the keys it did not use for the main
/// window.
fn forwarded_key() -> Id {
    Id::NULL.with("caspar-os-window-forwarded-keys")
}

/// A modeless dialog window (`show()`n in the original, such as the Client
/// Log or the Presenter View) that has the keyboard is the active window:
/// Qt still runs the application's shortcuts (the panic clear) for it.
/// Marks the window active for [`crate::dialog::modeless_active`] and keeps
/// the key presses its contents left for the main window, which takes them
/// with [`take_forwarded_keys`]. Keys a text field may use stay with it:
/// only Esc, F-keys and Ctrl/Alt chords go on then.
fn forward_keys(ctx: &Context) {
    if !ctx.input(|i| i.focused) {
        return;
    }
    crate::dialog::mark_modeless_active(ctx);
    let typing = ctx.text_edit_focused();
    let keys: Vec<egui::Event> = ctx.input(|i| {
        i.events
            .iter()
            .filter(|e| match e {
                egui::Event::Key { key, modifiers, .. } => {
                    !typing
                        || *key == egui::Key::Escape
                        || key
                            .name()
                            .strip_prefix('F')
                            .is_some_and(|n| n.parse::<u8>().is_ok())
                        || modifiers.ctrl
                        || modifiers.command
                        || modifiers.alt
                }
                _ => false,
            })
            .cloned()
            .collect()
    });
    if keys.is_empty() {
        return;
    }
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<egui::Event>>(forwarded_key())
            .extend(keys)
    });
    ctx.request_repaint_of(ViewportId::ROOT);
}

/// The key presses modeless dialog windows left for the main window since
/// the last call: feed them to the application shortcuts.
pub fn take_forwarded_keys(ctx: &Context) -> Vec<egui::Event> {
    ctx.data_mut(|d| d.remove_temp::<Vec<egui::Event>>(forwarded_key()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_opens_centred_over_its_window() {
        let parent = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(1200.0, 800.0));
        assert_eq!(
            centred(Some(parent), Vec2::new(400.0, 200.0)),
            Pos2::new(500.0, 350.0)
        );
        // Bigger than the window: its top-left corner, as Qt keeps the
        // title bar reachable.
        assert_eq!(
            centred(Some(parent), Vec2::new(1400.0, 900.0)),
            Pos2::new(100.0, 50.0)
        );
    }

    #[test]
    fn embedded_it_is_the_window_it_always_was() {
        let ctx = Context::default();
        let mut close = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let r = OsWindow::new("About CasparCG Client").show(ui.ctx(), |ui| {
                ui.label("text");
                7
            });
            assert_eq!(r.inner, 7);
            assert!(!r.native);
            close = Some(r.close_requested);
        });
        out.textures_delta.clear();
        assert_eq!(close, Some(false));
        assert!(ctx
            .memory(|m| m.area_rect(Id::unique(Some("About CasparCG Client"))))
            .is_some());
    }

    fn vp(name: &str) -> ViewportId {
        ViewportId::from_hash_of(name)
    }

    fn dialog(name: &str, owner: ViewportId, modal: bool) -> ShownDialog {
        ShownDialog {
            dialog: vp(name),
            owner,
            modal,
        }
    }

    #[test]
    fn a_modal_dialog_blocks_every_other_window_until_it_closes() {
        let root = ViewportId::ROOT;
        let log = dialog("Log Viewer", root, false);
        let settings = dialog("Settings", root, true);
        let mut m = ModalWindows::default();
        // A non-modal dialog blocks nothing.
        let c = m.update(&[log], &[root, log.dialog]);
        assert_eq!(c.mark, vec![log]);
        assert!(c.disable.is_empty() && c.enable.is_empty());
        // Settings is shown before its window exists (created this pass):
        // marked once the window is there.
        let c = m.update(&[log, settings], &[root, log.dialog]);
        assert!(c.mark.is_empty());
        let mut want = vec![root, log.dialog];
        want.sort();
        assert_eq!(c.disable, want);
        let c = m.update(&[log, settings], &[root, log.dialog, settings.dialog]);
        assert_eq!(c.mark, vec![settings]);
        assert!(c.disable.is_empty());
        // A message box from Settings: Settings is blocked too, the box not.
        let boxed = dialog("Remove server", settings.dialog, true);
        let all = [root, log.dialog, settings.dialog, boxed.dialog];
        let c = m.update(&[log, settings, boxed], &all);
        assert_eq!(c.disable, vec![settings.dialog]);
        assert_eq!(c.mark, vec![boxed]);
        // The box answers: Settings takes input again, and the box is gone.
        let c = m.update(&[log, settings], &all);
        assert_eq!(c.enable, vec![settings.dialog]);
        assert_eq!(c.closed, vec![boxed.dialog]);
        // Settings closes: everything is enabled again in that same pass,
        // before its window goes.
        let c = m.update(&[log], &[root, log.dialog, settings.dialog]);
        assert_eq!(c.enable, want);
        assert_eq!(c.closed, vec![settings.dialog]);
        assert_eq!(m.blocked().count(), 0);
    }

    #[test]
    fn a_dialog_opened_again_is_marked_again() {
        let root = ViewportId::ROOT;
        let about = dialog("About", root, true);
        let mut m = ModalWindows::default();
        assert_eq!(m.update(&[about], &[root, about.dialog]).mark, vec![about]);
        assert_eq!(m.update(&[], &[root]).closed, vec![about.dialog]);
        assert_eq!(m.update(&[about], &[root, about.dialog]).mark, vec![about]);
    }

    #[test]
    fn shown_dialogs_are_listed_per_pass_with_their_owner() {
        // Embedded windows are not system windows: nothing listed.
        let ctx = Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = OsWindow::new("About").modal(true).show(ui.ctx(), |_| {});
        });
        out.textures_delta.clear();
        assert!(shown_this_pass(&ctx).is_empty());
        // The native path records before creating the window.
        let ctx = Context::default();
        let mut listed = vec![];
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            register_shown(ui.ctx(), vp("a"), true);
            register_shown(ui.ctx(), vp("a"), true);
            listed = shown_this_pass(ui.ctx());
        });
        out.textures_delta.clear();
        assert_eq!(listed, vec![dialog("a", ViewportId::ROOT, true)]);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            listed = shown_this_pass(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(listed.is_empty());
    }

    #[test]
    fn a_modal_dialog_makes_the_window_behind_stand_aside() {
        let ctx = Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = OsWindow::new("Auto-Loop Delay")
                .modal(true)
                .show(ui.ctx(), |_| {});
        });
        out.textures_delta.clear();
        assert!(crate::dialog::exec_open(&ctx));
    }
}
