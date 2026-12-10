//! macOS: the window level of a modal dialog, as `QCocoaWindow::windowLevel`
//! puts every application-modal window at `NSModalPanelWindowLevel`.

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSModalPanelWindowLevel, NSNormalWindowLevel, NSView, NSWindow};
use raw_window_handle::RawWindowHandle;

fn window(handle: RawWindowHandle) -> Option<Retained<NSWindow>> {
    MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = handle else {
        return None;
    };
    // SAFETY: winit gives the NSView of a window that is open (the caller
    // got the handle from the live window this pass, on the main thread);
    // the view is only borrowed for `window`, which retains its result.
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

pub fn set_dialog(dialog: RawWindowHandle, _owner: RawWindowHandle, modal: bool) -> bool {
    let Some(dialog) = window(dialog) else {
        return false;
    };
    dialog.setLevel(if modal {
        NSModalPanelWindowLevel
    } else {
        NSNormalWindowLevel
    });
    true
}

pub fn set_input_enabled(_window: RawWindowHandle, _enabled: bool) -> bool {
    false
}
