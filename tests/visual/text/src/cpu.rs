//! egui's output drawn on the CPU, the way `egui_glow` draws it, so the text
//! can be pictured at any scale without a window or a GPU (the Windows
//! measurement of item 386 needs 250 %, a 1600 px wide picture).
//!
//! egui lays out and rasterizes text itself, from the bundled font files, so
//! nothing here depends on the operating system. What `egui_glow` adds is
//! sampling the font atlas (linear filtering, texel centres at `i + 0.5`) and
//! blending in gamma space (premultiplied, `ONE, ONE_MINUS_SRC_ALPHA`, shader
//! colour = vertex colour × texel); this module does the same per pixel
//! centre. The one thing left out is eframe's dithering (± half a grey
//! level), which is noise, not rendering. `run.sh` checks that a picture made
//! here equals one taken from a real window on Xvfb.

use std::collections::HashMap;

use eframe::egui::{self, epaint, Color32, ImageData, TextureId};

/// A picture `width` × `height` physical pixels, RGB, painted with `primitives`
/// over `background`.
pub fn paint(
    width: usize,
    height: usize,
    background: Color32,
    textures: &HashMap<TextureId, egui::ColorImage>,
    primitives: &[epaint::ClippedPrimitive],
    pixels_per_point: f32,
) -> Vec<[f32; 3]> {
    let bg = [
        background.r() as f32 / 255.0,
        background.g() as f32 / 255.0,
        background.b() as f32 / 255.0,
    ];
    let mut buffer = vec![bg; width * height];
    for clipped in primitives {
        let epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
            continue;
        };
        let Some(texture) = textures.get(&mesh.texture_id) else {
            continue;
        };
        // The scissor rectangle, in physical pixels, as egui_glow rounds it.
        let clip = clipped.clip_rect;
        let cx0 = (clip.min.x * pixels_per_point).round().max(0.0) as usize;
        let cy0 = (clip.min.y * pixels_per_point).round().max(0.0) as usize;
        let cx1 = ((clip.max.x * pixels_per_point).round().max(0.0) as usize).min(width);
        let cy1 = ((clip.max.y * pixels_per_point).round().max(0.0) as usize).min(height);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let mut v = [
                &mesh.vertices[tri[0] as usize],
                &mesh.vertices[tri[1] as usize],
                &mesh.vertices[tri[2] as usize],
            ];
            let at = |v: &epaint::Vertex| (v.pos.x * pixels_per_point, v.pos.y * pixels_per_point);
            if edge(at(v[0]), at(v[1]), at(v[2])) < 0.0 {
                v.swap(1, 2);
            }
            let p = [at(v[0]), at(v[1]), at(v[2])];
            let area = edge(p[0], p[1], p[2]);
            if area == 0.0 {
                continue;
            }
            // A pixel centre exactly on an edge two triangles share is drawn
            // once (the top-left rule, as GPUs rasterize).
            let owns = [
                top_left(p[1], p[2]),
                top_left(p[2], p[0]),
                top_left(p[0], p[1]),
            ];
            let min_x = p
                .iter()
                .map(|p| p.0)
                .fold(f32::MAX, f32::min)
                .floor()
                .max(cx0 as f32) as usize;
            let max_x = (p.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as usize).min(cx1);
            let min_y = p
                .iter()
                .map(|p| p.1)
                .fold(f32::MAX, f32::min)
                .floor()
                .max(cy0 as f32) as usize;
            let max_y = (p.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as usize).min(cy1);
            for y in min_y..max_y {
                for x in min_x..max_x {
                    let c = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = [
                        edge(p[1], p[2], c),
                        edge(p[2], p[0], c),
                        edge(p[0], p[1], c),
                    ];
                    if (0..3).any(|i| e[i] < 0.0 || (e[i] == 0.0 && !owns[i])) {
                        continue;
                    }
                    let (w0, w1, w2) = (e[0] / area, e[1] / area, e[2] / area);
                    let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                    let t = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                    let texel = sample(texture, u, t);
                    let mut colour = [0.0f32; 4];
                    for (i, c) in colour.iter_mut().enumerate() {
                        let vc = w0 * channel(v[0].color, i)
                            + w1 * channel(v[1].color, i)
                            + w2 * channel(v[2].color, i);
                        *c = vc * texel[i];
                    }
                    let dst = &mut buffer[y * width + x];
                    for i in 0..3 {
                        dst[i] = colour[i] + dst[i] * (1.0 - colour[3]);
                    }
                }
            }
        }
    }
    buffer
}

fn edge(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// With y down and positive area, an edge going right along the top or up
/// the left side.
fn top_left(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.1 == b.1 && b.0 < a.0) || b.1 < a.1
}

fn channel(c: Color32, i: usize) -> f32 {
    c.to_array()[i] as f32 / 255.0
}

/// Bilinear, clamped to the edge, texel centres at `(i + 0.5) / size`.
fn sample(image: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = image.resolution();
    let x = u * w as f32 - 0.5;
    let y = v * h as f32 - 0.5;
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let at = |xi: f32, yi: f32| {
        let xi = (xi.max(0.0) as usize).min(w - 1);
        let yi = (yi.max(0.0) as usize).min(h - 1);
        let p = image.pixels()[yi * w + xi].to_array();
        [
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
            p[3] as f32 / 255.0,
        ]
    };
    let (a, b, c, d) = (
        at(x0, y0),
        at(x0 + 1.0, y0),
        at(x0, y0 + 1.0),
        at(x0 + 1.0, y0 + 1.0),
    );
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        out[i] = top + (bottom - top) * fy;
    }
    out
}

/// Keeps the textures as `egui_glow` would after applying `delta`.
pub fn apply_textures(
    textures: &mut HashMap<TextureId, egui::ColorImage>,
    delta: &epaint::textures::TexturesDelta,
) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            let ImageData::Color(image) = &d.image;
            match d.pos {
                None => {
                    textures.insert(*id, (**image).clone());
                }
                Some([px, py]) => {
                    let target = textures.get_mut(id).expect("patch to an existing texture");
                    let tw = target.resolution()[0];
                    let [iw, ih] = image.resolution();
                    let target = target.pixels_mut();
                    for y in 0..ih {
                        for x in 0..iw {
                            target[(py + y) * tw + px + x] = image.pixels()[y * iw + x];
                        }
                    }
                }
            }
        }
    }
    for id in &delta.free {
        textures.remove(id);
    }
}
