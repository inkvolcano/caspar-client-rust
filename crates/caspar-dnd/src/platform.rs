//! The backend for this OS.

#[cfg(all(unix, not(target_os = "macos")))]
mod unix;
#[cfg(all(unix, not(target_os = "macos")))]
#[allow(unsafe_code)] // docs/unsafe.md: winit's wl_display and wl_surface named by pointer.
mod wayland;
#[cfg(all(unix, not(target_os = "macos")))]
mod x11;
#[cfg(all(unix, not(target_os = "macos")))]
pub use unix::Backend;

#[cfg(windows)]
#[allow(unsafe_code)] // docs/unsafe.md: COM drop target, data object and drag source.
mod windows;
#[cfg(windows)]
pub use self::windows::Backend;

#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
mod none;
#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
pub use none::Backend;
