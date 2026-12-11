//! The OS high-contrast mode.
//!
//! The C++ client ignores it: its stylesheets set every colour, so Windows'
//! high-contrast colours never reach the widgets. The Rust client follows it
//! (a deliberate difference, crates/caspar-ui/DIFFERENCES.md): while Windows
//! high contrast is on, the whole UI paints with the system colours
//! (`GetSysColor`) instead of the theme's, whichever theme is chosen. Other
//! OSes have no system-wide equivalent that applications read; there the
//! themes stay as they are.
//!
//! `CASPAR_HIGH_CONTRAST` overrides the OS: `1` or `black` paints with
//! Windows' "High Contrast Black" colours, `white` with "High Contrast
//! White", `0` turns it off. The screenshot sweep (tools/a11y/sweep.sh) uses
//! it on Linux.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::color::Rgba;
use crate::theme::Palette;

/// The system colours a high-contrast palette is built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemColors {
    /// `COLOR_WINDOW`.
    pub window: Rgba,
    /// `COLOR_WINDOWTEXT`.
    pub window_text: Rgba,
    /// `COLOR_HIGHLIGHT`.
    pub highlight: Rgba,
    /// `COLOR_HIGHLIGHTTEXT`.
    pub highlight_text: Rgba,
    /// `COLOR_GRAYTEXT`.
    pub gray_text: Rgba,
    /// `COLOR_BTNFACE`.
    pub button_face: Rgba,
    /// `COLOR_HOTLIGHT`: links.
    pub hot_light: Rgba,
}

/// Windows' "High Contrast Black" scheme.
pub const BLACK: SystemColors = SystemColors {
    window: Rgba::opaque(0, 0, 0),
    window_text: Rgba::opaque(255, 255, 255),
    highlight: Rgba::opaque(26, 235, 255),
    highlight_text: Rgba::opaque(0, 0, 0),
    gray_text: Rgba::opaque(63, 242, 63),
    button_face: Rgba::opaque(0, 0, 0),
    hot_light: Rgba::opaque(255, 255, 0),
};

/// Windows' "High Contrast White" scheme.
pub const WHITE: SystemColors = SystemColors {
    window: Rgba::opaque(255, 255, 255),
    window_text: Rgba::opaque(0, 0, 0),
    highlight: Rgba::opaque(55, 0, 110),
    highlight_text: Rgba::opaque(255, 255, 255),
    gray_text: Rgba::opaque(96, 0, 0),
    button_face: Rgba::opaque(255, 255, 255),
    hot_light: Rgba::opaque(0, 0, 159),
};

impl SystemColors {
    /// Every palette entry from the system colours: one background, one text
    /// colour, the highlight pair, and no gradients, tints or dimmed text.
    pub fn palette(&self) -> Palette {
        let luminance = |c: Rgba| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        Palette {
            dark: luminance(self.window) < 3 * 128,
            window: self.window,
            base: self.window,
            border: self.window_text,
            text: self.window_text,
            text_dim: self.window_text,
            disabled: self.gray_text,
            accent: self.highlight,
            selection: self.highlight,
            button: self.button_face,
            button_hover: self.button_face,
            button_pressed: self.button_face,
            button_hover_border: self.highlight,
            button_pressed_border: self.highlight,
            menu: self.window,
            tab: self.button_face,
            tab_selected: self.highlight,
            pane_line: self.window_text,
            scroll_handle: self.window_text,
            dialog: self.window,
            menu_selection: self.highlight,
            line_edit: self.window,
            link: self.hot_light,
            selected_text: self.highlight_text,
            radius: 0,
            flat_tabs: false,
            high_contrast: true,
            tabs: super::TabGeometry::FLAT,
            panel_tabs: [super::TabGeometry::FLAT; super::PANEL_TAB_WIDGETS.len()],
        }
    }
}

/// What `CASPAR_HIGH_CONTRAST` asks for: `Some(None)` = off, `None` = ask the OS.
fn from_env(value: Option<&str>) -> Option<Option<SystemColors>> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "0" | "off" | "no" | "false" => Some(None),
        "white" => Some(Some(WHITE)),
        _ => Some(Some(BLACK)),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // user32 calls: see docs/unsafe.md
