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

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // docs/unsafe.md: the view's drag class, Cocoa drag and drop.
pub(crate) mod macos;
#[cfg(target_os = "macos")]
pub use macos::Backend;

#[cfg(not(any(windows, unix)))]
mod none;
#[cfg(not(any(windows, unix)))]
pub use none::Backend;
