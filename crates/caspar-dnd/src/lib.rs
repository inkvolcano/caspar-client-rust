//! Drag and drop between programs, in the C++ client's MIME formats.
//!
//! The C++ client is a Qt program: a rundown row or a Library entry dragged
//! out of it is a `QDrag` whose `QMimeData` carries one of the formats below,
//! and its rundown takes the same formats from any program. winit, under
//! eframe, starts no drags and accepts only files, so rows could not be
//! dragged between the C++ and the Rust client (`ui/no-drag-between-clients`,
//! EL-14b in `docs/egui-limits.md`). This crate speaks the operating
//! system's own drag-and-drop protocol beside winit, as Qt does:
//!
//! | OS | Drop target | Drag source | Formats |
//! |---|---|---|---|
//! | X11 | XDND 5 on a proxy window (`XdndProxy` on winit's window) | XDND 5, following the pointer | one atom per MIME type, raw bytes (`QXcbMime`) |
//! | Windows | `IDropTarget` in place of winit's | `DoDragDrop` on its own thread | `RegisterClipboardFormat(mime)`, raw bytes in an `HGLOBAL` (`QLastResortMimes`) |
//! | Wayland | `wl_data_device` on winit's surface, from a data device of its own on winit's `wl_display` | `wl_data_device.start_drag` with the press serial its own `wl_pointer` heard | MIME types as they are, raw bytes through a pipe (`QWaylandMimeData`) |
//! | macOS | `NSDraggingDestination` on winit's `NSView` (a run-time subclass) | `NSDraggingSession` from the last drag event | `com.trolltech.anymime.<type with / as -->`, raw bytes, plus `com.trolltech.qt.MimeTypeName` ([`qt_mac`]) |
//!
//! The crate knows nothing of rundowns: it moves [`DragData`] (MIME type and
//! bytes, in the order Qt lists them) and reports what happens over the
//! window as [`TargetEvent`]s. Files dropped from a file manager come
//! through here too on the platforms where this replaces winit's drop
//! target, as [`TargetEvent::Files`].
//!
//! Positions are physical pixels from the window's top-left corner.

#![deny(missing_docs)]
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]

use std::sync::Arc;

mod platform;
pub mod qt_mac;
#[cfg(all(unix, not(target_os = "macos")))]
mod uri;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use uri::uri_list_paths;
pub mod xdnd;

/// The general pasteboard in the drag layout, for the tests against Qt
/// (`tests/macos_qt.rs`).
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub mod macos_pasteboard {
    pub use crate::platform::macos::{general_types, read_general, write_general};
}

/// `application/rundown-item`: rundown rows, the rundown XML that
/// `RundownTreeBaseWidget::copySelectedItems` writes (`<items>...`).
pub const RUNDOWN_ITEM: &str = "application/rundown-item";
/// `application/rundown-clone`: `"1"` beside the rows when Ctrl was held at
/// the start of the drag (drop linked clones).
pub const RUNDOWN_CLONE: &str = "application/rundown-clone";
/// `application/library-item`: Library entries (`<treeWidgetVideo>,,...`).
pub const LIBRARY_ITEM: &str = "application/library-item";
/// `application/library-dataitem`: a stored-data entry
/// (`<treeWidgetData>,,name`).
pub const LIBRARY_DATA_ITEM: &str = "application/library-dataitem";
/// `text/uri-list`: files from a file manager.
pub const URI_LIST: &str = "text/uri-list";

/// The client formats, the ones a drop is read for, in the order a drop
/// target asks for them.
pub const CLIENT_FORMATS: [&str; 4] =
    [RUNDOWN_ITEM, RUNDOWN_CLONE, LIBRARY_ITEM, LIBRARY_DATA_ITEM];

/// What a drag carries: `(MIME type, bytes)` pairs, as `QMimeData::setData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragData {
    /// The formats in the order they were set.
    pub formats: Vec<(String, Vec<u8>)>,
}

impl DragData {
    /// A drag carrying `data` as `mime`.
    pub fn new(mime: &str, data: impl Into<Vec<u8>>) -> Self {
        let mut d = Self::default();
        d.set(mime, data);
        d
    }

    /// `QMimeData::setData`: replaces the format if it is there.
    pub fn set(&mut self, mime: &str, data: impl Into<Vec<u8>>) {
        let data = data.into();
        match self.formats.iter_mut().find(|(m, _)| m == mime) {
            Some(slot) => slot.1 = data,
            None => self.formats.push((mime.to_string(), data)),
        }
    }

    /// `QMimeData::data`.
    pub fn get(&self, mime: &str) -> Option<&[u8]> {
        self.formats
            .iter()
            .find(|(m, _)| m == mime)
            .map(|(_, d)| d.as_slice())
    }

    /// `QMimeData::hasFormat`.
    pub fn has(&self, mime: &str) -> bool {
        self.get(mime).is_some()
    }

    /// The format as text (`QString::fromUtf8`, lossy).
    pub fn text(&self, mime: &str) -> Option<String> {
        self.get(mime)
            .map(|d| String::from_utf8_lossy(trim_nul(d)).into_owned())
    }

    /// `QMimeData::formats`.
    pub fn mime_types(&self) -> Vec<String> {
        self.formats.iter().map(|(m, _)| m.clone()).collect()
    }
}

/// Windows hands data over in an `HGLOBAL` whose size can be rounded up, and
/// Qt reads all of it: whatever follows the text is zeros.
pub fn trim_nul(data: &[u8]) -> &[u8] {
    let end = data.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    &data[..end]
}

