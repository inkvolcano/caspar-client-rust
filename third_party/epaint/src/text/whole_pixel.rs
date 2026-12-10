//! Whole-pixel glyph advances without kerning, as Windows GDI lays text out.
//!
//! **Patch for the CasparCG client** (see `third_party/README.md`): not part of upstream
//! epaint. EL-12a in the client's `docs/egui-limits.md`.
//!
//! Qt 6.5 on Windows draws with GDI while no screen is scaled. GDI gives every glyph an
//! advance of a whole number of pixels (the font's advance at the pixel size, rounded) and
//! applies no kerning, so a line is exactly the sum of its rounded advances. epaint keeps
//! fractional advances and kerns (the shaper's `kern` feature), so a line of 12 px text
//! comes out up to 10 px narrower or wider than Qt's and elides at a different character.
//!
//! When [`set_whole_pixel_advances`] is on, the layout:
//!
//! - shapes with the `kern` feature off;
//! - rounds every glyph's advance (also tabs, thin spaces and fallback-face glyphs) to whole
//!   physical pixels, so every glyph starts on a whole pixel.
//!
//! Glyph outlines, ligatures and mark positioning are unchanged. Colour emoji drawn as
//! bitmaps keep their advance. The setting is part of the galley cache key, so changing it
//! lays text out again; it is global (like [`super::lcd`]) because egui destructures
//! [`crate::text::TextOptions`] exhaustively.

use std::sync::atomic::{AtomicBool, Ordering};

static WHOLE_PIXEL_ADVANCES: AtomicBool = AtomicBool::new(false);

/// Turn GDI-style layout (whole-pixel advances, no kerning) on or off for all text laid
/// out from now on. Off by default (upstream epaint).
pub fn set_whole_pixel_advances(on: bool) {
    WHOLE_PIXEL_ADVANCES.store(on, Ordering::Relaxed);
}

/// Is GDI-style layout on? See [`set_whole_pixel_advances`].
#[inline]
pub fn whole_pixel_advances() -> bool {
    WHOLE_PIXEL_ADVANCES.load(Ordering::Relaxed)
}

/// An advance in physical pixels as the layout uses it: rounded when
/// [`whole_pixel_advances`] is on.
#[inline]
pub(crate) fn advance_px(advance_px: f32, whole_pixels: bool) -> f32 {
    if whole_pixels {
        advance_px.round()
    } else {
        advance_px
    }
}
