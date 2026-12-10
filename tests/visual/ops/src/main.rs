//! Item 187: draws one of the shell's show-operation panels or dialogs from a
//! fixture and writes a PNG, for the side-by-side images in `docs/visual/`.
//! `tests/visual/ops/run.sh` runs it beside the C++ client's capture hook
//! (`oracle/visual_ops`).
//!
//! ```text
//! visual-ops <target> <fixture.sql> <rundown.xml> <out.png> <W>x<H> [find text]
//! ```
//!
//! The database is the shell's own (`~/.CasparCG/Client/Database.s3db` under
//! `$HOME`), initialised as the client does and then given the fixture's SQL,
//! so the panels read their settings and servers the way they do in the
//! window. The rundown opens through File > Open's code. Panels are drawn in
//! one dock tab with the window's dock style; dialogs are drawn over a magenta
//! background that the run script trims away.

use std::path::PathBuf;
use std::time::Instant;

use caspar_core::client::{open_database_in, DatabaseSource};
use caspar_ui::config::Config;
use caspar_ui::dock::Tab;
use caspar_ui::host::ops::{OpsConfig, OpsHost, ShellRundown};
use caspar_ui::host::rundown_file::{NativeDialogs, RundownFiles};
use caspar_ui::host::workspace_files::{TabFiles, WorkspaceTabs};
use caspar_ui::hosted::{HostedPanels, ShellHost, TimedLocks};
use caspar_ui::menu::Command;
use caspar_ui::mock::MockData;
use caspar_ui::panels::{self, PanelContext, PanelKind};
use caspar_ui::services::Services;
use caspar_ui::shell::Shell;
use caspar_ui::theme;
use eframe::egui;
use egui_dock::{DockArea, DockState, TabViewer};

/// The magenta the dialogs are drawn over (trimmed by the run script).
const BACKDROP: egui::Color32 = egui::Color32::from_rgb(255, 0, 255);

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Panel(PanelKind),
    SimpleMode,
    Dialog(Command),
}

fn target(name: &str) -> Target {
    match name {
        "shotbox" => Target::Panel(PanelKind::Shotbox),
        "trigger-banks" => Target::Panel(PanelKind::TriggerBanks),
        "sheets" => Target::Panel(PanelKind::Sheets),
        "simple-mode" => Target::SimpleMode,
        "find-replace" => Target::Dialog(Command::FindAndReplace),
        "readiness" => Target::Dialog(Command::CheckBeforeGoingLive),
        "rundown-versions" => Target::Dialog(Command::RundownVersions),
        other => panic!("unknown target {other}"),
    }
}

struct Harness {
    target: Target,
    out: PathBuf,
    find: String,
    shell: Shell,
    hosted: HostedPanels,
    services: Services,
    timed_locks: TimedLocks,
    data: MockData,
    selected: Option<usize>,
    dock: DockState<Tab>,
    frame: u32,
    asked: bool,
}

struct Viewer<'a> {
    cx: PanelContext<'a>,
}

impl TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::unique(format!("{tab:?}"))
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        match tab {
            Tab::Panel(id) => caspar_common::panel_registry::display_name(id).into(),
            Tab::SimpleMode => "Simple Mode".into(),
            _ => "".into(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        match tab {
            Tab::Panel(id) => {
                if let Some(kind) = PanelKind::from_id(id) {
                    panels::draw(kind, ui, &mut self.cx);
                }
            }
            Tab::SimpleMode => panels::simple_mode(ui, &mut self.cx),
            _ => {}
        }
    }

    fn is_closeable(&self, _tab: &Tab) -> bool {
        false
    }
}

impl Harness {
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let palette = self.shell.theme.effective_palette();
        let now = chrono::Local::now();
        match self.target {
            Target::Dialog(command) => {
                if self.frame == 1 {
                    OpsHost::run(
                        command,
                        &mut self.shell,
                        &mut self.hosted,
                        Some(&self.services),
                        now,
                    );
                    if command == Command::FindAndReplace {
                        self.find_all();
                    }
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(BACKDROP))
                    .show(ui, |_| {});
                let hosted = &mut self.hosted;
                let mut writes = Vec::new();
                hosted.ops.windows(
                    &ctx,
                    &mut hosted.rundown.model,
                    OpsConfig {
                        config: &mut self.shell.config,
                        writes: &mut writes,
                    },
                    Some(&self.services),
                    now,
                );
            }
            Target::Panel(_) | Target::SimpleMode => {
                let dock_style = palette.dock_style(&ctx.global_style());
                let host = ShellHost {
                    shell: &mut self.shell,
                    services: Some(&self.services),
                    writes: Vec::new(),
                    servers: Vec::new(),
                    timed_locks: &mut self.timed_locks,
                    now: now.with_timezone(&chrono::Utc),
                    help: None,
                    server_downloads: Vec::new(),
                    server_configs: Vec::new(),
                    sheets: None,
                };
                let mut viewer = Viewer {
                    cx: PanelContext {
                        data: &self.data,
                        palette: &palette,
                        time: 0.0,
                        selected: &mut self.selected,
                        hosted: &mut self.hosted,
                        host,
                        rebuild_layout: false,
                        release_outline: None,
                    },
                };
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(palette.window.to_color32()))
                    .show(ui, |ui| {
                        DockArea::new(&mut self.dock)
                            .style(dock_style)
                            .show_close_buttons(false)
                            .show_add_buttons(false)
                            .show_leaf_close_all_buttons(false)
                            .show_leaf_collapse_buttons(false)
                            .show_inside(ui, &mut viewer);
                    });
            }
        }
    }

    /// Types the fixture's text into Find and presses Find All.
    fn find_all(&mut self) {
        let hosted = &mut self.hosted;
        let Some(window) = hosted.ops.find.as_mut() else {
            return;
        };
        window.model.find = self.find.clone();
        window.model.settings_changed();
        let mut playout = Vec::new();
        let mut rundown = ShellRundown::new(
            &mut hosted.rundown.model,
            &mut hosted.ops.extras,
            &mut playout,
        );
        window.model.find_all(&[&mut rundown], Some(0));
    }
}

