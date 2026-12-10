//! The system clipboard as Qt reads and writes it (item 281), so rundown
//! rows copied in the C++ client paste in this one and back.
//!
//! What both clients put there: the C++ `RundownTreeBaseWidget::copySelectedItems`
//! calls `QClipboard::setText` with the rundown XML, and pastes from
//! `QClipboard::text()`. Nothing else: no custom MIME type. So the system
//! clipboard carries plain text on every OS, and the only rules to follow
//! are Qt's own conversions of that text:
//!
//! - Windows (`QWindowsMimeText`, Qt 6.4 `qwindowsmime.cpp`): writing puts a
//!   `\r` before every `\n` that has none (`CF_UNICODETEXT`); reading stops
//!   at the first NUL and turns every `\r\n` back into `\n`. Without this the
//!   Rust client wrote bare `\n` (Notepad and other Windows programs show one
//!   line) and kept the C++ client's `\r` in what it pasted.
//! - X11: Qt offers and asks `UTF8_STRING` / `text/plain;charset=utf-8`, as
//!   arboard does. No conversion.
//! - macOS: `public.utf8-plain-text`; the pasteboard converts between the
//!   string types. No conversion.
//! - Wayland: Qt uses the compositor's `wl_data_device` with its own window.
//!   The window copies there too ([`ClipboardBridge`]), and a paste key uses
//!   the text the window was handed with it, so a compositor without the
//!   data-control protocol (GNOME) still works.
//!
//! Library rows and dragged rundown rows travel between the clients only by
//! drag and drop (`application/library-item`, `application/rundown-item`),
//! which winit cannot offer or accept between programs; see
//! `docs/parity/clipboard.md`.

use std::sync::{Arc, Mutex};

/// `QWindowsMimeText::convertFromMime` for `CF_UNICODETEXT`.
pub fn qt_windows_to_os(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 40 + 3);
    let mut cr = false;
    for c in text.chars() {
        if c == '\r' {
            cr = true;
        } else {
            if c == '\n' && !cr {
                out.push('\r');
            }
            cr = false;
        }
        out.push(c);
    }
    out
}

/// `QWindowsMimeText::convertToMime` for `CF_UNICODETEXT`:
/// `QString::fromWCharArray` (to the first NUL), then `\r\n` -> `\n`.
pub fn qt_windows_from_os(text: &str) -> String {
    let text = text.split('\0').next().unwrap_or_default();
    text.replace("\r\n", "\n")
}

/// The text to give the system clipboard for `text`, on this OS.
pub fn to_os(text: &str) -> String {
    if cfg!(windows) {
        qt_windows_to_os(text)
    } else {
        text.to_string()
    }
}

/// What `QClipboard::text()` gives for the system clipboard's `text`.
pub fn from_os(text: &str) -> String {
    if cfg!(windows) {
        qt_windows_from_os(text)
    } else {
        text.to_string()
    }
}

/// Whether the window runs as a Wayland client (winit picks Wayland when
/// `WAYLAND_DISPLAY` is set).
pub fn wayland_session() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// What the rundowns' clipboard and the window pass each other in a frame.
#[derive(Debug, Default)]
pub struct ClipboardBridge {
    /// The text a paste key brought with it this frame (egui-winit read the
    /// system clipboard for it), already as `QClipboard::text()` gives it.
    paste: Mutex<Option<String>>,
    /// Rundown text copied this frame, for the window to copy as well.
    copied: Mutex<Option<String>>,
}

impl ClipboardBridge {
    /// A bridge to share between the rundowns and the window.
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    /// The window got a paste key carrying `text`.
    pub fn offer_paste(&self, text: Option<&str>) {
        if let Ok(mut paste) = self.paste.lock() {
            *paste = text.map(from_os);
        }
    }

    /// The text of this frame's paste key, if there was one.
    pub fn paste(&self) -> Option<String> {
        self.paste.lock().ok()?.clone()
    }

    /// The rundowns copied `text`.
    pub fn copied(&self, text: &str) {
        if let Ok(mut copied) = self.copied.lock() {
            *copied = Some(text.to_string());
        }
    }

    /// What the rundowns copied since the last call.
    pub fn take_copied(&self) -> Option<String> {
        self.copied.lock().ok()?.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_line_ends_as_qt_writes_them() {
        assert_eq!(qt_windows_to_os("<a>\n<b/>\n</a>"), "<a>\r\n<b/>\r\n</a>");
        // A \n already after a \r gets no second one.
        assert_eq!(qt_windows_to_os("x\r\ny"), "x\r\ny");
        assert_eq!(qt_windows_to_os("x\r\r\ny"), "x\r\r\ny");
        // A lone \r stays; the \n after another character gets one.
        assert_eq!(qt_windows_to_os("x\ry\nz"), "x\ry\r\nz");
        assert_eq!(qt_windows_to_os("\n\n"), "\r\n\r\n");
        assert_eq!(qt_windows_to_os(""), "");
    }

    #[test]
    fn windows_line_ends_as_qt_reads_them() {
        assert_eq!(qt_windows_from_os("<a>\r\n<b/>\r\n</a>"), "<a>\n<b/>\n</a>");
        assert_eq!(qt_windows_from_os("x\ry\r\r\nz"), "x\ry\r\nz");
        assert_eq!(qt_windows_from_os("ab\0cd"), "ab");
    }

    #[test]
    fn a_round_trip_through_windows_gives_the_text_back() {
        for text in ["<items>\n  <item/>\n</items>\n", "one line", "a\r\nb"] {
            let back = qt_windows_from_os(&qt_windows_to_os(text));
            assert_eq!(back, text.replace("\r\n", "\n"));
        }
    }

    #[test]
    fn the_bridge_hands_over_once() {
        let bridge = ClipboardBridge::new();
        bridge.copied("<items/>");
        assert_eq!(bridge.take_copied().as_deref(), Some("<items/>"));
        assert_eq!(bridge.take_copied(), None);
        bridge.offer_paste(Some("<items/>"));
        assert_eq!(bridge.paste().as_deref(), Some("<items/>"));
        bridge.offer_paste(None);
        assert_eq!(bridge.paste(), None);
    }
}
