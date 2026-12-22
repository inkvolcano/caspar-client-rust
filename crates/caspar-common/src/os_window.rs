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
    fit_width_free: bool,
    grow: bool,
    esc: bool,
    alert: bool,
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
    /// The egui window's response when the dialog is drawn as an egui
    /// window inside the main one (the embedded fallback).
    pub window: Option<egui::Response>,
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
            fit_width_free: false,
            grow: false,
            esc: false,
            alert: false,
        }
    }

    /// Identifies the window by `id` instead of its title.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Opens as the original opens this dialog: its size, smallest size,
    /// fixed or not, modal or not (`crate::dialog_behaviour`, recorded from
    /// the C++ client).
    pub fn behaviour(self, b: &crate::dialog_behaviour::Behaviour) -> Self {
        let window = self.default_size(b.size).resizable(!b.fixed).modal(b.modal);
        if b.fixed {
            window
        } else {
            window.min_size(b.min)
        }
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

    /// Screen readers announce the window as an alert, as Qt's
    /// `QAccessibleMessageBox` (`AlertMessage`) does for a QMessageBox.
    pub fn alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        self
    }

    /// The window takes the size of what it shows, as a Qt dialog with a
    /// `SetFixedSize`/size-hint layout does (`QMessageBox`, `QInputDialog`):
    /// [`Self::default_size`] is only the first guess.
    pub fn fit_content(mut self, fit: bool) -> Self {
        self.fit = fit;
        self
    }

    /// With [`Self::fit_content`]: only the height follows the contents and
    /// stays fixed; the width opens at the contents' width and can be
    /// dragged wider, as a `QInputDialog`'s (`maximumSize` 524287 x its
    /// height), whose field then grows with it.
    pub fn fit_width_free(mut self, free: bool) -> Self {
        self.fit_width_free = free;
        self
    }

    /// The window grows when what it shows needs more room than it has, and
    /// the smallest size grows with it, as a Qt dialog does when its layout's
    /// minimum grows (a widget shown, `textNotes->setVisible(true)`). It does
    /// not shrink back.
    pub fn grow_to_content(mut self, grow: bool) -> Self {
        self.grow = grow;
        self
    }

    /// Esc rejects the dialog, as `QDialog::keyPressEvent` does when no
    /// widget of it takes the key: [`OsWindowResponse::close_requested`] is
    /// set. For a dialog whose own buttons do not answer Esc already
    /// (`crate::dialog::ButtonBox` and `fixed_row` do). Not while a popup
    /// (an open combo box) is up: Esc closes that first.
    pub fn esc_rejects(mut self, esc: bool) -> Self {
        self.esc = esc;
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
                window: None,
            };
        }
        let viewport = viewport_id(id);
        register_shown(ctx, viewport, self.modal);
        if self.modal {
            ctx.data_mut(|d| d.insert_temp(last_modal_key(), viewport));
        }
        // Centred over the window that opened it, once: after that the
        // operator may move it, and the builder must stay the same for egui
        // not to move it back.
        let position_key = id.with("os-window-position");
        let opening = opening_pass(ctx, id);
        if opening {
            // Qt builds a new dialog each time: it opens centred again,
            // at its own size, however it was left last time. Before the
            // fitted size is read, so a box shown again is not placed for
            // the last one's size.
            forget(ctx, id);
        }
        let fitted_key = id.with("os-window-fitted");
        let fitted = if self.fit {
            ctx.data(|d| d.get_temp::<Vec2>(fitted_key))
        } else {
            None
        };
        let size = fitted.or(self.size).unwrap_or(Vec2::new(400.0, 300.0));
        let position = match ctx.data(|d| d.get_temp::<Pos2>(position_key)) {
            Some(position) => position,
            None => {
                let (inner, outer) =
                    ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
                let position = match (self.at, inner) {
                    (Some(at), Some(inner)) => inner.min + at.to_vec2(),
                    _ => match inner {
                        Some(inner) => adjust_position(
                            inner,
                            outer.map_or(Vec2::ZERO, |outer| inner.min - outer.min),
                            size,
                            // Qt: the opener's own screen (`w->screen()`),
                            // which for a dialog opened from a dialog may
                            // not be the main window's.
                            desk_of(ctx, outer.unwrap_or(inner)).or_else(|| desk(ctx)),
                        ),
                        None => centred(outer, size),
                    },
                };
                ctx.data_mut(|d| d.insert_temp(position_key, position));
                position
            }
        };
        let mut builder = ViewportBuilder::default()
            .with_title(self.title.clone())
            .with_inner_size(size)
            .with_position(position)
            .with_resizable(self.resizable || self.fit && self.fit_width_free)
            .with_minimize_button(false)
            .with_maximize_button(self.resizable && !self.fit);
        let width_free = self.fit && self.fit_width_free;
        if width_free {
            // Qt's QWIDGETSIZE_MAX wide, exactly its height high.
            builder = builder
                .with_min_inner_size(size)
                .with_max_inner_size(Vec2::new(16_777_215.0, size.y));
        } else if let Some(min) = self.min_size {
            builder = builder.with_min_inner_size(min);
        } else if !self.resizable && !self.fit {
            builder = builder.with_min_inner_size(size).with_max_inner_size(size);
        }
        let keep_on_close = self.keep_on_close;
        let margin = self.margin;
        let fit = self.fit;
        let grow = self.grow;
        let esc = self.esc;
        let dump_title = crate::geometry_dump::enabled().then(|| self.title.clone());
        let modal = self.modal;
        let alert = self.alert;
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
        // Put back however the window's pass ends, a panic in egui itself
        // included.
        struct Restore<'a>(&'a Context, std::num::NonZeroUsize);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                let passes = self.1;
                self.0.options_mut(|o| o.max_passes = passes);
            }
        }
        let restore = Restore(ctx, passes);
        // A panic in the contents is caught inside the window's pass, so
        // egui ends that pass and puts `max_passes` back before it goes on
        // up (the window's own guard then skips the frame, as it did for an
        // egui window).
        let shown = ctx.show_viewport_immediate(viewport, builder, |ui, class| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let close = ui.input(|i| i.viewport().close_requested());
                // A window a modal dialog blocks takes no close either (Qt
                // drops a blocked window's close event).
                let blocked = input_blocked(ui.ctx());
                let close = close && !blocked;
                if ui.input(|i| i.viewport().close_requested()) && (keep_on_close || blocked) {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                let native = class != ViewportClass::EmbeddedWindow;
                if alert {
                    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                        node.set_role(egui::accesskit::Role::AlertDialog)
                    });
                }
                // A box over this window (opened from its contents) takes
                // its keys.
                drop_blocked_keys(ui.ctx());
                if native && !modal {
                    // Before the contents: the application's shortcuts
                    // see a key first, as Qt's ShortcutOverride does.
                    forward_keys(ui.ctx());
                }
                let inner = egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(ui.visuals().window_fill)
                            .inner_margin(egui::Margin::same(margin)),
                    )
                    .show(ui, |ui| {
                        set_opening(ui.ctx(), opening);
                        if !fit {
                            let inner = add_contents(ui);
                            return (inner, ui.min_rect().size());
                        }
                        // Lay out at the contents' own size, not the
                        // window's, so the window can grow or shrink to it;
                        // once measured, a width-free window lays out at
                        // the width the operator gave it.
                        let width = match fitted {
                            Some(_) if width_free => ui.available_width(),
                            _ => fit_width,
                        };
                        let room =
                            Rect::from_min_size(ui.min_rect().min, Vec2::new(width, f32::INFINITY));
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(room)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        let inner = add_contents(&mut child);
                        (inner, child.min_rect().size())
                    })
                    .inner;
                set_opening(ui.ctx(), false);
                if let Some(title) = &dump_title {
                    crate::geometry_dump::record(ui.ctx(), title);
                }
                let close = close || esc && esc_pressed(ui, None);
                let (inner, used) = inner;
                if grow && !fit {
                    let want = (used + Vec2::splat(2.0 * f32::from(margin))).ceil();
                    let have = ui.input(|i| i.viewport().inner_rect).map(|r| r.size());
                    match have {
                        Some(have) if want.x > have.x + 0.5 || want.y > have.y + 0.5 => {
                            let to = have.max(want);
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::MinInnerSize(to));
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::InnerSize(to));
                        }
                        _ => {}
                    }
                }
                if fit {
                    let mut want = (used + Vec2::splat(2.0 * f32::from(margin))).round();
                    if width_free && fitted.is_some() {
                        // The width is the operator's now: only the height
                        // follows the contents.
                        want.x = size.x;
                    }
                    if (want - size).abs().max_elem() >= 1.0 {
                        // Centred again at the size it settles at while it
                        // opens (Qt's adjustPosition on the first show);
                        // later growth (Show Details..., release notes)
                        // keeps the place the operator gave it.
                        let first = fitted.is_none();
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(fitted_key, want);
                            if first {
                                d.remove::<Pos2>(position_key);
                            }
                        });
                        ui.ctx().request_repaint();
                    }
                }
                if native && !modal && crate::dialog::exec_open(ui.ctx()) {
                    // An `exec()`ed dialog is up: Qt's are application
                    // modal, so this modeless window takes no clicks or
                    // keys either, and a click on it raises the dialog.
                    if let Some(over) = ui
                        .ctx()
                        .data(|d| d.get_temp::<ViewportId>(last_modal_key()))
                    {
                        block_parent(ui.ctx(), id.with("os-window-app-modal"), over);
                    }
                }
                (inner, close, native)
            }))
        });
        drop(restore);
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
            window: None,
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
            let opening = opening_pass(ctx, id);
            let mut area = egui::Modal::default_area(id);
            if self.alert {
                area = area.role(egui::accesskit::Role::AlertDialog);
            }
            // Modal, but the window behind stays as it is: no darkened
            // backdrop (item 391).
            let inner = egui::Modal::new(id)
                .area(area)
                .backdrop_color(egui::Color32::TRANSPARENT)
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new(title).strong());
                    ui.add_space(6.0);
                    set_opening(ui.ctx(), opening);
                    let inner = add_contents(ui);
                    set_opening(ui.ctx(), false);
                    inner
                })
                .inner;
            return OsWindowResponse {
                inner,
                close_requested: false,
                native: false,
                window: None,
            };
        }
        // Embedded (tests), egui keeps where the window was: only the focus
        // follows Qt here.
        let opening = opening_pass(ctx, id);
        let mut open = true;
        let mut window = egui::Window::new(self.title.as_str())
            .id(id)
            .collapsible(false)
            .resizable(self.resizable)
            .open(&mut open);
        // The dialog's own margin and, for a fixed dialog, its whole size
        // under the drawn title bar, as the system window's client area: a
        // fixed egui window otherwise shrinks to what its contents allocate,
        // which cuts off what a dialog places at fixed spots (About's OK).
        window = window.frame(
            egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(self.margin)),
        );
        let margins = 2.0 * f32::from(self.margin);
        match self.size {
            Some(size) if !self.resizable && !self.fit => {
                window = window.fixed_size(size - Vec2::splat(margins));
            }
            Some(size) => window = window.default_size(size),
            None => {}
        }
        if let Some(min) = self.min_size {
            window = window.min_size(min);
        }
        if let Some(at) = self.at {
            window = window.current_pos(at);
        }
        let esc = self.esc;
        let mut esc_closed = false;
        let shown = window.show(ctx, |ui| {
            set_opening(ui.ctx(), opening);
            let inner = add_contents(ui);
            set_opening(ui.ctx(), false);
            esc_closed = esc && esc_pressed(ui, Some(id));
            inner
        });
        let response = shown.as_ref().map(|r| r.response.clone());
        let inner = shown.and_then(|r| r.inner);
        OsWindowResponse {
            inner: inner.expect("an open window draws its contents"),
            close_requested: !open || esc_closed,
            native: false,
            window: response,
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

/// Esc was pressed in the dialog and nothing took it. `embedded`: the
/// dialog's id when it shares the main window, where it only has the keys
/// while it is the active window.
fn esc_pressed(ui: &Ui, embedded: Option<Id>) -> bool {
    if ui.ctx().any_popup_open() {
        return false;
    }
    if let Some(id) = embedded {
        if !crate::dialog::window_is_active(ui, id) {
            return false;
        }
    }
    ui.input(|i| i.key_pressed(egui::Key::Escape))
}

/// Whether the dialog `id` is opening this pass: it was not drawn in the
/// pass before. Records that it is drawn now.
fn frames_key() -> Id {
    Id::unique("caspar-os-window-frames-drawn")
}

/// Says that the window drew a whole frame: its `ui` ran to the end. Call it
/// once at the end of every such frame. A dialog then counts as opening when
/// it was not drawn in the last whole frame before this one, so a pass
/// that draws no dialogs (the minimized window's logic pass, a frame whose
/// `ui` panicked before the dialogs) does not make an open dialog start over
/// (re-centred, its own size, the focus back on its first field): in Qt a
/// dialog the operator moved stays put across a minimize and restore. Without
/// it (tests, a host that never calls it), egui's passes are counted instead.
pub fn frame_drawn(ctx: &Context) {
    ctx.data_mut(|d| {
        let frames = d.get_temp::<u64>(frames_key()).unwrap_or(0);
        d.insert_temp(frames_key(), frames + 1);
    });
}

fn opening_pass(ctx: &Context, id: Id) -> bool {
    let pass = ctx
        .data(|d| d.get_temp::<u64>(frames_key()))
        .unwrap_or_else(|| ctx.cumulative_pass_nr());
    let key = id.with("os-window-drawn");
    let last = ctx.data_mut(|d| {
        let last = d.get_temp::<u64>(key);
        d.insert_temp(key, pass);
        last
    });
    !last.is_some_and(|last| last == pass || last + 1 == pass)
}

fn opening_key() -> Id {
    Id::unique("caspar-os-window-opening")
}

fn set_opening(ctx: &Context, opening: bool) {
    ctx.data_mut(|d| d.insert_temp(opening_key(), opening));
}

/// True while the contents of a dialog are drawn in the pass it opens in.
/// A dialog gives the focus to the widget Qt gives it then
/// ([`focus_on_open`]); Qt otherwise gives it to the first widget of the
/// dialog's focus chain.
pub fn opening(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(opening_key()))
        .unwrap_or(false)
}