impl eframe::App for Harness {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame += 1;
        self.hosted.pump(chrono::Local::now(), Some(&self.services));
        self.draw(ui);
        // Let the rundown, the servers' first attempt and the layout settle.
        if self.frame >= 40 && !self.asked {
            self.asked = true;
            let out = self.out.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let [w, h] = image.resolution();
                    let rgba: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
                    image::save_buffer(&out, &rgba, w as u32, h as u32, image::ColorType::Rgba8)
                        .expect("write the PNG");
                    eprintln!("visual: wrote {} ({w}x{h})", out.display());
                    std::process::exit(0);
                }),
            ));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [name, sql, rundown, out, size, rest @ ..] = args.as_slice() else {
        eprintln!(
            "usage: visual-ops <target> <fixture.sql> <rundown.xml> <out.png> <W>x<H> [find]"
        );
        std::process::exit(2);
    };
    let target = target(name);
    let (w, h) = size.split_once('x').expect("WxH");
    let (w, h): (f32, f32) = (w.parse().unwrap(), h.parse().unwrap());

    // The database as the client makes it, then the fixture.
    let home = PathBuf::from(caspar_settings::paths::home_path());
    let file = home.join(".CasparCG/Client/Database.s3db");
    let source = DatabaseSource::File(file.clone());
    drop(open_database_in(&home, &source).expect("initialise the database"));
    let conn = rusqlite::Connection::open(&file).unwrap();
    conn.execute_batch(&std::fs::read_to_string(sql).expect("read the fixture"))
        .expect("run the fixture");
    drop(conn);
    let services = Services::start(&source).expect("start the services");
    let config: Config = services
        .core
        .database
        .get_all_configurations()
        .into_iter()
        .collect();

    let shell = Shell::new(config, false);
    let mut hosted = HostedPanels::new(&shell.config, Some(&services), false);
    if !rundown.is_empty() {
        let mut files: RundownFiles<caspar_rundown_tabs::TabId> = RundownFiles::new(
            home.to_string_lossy().to_string(),
            true,
            false,
            Instant::now(),
        );
        let mut tab_files = TabFiles::new();
        let mut tabs = WorkspaceTabs::new(&mut tab_files, &mut hosted.rundown.model);
        files.open(
            &mut tabs,
            &*services.core.database,
            &mut NativeDialogs,
            rundown,
        );
    }
    let dock = DockState::new(vec![match target {
        Target::Panel(kind) => Tab::Panel(kind.id().to_string()),
        _ => Tab::SimpleMode,
    }]);
    let harness = Harness {
        target,
        out: PathBuf::from(out),
        find: rest.first().cloned().unwrap_or_default(),
        shell,
        hosted,
        services,
        timed_locks: TimedLocks::new(),
        data: MockData::new(),
        selected: None,
        dock,
        frame: 0,
        asked: false,
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title("visual-ops")
        .with_inner_size([w, h])
        .with_resizable(false);
    let native = eframe::NativeOptions {
        viewport,
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "visual-ops",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            egui_extras_free_loaders(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx, harness.shell.theme, harness.shell.font_px);
            cc.egui_ctx.set_zoom_factor(1.0);
            if matches!(harness.target, Target::Dialog(_)) {
                cc.egui_ctx.global_style_mut(|s| {
                    s.visuals.window_shadow = egui::epaint::Shadow::NONE;
                });
            }
            Ok(Box::new(harness))
        }),
    )
    .expect("run the window");
}

/// The shell installs egui_extras' image loaders; the panels drawn here show
/// no images, so nothing is needed.
fn egui_extras_free_loaders(_: &egui::Context) {}
