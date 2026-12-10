//! Owner windows for viewports (caspar-client-rust patch, see
//! `third_party/README.md`).
//!
//! egui's `ViewportBuilder` has no owner or parent window, so a viewport
//! opened as a dialog is a free-standing top-level window: on Windows it
//! gets its own taskbar button and falls behind the main window when that is
//! clicked. Qt dialogs are owned by the window that opened them. This module
//! lets the application name a viewport's owner before the window is created,
//! and look up the native window of any viewport (for OS calls such as
//! `EnableWindow` while a modal dialog is open).
//!
//! The owner is applied when the window is created: on Windows as
//! `WindowAttributesExtWindows::with_owner_window`. Other platforms have no
//! creation-time owner in winit 0.30; the application sets it afterwards from
//! [`window`] (X11 `WM_TRANSIENT_FOR`, macOS child window).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use egui::ViewportId;
use winit::window::Window;

#[derive(Default)]
struct Registry {
    owners: HashMap<ViewportId, ViewportId>,
    windows: HashMap<ViewportId, Weak<Window>>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let mut guard = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Registry::default))
}

/// Names `owner` as the window that owns `child`'s window, or forgets the
/// owner with `None`. Takes effect when `child`'s window is created, so call
/// it before the viewport is first shown.
pub fn set_owner(child: ViewportId, owner: Option<ViewportId>) {
    with(|r| match owner {
        Some(owner) => {
            r.owners.insert(child, owner);
        }
        None => {
            r.owners.remove(&child);
        }
    });
}

/// The owner named for `child`, if any.
pub fn owner(child: ViewportId) -> Option<ViewportId> {
    with(|r| r.owners.get(&child).copied())
}

/// The native window of a viewport while it is open.
pub fn window(id: ViewportId) -> Option<Arc<Window>> {
    with(|r| r.windows.get(&id).and_then(Weak::upgrade))
}

/// The viewports that have a native window now.
pub fn open_viewports() -> Vec<ViewportId> {
    with(|r| {
        r.windows.retain(|_, w| w.strong_count() > 0);
        r.windows.keys().copied().collect()
    })
}

/// Records a viewport's freshly created window.
pub(crate) fn created(id: ViewportId, window: &Arc<Window>) {
    with(|r| {
        r.windows.retain(|_, w| w.strong_count() > 0);
        r.windows.insert(id, Arc::downgrade(window));
    });
}

/// Applies the owner named for `id` to the attributes of its new window.
pub(crate) fn apply_owner(
    id: ViewportId,
    attributes: winit::window::WindowAttributes,
) -> winit::window::WindowAttributes {
    let Some(owner) = owner(id).and_then(window) else {
        return attributes;
    };
    apply_owner_window(attributes, &owner)
}

#[cfg(target_os = "windows")]
fn apply_owner_window(
    attributes: winit::window::WindowAttributes,
    owner: &Window,
) -> winit::window::WindowAttributes {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use winit::platform::windows::WindowAttributesExtWindows as _;
    match owner.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => attributes.with_owner_window(handle.hwnd.get()),
        _ => attributes,
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_owner_window(
    attributes: winit::window::WindowAttributes,
    _owner: &Window,
) -> winit::window::WindowAttributes {
    attributes
}
