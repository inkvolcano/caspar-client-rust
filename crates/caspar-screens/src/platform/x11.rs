//! X11: RandR monitors and `_NET_WORKAREA`, as Qt's xcb plugin does
//! (`QXcbScreen`, `QXcbVirtualDesktop::workArea`). Under Wayland, where
//! winit runs natively whenever `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` is
//! set, nothing says where a window or a screen is, so there is no answer.

use crate::{Rect, Screen, Screens, Units};
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};

/// winit's choice in `EventLoop::new`: Wayland first when it is there.
fn under_wayland() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|v| std::env::var(v).is_ok_and(|s| !s.is_empty()))
}

pub fn query() -> Option<Screens> {
    if under_wayland() {
        return None;
    }
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root_screen = conn.setup().roots.get(screen_num)?;
    let root = root_screen.root;
    let whole_root = Rect::new(
        0,
        0,
        i32::from(root_screen.width_in_pixels),
        i32::from(root_screen.height_in_pixels),
    );
    let work_area = work_area(&conn, root);
    let scale = scale_factor(&conn, root);
    // QXcbVirtualDesktop::availableGeometry: the work area cut to the screen,
    // or the whole screen when the window manager sets none.
    let available = |geometry: Rect| match work_area {
        Some(area) if area.width >= 0 && area.height >= 0 => area.intersected(&geometry),
        _ => geometry,
    };

    let monitors = conn
        .randr_get_monitors(root, true)
        .ok()
        .and_then(|cookie| cookie.reply().ok());
    let screens: Vec<Screen> = match monitors {
        Some(reply) if !reply.monitors.is_empty() => reply
            .monitors
            .iter()
            .map(|m| {
                let geometry = Rect::new(
                    i32::from(m.x),
                    i32::from(m.y),
                    i32::from(m.width),
                    i32::from(m.height),
                );
                let name = conn
                    .get_atom_name(m.name)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                    .unwrap_or_default();
                Screen {
                    name,
                    geometry,
                    available: available(geometry),
                    scale,
                    primary: m.primary,
                }
            })
            .collect(),
        _ => vec![Screen {
            name: String::new(),
            geometry: whole_root,
            available: available(whole_root),
            scale,
            primary: true,
        }],
    };
    Some(Screens {
        screens,
        units: Units::Physical,
    })
}

fn atom(conn: &impl Connection, name: &[u8]) -> Option<u32> {
    let atom = conn.intern_atom(true, name).ok()?.reply().ok()?.atom;
    (atom != 0).then_some(atom)
}

/// `QXcbVirtualDesktop::getWorkArea`: the first four CARDINALs of
/// `_NET_WORKAREA` on the root window (desktop 0's work area).
fn work_area(conn: &impl Connection, root: Window) -> Option<Rect> {
    let net_workarea = atom(conn, b"_NET_WORKAREA")?;
    let reply = conn
        .get_property(false, root, net_workarea, AtomEnum::CARDINAL, 0, 4)
        .ok()?
        .reply()
        .ok()?;
    let v: Vec<u32> = reply.value32()?.collect();
    if v.len() < 4 {
        return None;
    }
    Some(Rect::new(
        v[0] as i32,
        v[1] as i32,
        v[2] as i32,
        v[3] as i32,
    ))
}

/// The scale winit gives windows on X11: `WINIT_X11_SCALE_FACTOR` when it is
/// a number, else `Xft.dpi` / 96 from the resource database. (winit's last
/// resort, a guess from the monitor's size in millimetres, is not repeated:
/// the scale is only for information here.)
fn scale_factor(conn: &impl Connection, root: Window) -> Option<f64> {
    if let Some(forced) = std::env::var("WINIT_X11_SCALE_FACTOR")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|f| *f > 0.0)
    {
        return Some(forced);
    }
    let reply = conn
        .get_property(
            false,
            root,
            AtomEnum::RESOURCE_MANAGER,
            AtomEnum::STRING,
            0,
            100_000_000,
        )
        .ok()?
        .reply()
        .ok()?;
    xft_dpi(&String::from_utf8_lossy(&reply.value)).map(|dpi| dpi / 96.0)
}

/// `Xft.dpi` from an X resource database string.
fn xft_dpi(resources: &str) -> Option<f64> {
    resources.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == "Xft.dpi")
            .then(|| value.trim().parse::<f64>().ok())
            .flatten()
            .filter(|d| *d > 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::xft_dpi;

    // difference: screens/x11-scale-factor
    #[test]
    fn reads_xft_dpi() {
        assert_eq!(xft_dpi("Xft.antialias:\t1\nXft.dpi:\t144\n"), Some(144.0));
        assert_eq!(xft_dpi("Xcursor.size: 24"), None);
    }

    // difference: screens/wayland-has-no-answer
    #[test]
    fn under_wayland_there_is_no_answer() {
        // Only this test in the crate reads these variables.
        let saved = std::env::var_os("WAYLAND_DISPLAY");
        std::env::set_var("WAYLAND_DISPLAY", "wayland-0");
        assert!(super::under_wayland());
        assert!(crate::query().is_none());
        match saved {
            Some(v) => std::env::set_var("WAYLAND_DISPLAY", v),
            None => std::env::remove_var("WAYLAND_DISPLAY"),
        }
    }
}