/// A position in the window, in physical pixels from its top-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    /// Pixels from the left edge.
    pub x: f32,
    /// Pixels from the top edge.
    pub y: f32,
}

/// What another program's drag (or this window's own, carried by the OS)
/// does over the window.
#[derive(Clone, Debug, PartialEq)]
pub enum TargetEvent {
    /// A drag came over the window carrying these MIME types
    /// (`dragEnterEvent`'s `formats()`).
    Enter {
        /// The MIME types offered, as the source listed them.
        formats: Vec<String>,
        /// The drag is this window's own, carried by the OS (Windows: it
        /// left the window and came back). The window still holds what it
        /// dragged.
        own: bool,
    },
    /// Files from a file manager, read as soon as they are known (winit's
    /// `HoveredFile`).
    Files(Vec<std::path::PathBuf>),
    /// The pointer moved over the window (`dragMoveEvent`).
    Over(Position),
    /// The drag left the window or was cancelled (`dragLeaveEvent`).
    Leave,
    /// The drag was let go over the window (`dropEvent`), with the client
    /// formats and files it carried.
    Drop {
        /// Where.
        at: Position,
        /// What: the [`CLIENT_FORMATS`] the source had, and the files.
        data: DragData,
        /// The drag is this window's own (see [`TargetEvent::Enter`]).
        own: bool,
    },
}

/// How a drag this window started ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceEnd {
    /// Another program took it.
    Dropped,
    /// Let go where nothing took it, or cancelled.
    Cancelled,
    /// Let go over this window: the window's own drop handling has it.
    OverOwnWindow,
}

/// Called from the drag-and-drop thread when there is something to read:
/// the window asks for a repaint.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Drag and drop with other programs for one window.
pub struct OsDnd {
    inner: platform::Backend,
}

impl OsDnd {
    /// Starts drag and drop for the window, or `None` where this crate has
    /// no backend or the window system refused. On macOS it must be called
    /// on the main thread.
    ///
    /// On Windows this takes over winit's drop target; files still arrive,
    /// as [`TargetEvent::Files`] and [`TargetEvent::Drop`].
    pub fn attach(
        window: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
        waker: Waker,
    ) -> Option<Self> {
        let display = window.display_handle().ok()?.as_raw();
        let window = window.window_handle().ok()?.as_raw();
        platform::Backend::attach(window, Some(display), waker).map(|inner| Self { inner })
    }

    /// [`OsDnd::attach`] for a window known by its raw handle: an X11
    /// window id (Xlib or XCB), a Win32 `HWND` or an AppKit `NSView`. The
    /// window must outlive the returned value.
    ///
    /// A Wayland window needs its display too: see [`OsDnd::attach`].
    pub fn attach_raw(window: raw_window_handle::RawWindowHandle, waker: Waker) -> Option<Self> {
        platform::Backend::attach(window, None, waker).map(|inner| Self { inner })
    }

    /// What happened over the window since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        self.inner.take_events()
    }

    /// Whether a drop where the pointer now is would be taken: the answer
    /// the source gets for the next position (its cursor).
    pub fn set_accepting(&mut self, accept: bool) {
        self.inner.set_accepting(accept);
    }

    /// The window's scale factor (physical pixels per logical one). Wayland
    /// reports a drag's position in the surface's logical units; the other
    /// window systems in physical pixels, and ignore this.
    pub fn set_scale(&mut self, scale: f32) {
        self.inner.set_scale(scale);
    }

    /// Starts handing `data` to other programs: the pointer, with the
    /// button held, has left the window carrying it. The window's own drag
    /// goes on; it hears how this ended from [`OsDnd::take_source_end`].
    pub fn start_drag(&mut self, data: DragData) -> bool {
        self.inner.start_drag(data)
    }

    /// Whether the window still hears the pointer's button during a drag
    /// out (X11: winit keeps the grab). Where it does not (Windows, macOS),
    /// the window has to be told the button went up when the drag ends.
    pub fn hears_release(&self) -> bool {
        self.inner.hears_release()
    }

    /// A drag started by [`OsDnd::start_drag`] is still going.
    pub fn dragging(&self) -> bool {
        self.inner.dragging()
    }

    /// Whether the top window under the pointer is this one: `Some(false)`
    /// when another program's window covers the spot, even inside this
    /// window's rectangle. `None` where the window system cannot say
    /// (Wayland, no backend); the caller then goes by the window's rect.
    pub fn pointer_over_own_window(&self) -> Option<bool> {
        self.inner.pointer_over_own_window()
    }

    /// How the last drag ended, once.
    pub fn take_source_end(&mut self) -> Option<SourceEnd> {
        self.inner.take_source_end()
    }
}

impl std::fmt::Debug for OsDnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OsDnd").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_replaces_and_keeps_order() {
        let mut d = DragData::new(RUNDOWN_ITEM, "<items/>");
        d.set(RUNDOWN_CLONE, "1");
        d.set(RUNDOWN_ITEM, "<items></items>");
        assert_eq!(d.mime_types(), vec![RUNDOWN_ITEM, RUNDOWN_CLONE]);
        assert_eq!(d.text(RUNDOWN_ITEM).as_deref(), Some("<items></items>"));
        assert!(!d.has(LIBRARY_ITEM));
    }

    #[test]
    fn padding_after_the_text_is_dropped() {
        assert_eq!(trim_nul(b"abc\0\0\0"), b"abc");
        assert_eq!(trim_nul(b"\0"), b"");
        assert_eq!(trim_nul(b"a\0b"), b"a\0b");
    }
}
