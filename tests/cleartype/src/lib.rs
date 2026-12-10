//! A CPU model of how the patched `egui_glow` draws text, sub-pixel (ClearType) glyphs
//! included, so that a real OpenGL window can be checked against it pixel by pixel.
//!
//! [`draw_meshes`] draws egui meshes the way the glow shader and blend unit do: grey texels
//! with premultiplied "over", sub-pixel texels (`epaint::text::lcd`) with one opacity per
//! colour channel from [`qt_blend_opacity`]. The framebuffer is eight bits per channel, so
//! every blend rounds, as the GPU's does.
//!
//! Only axis-aligned, pixel-aligned quads (what text tessellates to at a whole
//! `pixels_per_point`) are drawn; other triangles are ignored, and the caller compares only
//! where text is.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use eframe::egui::{Color32, ColorImage, Mesh, TextureId};
use eframe::egui_glow::lcd::qt_blend_opacity;
use eframe::epaint::text::lcd::{is_lcd_texel, LcdText};

/// Draw the font-atlas quads of `meshes` onto `canvas` as the glow painter would.
pub fn draw_meshes(canvas: &mut ColorImage, meshes: &[Mesh], atlas: &ColorImage, lcd: &LcdText) {
    for mesh in meshes
        .iter()
        .filter(|m| m.texture_id == TextureId::default())
    {
        for quad in mesh.indices.as_chunks::<6>().0 {
            let corners: Vec<_> = quad.iter().map(|&i| mesh.vertices[i as usize]).collect();
            draw_quad(canvas, &corners, atlas, lcd);
        }
    }
}

fn draw_quad(
    canvas: &mut ColorImage,
    corners: &[eframe::epaint::Vertex],
    atlas: &ColorImage,
    lcd: &LcdText,
) {
    let min_x = corners.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min);
    let max_x = corners.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max);
    let min_y = corners.iter().map(|v| v.pos.y).fold(f32::MAX, f32::min);
    let max_y = corners.iter().map(|v| v.pos.y).fold(f32::MIN, f32::max);
    let min_u = corners.iter().map(|v| v.uv.x).fold(f32::MAX, f32::min);
    let min_v = corners.iter().map(|v| v.uv.y).fold(f32::MAX, f32::min);
    let max_u = corners.iter().map(|v| v.uv.x).fold(f32::MIN, f32::max);
    let max_v = corners.iter().map(|v| v.uv.y).fold(f32::MIN, f32::max);
    if max_x <= min_x || max_y <= min_y {
        return;
    }
    let color = corners[0].color;
    let [aw, ah] = atlas.resolution();
    let [cw, ch] = canvas.resolution();
    let (x0, x1) = (min_x.round() as i64, max_x.round() as i64);
    let (y0, y1) = (min_y.round() as i64, max_y.round() as i64);
    for y in y0.max(0)..y1.min(ch as i64) {
        for x in x0.max(0)..x1.min(cw as i64) {
            // Pixel centre to texel, as the rasteriser interpolates the UVs.
            let fx = (x as f32 + 0.5 - min_x) / (max_x - min_x);
            let fy = (y as f32 + 0.5 - min_y) / (max_y - min_y);
            let u = (min_u + fx * (max_u - min_u)) * aw as f32;
            let v = (min_v + fy * (max_v - min_v)) * ah as f32;
            let texel = atlas[(u.floor() as usize, v.floor() as usize)];
            let dst = &mut canvas[(x as usize, y as usize)];
            *dst = blend(*dst, color, texel, lcd);
        }
    }
}

