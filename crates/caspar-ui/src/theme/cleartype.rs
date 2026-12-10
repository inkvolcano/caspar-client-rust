//! ClearType (sub-pixel) text on Windows, as Qt draws it.
//!
//! Qt 6.5 on Windows draws text with ClearType when the system's font smoothing type is
//! ClearType (`QRasterPaintEngine::clearTypeFontsEnabled`, `SPI_GETFONTSMOOTHINGTYPE`), and
//! blends each colour channel's coverage in the gamma `SPI_GETFONTSMOOTHINGCONTRAST / 1000`
//! (`QWindowsFontDatabase::fontSmoothingGamma`, 1.4 when the value is out of 1-5;
//! `qt_alphargbblit_argb32`). The glyph rendering and blending live in the patched
//! `epaint` / `egui_glow` in `third_party/` (`text::lcd`, `lcd.rs`); this module reads the
//! system setting, checks the OpenGL context can blend per channel, and turns it on.
//!
//! The blend unit cannot read the background, so the blend assumes the theme's window
//! colour under text of the opposite lightness (`epaint::text::lcd::LcdText`); text on
//! other backgrounds is within a few grey levels of Qt's. See `docs/egui-limits.md`.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::epaint::text::lcd::{LcdText, SubpixelOrder};

use super::Palette;

/// The system's font smoothing settings, as `SystemParametersInfo` reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct System {
    /// `SPI_GETFONTSMOOTHINGTYPE` is `FE_FONTSMOOTHINGCLEARTYPE`.
    pub cleartype: bool,
    /// `SPI_GETFONTSMOOTHINGORIENTATION` is `FE_FONTSMOOTHINGORIENTATIONBGR`.
    pub bgr: bool,
    /// `SPI_GETFONTSMOOTHINGCONTRAST`, when the call succeeded.
    pub contrast: Option<u32>,
}

/// `QWindowsFontDatabase::fontSmoothingGamma`: the contrast over 1000, 1 when the call
/// fails, 1.4 for a value out of 1 to 5 ("corrupt registry values").
pub fn qt_font_smoothing_gamma(contrast: Option<u32>) -> f32 {
    let result = contrast.map_or(1.0, |c| c as f64 / 1000.0);
    if !(1.0..=5.0).contains(&result) {
        1.4
    } else {
        result as f32
    }
}

/// Grey level of a colour (Rec. 601 luma, 0-1, gamma encoded), as the shader measures text.
fn grey(c: crate::color::Rgba) -> f32 {
    (0.299 * f32::from(c.r) + 0.587 * f32::from(c.g) + 0.114 * f32::from(c.b)) / 255.0
}

/// The sub-pixel settings for `system` with the theme `palette`: off unless ClearType is on.
pub fn settings(system: System, palette: &Palette) -> LcdText {
    if !system.cleartype {
        return LcdText::OFF;
    }
    // Light text stands on the dark themes' window colour, dark text on the light one's;
    // the other kind (white on a selection, black on a Light button) gets the extreme.
    let window = grey(palette.window);
    let (background_for_light_text, background_for_dark_text) = if palette.dark {
        (window, 1.0)
    } else {
        (0.0, window)
    };
    LcdText {
        order: if system.bgr {
            SubpixelOrder::Bgr
        } else {
            SubpixelOrder::Rgb
        },
        gamma: qt_font_smoothing_gamma(system.contrast),
        background_for_light_text,
        background_for_dark_text,
    }
}

/// Set once the window's OpenGL context is known to blend per channel.
static SUPPORTED: AtomicBool = AtomicBool::new(false);

/// Called with the window's OpenGL context (`CreationContext::gl`) before the first frame.
/// Without one (tests, other renderers) or without dual-source blending, text stays grey.
pub fn allow(gl: Option<&eframe::glow::Context>) {
    let supported = gl.is_some_and(eframe::egui_glow::lcd::supports_lcd_text);
    SUPPORTED.store(supported, Ordering::Relaxed);
    if !supported {
        eframe::epaint::text::lcd::set_lcd_text(LcdText::OFF);
    }
}

