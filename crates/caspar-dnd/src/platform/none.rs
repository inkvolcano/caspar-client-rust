//! macOS (and anything else): no backend yet. `NSDraggingSession` /
//! `NSDraggingDestination` on winit's `NSView` would be the way (EL-14b).

use crate::{DragData, SourceEnd, TargetEvent, Waker};

pub struct Backend;

impl Backend {
    pub fn attach(
        _window: raw_window_handle::RawWindowHandle,
        _display: Option<raw_window_handle::RawDisplayHandle>,
        _waker: Waker,
    ) -> Option<Self> {
        None
    }
    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        Vec::new()
    }
    pub fn set_accepting(&mut self, _accept: bool) {}
    pub fn set_scale(&mut self, _scale: f32) {}
    pub fn start_drag(&mut self, _data: DragData) -> bool {
        false
    }
    pub fn dragging(&self) -> bool {
        false
    }
    pub fn pointer_over_own_window(&self) -> Option<bool> {
        None
    }
    pub fn take_source_end(&mut self) -> Option<SourceEnd> {
        None
    }
}
