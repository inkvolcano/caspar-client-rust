//! Draws the scroll bars, a tooltip and item-view rows with
//! `caspar_common::qt_chrome` in one theme, at the sizes and states
//! `oracle/qt_chrome` renders with Qt, and saves a screenshot; the crops of
//! it sit beside Qt's in `docs/visual/qt-chrome/` (`oracle/qt_chrome/compare.py`).
//!
//! ```text
//! xvfb-run -a cargo run -p caspar-ui --example qt_chrome_gallery -- Flat /tmp/flat.png
//! ```
//!
//! Prints `name x y w h` for each part it drew.

use caspar_common::qt_chrome::{self, item_row, ItemKind, QtScrollArea as _};
use caspar_ui::theme::{self, Theme};
use eframe::egui::{self, pos2, vec2, Rect, Sense, Ui};

struct Gallery {
    out: String,
    frames: u32,
    extent: f32,
    printed: bool,
    pending: std::sync::Arc<std::sync::Mutex<bool>>,
}

const ROWS: [&str; 4] = ["AMB", "CG1080i50", "GO1080p25", "SPLIT"];

impl Gallery {
    fn parts(&self) -> Vec<(&'static str, Rect)> {
        let e = self.extent;
        vec![
            (
                "scroll-v",
                Rect::from_min_size(pos2(20.0 + 100.0, 20.0), vec2(e, 200.0)),
            ),
            (
                "scroll-h",
                Rect::from_min_size(pos2(160.0, 20.0 + 100.0), vec2(200.0, e)),
            ),
            (
                "tooltip-1",
                Rect::from_min_size(pos2(400.0, 20.0), vec2(1.0, 1.0)),
            ),
            (
                "tooltip-2",
                Rect::from_min_size(pos2(400.0, 60.0), vec2(1.0, 1.0)),
            ),
            (
                "tree-current",
                Rect::from_min_size(pos2(20.0, 260.0), vec2(200.0, 140.0)),
            ),
        ]
    }
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |ui| {
            let first = self.frames == 0;
            // A view 100 + bar wide, 200 tall, 600 of content at 100: Qt's
            // range 0..400, page 200, value 100.
            let v = Rect::from_min_size(pos2(20.0, 20.0), vec2(100.0 + self.extent, 200.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(v));
            let mut area = egui::ScrollArea::vertical()
                .id_salt("v")
                .auto_shrink([false, false]);
            if first {
                area = area.vertical_scroll_offset(100.0);
            }
            area.show_qt(&mut child, |ui| {
                ui.allocate_exact_size(vec2(100.0, 600.0), Sense::hover());
            });
            let h = Rect::from_min_size(pos2(160.0, 20.0), vec2(200.0, 100.0 + self.extent));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(h));
            let mut area = egui::ScrollArea::horizontal()
                .id_salt("h")
                .auto_shrink([false, false]);
            if first {
                area = area.horizontal_scroll_offset(100.0);
            }
            area.show_qt(&mut child, |ui| {
                ui.allocate_exact_size(vec2(600.0, 100.0), Sense::hover());
            });
            // Rows: one selected, the current one (focused, not selected).
            let rows = Rect::from_min_size(pos2(20.0, 260.0), vec2(200.0, 140.0));
            ui.painter()
                .rect_filled(rows, 0.0, ui.visuals().extreme_bg_color);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rows.shrink(1.0)));
            child.spacing_mut().item_spacing.y = 0.0;
            for (i, name) in ROWS.iter().enumerate() {
                let r = item_row(&mut child, ItemKind::Tree, false, *name);
                if i == 1 && self.frames >= 2 && !r.has_focus() {
                    r.request_focus();
                }
            }
        });
        qt_chrome::tip::paint_tip_at(
            &ctx,
            egui::Id::unique("tip1"),
            "Restart the selected item",
            pos2(400.0, 20.0),
        );
        qt_chrome::tip::paint_tip_at(
            &ctx,
            egui::Id::unique("tip2"),
            "Line one\nLine two is longer",
            pos2(400.0, 60.0),
        );
        self.frames += 1;
        if !self.printed && self.frames == 30 {
            self.printed = true;
            for (name, r) in self.parts() {
                println!(
                    "{name} {} {} {} {}",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height()
                );
            }
            let out = self.out.clone();
            let pending = self.pending.clone();
            *pending.lock().unwrap() = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let mut buf = image::RgbImage::new(image.width() as u32, image.height() as u32);
                    for (i, px) in image.pixels().iter().enumerate() {
                        buf.put_pixel(
                            (i % image.width()) as u32,
                            (i / image.width()) as u32,
                            image::Rgb([px.r(), px.g(), px.b()]),
                        );
                    }
                    buf.save(&out).expect("write screenshot");
                    *pending.lock().unwrap() = false;
                }),
            ));
        }
        if self.printed && !*self.pending.lock().unwrap() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let theme = Theme::from_config(&args.next().unwrap_or_else(|| "Flat".into()));
    let out = args.next().unwrap_or_else(|| "qt-chrome.png".into());
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([700.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "qt chrome gallery",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, theme, 12.0);
            let extent = qt_chrome::chrome(&cc.egui_ctx).scroll_v.extent;
            Ok(Box::new(Gallery {
                out,
                frames: 0,
                extent,
                printed: false,
                pending: Default::default(),
            }))
        }),
    )
}
