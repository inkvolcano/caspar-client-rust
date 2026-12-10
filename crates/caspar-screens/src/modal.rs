//! Making a dialog window belong to the window that opened it, and blocking
//! that window while a modal dialog is open, as Qt does for a `QDialog` with
//! a parent and for `exec()`.
//!
//! egui opens each dialog as its own native window (`OsWindow` in
//! caspar-common); the patched eframe (`third_party/eframe`) gives the
//! windows' handles. Per windowing system:
//!
//! | OS | Owner | Modal |
//! |---|---|---|
//! | Windows | owner window at creation (eframe patch): no taskbar button, stays above the owner | `EnableWindow(owner, FALSE)` on every other client window, as `QWindowsWindow::setEnabled` does for `exec()` |
//! | X11 | `WM_TRANSIENT_FOR` + `_NET_WM_WINDOW_TYPE_DIALOG`, as Qt's xcb plugin sets | `_NET_WM_STATE_MODAL` |
//! | macOS | - (Qt dialogs are ordinary windows there) | window level `NSModalPanelWindowLevel`, as `QCocoaWindow::windowLevel` gives a modal window |
//! | Wayland | winit 0.30 exposes no `xdg_toplevel.set_parent` | - |
//!
//! Everything else Qt's modality does (clicks on a blocked window raise the
//! dialog; playout, timers and repaint go on) is done by the client in egui,
//! so it holds on every system; these calls add what only the OS can do.

use raw_window_handle::RawWindowHandle;

#[cfg(target_os = "macos")]
#[path = "modal/macos.rs"]
#[allow(unsafe_code)] // NSView -> NSWindow level: see docs/unsafe.md
mod imp;

#[cfg(windows)]
#[path = "modal/windows.rs"]
#[allow(unsafe_code)] // EnableWindow: see docs/unsafe.md
mod imp;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "modal/x11.rs"]
mod imp;

#[cfg(not(any(unix, windows)))]
mod imp {
    use raw_window_handle::RawWindowHandle;
    pub fn set_dialog(_: RawWindowHandle, _: RawWindowHandle, _: bool) -> bool {
        false
    }
    pub fn set_input_enabled(_: RawWindowHandle, _: bool) -> bool {
        false
    }
}

/// Marks `dialog` as a dialog belonging to `owner`, modal or not. Returns
/// whether the windowing system took it (false on Wayland and for handles of
/// another system). Call once, when the dialog's window exists.
pub fn set_dialog(dialog: RawWindowHandle, owner: RawWindowHandle, modal: bool) -> bool {
    imp::set_dialog(dialog, owner, modal)
}

/// Lets `window` take input or not (`EnableWindow`). Only Windows has this;
/// elsewhere it returns false and the client's own blocking does the work.
/// A window must be enabled again before the dialog that blocked it closes,
/// or Windows activates some other application.
pub fn set_input_enabled(window: RawWindowHandle, enabled: bool) -> bool {
    imp::set_input_enabled(window, enabled)
}
