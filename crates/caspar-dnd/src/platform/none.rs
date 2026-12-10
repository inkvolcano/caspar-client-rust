//! Anything without a backend (not Windows, X11 or macOS): drags stay in
//! the window.

use crate::{DragData, SourceEnd, TargetEvent, Waker};

pub struct Backend;

impl Backend {
    pub fn attach(_window: raw_window_handle::RawWindowHandle, _waker: Waker) -> Option<Self> {
        None
    }
    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        Vec::new()
    }
    pub fn set_accepting(&mut self, _accept: bool) {}
    pub fn start_drag(&mut self, _data: DragData) -> bool {
        false
    }
    /// The window hears the button go up during a drag out (no drags out).
    pub fn hears_release(&self) -> bool {
        false
    }

    pub fn dragging(&self) -> bool {
        false
    }
    pub fn take_source_end(&mut self) -> Option<SourceEnd> {
        None
    }
}
