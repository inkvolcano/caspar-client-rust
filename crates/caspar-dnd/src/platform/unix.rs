//! Linux and the BSDs: X11 or Wayland, whichever the window is on.

use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use super::{wayland, x11};
use crate::{DragData, SourceEnd, TargetEvent, Waker};

pub enum Backend {
    X11(x11::Backend),
    Wayland(wayland::Backend),
}

impl Backend {
    pub fn attach(
        window: RawWindowHandle,
        display: Option<RawDisplayHandle>,
        waker: Waker,
    ) -> Option<Self> {
        match (window, display) {
            (RawWindowHandle::Wayland(_), Some(display)) => {
                wayland::Backend::attach(window, display, waker).map(Self::Wayland)
            }
            (RawWindowHandle::Wayland(_), None) => None,
            _ => x11::Backend::attach(window, waker).map(Self::X11),
        }
    }

    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        match self {
            Self::X11(b) => b.take_events(),
            Self::Wayland(b) => b.take_events(),
        }
    }

    pub fn set_accepting(&mut self, accept: bool) {
        match self {
            Self::X11(b) => b.set_accepting(accept),
            Self::Wayland(b) => b.set_accepting(accept),
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        if let Self::Wayland(b) = self {
            b.set_scale(scale);
        }
    }

    pub fn start_drag(&mut self, data: DragData) -> bool {
        match self {
            Self::X11(b) => b.start_drag(data),
            Self::Wayland(b) => b.start_drag(data),
        }
    }

    pub fn dragging(&self) -> bool {
        match self {
            Self::X11(b) => b.dragging(),
            Self::Wayland(b) => b.dragging(),
        }
    }

    /// X11: winit keeps the implicit grab and hears the release. Wayland:
    /// the compositor's drag has the pointer.
    pub fn hears_release(&self) -> bool {
        matches!(self, Self::X11(_))
    }

    pub fn pointer_over_own_window(&self) -> Option<bool> {
        match self {
            Self::X11(b) => b.pointer_over_own_window(),
            // Wayland keeps the pointer on the surface that has the button
            // and never says what is under it.
            Self::Wayland(_) => None,
        }
    }

    pub fn take_source_end(&mut self) -> Option<SourceEnd> {
        match self {
            Self::X11(b) => b.take_source_end(),
            Self::Wayland(b) => b.take_source_end(),
        }
    }
}
