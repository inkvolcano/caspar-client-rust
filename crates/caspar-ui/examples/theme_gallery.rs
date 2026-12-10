//! Draws the widgets `oracle/theme` renders with Qt (a tab bar, a list with a
//! selected row, a line edit, a button and a label at FontSize 12) in the
//! egui theme, and saves a screenshot, for side-by-side comparison with
//! `tests/golden/theme/<Theme>.png`:
//!
//! ```text
//! cargo run -p caspar-ui --example theme_gallery -- Flat /tmp/flat-egui.ppm
//! ```
//!
//! The screenshot is written as binary PPM (no image dependency); convert it
//! with any image tool.

use caspar_ui::theme::{self, Theme};
use eframe::egui::{self, Color32, Sense, Stroke, Ui};

struct Gallery {
    theme: Theme,
    out: String,
    frames: u32,
    filter: String,
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = self.theme.palette();
        let body = egui::TextStyle::Body.resolve(ui.style());
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::color(p.window))
                    .inner_margin(9.0),
            )
            .show(ui, |ui| {
                // Tab bar: selected "Library", unselected "Inspector".
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (i, name) in ["Library", "Inspector"].into_iter().enumerate() {
                        let galley =
                            ui.painter()
                                .layout_no_wrap(name.into(), body.clone(), Color32::WHITE);
                        let size = galley.size() + egui::vec2(20.0, 5.0);
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(size.x, size.y.max(21.0)),
                            Sense::hover(),
                        );
                        let (fill, text) = if i == 0 {
                            (p.tab_selected, p.text)
                        } else {
                            (p.tab, p.text_dim)
                        };
                        let sheet = self.theme.stylesheet();
                        let rule = if i == 0 {
                            "QTabBar::tab:selected"
                        } else {
                            "QTabBar::tab"
                        };
                        match sheet.fill(rule, "background-color") {
                            Some(f) => theme::paint_fill(ui.painter(), rect, &f),
                            None => {
                                ui.painter().rect_filled(rect, 0.0, theme::color(fill));
                            }
                        }
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            name,
                            body.clone(),
                            theme::color(text),
                        );
                    }
                });
                // List with the second row selected.
                egui::Frame::new()
                    .fill(theme::color(p.base))
                    .stroke(Stroke::new(1.0, theme::color(p.border)))
                    .inner_margin(1.0)
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(ui.available_width(), 120.0));
                        for (i, name) in ["AMB", "CG1080i50", "GO1080p25", "SPLIT"]
                            .into_iter()
                            .enumerate()
                        {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 18.0),
                                Sense::hover(),
                            );
                            if i == 1 {
                                ui.painter()
                                    .rect_filled(rect, 0.0, theme::color(p.selection));
                            }
                            ui.painter().text(
                                rect.left_center() + egui::vec2(4.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                name,
                                body.clone(),
                                theme::color(p.text),
                            );
                        }
                    });
                ui.horizontal(|ui| {
                    ui.add(
                        caspar_common::text_field::TextField::singleline(&mut self.filter)
                            .desired_width(250.0),
                    );
                    let _ = ui.button("Refresh");
                });
                ui.label("Open Sans 12px: The quick brown fox 0123456789");
            });

        self.frames += 1;
        if self.frames == 5 {
            let out = self.out.clone();
            let close = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let mut ppm =
                        format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
                    for px in image.pixels() {
                        ppm.extend_from_slice(&[px.r(), px.g(), px.b()]);
                    }
                    std::fs::write(&out, ppm).expect("write screenshot");
                    close.send_viewport_cmd(egui::ViewportCommand::Close);
                }),
            ));
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let theme = Theme::from_config(&args.next().unwrap_or_default());
    let out = args.next().unwrap_or_else(|| "theme-gallery.ppm".into());
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([360.0, 240.0]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "theme gallery",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, theme, 12.0);
            Ok(Box::new(Gallery {
                theme,
                out,
                frames: 0,
                filter: "Filter".into(),
            }))
        }),
    )
}
