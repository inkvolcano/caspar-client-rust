//! Asking the OS for its screens, one module per windowing system.

#[cfg(target_os = "macos")]
#[path = "platform/macos.rs"]
mod imp;

#[cfg(windows)]
#[path = "platform/windows.rs"]
#[allow(unsafe_code)] // EnumDisplayMonitors and its callback: see docs/unsafe.md
mod imp;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "platform/x11.rs"]
mod imp;

#[cfg(not(any(unix, windows)))]
mod imp {
    pub fn query() -> Option<crate::Screens> {
        None
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
/// X11 and Wayland: Qt leaves where a new window opens to the window
/// manager there, so the pointer is never asked for.
pub fn cursor() -> Option<crate::Point> {
    None
}

#[cfg(any(windows, target_os = "macos"))]
pub use imp::cursor;
pub use imp::query;
