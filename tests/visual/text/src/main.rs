//! Draws the lines of `samples.txt` with the client's fonts and text
//! settings ([`caspar_ui::theme`]), laid out like `oracle/text_render` lays
//! them out with Qt, and saves the picture, so `compare.py` can measure the
//! difference glyph by glyph:
//!
//! ```text
//! caspar-visual-text <samples.txt> <out.png> <theme> [hinted|unhinted|default] [scale [qt.txt]]
//! ```
//!
//! The fourth argument overrides the client's hinting choice
//! ([`caspar_ui::theme::font_hinting`]), to measure the other one. Without a scale it opens a real window (needs a
//! display, Xvfb) and takes a screenshot; with one it draws headless at that
//! `pixels_per_point`, on the CPU as `egui_glow` would ([`cpu`]). With Qt's
//! metrics file (`oracle/text_render`'s stdout) it also cuts each sample at
//! Qt's elision width, as `QFontMetrics::elidedText` does.
//!
//! Prints one `advance<TAB>height[<TAB>elided]` line per sample (points).
//! `run.sh` runs both sides.
#![deny(missing_docs)]

mod cpu;

use std::sync::{Arc, Mutex};

use caspar_ui::theme::{self, Theme, Weight};
use eframe::egui::{self, Color32, FontId, Pos2};

/// One sample line: pixel size, face, text.
struct Sample {
    px: f32,
    weight: Weight,
    italic: bool,
    text: String,
}

/// The band each sample is drawn in, as `text_render.cpp` has it.
fn row(px: f32) -> f32 {
    px * 2.0 + 4.0
}

fn read_samples(path: &str) -> Vec<Sample> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.splitn(3, '|');
            let px = f.next()?.parse().ok()?;
            let face = f.next()?;
            let text = f.next()?.to_string();
            let (weight, italic) = match face {
                "Bold" => (Weight::Bold, false),
                "Semibold" => (Weight::Semibold, false),
                "Light" => (Weight::Light, false),
                "Italic" => (theme::body_weight(), true),
                _ => (theme::body_weight(), false),
            };
            Some(Sample {
                px,
                weight,
                italic,
                text,
            })
        })
        .collect()
}

struct App {
    samples: Vec<Sample>,
    out: String,
    theme: Theme,
    frames: u32,
    asked: bool,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = self.theme.effective_palette();
        let painter = ui.painter().clone();
        painter.rect_filled(ctx.content_rect(), 0.0, theme::color(palette.window));
        let colour = theme::color(palette.text);
        let mut y = 0.0;
        let mut widths = Vec::new();
        for s in &self.samples {
            let font = FontId::new(s.px, theme::family(s.weight, s.italic));
            let galley = painter.layout_no_wrap(s.text.clone(), font, colour);
            widths.push((galley.size().x, galley.size().y));
            painter.galley(Pos2::new(4.0, y), galley, Color32::PLACEHOLDER);
            y += row(s.px);
        }

        let taken = self.shot.lock().unwrap().take();
        if let Some(image) = taken {
            let w = image.width();
            let h = y as usize;
            let mut buffer = image::RgbImage::new(640, h as u32);
            for yy in 0..h {
                for x in 0..640 {
                    let p = image.pixels()[yy * w + x];
                    buffer.put_pixel(x as u32, yy as u32, image::Rgb([p.r(), p.g(), p.b()]));
                }
            }
            buffer.save(&self.out).expect("write the picture");
            for (w, h) in widths {
                println!("{w}\t{h}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.frames += 1;
        if self.frames >= 3 && !self.asked {
            self.asked = true;
            let shot = self.shot.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    *shot.lock().unwrap() = Some(image);
                }),
            ));
        }
        ctx.request_repaint();
    }
}

