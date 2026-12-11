//! The cursor pictures Qt draws itself, and the X11 `WM_CLASS` Qt sets
//! (item 383 follow-up, `docs/parity/window-chrome.md`).
//!
//! winit shows system cursors only. Where Qt uses its own pictures the
//! window shows them here:
//!
//! - **Windows**: Qt ships PNGs for the split, open/closed hand and drag
//!   cursors (`qtbase/src/plugins/platforms/windows/images`, 32/48/64 px,
//!   picked by the system cursor size). The window is subclassed: while the
//!   frame asks for one of those shapes, `WM_SETCURSOR` sets Qt's picture.
//! - **X11**: Qt asks the cursor theme for "dnd-move" before "move" for a
//!   move drag; winit asks for "move" only. While a move drag is shown the
//!   window's cursor is set to the theme's "dnd-move". `WM_CLASS` is set to
//!   Qt's (instance = executable name, class = "CasparCG Client"), which egui
//!   cannot give winit.
//!
//! [`NativeCursors::frame`] runs at the end of every frame with the cursor
//! the frame asked for.

use eframe::egui::CursorIcon;

/// A cursor Qt draws from its own picture on Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QtPicture {
    /// `Qt::SplitHCursor`.
    SplitH,
    /// `Qt::SplitVCursor`.
    SplitV,
    /// `Qt::OpenHandCursor`.
    OpenHand,
    /// `Qt::ClosedHandCursor`.
    ClosedHand,
    /// `Qt::DragCopyCursor`.
    DragCopy,
    /// `Qt::DragMoveCursor`.
    DragMove,
}

impl QtPicture {
    /// Every picture.
    pub const ALL: [QtPicture; 6] = [
        QtPicture::SplitH,
        QtPicture::SplitV,
        QtPicture::OpenHand,
        QtPicture::ClosedHand,
        QtPicture::DragCopy,
        QtPicture::DragMove,
    ];

    /// The picture for the egui cursor [`caspar_common::cursor::QtCursor`]
    /// gives that Qt shape.
    pub fn from_egui(icon: CursorIcon) -> Option<QtPicture> {
        Some(match icon {
            CursorIcon::ResizeColumn => QtPicture::SplitH,
            CursorIcon::ResizeRow => QtPicture::SplitV,
            CursorIcon::Grab => QtPicture::OpenHand,
            CursorIcon::Grabbing => QtPicture::ClosedHand,
            CursorIcon::Copy => QtPicture::DragCopy,
            CursorIcon::Move => QtPicture::DragMove,
            _ => return None,
        })
    }

    #[cfg(windows)]
    fn index(self) -> usize {
        self as usize
    }
}

/// One of Qt's PNG cursors: `QWindowsCustomPngCursor`.
#[derive(Clone, Copy, Debug)]
pub struct PngCursor {
    /// The shape.
    pub picture: QtPicture,
    /// The cursor size it is drawn for.
    pub size: u32,
    /// The PNG.
    pub png: &'static [u8],
    /// The hot spot.
    pub hot_spot: (u32, u32),
}

macro_rules! png {
    ($picture:ident, $size:literal, $file:literal, $x:literal, $y:literal) => {
        PngCursor {
            picture: QtPicture::$picture,
            size: $size,
            png: include_bytes!(concat!("../assets/qt-cursors/", $file)),
            hot_spot: ($x, $y),
        }
    };
}

