//! X11: the hints Qt's xcb plugin sets on a dialog (`QXcbWindow`):
//! `WM_TRANSIENT_FOR` the parent, `_NET_WM_WINDOW_TYPE_DIALOG`, and
//! `_NET_WM_STATE_MODAL` for a modal one, sent to the window manager as a
//! `_NET_WM_STATE` client message because the window is already mapped.
//! Wayland windows (and XWayland ones seen through a Wayland handle) are
//! left alone.

use std::sync::OnceLock;

use raw_window_handle::RawWindowHandle;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

fn xid(handle: RawWindowHandle) -> Option<Window> {
    match handle {
        RawWindowHandle::Xlib(h) => Window::try_from(h.window).ok(),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    }
}

fn connection() -> Option<&'static (RustConnection, usize)> {
    static CONNECTION: OnceLock<Option<(RustConnection, usize)>> = OnceLock::new();
    CONNECTION
        .get_or_init(|| RustConnection::connect(None).ok())
        .as_ref()
}

fn atom(conn: &RustConnection, name: &str) -> Option<u32> {
    Some(
        conn.intern_atom(false, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom,
    )
}

pub fn set_dialog(dialog: RawWindowHandle, owner: RawWindowHandle, modal: bool) -> bool {
    let (Some(dialog), Some(owner)) = (xid(dialog), xid(owner)) else {
        return false;
    };
    let Some((conn, screen)) = connection() else {
        return false;
    };
    set_dialog_on(conn, *screen, dialog, owner, modal).is_some()
}

fn set_dialog_on(
    conn: &RustConnection,
    screen: usize,
    dialog: Window,
    owner: Window,
    modal: bool,
) -> Option<()> {
    conn.change_property32(
        PropMode::REPLACE,
        dialog,
        AtomEnum::WM_TRANSIENT_FOR,
        AtomEnum::WINDOW,
        &[owner],
    )
    .ok()?;
    let window_type = atom(conn, "_NET_WM_WINDOW_TYPE")?;
    let dialog_type = atom(conn, "_NET_WM_WINDOW_TYPE_DIALOG")?;
    conn.change_property32(
        PropMode::REPLACE,
        dialog,
        window_type,
        AtomEnum::ATOM,
        &[dialog_type],
    )
    .ok()?;
    if modal {
        let state = atom(conn, "_NET_WM_STATE")?;
        let modal_state = atom(conn, "_NET_WM_STATE_MODAL")?;
        // _NET_WM_STATE_ADD, the state, no second state, source: application.
        let event = ClientMessageEvent::new(32, dialog, state, [1, modal_state, 0, 1, 0]);
        let root = conn.setup().roots.get(screen)?.root;
        conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )
        .ok()?;
    }
    conn.flush().ok()?;
    Some(())
}

pub fn set_input_enabled(_window: RawWindowHandle, _enabled: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};

    /// Needs an X server (`DISPLAY`); skipped without one.
    #[test]
    fn a_dialog_names_its_owner_and_is_a_dialog() {
        let Some((conn, screen)) = connection() else {
            eprintln!("no X display: skipped");
            return;
        };
        let root = conn.setup().roots[*screen].root;
        let make = || {
            let id = conn.generate_id().unwrap();
            conn.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                id,
                root,
                0,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new(),
            )
            .unwrap();
            id
        };
        let (owner, dialog) = (make(), make());
        let handle = |w: Window| {
            RawWindowHandle::Xlib(raw_window_handle::XlibWindowHandle::new(u64::from(w)))
        };
        assert!(set_dialog(handle(dialog), handle(owner), true));
        let transient = conn
            .get_property(
                false,
                dialog,
                AtomEnum::WM_TRANSIENT_FOR,
                AtomEnum::WINDOW,
                0,
                1,
            )
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(
            transient.value32().unwrap().collect::<Vec<_>>(),
            vec![owner]
        );
        let window_type = atom(conn, "_NET_WM_WINDOW_TYPE").unwrap();
        let types = conn
            .get_property(false, dialog, window_type, AtomEnum::ATOM, 0, 4)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(
            types.value32().unwrap().collect::<Vec<_>>(),
            vec![atom(conn, "_NET_WM_WINDOW_TYPE_DIALOG").unwrap()]
        );
        // Not an X window: nothing happens.
        let wayland = RawWindowHandle::Wayland(raw_window_handle::WaylandWindowHandle::new(
            std::ptr::NonNull::dangling(),
        ));
        assert!(!set_dialog(wayland, handle(owner), true));
    }
}
