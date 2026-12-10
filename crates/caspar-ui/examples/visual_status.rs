//! Draws one status panel from a fixture of `tests/visual/status/fixtures`,
//! the way the shell hosts it (its dock tab, the theme, the shell's panel
//! hosts), and saves a screenshot, for the side-by-side comparison with the
//! C++ client's panel rendered by `oracle/visual_status`:
//!
//! ```text
//! cargo run -p caspar-ui --example visual_status -- \
//!     tests/visual/status/fixtures/activity.fixture /tmp/activity-rust.ppm
//! ```
//!
//! Needs a display (Xvfb is enough); `tests/visual/status/run.sh` runs every
//! fixture through both renderers. The screenshot is binary PPM.

use caspar_core::events::{
    ChannelActivityEvent, DurationChangedEvent, PlaybackProgressEvent, StatusbarEvent,
};
use caspar_panel_status::osc_time::OscTime;
use caspar_panel_status::performance::Cell;
use caspar_panel_status::server_status::ServerInfo;
use caspar_ui::color::ToColor32;
use caspar_ui::config::Config;
use caspar_ui::hosted::{HostedPanels, ShellHost, TimedLocks};
use caspar_ui::panels::{self, PanelContext, PanelKind};
use caspar_ui::shell::Shell;
use caspar_ui::theme;
use chrono::{DateTime, Utc};
use eframe::egui::{self, Ui};

/// One `verb | field | ...` line.
struct Line {
    verb: String,
    fields: Vec<String>,
}

fn read_fixture(path: &str) -> Vec<Line> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.split('|').map(|p| p.trim().to_string());
            Line {
                verb: parts.next().unwrap_or_default(),
                fields: parts.collect(),
            }
        })
        .collect()
}

struct Fixture {
    panel: String,
    size: [f32; 2],
    now: DateTime<Utc>,
    config: Config,
    servers: Vec<ServerInfo>,
    lines: Vec<Line>,
}

impl Fixture {
    fn load(path: &str) -> Fixture {
        let lines = read_fixture(path);
        let mut fixture = Fixture {
            panel: String::new(),
            size: [300.0, 200.0],
            now: Utc::now(),
            config: Config::schema_defaults(),
            servers: Vec::new(),
            lines: Vec::new(),
        };
        // The sweep over the three themes (Settings > Appearance > Theme),
        // set before the fixture's own config lines as the C++ side does,
        // so a fixture's `config | Theme` wins on both sides.
        if let Ok(theme) = std::env::var("VISUAL_THEME") {
            fixture.config.set("Theme".to_string(), theme);
        }
        for line in &lines {
            let f = &line.fields;
            match line.verb.as_str() {
                "panel" => fixture.panel = f[0].clone(),
                // `hint`: the C++ panel's size hint, which run.sh passes on.
                "size" => {
                    let hint = std::env::var("VISUAL_HEIGHT")
                        .ok()
                        .and_then(|h| h.parse().ok());
                    fixture.size = [
                        f[0].parse().unwrap(),
                        f[1].parse().ok().or(hint).unwrap_or(300.0),
                    ]
                }
                "now" => fixture.now = f[0].parse().expect("now: RFC 3339"),
                "config" => fixture.config.set(f[0].clone(), f[1].clone()),
                "server" => fixture.servers.push(ServerInfo {
                    name: f[0].clone(),
                    connected: f[1] == "live",
                    channels: f[2].parse().unwrap_or(0),
                    // A server reports its version once connected.
                    version: if f[1] == "live" {
                        f.get(3).cloned().unwrap_or_default()
                    } else {
                        String::new()
                    },
                }),
                _ => {}
            }
        }
        // The sweep over the three themes (Settings > Appearance > Theme).
        if let Ok(theme) = std::env::var("VISUAL_THEME") {
            fixture.config.set("Theme".to_string(), theme);
        }
        // The device manager lists servers by name (`ORDER BY d.Name`).
        fixture.servers.sort_by(|a, b| a.name.cmp(&b.name));
        fixture.lines = lines;
        fixture
    }
}

fn percent_cell(value: &str) -> Cell {
    match value.parse::<f64>() {
        Ok(percent) => Cell {
            text: format!("{percent:.1}%"),
            percent,
        },
        Err(_) => Cell {
            text: "--".into(),
            percent: 0.0,
        },
    }
}

/// Help > Show Log...'s host: the fixture's time.
struct LogHost {
    now: DateTime<Utc>,
}

impl caspar_panel_status::log_viewer::LogViewerHost for LogHost {
    fn now_ms(&self) -> i64 {
        self.now.timestamp_millis()
    }
    fn today(&self) -> chrono::NaiveDate {
        self.now.with_timezone(&chrono::Local).date_naive()
    }
    fn open_folder(&mut self, _folder: &std::path::Path) {}
}

struct Visual {
    log_viewer: Option<caspar_panel_status::log_viewer::LogViewer>,
    fixture: Fixture,
    shell: Shell,
    hosted: HostedPanels,
    osc: OscTime,
    timed_locks: TimedLocks,
    out: String,
    frames: u32,
}

