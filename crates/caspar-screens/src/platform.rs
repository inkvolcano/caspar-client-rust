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

pub use imp::query;