/// Gives `response`'s widget the keyboard focus when its dialog opens, as the
/// original's `setFocus()` in the constructor (or Qt's first widget in the
/// focus chain) does. Returns the response for chaining.
pub fn focus_on_open(response: egui::Response) -> egui::Response {
    if opening(&response.ctx) {
        response.request_focus();
    }
    response
}

/// The work area of the screen the main window is on, in points: Qt's
/// `QScreen::availableGeometry()` that [`adjust_position`] keeps a dialog
/// inside. The window sets it each pass ([`set_desk`]).
pub fn desk(ctx: &Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(desk_key()))
}

/// Records the work area of the main window's screen, in points, for
/// [`desk`].
pub fn set_desk(ctx: &Context, desk: Option<Rect>) {
    ctx.data_mut(|d| match desk {
        Some(desk) => {
            d.insert_temp(desk_key(), desk);
        }
        None => d.remove::<Rect>(desk_key()),
    });
}

fn desk_key() -> Id {
    Id::unique("caspar-os-window-desk")
}

fn screens_key() -> Id {
    Id::unique("caspar-os-window-screens")
}

/// Records every screen, in points, as (whole screen, work area), for
/// [`desk_of`]. The window sets it with [`set_desk`].
pub fn set_screens(ctx: &Context, screens: Vec<(Rect, Rect)>) {
    ctx.data_mut(|d| d.insert_temp(screens_key(), screens));
}