const SETTLE_MS: i64 = 1000;

/// How long a fixture's timed lock has been running when the picture is
/// taken (the C++ grab is a second after the lock is set).
const TIMED_LOCK_AGE_MS: i64 = 1000;

impl Visual {
    fn new(fixture: Fixture, out: String) -> Visual {
        let mut shell = Shell::new(fixture.config.clone(), false);
        let mut timed_locks = TimedLocks::new();
        let mut hosted = HostedPanels::new(&fixture.config, None, false);
        let drop_frame = fixture.config.get("UseDropFrameNotation") == "true";
        let mut osc = OscTime::new(
            drop_frame,
            fixture.config.get("DisableInAndOutPoints") == "true",
        );
        let events_at = fixture.now.timestamp_millis() - SETTLE_MS;
        let time = fixture
            .now
            .with_timezone(&chrono::Local)
            .format("%H:%M:%S")
            .to_string();
        for line in &fixture.lines {
            let f = &line.fields;
            let num = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
            let int = |i: usize| f[i].parse::<i32>().unwrap_or(0);
            match (fixture.panel.as_str(), line.verb.as_str()) {
                ("Activity", "progress") => hosted.activity.model.playback_progress(
                    &PlaybackProgressEvent {
                        channel: int(0),
                        videolayer: int(1),
                        label: f[2].clone(),
                        item_type: f[3].clone(),
                        time: num(4),
                        total_time: num(5),
                        clip: num(6),
                        total_clip: num(7),
                        fps: num(8),
                        paused: f[9] == "true",
                        looping: f[10] == "true",
                    },
                    events_at,
                ),
                ("Activity", "activity") => hosted.activity.model.channel_activity(
                    &ChannelActivityEvent {
                        channel: int(0),
                        videolayer: int(1),
                        label: f[2].clone(),
                        item_type: f[3].clone(),
                        active: f[4] == "true",
                    },
                    events_at,
                ),
                (_, "http") => hosted
                    .http_log
                    .log
                    .response(&time, &f[0], &f[1], int(2), &f[3]),
                (_, "playout") => {
                    hosted
                        .http_log
                        .log
                        .playout_action(&time, &f[0], &f[1], &f[2], int(3), int(4))
                }
                // DurationWidget counts on the monotonic clock
                // (QElapsedTimer), as the panel reads it in the window.
                (_, "duration") => {
                    let started = hosted.mono.now_ms() - SETTLE_MS;
                    hosted
                        .duration
                        .duration_changed(DurationChangedEvent { duration: int(0) }, started)
                }
                (_, "fps") => osc.set_frames_per_second(num(0)),
                (_, "inout") => osc.set_in_out_time(num(0), num(1)),
                // Still arriving: OSC time goes stale 500 ms after the last.
                (_, "time") => osc.set_time(num(0), fixture.now.timestamp_millis()),
                (_, "oscprogress") => osc.set_progress(num(0)),
                (_, "status") => hosted.status_bar.model.message(
                    &StatusbarEvent {
                        message: f[0].clone(),
                        timeout: f.get(1).map_or(3000, |t| t.parse().unwrap_or(0)),
                        is_error: f.get(2).is_some_and(|e| e == "true"),
                    },
                    &time,
                    events_at,
                ),
                (_, "expand") => hosted.status_bar.model.expanded = true,
                _ => {}
            }
        }
        // Server Status: channel locks, timed locks (set a second before the
        // picture, as the C++ grab is), locks on every server, frozen outputs
        // (reported 750 ms before, in the flash's bright half).
        let mut frozen = Vec::new();
        for line in &fixture.lines {
            let f = &line.fields;
            let mut lock = |server: &str, channel: i32| {
                let servers = shell.locked.entry(channel).or_default();
                if !servers.iter().any(|s| s == server) {
                    servers.push(server.to_string());
                }
            };
            match line.verb.as_str() {
                "lock" => lock(&f[0], f[1].parse().unwrap_or(0)),
                "globallock" => lock("All", f[0].parse().unwrap_or(0)),
                "timedlock" => {
                    let channel = f[1].parse().unwrap_or(0);
                    let seconds: i64 = f[2].parse().unwrap_or(0);
                    lock(&f[0], channel);
                    timed_locks.insert(
                        (f[0].clone(), channel),
                        fixture.now.timestamp_millis() + seconds * 1000 - TIMED_LOCK_AGE_MS,
                    );
                }
                "frozen" => frozen.push((f[0].clone(), f[1].parse().unwrap_or(0))),
                _ => {}
            }
        }
        if !frozen.is_empty() {
            if let Ok(mut outputs) =
                caspar_preview::frozen_outputs::FrozenOutputs::instance().lock()
            {
                for (source, (server, channel)) in frozen.iter().enumerate() {
                    outputs.report(source as u64 + 1, server, *channel, true);
                }
            }
            hosted
                .server_status
                .model
                .set_frozen(frozen, fixture.now.timestamp_millis() - 750);
        }
        // Help > Show Log...: today's log, written from the fixture's `log`
        // lines (the C++ dialog reads the same lines from its own folder).
        let log_viewer = (fixture.panel == "LogViewer").then(|| {
            // A folder of its own, never the client's real log folder.
            let folder = std::env::temp_dir()
                .join(format!("caspar-visual-status-logs-{}", std::process::id()));
            std::fs::create_dir_all(&folder).expect("log folder");
            let today = fixture.now.with_timezone(&chrono::Local).date_naive();
            let text: String = fixture
                .lines
                .iter()
                .filter(|l| l.verb == "log")
                .map(|l| l.fields.join(" | ") + "\n")
                .collect();
            std::fs::write(
                folder.join(caspar_panel_status::log_viewer::file_name_for(today)),
                text,
            )
            .expect("write the log");
            caspar_panel_status::log_viewer::LogViewer::new(folder, today)
        });
        Visual {
            log_viewer,
            fixture,
            shell,
            hosted,
            osc,
            timed_locks,
            out,
            frames: 0,
        }
    }

