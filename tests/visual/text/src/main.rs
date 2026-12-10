//! Draws the lines of `samples.txt` with the client's fonts and text
//! settings ([`caspar_ui::theme`]), laid out like `oracle/text_render` lays
//! them out with Qt, and saves the picture, so `compare.py` can measure the
//! difference glyph by glyph:
//!
//! ```text
//! caspar-visual-text <samples.txt> <out.png> <theme> [hinted|unhinted]
//! ```
//!
//! The last argument overrides [`caspar_ui::theme::FONT_HINTING`], to measure
//! the other choice.
//!
//! Prints one `advance<TAB>height` line per sample. Needs a display (Xvfb);
//! `run.sh` runs both sides.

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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: caspar-visual-text <samples.txt> <out.png> <theme> [hinted|unhinted]");
        std::process::exit(2);
    }
    let samples = read_samples(&args[1]);
    let theme = Theme::from_config(&args[3]);
    let hinting = match args.get(4).map(String::as_str) {
        Some("hinted") => true,
        Some("unhinted") => false,
        _ => theme::FONT_HINTING,
    };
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
