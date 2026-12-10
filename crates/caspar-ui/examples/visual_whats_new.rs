//! The Rust half of `tests/visual/whats-new`: the splash screen (the real
//! splash window, grabbed off the screen with ImageMagick's `import` while it
//! is up, as the window's first pass would leave it) and the What's New
//! window as the shell draws it over the real database: at the top, at the
//! Configurable Hotkeys section and at the end. One PNG per view.
//!
//! ```text
//! HOME=<fixture home> cargo run -p caspar-ui --example visual_whats_new -- <out-dir>
//! ```
//!
//! `tests/visual/whats-new/capture.sh` runs it beside the C++ harness on the
//! same fixture home; see `docs/visual/whats-new.md`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use caspar_core::client::DatabaseSource;
use caspar_ui::host::help::Help;
use caspar_ui::services::Services;
use caspar_ui::splash::{self, Splash};
use caspar_ui::theme::{self, Theme};
use eframe::egui;

const VIEWS: [&str; 6] = [
    "whats-new",
    "whats-new-hotkeys",
    "whats-new-dialog-positioning",
    "whats-new-ograf",
    "whats-new-reference-from-preview",
    "whats-new-end",
];

struct Capture {
    help: Help,
    splash: Splash,
    out: PathBuf,
    at: usize,
    frame: u32,
    pending: Arc<Mutex<bool>>,
}

impl Capture {
    /// The splash as the window's first pass shows it, grabbed off the
    /// screen while the pass is still running (the window is being built).
    fn splash(&mut self, ctx: &egui::Context) {
        self.splash.show(ctx);
        let monitor = ctx
            .input(|i| i.viewport().monitor_size)
            .expect("monitor size");
        let at = splash::position(monitor);
        let path = self.out.join("splash.png");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let status = std::process::Command::new("import")
            .args(["-silent", "-window", "root", "-crop"])
            .arg(format!(
                "{}x{}+{}+{}",
                splash::SIZE.x,
                splash::SIZE.y,
                at.x,
                at.y
            ))
            .arg("+repage")
            .arg(&path)
            .status()
            .expect("ImageMagick import");
        assert!(status.success());
        println!(
            "{} 512x512 at {},{} on {}x{}",
            path.display(),
            at.x,
            at.y,
            monitor.x,
            monitor.y
        );
    }

    fn scroll(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.help.whats_new.as_mut() else {
            return;
        };
        if self.frame != 1 {
            return;
        }
        // (frame 1: the first frame after the list is laid out)
        match VIEWS[self.at] {
            "whats-new" => {}
            "whats-new-end" => dialog.scroll_to_end(),
            view => {
                let anchor = format!("#{}", view.trim_start_matches("whats-new-"));
                dialog.follow(ctx, &anchor);
            }
        }
    }
}

impl eframe::App for Capture {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |_| {});
        if self.at == usize::MAX {
            self.splash(&ctx);
            self.at = 0;
            self.help.whats_new_on_startup();
            ctx.request_repaint();
            return;
        }
        if *self.pending.lock().unwrap() {
            self.help.ui(&ctx);
            ctx.request_repaint();
            return;
        }
        if self.at == VIEWS.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.scroll(&ctx);
        self.help.ui(&ctx);
        // Counted once the list is laid out (a slice per frame).
        if self.help.whats_new.as_ref().is_some_and(|d| d.laid_out()) {
            self.frame += 1;
        }
        if self.frame == 10 {
            // The inside, as the C++ harness grabs the dialog without its
            // title bar.
            let rect = self
                .help
                .whats_new
                .as_ref()
                .expect("window open")
                .inside_rect();
            let ppp = ctx.pixels_per_point();
            let path = self.out.join(format!("{}.png", VIEWS[self.at]));
            let pending = self.pending.clone();
            *pending.lock().unwrap() = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let x0 = (rect.min.x * ppp).round().max(0.0) as usize;
                    let y0 = (rect.min.y * ppp).round().max(0.0) as usize;
                    let x1 = ((rect.max.x * ppp).round() as usize).min(image.width());
                    let y1 = ((rect.max.y * ppp).round() as usize).min(image.height());
                    let mut buf = image::RgbImage::new((x1 - x0) as u32, (y1 - y0) as u32);
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let px = image.pixels()[y * image.width() + x];
                            buf.put_pixel(
                                (x - x0) as u32,
                                (y - y0) as u32,
                                image::Rgb([px.r(), px.g(), px.b()]),
                            );
                        }
                    }
                    buf.save(&path).expect("write screenshot");
                    println!(
                        "{} {}x{} at {},{}",
                        path.display(),
                        x1 - x0,
                        y1 - y0,
                        rect.min.x,
                        rect.min.y
                    );
                    *pending.lock().unwrap() = false;
                }),
            ));
            self.frame = 0;
            self.at += 1;
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "visual-whats-new".into()),
    );
    std::fs::create_dir_all(&out).expect("out dir");
    let home = std::env::var("HOME").expect("HOME");
    let database = PathBuf::from(home).join(".CasparCG/Client/Database.s3db");
    let services = Services::start(&DatabaseSource::File(database)).expect("database");
    let db = &services.core.database;
    let theme_name = db.get_configuration_by_name("Theme").value;
    let font = db.get_configuration_by_name("FontSize").value;
    let help = Help::new(Some(&services));
    let native = eframe::NativeOptions {
        // The main window, as caspar_ui::run opens it.
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(caspar_ui::window::DEFAULT_SIZE)
            .with_position([0.0, 0.0]),
        ..Default::default()
    };
    eframe::run_native(
        "visual whats new",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::apply(
                &cc.egui_ctx,
                Theme::from_config(&theme_name),
                theme::font_size(&font),
            );
            Ok(Box::new(Capture {
                help,
                splash: Splash::default(),
                out,
                at: usize::MAX,
                frame: 0,
                pending: Arc::new(Mutex::new(false)),
            }))
        }),
    )
}