/// `QWindowsCursor::customCursor`'s table (Qt 6.4), the same files and hot
/// spots.
pub const PNG_CURSORS: [PngCursor; 18] = [
    png!(SplitV, 32, "splitvcursor_32.png", 11, 11),
    png!(SplitV, 48, "splitvcursor_48.png", 16, 17),
    png!(SplitV, 64, "splitvcursor_64.png", 22, 22),
    png!(SplitH, 32, "splithcursor_32.png", 11, 11),
    png!(SplitH, 48, "splithcursor_48.png", 16, 17),
    png!(SplitH, 64, "splithcursor_64.png", 22, 22),
    png!(OpenHand, 32, "openhandcursor_32.png", 10, 12),
    png!(OpenHand, 48, "openhandcursor_48.png", 15, 16),
    png!(OpenHand, 64, "openhandcursor_64.png", 20, 24),
    png!(ClosedHand, 32, "closedhandcursor_32.png", 10, 12),
    png!(ClosedHand, 48, "closedhandcursor_48.png", 15, 16),
    png!(ClosedHand, 64, "closedhandcursor_64.png", 20, 24),
    png!(DragCopy, 32, "dragcopycursor_32.png", 0, 0),
    png!(DragCopy, 48, "dragcopycursor_48.png", 0, 0),
    png!(DragCopy, 64, "dragcopycursor_64.png", 0, 0),
    png!(DragMove, 32, "dragmovecursor_32.png", 0, 0),
    png!(DragMove, 48, "dragmovecursor_48.png", 0, 0),
    png!(DragMove, 64, "dragmovecursor_64.png", 0, 0),
];

/// The picture Qt picks for a system cursor size: the first of the
/// smallest size difference (`customCursor`'s loop).
pub fn best_fit(picture: QtPicture, cursor_size: u32) -> &'static PngCursor {
    let mut best: Option<&PngCursor> = None;
    let mut delta = u32::MAX;
    for c in PNG_CURSORS.iter().filter(|c| c.picture == picture) {
        let d = c.size.abs_diff(cursor_size);
        if d < delta {
            best = Some(c);
            delta = d;
            if d == 0 {
                break;
            }
        }
    }
    best.expect("every picture has a 32 px file")
}

/// A decoded cursor picture: straight-alpha RGBA rows, top to bottom.
pub struct Rgba {
    /// Width and height.
    pub size: (u32, u32),
    /// The pixels.
    pub pixels: Vec<u8>,
}

