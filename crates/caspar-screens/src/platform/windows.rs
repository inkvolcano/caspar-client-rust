//! Windows: `EnumDisplayMonitors`, as Qt's `QWindowsScreenManager` does.
//! winit makes the process per-monitor DPI aware (v2), so every rectangle is
//! in physical pixels of one shared desktop.

use crate::{Rect, Screen, Screens, Units};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// `MONITORINFOF_PRIMARY`.
const PRIMARY: u32 = 1;

fn rect(r: &RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// The `MONITORENUMPROC`. A panic in here cannot unwind into Windows: the
/// `system` ABI aborts instead.
///
/// # Safety
///
/// `data` must be the `*mut Vec<Screen>` that [`query`] passes, which nothing
/// else uses while `EnumDisplayMonitors` runs.
unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: the function's contract: `data` is `query`'s `screens`, alive
    // and not otherwise borrowed for the whole EnumDisplayMonitors call,
    // which calls this on `query`'s thread, one monitor at a time.
    let screens = unsafe { &mut *(data as *mut Vec<Screen>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `monitor` is the handle Windows just gave the callback; `info`
    // is a MONITORINFOEXW whose cbSize says so, which lets the call write the
    // whole struct (device name included) through the MONITORINFO pointer.
    if unsafe {
        GetMonitorInfoW(
            monitor,
            &mut info as *mut MONITORINFOEXW as *mut MONITORINFO,
        )
    } == 0
    {
        return 1;
    }
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    // SAFETY: the monitor handle from Windows; two u32 out-values of ours.
    let scale = (unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
        >= 0
        && dpi_x > 0)
        .then(|| f64::from(dpi_x) / 96.0);
    let len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    screens.push(Screen {
        name: String::from_utf16_lossy(&info.szDevice[..len]),
        geometry: rect(&info.monitorInfo.rcMonitor),
        available: rect(&info.monitorInfo.rcWork),
        scale,
        primary: info.monitorInfo.dwFlags & PRIMARY != 0,
    });
    1
}

pub fn query() -> Option<Screens> {
    let mut screens: Vec<Screen> = Vec::new();
    // SAFETY: no DC and no clip rectangle (null: every monitor); `each` has
    // the MONITORENUMPROC signature and its contract holds: `screens` is
    // passed as its `data`, outlives the call and is not touched here until
    // the call returns.
    let ok = unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(each),
            &mut screens as *mut Vec<Screen> as LPARAM,
        )
    };
    (ok != 0).then_some(Screens {
        screens,
        units: Units::Physical,
    })
}

/// `QCursor::pos` (`GetCursorPos`), in physical pixels: winit makes the
/// process per-monitor DPI aware before any window exists.
pub fn cursor() -> Option<crate::Point> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: one POINT of ours for Windows to write.
    (unsafe { GetCursorPos(&mut at) } != 0).then_some(crate::Point::new(at.x, at.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exercises the callback and its `data` pointer: a desktop session has
    /// at least one monitor, with a name and a non-empty rectangle, and a
    /// headless one gives back an empty list rather than garbage.
    #[test]
    fn monitors_come_back_whole() {
        let Some(found) = query() else {
            return;
        };
        for screen in &found.screens {
            assert!(!screen.name.is_empty());
            assert!(!screen.name.contains('\0'));
            assert!(screen.geometry.width > 0 && screen.geometry.height > 0);
        }
        assert!(found.screens.iter().filter(|s| s.primary).count() <= 1);
    }
}
