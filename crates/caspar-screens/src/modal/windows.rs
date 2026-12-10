//! Windows: `EnableWindow`. The owner itself is set when the dialog's window
//! is created (`WindowAttributesExtWindows::with_owner_window` in the eframe
//! patch).

use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;

fn hwnd(handle: RawWindowHandle) -> Option<HWND> {
    match handle {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
        _ => None,
    }
}

pub fn set_dialog(dialog: RawWindowHandle, owner: RawWindowHandle, _modal: bool) -> bool {
    hwnd(dialog).is_some() && hwnd(owner).is_some()
}

pub fn set_input_enabled(window: RawWindowHandle, enabled: bool) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    // SAFETY: EnableWindow takes the window by value and a flag; an HWND
    // that is no longer a window makes it fail, nothing worse. The return
    // value is the previous state, not an error.
    unsafe { EnableWindow(hwnd, i32::from(enabled)) };
    true
}
