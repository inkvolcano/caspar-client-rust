//! ClearType text in a real OpenGL window (Mesa under Xvfb in CI) against the CPU model.
//!
//! Draws white, black and coloured text at three sizes on the backgrounds the blend
//! assumes, with sub-pixel text on, takes a screenshot, and checks every pixel of the text
//! against `caspar_cleartype::draw_meshes`: proof that the patched shader and dual-source
//! blend draw what the model (and so Qt's `qt_alphargbblit_argb32`) says. It also checks
//! that the text has colour fringes, so a painter that fell back to grey cannot pass.
//!
//! Runs on Linux with a display only (`xvfb-run cargo test`); elsewhere it says why it
//! skipped. Windows CI has no OpenGL 3.3 (GDI's 1.1), see docs/software-rendering.md.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, ColorImage, FontId, Pos2, Rect, Shape};
use eframe::epaint::text::lcd::{set_lcd_text, LcdText, SubpixelOrder};

const DARK: Color32 = Color32::from_gray(43);
const LIGHT: Color32 = Color32::WHITE;
const SIZE: [f32; 2] = [520.0, 260.0];

fn settings() -> LcdText {
    LcdText {
        order: SubpixelOrder::Rgb,
        gamma: 1.4,
        background_for_light_text: 43.0 / 255.0,
        background_for_dark_text: 1.0,
    }
}

type Outcome = Arc<Mutex<Option<Result<String, String>>>>;

struct App {
    frames: u32,
    outcome: Outcome,
    /// Each shape, with the rect to compare and whether its text is grey (white or black).
    shapes: Vec<(Shape, Rect, bool)>,
}

impl App {
    fn scene(ctx: &egui::Context) -> Vec<(Shape, Rect, bool)> {
        let mut shapes = Vec::new();
        let text = "The quick brown fox jumps 0123456789 Wij";
        let lines = [
            (DARK, Color32::WHITE),
            (DARK, Color32::from_rgb(79, 195, 247)),
            (LIGHT, Color32::BLACK),
            (LIGHT, Color32::from_rgb(200, 30, 30)),
        ];
        let mut y = 4.0;
        for size in [9.0, 12.0, 18.0] {
            for (bg, fg) in lines {
                let galley = ctx.fonts_mut(|f| {
                    f.layout_no_wrap(text.to_owned(), FontId::proportional(size), fg)
                });
                let rect = Rect::from_min_size(Pos2::new(6.0, y), galley.size());
                let band = rect.expand(4.0);
                shapes.push((Shape::rect_filled(band, 0.0, bg), Rect::NOTHING, false));
                let grey = fg.r() == fg.g() && fg.g() == fg.b();
                shapes.push((Shape::galley(rect.min, galley, fg), rect.expand(1.0), grey));
                y += rect.height().ceil() + 2.0;
            }
        }
        shapes
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.shapes.is_empty() {
            self.shapes = Self::scene(&ctx);
        }
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(ctx.content_rect(), 0.0, Color32::from_gray(128));
        for (shape, _, _) in &self.shapes {
            painter.add(shape.clone());
        }
        self.frames += 1;
        if self.frames == 4 {
            // The model of this frame: the same shapes, tessellated as egui does, onto
            // the background bands, with the atlas as it is now.
            let ppp = ctx.pixels_per_point();
            let clipped: Vec<_> = self
                .shapes
                .iter()
                .map(|(shape, _, _)| egui::epaint::ClippedShape {
                    clip_rect: Rect::EVERYTHING,
                    shape: shape.clone(),
                    transform_after_tessellation: Default::default(),
                })
                .collect();
            let meshes: Vec<_> =
                ctx.tessellate(clipped, ppp)
                    .into_iter()
                    .filter_map(|p| match p.primitive {
                        egui::epaint::Primitive::Mesh(mesh) => Some(mesh),
                        egui::epaint::Primitive::Callback(_)
                        | egui::epaint::Primitive::Clear(_) => None,
                    })
                    .collect();
            let atlas = ctx.fonts(|f| f.image());
            let texts: Vec<(Rect, bool)> = self
                .shapes
                .iter()
                .filter(|(_, r, _)| r.is_positive())
                .map(|(_, r, grey)| (*r, *grey))
                .collect();
            let bands: Vec<(Rect, Color32)> = self
                .shapes
                .iter()
                .filter_map(|(s, _, _)| match s {
                    Shape::Rect(r) => Some((r.rect, r.fill)),
                    _ => None,
                })
                .collect();
            let outcome = self.outcome.clone();
            let close = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |shot| {
                    if let Some(path) = std::env::var_os("CLEARTYPE_SHOT") {
                        save_ppm(&shot, path.as_ref());
                    }
                    let result = if (ppp - 1.0).abs() > f32::EPSILON {
                        Err(format!("pixels_per_point {ppp}, the model needs 1"))
                    } else {
                        compare(&shot, &meshes, &atlas, &texts, &bands)
                    };
                    *outcome.lock().unwrap() = Some(result);
                    close.send_viewport_cmd(egui::ViewportCommand::Close);
                }),
            ));
        }
        ctx.request_repaint();
    }
}