/// What `QFontMetrics::elidedText(text, Qt::ElideRight, width)` gives with
/// egui's widths: the text if it fits, else the longest start of it that is
/// narrower than `width` with "…" after it (Qt's loop stops at the first
/// character that reaches the width left for the text, and leaves it out),
/// or nothing when not even "…" fits.
fn elide(ctx: &egui::Context, text: &str, font: &FontId, width: f32) -> String {
    let measure = |s: &str| {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    if measure(text) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for n in (0..chars.len()).rev() {
        let s: String = chars[..n].iter().chain(std::iter::once(&'…')).collect();
        if measure(&s) < width || n == 0 && measure(&s) <= width {
            return s;
        }
    }
    String::new()
}

/// Draws the samples without a window at `scale` physical pixels per point.
fn headless(
    samples: &[Sample],
    theme: Theme,
    hinting: bool,
    scale: f32,
    elide_at: &[f32],
    out: &str,
) {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::fonts());
    theme::apply(&ctx, theme, 12.0);
    ctx.all_styles_mut(|style| style.visuals.text_options.font_hinting = hinting);
    // GDI layout (whole-pixel advances, no kerning) as the client picks it
    // on Windows at this scale, or as WHOLE_PIXEL_ADVANCES=1/0 says.
    let whole_pixels = match std::env::var("WHOLE_PIXEL_ADVANCES").ok().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => theme::whole_pixel_advances(scale != 1.0),
    };
    eframe::epaint::text::whole_pixel::set_whole_pixel_advances(whole_pixels);
    // TEXT_GAMMA=<g>: try egui's `alpha = coverage^g` transfer instead of the
    // theme's (Off), to measure it against Qt's gamma-blended text.
    if let Some(g) = std::env::var("TEXT_GAMMA")
        .ok()
        .and_then(|g| g.parse::<f32>().ok())
    {
        ctx.all_styles_mut(|style| {
            style.visuals.text_options.color_transfer_function =
                eframe::egui::epaint::FontColorTransferFunction::Gamma(g)
        });
    }
    let height: f32 = samples.iter().map(|s| row(s.px)).sum();
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(640.0, height),
        )),
        ..Default::default()
    };
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(scale);
    let palette = theme.effective_palette();
    let colour = theme::color(palette.text);
    let mut textures = std::collections::HashMap::new();
    let mut lines = Vec::new();
    let mut output = None;
    // The first pass loads the fonts; the second paints with them settled.
    for _ in 0..2 {
        lines.clear();
        let full = ctx.run_ui(input.clone(), |ui| {
            let painter = ui.painter().clone();
            let mut y = 0.0;
            for (i, s) in samples.iter().enumerate() {
                let font = FontId::new(s.px, theme::family(s.weight, s.italic));
                let galley = painter.layout_no_wrap(s.text.clone(), font.clone(), colour);
                let elided = elide_at.get(i).map(|w| elide(ui.ctx(), &s.text, &font, *w));
                lines.push((galley.size().x, galley.size().y, elided));
                painter.galley(Pos2::new(4.0, y), galley, Color32::PLACEHOLDER);
                y += row(s.px);
            }
        });
        let mut full = full;
        cpu::apply_textures(&mut textures, &full.textures_delta);
        full.textures_delta.clear();
        output = Some(full);
    }
    let full = output.expect("two passes ran");
    let ppp = full.pixels_per_point;
    let primitives = ctx.tessellate(full.shapes, ppp);
    let width = (640.0 * scale).round() as usize;
    let h = (height * scale).round() as usize;
    let pixels = cpu::paint(
        width,
        h,
        theme::color(palette.window),
        &textures,
        &primitives,
        ppp,
    );
    let mut buffer = image::RgbImage::new(width as u32, h as u32);
    for (i, p) in pixels.iter().enumerate() {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        buffer.put_pixel(
            (i % width) as u32,
            (i / width) as u32,
            image::Rgb([byte(p[0]), byte(p[1]), byte(p[2])]),
        );
    }
    buffer.save(out).expect("write the picture");
    for (w, h, elided) in lines {
        match elided {
            Some(e) => println!("{w}\t{h}\t{e}"),
            None => println!("{w}\t{h}"),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!(
            "usage: caspar-visual-text <samples.txt> <out.png> <theme> [hinted|unhinted|default] [scale [qt.txt]]"
        );
        std::process::exit(2);
    }
    let samples = read_samples(&args[1]);
    let theme = Theme::from_config(&args[3]);
    let scale = args.get(5).and_then(|s| s.parse::<f32>().ok());
    let hinting = match args.get(4).map(String::as_str) {
        Some("hinted") => true,
        Some("unhinted") => false,
        // What the client picks on a single screen at this scale.
        _ => theme::font_hinting(scale.is_some_and(|s| s != 1.0)),
    };
    if let Some(scale) = scale {
        // Qt's elision widths: column 0 is the advance, cut at 60 % in whole
        // pixels (text_render.cpp's elide_at).
        let elide_at: Vec<f32> = args
            .get(6)
            .map(|path| {
                std::fs::read_to_string(path)
                    .unwrap_or_else(|e| panic!("{path}: {e}"))
                    .lines()
                    .filter_map(|l| l.split('\t').next()?.trim().parse::<f32>().ok())
                    .map(|a| (a * 0.6).trunc())
                    .collect()
            })
            .unwrap_or_default();
        headless(&samples, theme, hinting, scale, &elide_at, &args[2]);
        return;
    }
    let height: f32 = samples.iter().map(|s| row(s.px)).sum();
    let app = App {
        samples,
        out: args[2].clone(),
        theme,
        frames: 0,
        asked: false,
        shot: Arc::new(Mutex::new(None)),
    };
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Text visual")
            .with_inner_size([640.0, height]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Text visual",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, theme, 12.0);
            cc.egui_ctx
                .all_styles_mut(|style| style.visuals.text_options.font_hinting = hinting);
            Ok(Box::new(app))
        }),
    )
    .expect("run the window");
}
