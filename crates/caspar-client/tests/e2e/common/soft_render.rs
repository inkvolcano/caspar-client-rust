//! A CPU renderer for the window's frames, so screenshots need no GPU, no X
//! server and come out the same on every machine. It fills egui's triangles
//! the way its GPU renderers do (vertex colour times texture, premultiplied
//! alpha, blended in gamma space), which is close enough to see what an
//! operator sees; it is not a pixel-exact copy of glow or wgpu.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use eframe::egui::{self, epaint, Color32, ImageData, TextureId, TexturesDelta};
use egui_kittest::TestRenderer;
use image::RgbaImage;

struct Texture {
    width: usize,
    height: usize,
    pixels: Vec<Color32>,
}

impl Texture {
    /// Bilinear sample at `uv` (0..1), clamped to the edge.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.pixels[y * self.width + x].to_array();
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
            let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
            out[i] = (top * (1.0 - fy) + bottom * fy) / 255.0;
        }
        out
    }
}

/// A CPU renderer. The harness feeds it the window's textures (as a
/// [`TestRenderer`]); a clone of it renders the last frame on request.
#[derive(Clone, Default)]
pub struct SoftRenderer {
    textures: Rc<RefCell<HashMap<TextureId, Texture>>>,
}

impl TestRenderer for SoftRenderer {
    fn handle_delta(&mut self, delta: &mut TexturesDelta) {
        let mut textures = self.textures.borrow_mut();
        for (id, updates) in std::mem::take(&mut delta.set) {
            for update in &updates {
                let ImageData::Color(image) = &update.image;
                let [w, h] = image.resolution();
                let pixels = image.pixels();
                match update.pos {
                    None => {
                        textures.insert(
                            id,
                            Texture {
                                width: w,
                                height: h,
                                pixels: pixels.to_vec(),
                            },
                        );
                    }
                    Some([px, py]) => {
                        if let Some(texture) = textures.get_mut(&id) {
                            for row in 0..h {
                                let start = (py + row) * texture.width + px;
                                texture.pixels[start..start + w]
                                    .copy_from_slice(&pixels[row * w..(row + 1) * w]);
                            }
                        }
                    }
                }
            }
        }
        for id in std::mem::take(&mut delta.free) {
            textures.remove(&id);
        }
    }
}

impl SoftRenderer {
    /// The frame `output` (the harness's last) as an image, at the context's
    /// pixels per point.
    pub fn render(&self, ctx: &egui::Context, output: &egui::FullOutput) -> RgbaImage {
        let textures = self.textures.borrow();
        let ppp = ctx.pixels_per_point();
        let size = ctx.content_rect().size() * ppp;
        let (width, height) = (size.x.round() as usize, size.y.round() as usize);
        let mut target = vec![[0.0f32; 4]; width * height];
        let primitives = ctx.tessellate(output.shapes.clone(), ppp);
        for clipped in &primitives {
            let epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            let Some(texture) = textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = clipped.clip_rect;
            let clip = [
                (clip.min.x * ppp).round().max(0.0) as usize,
                (clip.min.y * ppp).round().max(0.0) as usize,
                ((clip.max.x * ppp).round().max(0.0) as usize).min(width),
                ((clip.max.y * ppp).round().max(0.0) as usize).min(height),
            ];
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let v = [
                    &mesh.vertices[triangle[0] as usize],
                    &mesh.vertices[triangle[1] as usize],
                    &mesh.vertices[triangle[2] as usize],
                ];
                fill(&mut target, width, clip, ppp, v, texture);
            }
        }
        let mut image = RgbaImage::new(width as u32, height as u32);
        for (pixel, value) in image.pixels_mut().zip(&target) {
            // An opaque window: what is left uncovered is black.
            pixel.0 = [to_byte(value[0]), to_byte(value[1]), to_byte(value[2]), 255];
        }
        image
    }
}

fn to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn fill(
    target: &mut [[f32; 4]],
    width: usize,
    clip: [usize; 4],
    ppp: f32,
    v: [&epaint::Vertex; 3],
    texture: &Texture,
) {
    let p = v.map(|v| (v.pos.x * ppp, v.pos.y * ppp));
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
    if area.abs() < f32::EPSILON {
        return;
    }
    let min_x = p
        .iter()
        .map(|p| p.0)
        .fold(f32::MAX, f32::min)
        .floor()
        .max(0.0) as usize;
    let min_y = p
        .iter()
        .map(|p| p.1)
        .fold(f32::MAX, f32::min)
        .floor()
        .max(0.0) as usize;
    let max_x = p
        .iter()
        .map(|p| p.0)
        .fold(f32::MIN, f32::max)
        .ceil()
        .max(0.0) as usize;
    let max_y = p
        .iter()
        .map(|p| p.1)
        .fold(f32::MIN, f32::max)
        .ceil()
        .max(0.0) as usize;
    let (x0, y0) = (min_x.max(clip[0]), min_y.max(clip[1]));
    let (x1, y1) = (max_x.min(clip[2]), max_y.min(clip[3]));
    let colors = v.map(|v| v.color.to_array().map(|c| f32::from(c) / 255.0));
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
            let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
            let t = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
            let texel = texture.sample(u, t);
            let dst = &mut target[y * width + x];
            let mut src = [0.0; 4];
            for i in 0..4 {
                let color = w0 * colors[0][i] + w1 * colors[1][i] + w2 * colors[2][i];
                src[i] = color * texel[i];
            }
            for i in 0..4 {
                dst[i] = src[i] + dst[i] * (1.0 - src[3]);
            }
        }
    }
}