    /// The fixture's readings, over whatever the panel sampled.
    fn fixed_stats(&mut self) {
        for line in self.fixture.lines.iter().filter(|l| l.verb == "stat") {
            let cells = (percent_cell(&line.fields[1]), percent_cell(&line.fields[2]));
            let stats = &mut self.hosted.performance.stats;
            match line.fields[0].as_str() {
                "client" => stats.client = cells,
                "server" => stats.server = cells,
                _ => stats.system = cells,
            }
        }
    }
}

struct Viewer<'a> {
    cx: PanelContext<'a>,
}

impl Viewer<'_> {
    /// The panel as the shell's viewer (app.rs) draws it: in its frame,
    /// with the tab bar's corner for its ≡.
    fn ui(&mut self, ui: &mut Ui, id: &str, style: &caspar_ui::dock::FrameStyle) {
        let kind = PanelKind::from_id(id).expect("a panel id");
        let title = caspar_common::panel_registry::display_name(id);
        let rect = ui.max_rect();
        // The status bar and the Duration counter are bare widgets in the
        // column (dock::NO_TITLE_TAB).
        if !caspar_ui::dock::has_title_tab(&caspar_ui::dock::Tab::Panel(id.to_string())) {
            let frame = caspar_ui::dock::PanelFrame::new(rect, false, style);
            let mut page = frame.page_ui(ui, egui::Id::unique(("caspar-panel", id)));
            panels::draw(kind, &mut page, &mut self.cx);
            return;
        }
        caspar_ui::dock::PanelFrame::show(ui, rect, style, &title, |ui, frame| {
            caspar_panel_status::style::in_tab(ui, frame.bar, |ui| {
                panels::draw(kind, ui, &mut self.cx)
            })
        });
    }
}

impl eframe::App for Visual {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let palette = self.shell.theme.effective_palette();
        let now = self.fixture.now;
        let now_ms = now.timestamp_millis();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.window.to_color32()))
            .show(ui, |ui| {
                if self.fixture.panel == "OscTime" {
                    self.osc.ui(ui, now_ms);
                    return;
                }
                // The Log Viewer's contents, as its window holds them.
                if let Some(viewer) = self.log_viewer.as_mut() {
                    let margin = ctx.global_style().spacing.window_margin;
                    let now = self.fixture.now;
                    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                        let mut host = LogHost { now };
                        let today = now.with_timezone(&chrono::Local).date_naive();
                        viewer.contents(ui, &mut host, now_ms, today);
                    });
                    return;
                }
                // The status bar has no title tab (dock::NO_TITLE_TAB).
                if self.fixture.panel == "StatusBar" {
                    self.hosted.status_bar.ui(ui, now_ms);
                    return;
                }
                let frame_style = palette.frame_style(&ctx.global_style());
                let host = ShellHost {
                    shell: &mut self.shell,
                    services: None,
                    writes: Vec::new(),
                    servers: self.fixture.servers.clone(),
                    timed_locks: &mut self.timed_locks,
                    now,
                    help: None,
                    server_downloads: Vec::new(),
                    server_configs: Vec::new(),
                    sheets: None,
                };
                let mut viewer = Viewer {
                    cx: PanelContext {
                        palette: &palette,
                        time: 0.0,
                        hosted: &mut self.hosted,
                        host,
                        rebuild_layout: false,
                        release_outline: None,
                    },
                };
                let panel = self.fixture.panel.clone();
                viewer.ui(ui, &panel, &frame_style);
            });
        // The Performance panel samples the machine when drawn; the fixture's
        // numbers replace the sample for the next frame.
        self.fixed_stats();

        self.frames += 1;
        if self.frames == 6 {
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
    let fixture = Fixture::load(
        &args
            .next()
            .expect("usage: visual_status <fixture> <out.ppm>"),
    );
    let out = args.next().unwrap_or_else(|| "visual.ppm".into());
    let size = fixture.size;
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_resizable(false),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "visual status",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            let visual = Visual::new(fixture, out);
            theme::apply(&cc.egui_ctx, visual.shell.theme, visual.shell.font_px);
            Ok(Box::new(visual))
        }),
    )
}