/// Apply the system setting with this theme (from `theme::apply`). Does nothing unless
/// [`allow`] found the context able to.
pub fn apply(palette: &Palette) {
    if !SUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    let wanted = os::system().map_or(LcdText::OFF, |system| settings(system, palette));
    if eframe::epaint::text::lcd::lcd_text() != wanted {
        log::info!("ClearType text: {wanted:?}");
        eframe::epaint::text::lcd::set_lcd_text(wanted);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // user32 calls: see docs/unsafe.md
mod os {
    use super::System;
    use std::ffi::c_void;

    const SPI_GETFONTSMOOTHINGTYPE: u32 = 0x200A;
    const SPI_GETFONTSMOOTHINGCONTRAST: u32 = 0x200C;
    const SPI_GETFONTSMOOTHINGORIENTATION: u32 = 0x2012;
    const FE_FONTSMOOTHINGCLEARTYPE: u32 = 0x0002;
    const FE_FONTSMOOTHINGORIENTATIONBGR: u32 = 0x0000;

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
    }

    /// One `UINT` setting, or `None` when the call fails.
    fn uint(action: u32) -> Option<u32> {
        let mut value: u32 = 0;
        // SAFETY: these three actions write one UINT through `pv`, which points at `value`
        // for the length of the call.
        let ok = unsafe { SystemParametersInfoW(action, 0, (&mut value as *mut u32).cast(), 0) };
        (ok != 0).then_some(value)
    }

    pub fn system() -> Option<System> {
        Some(System {
            // Qt reads only the type (`winClearTypeFontsEnabled`), not SPI_GETFONTSMOOTHING.
            cleartype: uint(SPI_GETFONTSMOOTHINGTYPE)? == FE_FONTSMOOTHINGCLEARTYPE,
            bgr: uint(SPI_GETFONTSMOOTHINGORIENTATION) == Some(FE_FONTSMOOTHINGORIENTATIONBGR),
            contrast: uint(SPI_GETFONTSMOOTHINGCONTRAST),
        })
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_settings_can_be_read() {
            let system = super::system().expect("SPI_GETFONTSMOOTHINGTYPE");
            // Every Windows install has a contrast between 1000 and 2200.
            let contrast = system.contrast.expect("SPI_GETFONTSMOOTHINGCONTRAST");
            assert!((1000..=2200).contains(&contrast), "{contrast}");
        }
    }
}

#[cfg(not(windows))]
mod os {
    /// Qt draws ClearType on Windows only (macOS and Linux text is grey there too).
    pub fn system() -> Option<super::System> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    const CLEARTYPE: System = System {
        cleartype: true,
        bgr: false,
        contrast: Some(1200),
    };

    #[test]
    fn gamma_is_qts() {
        assert_eq!(qt_font_smoothing_gamma(Some(1200)), 1.2);
        assert_eq!(qt_font_smoothing_gamma(Some(2200)), 2.2);
        assert_eq!(qt_font_smoothing_gamma(Some(1000)), 1.0);
        // Out of 1-5: Qt's safeguard.
        assert_eq!(qt_font_smoothing_gamma(Some(900)), 1.4);
        assert_eq!(qt_font_smoothing_gamma(Some(6000)), 1.4);
        // The call failed: Qt keeps its starting 1.
        assert_eq!(qt_font_smoothing_gamma(None), 1.0);
    }

    #[test]
    fn off_unless_cleartype() {
        let palette = Theme::Flat.effective_palette();
        let grey = System {
            cleartype: false,
            ..CLEARTYPE
        };
        assert_eq!(settings(grey, &palette), LcdText::OFF);
        assert!(settings(CLEARTYPE, &palette).is_on());
    }

    #[test]
    fn order_follows_the_screen() {
        let palette = Theme::Flat.effective_palette();
        assert_eq!(settings(CLEARTYPE, &palette).order, SubpixelOrder::Rgb);
        let bgr = System {
            bgr: true,
            ..CLEARTYPE
        };
        assert_eq!(settings(bgr, &palette).order, SubpixelOrder::Bgr);
    }

    #[test]
    fn backgrounds_come_from_the_theme() {
        for theme in Theme::ALL {
            let palette = theme.effective_palette();
            let lcd = settings(CLEARTYPE, &palette);
            let window = grey(palette.window);
            if palette.dark {
                assert_eq!(lcd.background_for_light_text, window, "{theme:?}");
                assert_eq!(lcd.background_for_dark_text, 1.0);
            } else {
                assert_eq!(lcd.background_for_dark_text, window, "{theme:?}");
                assert_eq!(lcd.background_for_light_text, 0.0);
            }
        }
    }

    #[test]
    fn without_an_opengl_context_text_stays_grey() {
        allow(None);
        apply(&Theme::Flat.effective_palette());
        assert!(!eframe::epaint::text::lcd::lcd_text().is_on());
    }
}
