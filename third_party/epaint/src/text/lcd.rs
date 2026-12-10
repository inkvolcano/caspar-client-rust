//! Sub-pixel ("ClearType", LCD) text.
//!
//! **Patch for the CasparCG client** (see `PATCHES.md`): not part of upstream epaint.
//!
//! When [`LcdText::order`] is not [`SubpixelOrder::None`], outline glyphs are rendered at
//! three times their width, run through a five-tap filter (FreeType's default LCD filter,
//! which follows ClearType's) and stored in the font atlas as one coverage value per
//! colour channel. Such atlas texels have alpha 0 and a non-zero colour, which no
//! premultiplied colour has, so a painter can tell them from every other texel.
//!
//! Only a painter that knows about this may be used with it: one that blends each colour
//! channel with its own coverage ("dual-source blending"). `egui_glow` in this repository
//! does. Any other painter would draw such glyphs as additive light, so leave the order at
//! [`SubpixelOrder::None`] (the default) for them.
//!
//! The painter blends like Qt's raster engine does on Windows: in a gamma space given by
//! [`LcdText::gamma`] (Qt: `SPI_GETFONTSMOOTHINGCONTRAST / 1000`). The background is not
//! known to a blend unit, so the painter assumes [`LcdText::background_for_light_text`]
//! under light text and [`LcdText::background_for_dark_text`] under dark text.

use std::sync::RwLock;

use emath::vec2;

use vello_cpu::{color, kurbo};

use crate::{Color32, ColorImage, text::GlyphBitmap};

/// The order of the colour stripes in one screen pixel, left to right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SubpixelOrder {
    /// No sub-pixel text: grey anti-aliasing (upstream egui).
    #[default]
    None,

    /// Red, green, blue (by far the most common).
    Rgb,

    /// Blue, green, red.
    Bgr,
}

/// How sub-pixel text is rendered and blended. Set with [`set_lcd_text`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LcdText {
    /// Stripe order, or [`SubpixelOrder::None`] for grey text.
    pub order: SubpixelOrder,

    /// Gamma the painter blends glyph coverage in (Qt on Windows: the ClearType
    /// contrast setting divided by 1000, 1.0 to 2.2 in the ClearType tuner).
    pub gamma: f32,

    /// Grey level (0-1, gamma encoded) assumed under light text.
    pub background_for_light_text: f32,

    /// Grey level (0-1, gamma encoded) assumed under dark text.
    pub background_for_dark_text: f32,
}

impl LcdText {
    /// Grey text, as upstream egui draws it.
    pub const OFF: Self = Self {
        order: SubpixelOrder::None,
        gamma: 1.0,
        background_for_light_text: 0.0,
        background_for_dark_text: 1.0,
    };

    /// Is sub-pixel text on?
    #[inline]
    pub fn is_on(&self) -> bool {
        self.order != SubpixelOrder::None
    }
}

impl Default for LcdText {
    fn default() -> Self {
        Self::OFF
    }
}

static LCD_TEXT: RwLock<LcdText> = RwLock::new(LcdText::OFF);

/// Turn sub-pixel text on or off for the whole process.
///
/// Glyphs already in the atlas stay as they are; new glyphs are rendered the new way.
/// Set it before the first frame, and only with a painter that supports it (see the module
/// documentation).
pub fn set_lcd_text(settings: LcdText) {
    *LCD_TEXT.write().unwrap_or_else(|e| e.into_inner()) = settings;
}

/// The current sub-pixel text settings.
pub fn lcd_text() -> LcdText {
    *LCD_TEXT.read().unwrap_or_else(|e| e.into_inner())
}

/// FreeType's default LCD filter (`FT_LCD_FILTER_DEFAULT`), which sums to 256.
pub const LCD_FILTER: [u32; 5] = [0x08, 0x4D, 0x56, 0x4D, 0x08];

/// Is this atlas texel a sub-pixel coverage texel (see the module documentation)?
#[inline]
pub fn is_lcd_texel(texel: Color32) -> bool {
    texel.a() == 0 && (texel.r() | texel.g() | texel.b()) != 0
}

/// Turn a coverage mask rendered at three times the width into a sub-pixel glyph.
///
/// `coverage` is `width3 x height` values, `width3` a multiple of three, and the first
/// column starts at a pixel edge. Two columns of empty margin on each side keep the filter
/// from cutting off (the caller adds them).
pub(crate) fn filter_to_bitmap(
    coverage: &[u8],
    width3: usize,
    height: usize,
    offset_px: emath::Vec2,
    order: SubpixelOrder,
) -> GlyphBitmap {
    debug_assert!(width3 % 3 == 0, "width3 = {width3}");
    debug_assert_eq!(coverage.len(), width3 * height);
    let width = width3 / 3;
    let mut pixels = Vec::with_capacity(width * height);
    for row in coverage.chunks_exact(width3) {
        let filtered = |i: usize| -> u8 {
            let mut sum = 0;
            for (k, w) in LCD_FILTER.iter().enumerate() {
                let j = i + k;
                if (2..width3 + 2).contains(&j) {
                    sum += w * u32::from(row[j - 2]);
                }
            }
            ((sum + 128) / 256).min(255) as u8
        };
        for x in 0..width {
            let (a, b, c) = (filtered(3 * x), filtered(3 * x + 1), filtered(3 * x + 2));
            let (r, g, b) = match order {
                SubpixelOrder::Bgr => (c, b, a),
                SubpixelOrder::Rgb | SubpixelOrder::None => (a, b, c),
            };
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, 0));
        }
    }
    GlyphBitmap {
        image: ColorImage::new([width, height], pixels),
        offset_px,
        is_color: false,
    }
}

