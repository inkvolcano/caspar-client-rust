//! Draws one Markdown file as the update and server download dialogs do
//! ([`caspar_common::markdown::show`]), 540 px wide on Qt's default palette
//! (white, black text, `#0000ff` links) in Open Sans at 12 px, and saves the
//! picture, so `compare.py` can put it next to `oracle/markdown`'s.
//!
//!   caspar-visual-release-notes <file.md> <out.png>

#![deny(missing_docs)]

use std::sync::{Arc, Mutex};

use caspar_ui::theme::{self, Theme};
use eframe::egui::{self, Color32};

/// The picture's width, as the oracle's.
const WIDTH: f32 = 540.0;
/// `QTextDocument::documentMargin`.
const MARGIN: f32 = 4.0;

struct App {
    doc: caspar_common::markdown::Document,
    out: String,
    frames: u32,
    asked: bool,
    height: f32,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.painter()
            .rect_filled(ctx.content_rect(), 0.0, Color32::WHITE);
        let rect = egui::Rect::from_min_size(
            egui::pos2(MARGIN, MARGIN),
            egui::vec2(WIDTH - 2.0 * MARGIN, 100_000.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        caspar_common::markdown::show(&mut child, &self.doc);
        self.height = child.min_rect().bottom() + MARGIN;

        let taken = self.shot.lock().unwrap().take();
        if let Some(image) = taken {
            let w = image.width();
            let h = (self.height.ceil() as usize).min(image.height());
            let mut buffer = image::RgbImage::new(WIDTH as u32, h as u32);
            for y in 0..h {
                for x in 0..WIDTH as usize {
                    let p = image.pixels()[y * w + x];
                    buffer.put_pixel(x as u32, y as u32, image::Rgb([p.r(), p.g(), p.b()]));
                }
            }
            buffer.save(&self.out).expect("write the picture");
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
    if args.len() < 3 {
        eprintln!("usage: caspar-visual-release-notes <file.md> <out.png>");
        std::process::exit(2);
    }
    let text = std::fs::read_to_string(&args[1]).expect("read the notes");
    let app = App {
        doc: caspar_common::markdown::parse(&text),
        out: args[2].clone(),
        frames: 0,
        asked: false,
        height: 0.0,
        shot: Arc::new(Mutex::new(None)),
    };
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Release notes visual")
            .with_inner_size([WIDTH, 1400.0]),
        // glow, as the shipped client draws where OpenGL works: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Release notes visual",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, Theme::Light, 12.0);
            cc.egui_ctx.all_styles_mut(|style| {
                style.visuals.override_text_color = None;
                style.visuals.widgets.noninteractive.fg_stroke.color = Color32::BLACK;
                style.visuals.hyperlink_color = Color32::from_rgb(0, 0, 255);
                style.visuals.panel_fill = Color32::WHITE;
            });
            Ok(Box::new(app))
        }),
    )
    .expect("run the window");
}