/// Decodes one of the PNGs.
pub fn decode(cursor: &PngCursor) -> Option<Rgba> {
    let image = image::load_from_memory_with_format(cursor.png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    Some(Rgba {
        size: image.dimensions(),
        pixels: image.into_raw(),
    })
}

/// Qt's X11 `WM_CLASS`: the instance is the resource name (`RESOURCE_NAME`,
/// else the file name `argv[0]` gives), the class the application name with
/// its first letter upper case (`QXcbIntegration::wmClass`).
pub fn qt_wm_class(argv0: &str, resource_name: Option<&str>) -> (String, String) {
    let instance = match resource_name {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => argv0.rsplit('/').next().unwrap_or(argv0).to_string(),
    };
    let mut class = crate::shell::APPLICATION_NAME.to_string();
    if let Some(first) = class.get(..1) {
        class = first.to_uppercase() + &class[1..];
    }
    (instance, class)
}

/// The platform side: nothing to do on macOS and Wayland (their cursors are
/// the ones Qt uses there).
#[derive(Default)]
pub struct NativeCursors {
    #[cfg(windows)]
    hwnd: Option<isize>,
    #[cfg(target_os = "linux")]
    x11: Option<x11::X11>,
    last: Option<QtPicture>,
}

impl NativeCursors {
    /// Takes the window from eframe (its creation context or a frame).
    pub fn install(window: &dyn raw_window_handle::HasWindowHandle) -> Self {
        // Only Windows and X11 fill anything in (the arms below).
        #[cfg_attr(target_os = "macos", allow(unused_imports))]
        use raw_window_handle::RawWindowHandle;
        #[cfg_attr(target_os = "macos", allow(unused_mut))]
        let mut out = Self::default();
        let Ok(handle) = window.window_handle() else {
            return out;
        };
        match handle.as_raw() {
            #[cfg(windows)]
            RawWindowHandle::Win32(h) => {
                let hwnd = h.hwnd.get();
                if win::install(hwnd) {
                    out.hwnd = Some(hwnd);
                }
            }
            #[cfg(target_os = "linux")]
            RawWindowHandle::Xlib(h) => {
                crate::qt_file_dialog::set_parent_window(h.window as u32);
                out.x11 = x11::X11::connect(h.window as u32);
            }
            #[cfg(target_os = "linux")]
            RawWindowHandle::Xcb(h) => {
                crate::qt_file_dialog::set_parent_window(h.window.get());
                out.x11 = x11::X11::connect(h.window.get());
            }
            _ => {}
        }
        out
    }

    /// The cursor the frame asked for, after every panel and dialog.
    pub fn frame(&mut self, icon: CursorIcon) {
        let picture = QtPicture::from_egui(icon);
        #[cfg(windows)]
        if let Some(hwnd) = self.hwnd {
            if picture != self.last {
                win::want(hwnd, picture);
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(x11) = self.x11.as_mut() {
            // winit sets "move" whenever the cursor changes to Move, after
            // this frame: set "dnd-move" on every frame of a move drag.
            if picture == Some(QtPicture::DragMove) {
                x11.dnd_move();
            }
        }
        self.last = picture;
    }
}

#[cfg(target_os = "linux")]
mod x11 {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, PropMode};
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    pub struct X11 {
        conn: RustConnection,
        window: u32,
        dnd_move: Option<u32>,
    }

    impl X11 {
        /// A second connection to the window's display; sets `WM_CLASS` as
        /// Qt does and loads the move-drag cursor.
        pub fn connect(window: u32) -> Option<X11> {
            let (conn, screen) = RustConnection::connect(None).ok()?;
            let argv0 = std::env::args().next().unwrap_or_default();
            let resource = std::env::var("RESOURCE_NAME").ok();
            let (instance, class) = super::qt_wm_class(&argv0, resource.as_deref());
            let value = format!("{instance}\0{class}\0");
            conn.change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                value.as_bytes(),
            )
            .ok()?;
            let db = x11rb::resource_manager::new_from_default(&conn).ok();
            let dnd_move = db
                .as_ref()
                .and_then(|db| x11rb::cursor::Handle::new(&conn, screen, db).ok())
                .and_then(|cookie| cookie.reply().ok())
                .and_then(|handle| {
                    // QXcbCursor: "dnd-move", then "move".
                    ["dnd-move", "move"].iter().find_map(|name| {
                        handle
                            .load_cursor(&conn, name)
                            .ok()
                            .filter(|c| *c != x11rb::NONE)
                    })
                });
            conn.flush().ok()?;
            Some(X11 {
                conn,
                window,
                dnd_move,
            })
        }

        pub fn dnd_move(&mut self) {
            if let Some(cursor) = self.dnd_move {
                let aux = ChangeWindowAttributesAux::new().cursor(cursor);
                let _ = self.conn.change_window_attributes(self.window, &aux);
                let _ = self.conn.flush();
            }
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // user32/gdi32/comctl32 calls: see docs/unsafe.md
mod win {
    use super::{best_fit, decode, QtPicture};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Mutex;

    type Hwnd = isize;
    type Handle = isize;

    const WM_SETCURSOR: u32 = 0x0020;
    const WM_APP_CURSOR: u32 = 0x8000 + 383;
    const HTCLIENT: isize = 1;
    const SM_CXCURSOR: i32 = 13;
    const SUBCLASS_ID: usize = 383;

    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: Handle,
        hbm_color: Handle,
    }

    #[repr(C)]
    struct BitmapV5Header {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_ppm: i32,
        y_ppm: i32,
        clr_used: u32,
        clr_important: u32,
        red_mask: u32,
        green_mask: u32,
        blue_mask: u32,
        alpha_mask: u32,
        cs_type: u32,
        endpoints: [i32; 9],
        gamma_red: u32,
        gamma_green: u32,
        gamma_blue: u32,
        intent: u32,
        profile_data: u32,
        profile_size: u32,
        reserved: u32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        fn SetCursor(cursor: Handle) -> Handle;
        fn CreateIconIndirect(info: *const IconInfo) -> Handle;
        fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn GetDpiForWindow(hwnd: Hwnd) -> u32;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn ScreenToClient(hwnd: Hwnd, point: *mut Point) -> i32;
        fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateDIBSection(
            hdc: Handle,
            info: *const BitmapV5Header,
            usage: u32,
            bits: *mut *mut c_void,
            section: Handle,
            offset: u32,
        ) -> Handle;
        fn CreateBitmap(w: i32, h: i32, planes: u32, bits: u32, data: *const c_void) -> Handle;
        fn DeleteObject(object: Handle) -> i32;
    }

    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(hwnd: Hwnd, proc: SubclassProc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    /// The shape the last frame asked for: 0 none, else `index + 1`.
    static WANTED: AtomicU8 = AtomicU8::new(0);
    /// Cursors made so far, by picture and system cursor size. Only touched
    /// on the window's thread; never freed (Qt keeps them for the process).
    static CURSORS: Mutex<Option<HashMap<(QtPicture, u32), Handle>>> = Mutex::new(None);

    pub fn install(hwnd: Hwnd) -> bool {
        // SAFETY: `hwnd` is eframe's live top-level window, on this (its)
        // thread; `proc` matches SUBCLASSPROC and lives for the program.
        unsafe { SetWindowSubclass(hwnd, proc, SUBCLASS_ID, 0) != 0 }
    }

    pub fn want(hwnd: Hwnd, picture: Option<QtPicture>) {
        WANTED.store(
            picture.map_or(0, |p| p.index() as u8 + 1),
            Ordering::Relaxed,
        );
        // winit sets its own cursor after this frame; this message comes
        // after that and puts Qt's picture back.
        // SAFETY: posting to our own window; no pointers are passed.
        unsafe {
            PostMessageW(hwnd, WM_APP_CURSOR, 0, 0);
        }
    }

    fn wanted() -> Option<QtPicture> {
        match WANTED.load(Ordering::Relaxed) {
            0 => None,
            n => QtPicture::ALL.get(n as usize - 1).copied(),
        }
    }

    /// True when the pointer is over the client area.
    fn pointer_inside(hwnd: Hwnd) -> bool {
        let mut p = Point { x: 0, y: 0 };
        let mut r = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: the out-pointers are locals that live across the calls.
        let read = unsafe {
            GetCursorPos(&mut p) != 0
                && ScreenToClient(hwnd, &mut p) != 0
                && GetClientRect(hwnd, &mut r) != 0
        };
        read && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
    }

    fn cursor(hwnd: Hwnd, picture: QtPicture) -> Option<Handle> {
        // SAFETY: plain queries on our own window.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXCURSOR, GetDpiForWindow(hwnd)) };
        let size = u32::try_from(size).unwrap_or(32);
        let mut cache = CURSORS.lock().ok()?;
        let cache = cache.get_or_insert_with(HashMap::new);
        if let Some(c) = cache.get(&(picture, size)) {
            return Some(*c);
        }
        let png = best_fit(picture, size);
        let image = decode(png)?;
        let c = create(&image, png.hot_spot)?;
        cache.insert((picture, size), c);
        Some(c)
    }

    /// `QWindowsCursor::createPixmapCursor`: a 32-bit colour bitmap with
    /// alpha and an empty mask.
    fn create(image: &super::Rgba, hot_spot: (u32, u32)) -> Option<Handle> {
        let (w, h) = image.size;
        let header = BitmapV5Header {
            size: std::mem::size_of::<BitmapV5Header>() as u32,
            width: w as i32,
            // Top-down rows.
            height: -(h as i32),
            planes: 1,
            bit_count: 32,
            compression: 3, // BI_BITFIELDS
            size_image: 0,
            x_ppm: 0,
            y_ppm: 0,
            clr_used: 0,
            clr_important: 0,
            red_mask: 0x00ff_0000,
            green_mask: 0x0000_ff00,
            blue_mask: 0x0000_00ff,
            alpha_mask: 0xff00_0000,
            cs_type: 0,
            endpoints: [0; 9],
            gamma_red: 0,
            gamma_green: 0,
            gamma_blue: 0,
            intent: 0,
            profile_data: 0,
            profile_size: 0,
            reserved: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: the header is complete and lives across the call; `bits`
        // receives the section's w*h*4 bytes, which we fill exactly once.
        let color = unsafe { CreateDIBSection(0, &header, 0, &mut bits, 0, 0) };
        if color == 0 || bits.is_null() {
            return None;
        }
        let bgra: Vec<u8> = image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        // SAFETY: the section holds w*h*4 bytes, and so does `bgra`.
        unsafe {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
        }
        // SAFETY: a monochrome bitmap with no initial data.
        let mask = unsafe { CreateBitmap(w as i32, h as i32, 1, 1, std::ptr::null()) };
        let info = IconInfo {
            f_icon: 0,
            x_hotspot: hot_spot.0,
            y_hotspot: hot_spot.1,
            hbm_mask: mask,
            hbm_color: color,
        };
        // SAFETY: both bitmaps are valid; the cursor copies them, so they are
        // deleted right after.
        let cursor = unsafe {
            let c = CreateIconIndirect(&info);
            DeleteObject(color);
            if mask != 0 {
                DeleteObject(mask);
            }
            c
        };
        (cursor != 0).then_some(cursor)
    }

    unsafe extern "system" fn proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
        _id: usize,
        _data: usize,
    ) -> isize {
        let ours = match msg {
            WM_SETCURSOR => (lparam & 0xffff) == HTCLIENT,
            WM_APP_CURSOR => pointer_inside(hwnd),
            _ => false,
        };
        if ours {
            // A panic must not unwind into Windows.
            let set = std::panic::catch_unwind(|| {
                wanted().and_then(|p| cursor(hwnd, p)).map(|c| {
                    // SAFETY: a cursor this module made and keeps alive.
                    unsafe { SetCursor(c) };
                })
            })
            .ok()
            .flatten();
            if set.is_some() {
                return 1;
            }
            if msg == WM_APP_CURSOR {
                return 0;
            }
        }
        // SAFETY: passing the message on, as every subclass must.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_picks_the_nearest_size_first_on_a_tie() {
        assert_eq!(best_fit(QtPicture::OpenHand, 32).size, 32);
        assert_eq!(best_fit(QtPicture::OpenHand, 40).size, 32);
        assert_eq!(best_fit(QtPicture::OpenHand, 41).size, 48);
        assert_eq!(best_fit(QtPicture::SplitH, 80).size, 64);
        assert_eq!(best_fit(QtPicture::DragMove, 16).size, 32);
    }

    #[test]
    fn every_png_decodes_at_its_size() {
        for c in &PNG_CURSORS {
            let image = decode(c).expect("decodes");
            assert_eq!(image.size, (c.size, c.size), "{:?}", c.picture);
            assert!(c.hot_spot.0 < c.size && c.hot_spot.1 < c.size);
            // Something is drawn.
            assert!(image.pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        }
    }

    #[test]
    fn the_shapes_with_qt_pictures() {
        use caspar_common::cursor::QtCursor;
        let picture = |q: QtCursor| QtPicture::from_egui(q.egui());
        assert_eq!(picture(QtCursor::SplitH), Some(QtPicture::SplitH));
        assert_eq!(picture(QtCursor::SplitV), Some(QtPicture::SplitV));
        assert_eq!(picture(QtCursor::OpenHand), Some(QtPicture::OpenHand));
        assert_eq!(picture(QtCursor::ClosedHand), Some(QtPicture::ClosedHand));
        assert_eq!(picture(QtCursor::DragCopy), Some(QtPicture::DragCopy));
        if !cfg!(target_os = "macos") {
            assert_eq!(picture(QtCursor::DragMove), Some(QtPicture::DragMove));
        }
        // System cursors on Windows too.
        for q in [
            QtCursor::Arrow,
            QtCursor::IBeam,
            QtCursor::PointingHand,
            QtCursor::SizeVer,
            QtCursor::Forbidden,
        ] {
            assert_eq!(picture(q), None, "{q:?}");
        }
    }

    #[test]
    fn wm_class_is_qts() {
        assert_eq!(
            qt_wm_class("/usr/bin/casparcg-client", None),
            ("casparcg-client".into(), "CasparCG Client".into())
        );
        assert_eq!(
            qt_wm_class("casparcg-client", Some("studio")),
            ("studio".into(), "CasparCG Client".into())
        );
    }
}