/// Render `path` (in physical pixels) as a sub-pixel glyph.
pub(crate) fn rasterize_path(path: &kurbo::BezPath, order: SubpixelOrder) -> Option<GlyphBitmap> {
    let mut wide = path.clone();
    wide.apply_affine(kurbo::Affine::scale_non_uniform(3.0, 1.0));
    let bounds = wide.control_box();
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return None;
    }
    // Whole pixels, plus two sub-pixel columns of room for the filter on each side.
    let x0 = ((bounds.x0.floor() as i64 - 2).div_euclid(3)) * 3;
    let x1 = ((bounds.x1.ceil() as i64 + 2 + 2).div_euclid(3)) * 3;
    let y0 = bounds.y0.floor();
    let y1 = bounds.y1.ceil();
    let width3 = u16::try_from(x1 - x0).ok()?;
    let height = (y1 - y0) as u16;
    if width3 == 0 || height == 0 {
        return None;
    }

    let mut ctx =
        vello_cpu::RenderContext::new_with(width3, height, super::font_face::render_settings());
    ctx.set_transform(kurbo::Affine::translate((-(x0 as f64), -y0)));
    ctx.set_paint(color::OpaqueColor::<color::Srgb>::WHITE);
    ctx.fill_path(&wide);
    let mut dest = vello_cpu::Pixmap::new(width3, height);
    let mut resources = vello_cpu::Resources::new();
    ctx.flush();
    ctx.render(&mut dest, &mut resources);

    // White paint: the alpha of each premultiplied pixel is its coverage.
    let coverage: Vec<u8> = dest
        .data_as_u8_slice()
        .chunks_exact(4)
        .map(|px| px[3])
        .collect();
    Some(filter_to_bitmap(
        &coverage,
        usize::from(width3),
        usize::from(height),
        vec2((x0 / 3) as f32, y0 as f32),
        order,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_sums_to_one() {
        assert_eq!(LCD_FILTER.iter().sum::<u32>(), 256);
    }

    #[test]
    fn full_coverage_stays_full_and_spreads_two_subpixels() {
        // Three empty pixels, one full pixel, three empty pixels (in sub-pixels).
        let mut row = vec![0_u8; 21];
        row[9..12].fill(255);
        let glyph = filter_to_bitmap(&row, 21, 1, vec2(0.0, 0.0), SubpixelOrder::Rgb);
        let px = &glyph.image.pixels();
        assert_eq!(px.len(), 7);
        assert!(px.iter().all(|p| p.a() == 0));
        assert_eq!(px[0], Color32::TRANSPARENT);
        // Left neighbour: only its green (2 away) and blue (1 away) stripes are touched.
        assert_eq!((px[2].r(), px[2].g(), px[2].b()), (0, 8, 85));
        // The pixel itself, left to right: [86+77+8, 77+86+77, 8+77+86] / 256 of 255.
        assert_eq!((px[3].r(), px[3].g(), px[3].b()), (170, 239, 170));
        assert_eq!((px[4].r(), px[4].g(), px[4].b()), (85, 8, 0));
        assert!(is_lcd_texel(px[3]));
        assert!(!is_lcd_texel(px[0]));
    }

    #[test]
    fn bgr_swaps_red_and_blue() {
        let mut row = vec![0_u8; 9];
        row[3] = 255;
        let rgb = filter_to_bitmap(&row, 9, 1, vec2(0.0, 0.0), SubpixelOrder::Rgb);
        let bgr = filter_to_bitmap(&row, 9, 1, vec2(0.0, 0.0), SubpixelOrder::Bgr);
        for (a, b) in rgb.image.pixels().iter().zip(bgr.image.pixels()) {
            assert_eq!((a.r(), a.g(), a.b()), (b.b(), b.g(), b.r()));
        }
    }

    #[test]
    fn wide_solid_area_is_grey_inside() {
        let row = vec![255_u8; 30];
        let glyph = filter_to_bitmap(&row, 30, 1, vec2(0.0, 0.0), SubpixelOrder::Rgb);
        for p in &glyph.image.pixels()[1..9] {
            assert_eq!((p.r(), p.g(), p.b()), (255, 255, 255));
        }
    }

    #[test]
    fn rasterized_square_is_pixel_aligned_with_margin() {
        // A 2x2 px square at x 10..12.
        let mut path = kurbo::BezPath::new();
        path.move_to((10.0, 0.0));
        path.line_to((12.0, 0.0));
        path.line_to((12.0, 2.0));
        path.line_to((10.0, 2.0));
        path.close_path();
        let glyph = rasterize_path(&path, SubpixelOrder::Rgb).unwrap();
        let [w, h] = glyph.image.resolution();
        assert_eq!(h, 2);
        let left = glyph.offset_px.x as usize;
        // The filter softens the square's outer stripes and spills one pixel each side.
        let at = |x: usize| glyph.image.pixels()[x - left];
        assert_eq!((at(10).r(), at(10).g(), at(10).b()), (170, 247, 255));
        assert_eq!((at(11).r(), at(11).g(), at(11).b()), (255, 247, 170));
        assert_eq!((at(9).r(), at(9).g(), at(9).b()), (0, 8, 85));
        assert_eq!((at(12).r(), at(12).g(), at(12).b()), (85, 8, 0));
        assert!(left + w > 12);
    }

    #[test]
    fn settings_round_trip() {
        let on = LcdText {
            order: SubpixelOrder::Bgr,
            gamma: 1.2,
            background_for_light_text: 0.2,
            background_for_dark_text: 0.9,
        };
        set_lcd_text(on);
        assert_eq!(lcd_text(), on);
        set_lcd_text(LcdText::OFF);
        assert!(!lcd_text().is_on());
    }
}