/// One fragment of the glow shader plus the blend unit, at eight bits.
pub fn blend(dst: Color32, vertex: Color32, texel: Color32, lcd: &LcdText) -> Color32 {
    let f = |c: u8| f32::from(c) / 255.0;
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let d = [f(dst.r()), f(dst.g()), f(dst.b())];
    let out = if lcd.is_on() && is_lcd_texel(texel) {
        let alpha = f(vertex.a());
        if alpha <= 0.0 {
            return dst;
        }
        let text = [vertex.r(), vertex.g(), vertex.b()].map(|c| (f(c) / alpha).min(1.0));
        let luma = 0.299 * text[0] + 0.587 * text[1] + 0.114 * text[2];
        let background = if luma > 0.5 {
            lcd.background_for_light_text
        } else {
            lcd.background_for_dark_text
        };
        let cov = [f(texel.r()), f(texel.g()), f(texel.b())];
        let mut out = [0.0; 3];
        for i in 0..3 {
            let op = alpha * qt_blend_opacity(text[i], background, cov[i], lcd.gamma);
            out[i] = text[i] * op + d[i] * (1.0 - op);
        }
        out
    } else {
        let src = [
            f(vertex.r()) * f(texel.r()),
            f(vertex.g()) * f(texel.g()),
            f(vertex.b()) * f(texel.b()),
        ];
        let a = f(vertex.a()) * f(texel.a());
        [0, 1, 2].map(|i| src[i] + d[i] * (1.0 - a))
    };
    Color32::from_rgb(q(out[0]), q(out[1]), q(out[2]))
}

/// What Qt's `qt_alphargbblit_argb32` gives for opaque text `text` over `dst` with the
/// per-channel coverage `mask` (0-255) and gamma `gamma`, without its eight-bit tables.
pub fn qt_alphargbblit(dst: Color32, text: Color32, mask: [u8; 3], gamma: f32) -> Color32 {
    let f = |c: u8| f32::from(c) / 255.0;
    let s = [text.r(), text.g(), text.b()].map(f);
    let d = [dst.r(), dst.g(), dst.b()].map(f);
    let out = [0, 1, 2].map(|i| {
        let c = f(mask[i]);
        let v = (s[i].powf(gamma) * c + d[i].powf(gamma) * (1.0 - c)).powf(1.0 / gamma);
        (v * 255.0).round() as u8
    });
    Color32::from_rgb(out[0], out[1], out[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::epaint::text::lcd::SubpixelOrder;

    fn lcd(background_for_light_text: f32, background_for_dark_text: f32) -> LcdText {
        LcdText {
            order: SubpixelOrder::Rgb,
            gamma: 1.4,
            background_for_light_text,
            background_for_dark_text,
        }
    }

    /// Where the background is the one the blend assumes, the model is Qt's blend.
    #[test]
    fn on_the_assumed_background_the_blend_is_qts() {
        let dark = Color32::from_gray(43);
        let cases = [
            (dark, Color32::WHITE, lcd(43.0 / 255.0, 1.0)),
            (Color32::WHITE, Color32::BLACK, lcd(0.0, 1.0)),
            (
                Color32::from_gray(240),
                Color32::from_rgb(20, 40, 60),
                lcd(0.0, 240.0 / 255.0),
            ),
        ];
        for (background, text, settings) in cases {
            for mask in [[0, 8, 85], [170, 239, 170], [255, 247, 170], [30, 128, 220]] {
                let texel = Color32::from_rgba_premultiplied(mask[0], mask[1], mask[2], 0);
                let ours = blend(background, text, texel, &settings);
                let qt = qt_alphargbblit(background, text, mask, settings.gamma);
                for (a, b) in [(ours.r(), qt.r()), (ours.g(), qt.g()), (ours.b(), qt.b())] {
                    assert!(
                        a.abs_diff(b) <= 1,
                        "{background:?} {text:?} {mask:?}: {ours:?} vs Qt {qt:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn grey_texels_blend_as_upstream() {
        let texel = Color32::from_white_alpha(128);
        let out = blend(Color32::BLACK, Color32::WHITE, texel, &lcd(0.0, 1.0));
        assert_eq!(out, Color32::from_gray(128));
    }
}