/// The work area of the screen `window` (a window's frame, in points) is
/// on, as Qt's `QWidget::screen()`: the one it overlaps most, else the
/// nearest. `None` when the window has not told the screens
/// ([`set_screens`]).
pub fn desk_of(ctx: &Context, window: Rect) -> Option<Rect> {
    let screens = ctx.data(|d| d.get_temp::<Vec<(Rect, Rect)>>(screens_key()))?;
    let overlap = |s: &Rect| {
        let i = s.intersect(window);
        if i.is_positive() {
            i.area()
        } else {
            0.0
        }
    };
    let best = screens
        .iter()
        .map(|(screen, available)| (overlap(screen), *available))
        .filter(|(area, _)| *area > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, available)) = best {
        return Some(available);
    }
    let centre = window.center();
    screens
        .iter()
        .min_by(|a, b| {
            a.0.distance_sq_to_pos(centre)
                .total_cmp(&b.0.distance_sq_to_pos(centre))
        })
        .map(|(_, available)| *available)
}

/// Qt's `QDialog::adjustPosition`, which places every dialog of the
/// original when it is first shown: its contents centred on the contents of
/// the window that opens it (`parent`, `mapToGlobal(0,0)` and size), shifted
/// by the frame Qt reads off the windows already open (`frame`: the left and
/// top frame widths, `geometry().x() - x()`; 10 and 40 when either is 0 or
/// at least 10 and 40), then kept inside the screen's work area. Returns the
/// frame's top-left corner (`move(p)`), as `ViewportBuilder::with_position`
/// takes it. Qt's integer division (`width()/2`) is kept.
pub fn adjust_position(parent: Rect, frame: Vec2, size: Vec2, desk: Option<Rect>) -> Pos2 {
    let (mut extraw, mut extrah) = (frame.x.round(), frame.y.round());
    if extraw == 0.0 || extrah == 0.0 || extraw >= 10.0 || extrah >= 40.0 {
        extraw = 10.0;
        extrah = 40.0;
    }
    let half = |v: f32| (v.round() / 2.0).floor();
    let centre = Pos2::new(
        parent.min.x.round() + half(parent.width()),
        parent.min.y.round() + half(parent.height()),
    );
    let (w, h) = (size.x.round(), size.y.round());
    let mut p = Pos2::new(centre.x - half(w) - extraw, centre.y - half(h) - extrah);
    if let Some(desk) = desk {
        if p.x + extraw + w > desk.max.x {
            p.x = desk.max.x - w - extraw;
        }
        if p.x < desk.min.x {
            p.x = desk.min.x;
        }
        if p.y + extrah + h > desk.max.y {
            p.y = desk.max.y - h - extrah;
        }
        if p.y < desk.min.y {
            p.y = desk.min.y;
        }
    }
    p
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
    // The keys too: Qt sends a blocked window no key events at all.
    let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
    let key = blocked_key(ctx.viewport_id());
    ctx.data_mut(|d| d.insert_temp(key, pass));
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

fn last_modal_key() -> Id {
    Id::NULL.with("caspar-os-window-last-modal")
}

fn blocked_key(viewport: ViewportId) -> Id {
    Id::NULL.with(("caspar-os-window-blocked", viewport))
}

/// A modal dialog window blocks the window `ctx` draws (it was shown over
/// it in this pass of the main window or the one before): like a window Qt
/// blocks behind an `exec()`, it must take no keys. A window can still get
/// key events then: Alt+Tab to it, or a click under Wayland, where the
/// dialog cannot take the focus back.
pub fn input_blocked(ctx: &Context) -> bool {
    let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
    let key = blocked_key(ctx.viewport_id());
    ctx.data(|d| d.get_temp::<u64>(key))
        .is_some_and(|marked| marked + 1 >= pass)
}

/// Takes every key, text and clipboard event out of `ctx`'s input this
/// pass, when [`input_blocked`].
pub fn drop_blocked_keys(ctx: &Context) {
    if !input_blocked(ctx) {
        return;
    }
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            !matches!(
                e,
                egui::Event::Key { .. }
                    | egui::Event::Text(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Paste(_)
                    | egui::Event::Ime(_)
            )
        })
    });
}

