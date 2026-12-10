//! The operating system's side of the client's dialog windows: each dialog
//! is owned by the window that opened it, and while a modal dialog is open
//! every other client window is blocked, as Qt's `QDialog::exec()` does
//! (docs/egui-limits.md EL-2).
//!
//! `caspar_common::os_window::OsWindow` shows the dialogs and lists them per
//! pass; this module names each dialog's owner to the patched eframe before
//! its window is created ([`install`]), and after the pass marks the new
//! dialog windows and blocks or unblocks windows ([`sync`]) through
//! `caspar_screens::modal`. Blocking is input only: the blocked main window
//! keeps repainting and the on-air timers, OSC and GPI keep running, as they
//! do behind a Qt modal dialog.

use std::sync::Mutex;

use caspar_common::os_window::{self, ModalChanges, ModalWindows};
use eframe::egui::{self, ViewportId};
use eframe::viewport_owner;
use eframe::winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};

static MODAL: Mutex<Option<ModalWindows>> = Mutex::new(None);

/// Names each dialog's owner before egui creates its window. Idempotent.
pub fn install() {
    os_window::set_owner_hook(|dialog, owner| {
        if viewport_owner::owner(dialog) != Some(owner) {
            viewport_owner::set_owner(dialog, Some(owner));
        }
    });
}

fn handle(id: ViewportId) -> Option<RawWindowHandle> {
    let window = viewport_owner::window(id)?;
    let handle = window.window_handle().ok()?.as_raw();
    Some(handle)
}

/// After the window's pass (every dialog has been shown): tells the
/// operating system which windows are dialogs and which are blocked.
pub fn sync(ctx: &egui::Context) -> ModalChanges {
    let shown = os_window::shown_this_pass(ctx);
    let windows = viewport_owner::open_viewports();
    let changes = {
        let mut modal = MODAL.lock().unwrap_or_else(|e| e.into_inner());
        modal
            .get_or_insert_with(ModalWindows::default)
            .update(&shown, &windows)
    };
    for dialog in &changes.mark {
        if let (Some(d), Some(o)) = (handle(dialog.dialog), handle(dialog.owner)) {
            caspar_screens::modal::set_dialog(d, o, dialog.modal);
        }
    }
    // Enabled first: the window a closing dialog blocked must take input
    // before that dialog's window goes, or Windows activates another
    // application.
    for id in &changes.enable {
        if let Some(h) = handle(*id) {
            caspar_screens::modal::set_input_enabled(h, true);
        }
    }
    for id in &changes.disable {
        if let Some(h) = handle(*id) {
            caspar_screens::modal::set_input_enabled(h, false);
        }
    }
    for id in &changes.closed {
        viewport_owner::set_owner(*id, None);
    }
    changes
}