/// The screenshot as a PPM, for looking at (`CLEARTYPE_SHOT=<file>`).
fn save_ppm(image: &ColorImage, path: &std::path::Path) {
    let [w, h] = image.resolution();
    let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
    for px in image.pixels() {
        ppm.extend_from_slice(&[px.r(), px.g(), px.b()]);
    }
    std::fs::write(path, ppm).expect("write the screenshot");
}

fn compare(
    shot: &ColorImage,
    meshes: &[egui::Mesh],
    atlas: &ColorImage,
    texts: &[(Rect, bool)],
    bands: &[(Rect, Color32)],
) -> Result<String, String> {
    let mut model = ColorImage::filled(shot.resolution(), Color32::from_gray(128));
    for (rect, fill) in bands {
        for y in rect.min.y as usize..rect.max.y as usize {
            for x in rect.min.x as usize..rect.max.x as usize {
                if x < model.resolution()[0] && y < model.resolution()[1] {
                    model[(x, y)] = *fill;
                }
            }
        }
    }
    caspar_cleartype::draw_meshes(&mut model, meshes, atlas, &settings());
    let (mut checked, mut worst, mut off) = (0, 0, Vec::new());
    let (mut grey_pixels, mut fringed) = (0, 0);
    for (rect, grey) in texts {
        for y in rect.min.y.max(0.0) as usize..(rect.max.y as usize).min(shot.resolution()[1]) {
            for x in rect.min.x.max(0.0) as usize..(rect.max.x as usize).min(shot.resolution()[0]) {
                let (a, b) = (shot[(x, y)], model[(x, y)]);
                let diff = a
                    .r()
                    .abs_diff(b.r())
                    .max(a.g().abs_diff(b.g()))
                    .max(a.b().abs_diff(b.b()));
                worst = worst.max(diff);
                checked += 1;
                if diff > 2 && off.len() < 10 {
                    off.push(format!("({x},{y}) window {a:?} model {b:?}"));
                }
                // White and black text: any colour is a ClearType fringe.
                if *grey {
                    grey_pixels += 1;
                    if a.r().abs_diff(a.b()) > 40 {
                        fringed += 1;
                    }
                }
            }
        }
    }
    let summary = format!(
        "{checked} text pixels, worst channel difference {worst}, {fringed} of {grey_pixels} white or black text pixels with colour fringes"
    );
    if worst > 2 {
        return Err(format!("{summary}\n{}", off.join("\n")));
    }
    if fringed < grey_pixels / 50 {
        return Err(format!(
            "{summary}: too few fringes, the text was drawn grey"
        ));
    }
    Ok(summary)
}

fn main() {
    if !cfg!(target_os = "linux") {
        println!("opengl: skipped (Linux with Mesa only)");
        return;
    }
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        println!("opengl: skipped (no display; run under xvfb-run)");
        return;
    }
    let outcome: Outcome = Arc::default();
    let app_outcome = outcome.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(SIZE)
            .with_resizable(false),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let run = eframe::run_native(
        "ClearType test",
        options,
        Box::new(move |cc| {
            let gl = cc.gl.as_deref().ok_or("no OpenGL context")?;
            if !eframe::egui_glow::lcd::supports_lcd_text(gl) {
                return Err("this OpenGL has no dual-source blending (3.3)".into());
            }
            set_lcd_text(settings());
            Ok(Box::new(App {
                frames: 0,
                outcome: app_outcome,
                shapes: Vec::new(),
            }))
        }),
    );
    if let Err(err) = run {
        panic!("opengl: the window did not run: {err}");
    }
    let result = outcome.lock().unwrap().take();
    match result {
        Some(Ok(summary)) => println!("opengl: ok, {summary}"),
        Some(Err(err)) => panic!("opengl: the window differs from the model: {err}"),
        None => panic!("opengl: no screenshot was taken"),
    }
}