mod os {
    use super::SystemColors;
    use crate::color::Rgba;
    use std::ffi::c_void;

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        lpsz_default_scheme: *mut u16,
    }

    const SPI_GETHIGHCONTRAST: u32 = 0x0042;
    const SPI_GETKEYBOARDCUES: u32 = 0x100A;
    const HCF_HIGHCONTRASTON: u32 = 0x0001;

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
        fn GetSysColor(index: i32) -> u32;
    }

    fn sys(index: i32) -> Rgba {
        // SAFETY: GetSysColor takes any index and returns a COLORREF.
        let c = unsafe { GetSysColor(index) };
        Rgba::opaque(c as u8, (c >> 8) as u8, (c >> 16) as u8)
    }

    /// "Underline access keys" (Ease of Access > Keyboard): Qt's
    /// `QWindowsStyle` reads it for `SH_UnderlineShortcut`.
    pub fn keyboard_cues() -> bool {
        let mut cues: i32 = 0;
        // SAFETY: SPI_GETKEYBOARDCUES writes one BOOL to the pointer.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETKEYBOARDCUES, 0, (&mut cues as *mut i32).cast(), 0)
        };
        ok != 0 && cues != 0
    }

    pub fn system() -> Option<SystemColors> {
        let mut hc = HighContrastW {
            cb_size: std::mem::size_of::<HighContrastW>() as u32,
            dw_flags: 0,
            lpsz_default_scheme: std::ptr::null_mut(),
        };
        // SAFETY: `hc` is a HIGHCONTRASTW with cbSize set, as the call needs.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cb_size,
                (&mut hc as *mut HighContrastW).cast(),
                0,
            )
        };
        if ok == 0 || hc.dw_flags & HCF_HIGHCONTRASTON == 0 {
            return None;
        }
        Some(SystemColors {
            window: sys(5),
            window_text: sys(8),
            highlight: sys(13),
            highlight_text: sys(14),
            gray_text: sys(17),
            button_face: sys(15),
            hot_light: sys(26),
        })
    }
}

#[cfg(not(windows))]
mod os {
    pub fn system() -> Option<super::SystemColors> {
        None
    }

    pub fn keyboard_cues() -> bool {
        false
    }
}

/// Windows' "Underline access keys" setting (always false elsewhere), read
/// again every [`RECHECK`]: with it on, Qt underlines mnemonics without
/// waiting for Alt (caspar_common::mnemonic).
pub fn keyboard_cues() -> bool {
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, on)) = *cache {
        if at.elapsed() < RECHECK {
            return on;
        }
    }
    let on = os::keyboard_cues();
    *cache = Some((Instant::now(), on));
    on
}

/// How often the OS setting is read again: it can be switched while the
/// client runs (Left Alt + Left Shift + Print Screen).
const RECHECK: Duration = Duration::from_secs(2);

/// The high-contrast palette while high contrast is on, else `None`.
pub fn palette() -> Option<Palette> {
    static CACHE: Mutex<Option<(Instant, Option<Palette>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, palette)) = *cache {
        if at.elapsed() < RECHECK {
            return palette;
        }
    }
    let env = std::env::var("CASPAR_HIGH_CONTRAST").ok();
    let colors = from_env(env.as_deref()).unwrap_or_else(os::system);
    let palette = colors.map(|c| c.palette());
    *cache = Some((Instant::now(), palette));
    palette
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast::{ratio, AA_TEXT};

    // difference: ui/windows-high-contrast-followed
    #[test]
    fn env_values() {
        assert_eq!(from_env(None), None);
        assert_eq!(from_env(Some("")), None);
        assert_eq!(from_env(Some("0")), Some(None));
        assert_eq!(from_env(Some("1")), Some(Some(BLACK)));
        assert_eq!(from_env(Some("White")), Some(Some(WHITE)));
    }

    // difference: ui/windows-high-contrast-followed
    #[test]
    fn schemes_are_high_contrast() {
        for scheme in [BLACK, WHITE] {
            let p = scheme.palette();
            assert!(p.high_contrast);
            assert!(ratio(p.text, p.window) >= 7.0);
            assert!(ratio(p.selected_text, p.selection) >= AA_TEXT);
            assert!(ratio(p.disabled, p.window) >= AA_TEXT);
        }
        assert!(BLACK.palette().dark);
        assert!(!WHITE.palette().dark);
    }
}