/// Blocks the main window while a modal dialog shown from another dialog is
/// up (a question box over Rundown Versions): Qt's `exec()` is
/// application-modal, but [`OsWindow`] blocks only the window it was shown
/// from. Call it from the main window's pass, after the dialogs are drawn.
pub fn block_behind_nested_modal(ctx: &Context) {
    if ctx.viewport_id() != ViewportId::ROOT {
        return;
    }
    if let Some(nested) = shown_this_pass(ctx)
        .into_iter()
        .find(|s| s.modal && s.owner != ViewportId::ROOT)
    {
        block_parent(ctx, Id::unique("os-window-nested-modal"), nested.dialog);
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

/// Where a modeless window leaves the keys the application's shortcuts
/// take.
fn forwarded_key() -> Id {
    Id::NULL.with("caspar-os-window-forwarded-keys")
}

fn application_keys_key() -> Id {
    Id::NULL.with("caspar-os-window-application-keys")
}

/// Which key presses and releases are the application's own shortcuts
/// (`Qt::ApplicationShortcut`: the panic Esc, the preview and autostep
/// toggles, the rundown tab keys). The host sets it with
/// [`set_application_keys`].
#[derive(Clone)]
pub struct ApplicationKeys(pub std::sync::Arc<dyn Fn(&egui::Event) -> bool + Send + Sync>);

/// Tells the dialog windows which keys the application's shortcuts take.
/// Set it again when the hotkeys change.
pub fn set_application_keys(ctx: &Context, keys: ApplicationKeys) {
    ctx.data_mut(|d| d.insert_temp(application_keys_key(), keys));
}

/// A modeless dialog window (`show()`n in the original, such as the Client
/// Log, Find and Replace or the Presenter View) that has the keyboard is the
/// active window. Qt then sends its keys to its own widgets only, except
/// the application's shortcuts, which the shortcut map takes before the
/// focused widget sees them (`ShortcutOverride`). So a key that is one of
/// [`ApplicationKeys`] is taken out of this window's input and left for the
/// main window ([`take_forwarded_keys`]); every other key stays the
/// dialog's and never reaches the main window's rundown. A text field keeps
/// the plain keys it types with, as `QLineEdit` overrides them.
fn forward_keys(ctx: &Context) {
    if !ctx.input(|i| i.focused) {
        return;
    }
    crate::dialog::mark_modeless_active(ctx);
    let Some(keys) = ctx.data(|d| d.get_temp::<ApplicationKeys>(application_keys_key())) else {
        return;
    };
    let typing = ctx.text_edit_focused();
    // An open combo list or menu in the dialog takes Esc, Enter and the
    // arrows itself (QComboBox's container and QMenu accept their
    // ShortcutOverride), as the main window's keys leave them to a popup.
    let popup = egui::Popup::is_any_open(ctx) || caspar_widgets::combo_list_open(ctx);
    let takes = |e: &egui::Event| match e {
        egui::Event::Key { key, .. }
            if popup
                && matches!(
                    key,
                    egui::Key::Escape
                        | egui::Key::Enter
                        | egui::Key::ArrowUp
                        | egui::Key::ArrowDown
                        | egui::Key::ArrowLeft
                        | egui::Key::ArrowRight
                ) =>
        {
            false
        }
        egui::Event::Key { key, modifiers, .. } => {
            let typed = typing
                && *key != egui::Key::Escape
                && !key
                    .name()
                    .strip_prefix('F')
                    .is_some_and(|n| n.parse::<u8>().is_ok())
                && !(modifiers.ctrl || modifiers.command || modifiers.alt);
            !typed && (keys.0)(e)
        }
        _ => false,
    };
    let mut taken = Vec::new();
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            if takes(e) {
                taken.push(e.clone());
                false
            } else {
                true
            }
        })
    });
    leave_for_main_window(ctx, taken);
}

