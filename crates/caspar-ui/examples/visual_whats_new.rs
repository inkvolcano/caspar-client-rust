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

#![allow(
    clippy::disallowed_methods,
    reason = "a picture harness waits for the screen grab and its programs"
)]

use std::path::PathBuf;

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
            // The dialog is its own OS window, its inside the whole window
            // (the C++ harness grabs the dialog without its title bar). An
            // immediate viewport takes no Screenshot command: grab it off
            // the screen as the splash is.
            let window = caspar_common::os_window::viewport_id(egui::Id::unique(Some(
                caspar_panel_settings::info_dialogs::WhatsNewDialog::TITLE,
            )));
            let inside = self
                .help
                .whats_new
                .as_ref()
                .expect("window open")
                .inside_rect();
            let on_screen = ctx
                .input_for(window, |i| i.viewport().inner_rect)
                .expect("the window's place");
            let rect = inside.translate(on_screen.min.to_vec2());
            let ppp = ctx.pixels_per_point();
            let path = self.out.join(format!("{}.png", VIEWS[self.at]));
            let (w, h) = (
                (rect.width() * ppp).round() as u32,
                (rect.height() * ppp).round() as u32,
            );
            let (x, y) = (
                (rect.min.x * ppp).round() as i32,
                (rect.min.y * ppp).round() as i32,
            );
            let status = std::process::Command::new("import")
                .args(["-silent", "-window", "root", "-crop"])
                .arg(format!("{w}x{h}+{x}+{y}"))
                .arg("+repage")
                .arg(&path)
                .status()
                .expect("ImageMagick import");
            assert!(status.success());
            println!("{} {w}x{h} at {x},{y}", path.display());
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
            }))
        }),
    )
}
