//! Windows: `EnumDisplayMonitors`, as Qt's `QWindowsScreenManager` does.
//! winit makes the process per-monitor DPI aware (v2), so every rectangle is
//! in physical pixels of one shared desktop.

use crate::{Rect, Screen, Screens, Units};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

/// `MONITORINFOF_PRIMARY`.
const PRIMARY: u32 = 1;

fn rect(r: &RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<Screen>` that `query` passed in, alive
    // for the whole EnumDisplayMonitors call.
    let screens = unsafe { &mut *(data as *mut Vec<Screen>) };
    // SAFETY: plain C structs; all-zero is a valid value.
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` is a MONITORINFOEXW with cbSize set, as the call asks.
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
    // SAFETY: valid monitor handle and out pointers.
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
    // SAFETY: the callback only touches `screens` while the call runs.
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