/// Leaves application-shortcut key events a dialog window took for the
/// main window's shortcut map ([`take_forwarded_keys`]).
pub fn leave_for_main_window(ctx: &Context, events: Vec<egui::Event>) {
    if events.is_empty() {
        return;
    }
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<egui::Event>>(forwarded_key())
            .extend(events)
    });
    ctx.request_repaint_of(ViewportId::ROOT);
}

/// The application-shortcut key presses modeless dialog windows took since
/// the last call: give them to the application shortcuts only (never to the
/// main window's widgets).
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

    /// A dialog is kept inside the screen of the window that opens it, as
    /// Qt's `adjustPosition` takes `desk` from the parent's screen.
    #[test]
    fn the_openers_screen_is_the_one_it_overlaps_most() {
        let ctx = Context::default();
        let left = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let right = Rect::from_min_size(Pos2::new(1920.0, 0.0), Vec2::new(1920.0, 1080.0));
        let work = |r: Rect| Rect::from_min_max(r.min, r.max - Vec2::new(0.0, 40.0));
        assert_eq!(desk_of(&ctx, left), None);
        set_screens(&ctx, vec![(left, work(left)), (right, work(right))]);
        // Settings dragged mostly onto the right screen.
        let settings = Rect::from_min_size(Pos2::new(1700.0, 100.0), Vec2::new(1000.0, 740.0));
        assert_eq!(desk_of(&ctx, settings), Some(work(right)));
        // Off every screen: the nearest.
        let lost = Rect::from_min_size(Pos2::new(-900.0, 100.0), Vec2::new(500.0, 400.0));
        assert_eq!(desk_of(&ctx, lost), Some(work(left)));
        // The Device dialog opened from it stays on the right screen.
        let at = adjust_position(
            Rect::from_min_size(settings.min + Vec2::new(10.0, 40.0), settings.size()),
            Vec2::new(10.0, 40.0),
            Vec2::new(472.0, 370.0),
            desk_of(&ctx, settings),
        );
        assert!(at.x >= 1920.0, "{at:?}");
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

    /// A modal box shown from a dialog blocks the main window too.
    #[test]
    fn a_nested_modal_box_blocks_the_main_window() {
        let ctx = Context::default();
        let versions = ViewportId::from_hash_of("versions");
        let boxed = ViewportId::from_hash_of("put-back");
        let clicks = std::cell::Cell::new(0);
        let frame = |nested: bool, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                if ui.button("Tab").clicked() {
                    clicks.set(clicks.get() + 1);
                }
                if nested {
                    let pass = root_pass(ui.ctx());
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            shown_key(),
                            ShownThisPass {
                                pass,
                                dialogs: vec![ShownDialog {
                                    dialog: boxed,
                                    owner: versions,
                                    modal: true,
                                }],
                            },
                        )
                    });
                }
                block_behind_nested_modal(ui.ctx());
            });
            out.textures_delta.clear();
        };
        let at = Pos2::new(20.0, 15.0);
        let click = || {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        frame(false, vec![]);
        frame(false, click());
        frame(false, vec![]);
        assert_eq!(clicks.get(), 1, "the button takes clicks");
        // The block's first pass sizes it (egui's new-area pass).
        frame(true, vec![]);
        frame(true, vec![]);
        frame(true, click());
        frame(true, vec![]);
        assert_eq!(clicks.get(), 1, "blocked while the box is up");
    }

    #[test]
    fn a_dialog_is_opening_only_in_its_first_pass() {
        let ctx = Context::default();
        let mut seen = Vec::new();
        for drawn in [true, true, false, true] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if drawn {
                    let _ = OsWindow::new("Find and Replace")
                        .show(ui.ctx(), |ui| seen.push(opening(ui.ctx())));
                }
                assert!(!opening(ui.ctx()), "only while the contents are drawn");
            });
            out.textures_delta.clear();
        }
        // Closed for a pass (OK, Esc, the title bar), it opens anew: Qt
        // builds a new dialog.
        assert_eq!(seen, [true, false, true]);
    }

    /// With the window counting its whole frames, passes that draw no
    /// dialog and are not whole frames (minimized, a panicked `ui`) leave an
    /// open dialog as it was; whole frames without it close it.
    #[test]
    fn a_minimized_or_panicked_pass_does_not_reopen_a_dialog() {
        let ctx = Context::default();
        let mut seen = Vec::new();
        // (draw the dialog, the frame is whole)
        for (drawn, whole) in [
            (true, true),
            (true, true),
            (false, false), // minimized: the logic pass only
            (false, false),
            (true, false), // drawn, then the window's ui panicked
            (true, true),
            (false, true), // closed
            (true, true),
        ] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if drawn {
                    let _ =
                        OsWindow::new("Settings").show(ui.ctx(), |ui| seen.push(opening(ui.ctx())));
                }
            });
            out.textures_delta.clear();
            if whole {
                frame_drawn(&ctx);
            }
        }
        assert_eq!(seen, [true, false, false, false, true]);
    }

    #[test]
    fn the_widget_qt_focuses_has_the_focus_when_it_opens() {
        let ctx = Context::default();
        let mut focused = Vec::new();
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = OsWindow::new("Save Preset").show(ui.ctx(), |ui| {
                    let mut text = String::new();
                    let _ = ui.text_edit_singleline(&mut text);
                    let name = focus_on_open(ui.text_edit_singleline(&mut text));
                    focused.push(name.has_focus());
                });
            });
            out.textures_delta.clear();
        }
        assert_eq!(focused, [true, true, true], "the second field");
    }

    #[test]
    fn esc_rejects_a_dialog_that_asks_for_it() {
        let ctx = Context::default();
        let mut closed = Vec::new();
        for esc in [false, true] {
            let mut input = egui::RawInput::default();
            if esc {
                input.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut out = ctx.run_ui(input, |ui| {
                let r = OsWindow::new("Client Log")
                    .esc_rejects(true)
                    .show(ui.ctx(), |ui| ui.label("log"));
                closed.push(r.close_requested);
            });
            out.textures_delta.clear();
        }
        assert_eq!(closed, [false, true]);
    }

    #[test]
    fn placed_as_qt_places_a_dialog() {
        let desk = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let main = Rect::from_min_size(Pos2::new(60.0, 40.0), Vec2::new(1200.0, 700.0));
        // No frames known: Qt's 10 x 40 guess (the About dialog under Xvfb).
        assert_eq!(
            adjust_position(main, Vec2::ZERO, Vec2::new(541.0, 278.0), Some(desk)),
            Pos2::new(380.0, 211.0)
        );
        // Taller than there is room above: kept on the screen, at its top.
        assert_eq!(
            adjust_position(main, Vec2::ZERO, Vec2::new(1000.0, 740.0), Some(desk)),
            Pos2::new(150.0, 0.0)
        );
        // The opener near the bottom-right corner: kept inside the work area.
        let corner = Rect::from_min_size(Pos2::new(1520.0, 780.0), Vec2::new(1200.0, 700.0));
        assert_eq!(
            adjust_position(corner, Vec2::ZERO, Vec2::new(780.0, 520.0), Some(desk)),
            Pos2::new(1130.0, 520.0)
        );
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

    // A test double for eframe's native windows: each dialog window runs its
    // own pass with the input the test gives that window, as eframe runs
    // an immediate viewport with its winit window's input.
    mod native {
        use super::*;
        use std::cell::RefCell;
        use std::collections::HashMap;

        thread_local! {
            static INPUT: RefCell<HashMap<ViewportId, egui::RawInput>> = RefCell::default();
        }

        /// A context whose dialogs open in (simulated) system windows,
        /// three frames on (eframe shows the main window first).
        pub fn context() -> Context {
            let ctx = Context::default();
            ctx.set_embed_viewports(false);
            Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
                let id = viewport.ids.this;
                let mut input = INPUT
                    .with(|i| i.borrow_mut().remove(&id))
                    .unwrap_or_default();
                input.viewport_id = id;
                input.viewports.entry(id).or_default().focused = Some(input.focused);
                let mut out = ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui));
                out.textures_delta.clear();
            });
            for _ in 0..FIRST_WINDOW_FRAME {
                frame(&ctx, |_| {});
            }
            ctx
        }

        /// What the dialog window `id` gets in its next pass.
        pub fn give(id: Id, input: egui::RawInput) {
            INPUT.with(|i| i.borrow_mut().insert(viewport_id(id), input));
        }

        pub fn frame(ctx: &Context, mut draw: impl FnMut(&mut Ui)) {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| draw(ui));
            out.textures_delta.clear();
        }

        pub fn key(key: egui::Key) -> egui::Event {
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        }

        pub fn keys_seen(ui: &Ui) -> Vec<egui::Key> {
            ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key { key, .. } => Some(*key),
                        _ => None,
                    })
                    .collect()
            })
        }
    }

    fn focused(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            focused: true,
            events,
            ..Default::default()
        }
    }

    fn unfocused() -> egui::RawInput {
        egui::RawInput {
            focused: false,
            ..Default::default()
        }
    }

    /// Deep review batch 14: a modeless dialog in its own window has the
    /// keyboard while the OS gives its window the focus, and gives it up
    /// when the operator clicks the main window, so the main window's
    /// shortcuts (F2) come back.
    #[test]
    fn a_modeless_window_has_the_keys_only_while_it_has_the_focus() {
        let ctx = native::context();
        let id = Id::unique("find-replace");
        let show = |ctx: &Context| {
            let mut active = None;
            native::frame(ctx, |ui| {
                let r = OsWindow::new("Find and Replace")
                    .id(id)
                    .show(ui.ctx(), |ui| {
                        active = Some(crate::dialog::window_is_active(ui, id))
                    });
                assert!(r.native);
            });
            active
        };
        native::give(id, focused(vec![]));
        assert_eq!(show(&ctx), Some(true));
        assert!(crate::dialog::modeless_active(&ctx));
        // The operator clicks back into the main window.
        native::give(id, unfocused());
        assert_eq!(show(&ctx), Some(false));
        native::give(id, unfocused());
        assert_eq!(show(&ctx), Some(false));
        assert!(!crate::dialog::modeless_active(&ctx));
    }

    /// A modeless dialog window keeps every key but the application's
    /// shortcuts: those (the panic Esc) are taken before its contents see
    /// them and left for the main window's shortcut map. Delete, the arrows
    /// and the rest never leave it, so they cannot edit the rundown.
    #[test]
    fn a_modeless_window_leaves_only_the_application_keys() {
        let ctx = native::context();
        set_application_keys(
            &ctx,
            ApplicationKeys(std::sync::Arc::new(|e: &egui::Event| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        ..
                    }
                )
            })),
        );
        let id = Id::unique("client-log");
        let mut seen = Vec::new();
        native::give(
            id,
            focused(vec![
                native::key(egui::Key::Escape),
                native::key(egui::Key::Delete),
                native::key(egui::Key::ArrowUp),
            ]),
        );
        native::frame(&ctx, |ui| {
            OsWindow::new("Client Log")
                .id(id)
                .esc_rejects(true)
                .show(ui.ctx(), |ui| seen = native::keys_seen(ui));
        });
        assert_eq!(seen, [egui::Key::Delete, egui::Key::ArrowUp]);
        let forwarded: Vec<_> = take_forwarded_keys(&ctx)
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, .. } => Some(*key),
                _ => None,
            })
            .collect();
        assert_eq!(forwarded, [egui::Key::Escape]);
        // An unfocused window forwards nothing.
        native::give(
            id,
            egui::RawInput {
                focused: false,
                events: vec![native::key(egui::Key::Escape)],
                ..Default::default()
            },
        );
        native::frame(&ctx, |ui| {
            OsWindow::new("Client Log").id(id).show(ui.ctx(), |_| {});
        });
        assert!(take_forwarded_keys(&ctx).is_empty());
    }

    /// A box `exec()`ed from a dialog (Edit Action over Sheet Actions)
    /// blocks that dialog's window: its keys go nowhere, as Qt sends a
    /// blocked window none.
    #[test]
    fn a_box_over_a_dialog_blocks_that_dialogs_keys() {
        let ctx = native::context();
        let outer = Id::unique("sheet-actions");
        let inner = Id::unique("edit-action");
        let mut seen = Vec::new();
        for _ in 0..2 {
            native::give(outer, focused(vec![native::key(egui::Key::Delete)]));
            native::frame(&ctx, |ui| {
                OsWindow::new("Sheet Actions")
                    .id(outer)
                    .modal(true)
                    .show(ui.ctx(), |ui| {
                        seen = native::keys_seen(ui);
                        OsWindow::new("Edit Action")
                            .id(inner)
                            .modal(true)
                            .show(ui.ctx(), |ui| {
                                ui.label("form");
                            });
                    });
            });
        }
        assert!(seen.is_empty(), "{seen:?}");
    }

    /// A panic in a dialog's contents ends the dialog window's pass and
    /// puts egui's sizing passes back before it goes on up.
    #[test]
    fn a_panic_in_a_dialog_leaves_egui_as_it_was() {
        let ctx = native::context();
        let passes = ctx.options(|o| o.max_passes);
        let id = Id::unique("settings");
        native::give(id, focused(vec![]));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            OsWindow::new("Settings")
                .id(id)
                .show(&ctx, |_| -> () { panic!("a page panicked") });
        }));
        assert!(caught.is_err());
        assert_eq!(ctx.options(|o| o.max_passes), passes);
    }

    /// Deep review of #448: an open combo list or menu in the dialog keeps
    /// its Esc (it closes the list), as QComboBox's container takes the
    /// ShortcutOverride before the panic's application shortcut.
    #[test]
    fn a_dialogs_open_list_keeps_its_esc() {
        let ctx = native::context();
        set_application_keys(
            &ctx,
            ApplicationKeys(std::sync::Arc::new(|e: &egui::Event| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        ..
                    }
                )
            })),
        );
        let id = Id::unique("client-log-combo");
        let list = Id::unique("client-log-day-list");
        native::give(id, focused(vec![]));
        native::frame(&ctx, |ui| {
            OsWindow::new("Client Log").id(id).show(ui.ctx(), |ui| {
                egui::Popup::open_id(ui.ctx(), list);
            });
        });
        native::give(id, focused(vec![native::key(egui::Key::Escape)]));
        let mut seen = Vec::new();
        native::frame(&ctx, |ui| {
            OsWindow::new("Client Log")
                .id(id)
                .show(ui.ctx(), |ui| seen = native::keys_seen(ui));
        });
        assert_eq!(seen, [egui::Key::Escape]);
        assert!(take_forwarded_keys(&ctx).is_empty());
    }

    /// Final deep pass: the Client Log's Day and Show lists are
    /// caspar-widgets combo lists (`show_index`), which are not egui popups
    /// and say they are open through `combo_list_open`. Esc closes the list
    /// and does not arm the panic.
    #[test]
    fn a_dialogs_open_qt_combo_list_keeps_its_esc() {
        let ctx = native::context();
        set_application_keys(
            &ctx,
            ApplicationKeys(std::sync::Arc::new(|e: &egui::Event| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        ..
                    }
                )
            })),
        );
        let id = Id::unique("client-log-qt-combo");
        native::give(id, focused(vec![]));
        native::frame(&ctx, |ui| {
            OsWindow::new("Client Log").id(id).show(ui.ctx(), |ui| {
                caspar_widgets::note_combo_list_open(ui.ctx());
            });
        });
        native::give(id, focused(vec![native::key(egui::Key::Escape)]));
        let mut seen = Vec::new();
        native::frame(&ctx, |ui| {
            OsWindow::new("Client Log").id(id).show(ui.ctx(), |ui| {
                caspar_widgets::note_combo_list_open(ui.ctx());
                seen = native::keys_seen(ui);
            });
        });
        assert_eq!(seen, [egui::Key::Escape]);
        assert!(take_forwarded_keys(&ctx).is_empty());
    }

    /// An `exec()`ed dialog is application modal: an open modeless dialog
    /// window (Find and Replace beside Settings) takes no keys and no close
    /// while it is up.
    #[test]
    fn a_modal_dialog_blocks_the_open_modeless_windows() {
        let ctx = native::context();
        let find = Id::unique("find-and-replace-blocked");
        let settings = Id::unique("settings-over-find");
        let mut seen = Vec::new();
        let mut closed = false;
        for _ in 0..3 {
            native::give(
                find,
                egui::RawInput {
                    focused: true,
                    events: vec![native::key(egui::Key::Delete)],
                    viewports: std::iter::once((
                        viewport_id(find),
                        egui::ViewportInfo {
                            events: vec![egui::ViewportEvent::Close],
                            ..Default::default()
                        },
                    ))
                    .collect(),
                    ..Default::default()
                },
            );
            native::frame(&ctx, |ui| {
                let r = OsWindow::new("Find and Replace")
                    .id(find)
                    .show(ui.ctx(), |ui| seen = native::keys_seen(ui));
                closed = r.close_requested;
                OsWindow::new("Settings")
                    .id(settings)
                    .modal(true)
                    .show(ui.ctx(), |ui| {
                        ui.label("settings");
                    });
            });
        }
        assert!(seen.is_empty(), "{seen:?}");
        assert!(!closed);
    }
}
