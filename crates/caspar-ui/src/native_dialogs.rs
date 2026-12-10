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
///
/// `frame_panicked`: the pass was cut short by a panic the window caught. A
/// dialog whose contents panic is shown again every pass and never gets to
/// read its close button, so it must not keep the main window blocked: the
/// operator still needs the panic Esc and the F-keys. Such a pass counts as
/// no dialog shown, and the dialog's hold on the window's shortcuts is
/// dropped. (Qt would have crashed; playout going on behind a locked window
/// would be worse.)
pub fn sync(ctx: &egui::Context, frame_panicked: bool) -> ModalChanges {
    let shown = if frame_panicked {
        caspar_common::dialog::clear_exec(ctx);
        Vec::new()
    } else {
        os_window::shown_this_pass(ctx)
    };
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

/// The windows blocked now (none while no modal dialog is open).
pub fn blocked() -> Vec<ViewportId> {
    MODAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|m| m.blocked().collect())
        .unwrap_or_default()
}

/// Lets every blocked window take input again and forgets the dialogs: the
/// window is closing. Windows must not be left disabled behind the client.
pub fn release_all() {
    let blocked = {
        let mut modal = MODAL.lock().unwrap_or_else(|e| e.into_inner());
        let blocked: Vec<ViewportId> = modal
            .as_ref()
            .map(|m| m.blocked().collect())
            .unwrap_or_default();
        *modal = None;
        blocked
    };
    for id in blocked {
        if let Some(h) = handle(id) {
            caspar_screens::modal::set_input_enabled(h, true);
        }
    }
}
