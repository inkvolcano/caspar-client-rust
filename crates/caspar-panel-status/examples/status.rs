//! Every panel in this crate in one window, over mock data.
//!
//!     cargo run -p caspar-panel-status --example status

use caspar_common::qt_chrome::QtScrollArea as _;
use std::collections::BTreeSet;
use std::path::Path;

use caspar_core::events::{
    AutoLoopCountdownEvent as AutoLoopCountdown, ChannelActivityEvent as ChannelActivity,
    DurationChangedEvent as DurationChanged, PlaybackProgressEvent as PlaybackProgress,
    StatusbarEvent as Statusbar,
};
use caspar_panel_status::activity::{ActivityHost, ActivityPanel, ActivitySettings};
use caspar_panel_status::clock::{ClockHost, ClockPanel, ClockSettings};
use caspar_panel_status::duration::Duration;
use caspar_panel_status::http_log::{HttpLog, HttpLogHost, HttpLogPanel};
use caspar_panel_status::log_viewer::{LogViewer, LogViewerHost};
use caspar_panel_status::osc_time::OscTime;
use caspar_panel_status::performance::{PerformanceHost, PerformancePanel, SheetsKeyUsage};
use caspar_panel_status::server_status::ProcessControl;
use caspar_panel_status::server_status::{
    CacheStatus, RelayStatus, ServerInfo, ServerStatusHost, ServerStatusPanel, ServerStatusSettings,
};
use caspar_panel_status::status_bar::StatusBar;
use caspar_updater::process_control::Running;
use chrono::{DateTime, NaiveDate, Utc};
use eframe::egui;

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

struct NoProcesses;

impl ProcessControl for NoProcesses {
    fn supported(&self) -> bool {
        false
    }
    fn scanner_path_for(&self, server: &str) -> String {
        format!(
            "{}/scanner.exe",
            server.rsplit_once('/').map(|(d, _)| d).unwrap_or(".")
        )
    }
    fn running_named(&self, _: &str) -> Vec<Running> {
        Vec::new()
    }
    fn running_from(&self, _: &str) -> Vec<u32> {
        Vec::new()
    }
    fn same_path(&self, l: &str, r: &str) -> bool {
        l == r
    }
    fn is_file(&self, _: &str) -> bool {
        false
    }
    fn is_running(&self, _: u32) -> bool {
        false
    }
    fn terminate(&self, _: u32) -> bool {
        false
    }
    fn start_detached(&self, _: &str) -> bool {
        false
    }
}

const NAMES: [&str; 2] = ["Main", "Backup"];

/// Everything the panels ask for, made up.
struct Mock {
    connected: [bool; 2],
    locks: BTreeSet<(String, i32)>,
    global_locks: BTreeSet<i32>,
    timed: Option<(String, i32, i64)>,
    preview: bool,
    autostep: bool,
    bypass: bool,
    relay_checked: Option<i64>,
}

impl ServerStatusHost for Mock {
    fn now_ms(&self) -> i64 {
        now_ms()
    }
    fn servers(&self) -> Vec<ServerInfo> {
        NAMES
            .iter()
            .zip(self.connected)
            .map(|(n, c)| ServerInfo {
                name: n.to_string(),
                channels: 3,
                connected: c,
                version: "2.4.0".into(),
            })
            .collect()
    }
    fn is_channel_locked(&self, s: &str, c: i32) -> bool {
        self.locks.contains(&(s.to_string(), c))
            || self.global_locks.contains(&c)
            || self.is_timed_lock(s, c)
    }
    fn is_timed_lock(&self, s: &str, c: i32) -> bool {
        self.timed
            .as_ref()
            .is_some_and(|(ts, tc, until)| ts == s && *tc == c && *until > now_ms())
    }
    fn remaining_lock_seconds(&self, s: &str, c: i32) -> i32 {
        match &self.timed {
            Some((ts, tc, until)) if ts == s && *tc == c => {
                ((until - now_ms()) / 1000).max(0) as i32
            }
            _ => 0,
        }
    }
    fn is_global_locked(&self, c: i32) -> bool {
        self.global_locks.contains(&c)
    }
    fn toggle_channel_lock(&mut self, s: &str, c: i32) {
        let key = (s.to_string(), c);
        if !self.locks.remove(&key) {
            self.locks.insert(key);
        }
    }
    fn set_timed_channel_lock(&mut self, s: &str, c: i32, seconds: i32) {
        self.timed = Some((s.to_string(), c, now_ms() + seconds as i64 * 1000));
    }
    fn toggle_global_channel_lock(&mut self, c: i32) {
        if !self.global_locks.remove(&c) {
            self.global_locks.insert(c);
        }
    }
    fn connect(&mut self, s: &str) {
        if let Some(i) = NAMES.iter().position(|n| *n == s) {
            self.connected[i] = true;
        }
    }
    fn disconnect(&mut self, s: &str) {
        if let Some(i) = NAMES.iter().position(|n| *n == s) {
            self.connected[i] = false;
        }
    }
    fn refresh_listing(&mut self, _: &str, _: &str) {}
    fn preview_mode(&self) -> bool {
        self.preview
    }
    fn set_preview_mode(&mut self, on: bool) {
        self.preview = on;
    }
    fn preview_modifier_held(&self) -> bool {
        false
    }
    fn autostep_mode(&self) -> bool {
        self.autostep
    }
    fn set_autostep_mode(&mut self, on: bool) {
        self.autostep = on;
    }
    fn pvw_colour(&self) -> Option<egui::Color32> {
        None
    }
    fn step_colour(&self) -> Option<egui::Color32> {
        None
    }
    fn cache_status(&self) -> CacheStatus {
        CacheStatus {
            enabled: true,
            listening: true,
            bypassing: self.bypass,
            port: 3000,
        }
    }
    fn set_cache_bypassing(&mut self, b: bool) {
        self.bypass = b;
    }
    fn relay_status(&self) -> RelayStatus {
        RelayStatus {
            enabled: true,
            is_github: true,
            seconds_since_last_run: self.relay_checked.map(|t| (now_ms() - t) / 1000),
            last_check_ok: true,
            source_label: "venue/templates".into(),
            last_summary: "12 templates, none changed".into(),
            ..Default::default()
        }
    }
    fn relay_check_now(&mut self) {
        self.relay_checked = Some(now_ms());
    }
    fn frozen_channels(&self) -> Vec<(String, i32)> {
        vec![("Backup".into(), 2)]
    }
    fn latest_stable_release(&self) -> Option<String> {
        Some("2.5.0".into())
    }
    fn is_newer_version(&self, candidate: &str, running: &str) -> bool {
        candidate > running
    }
    fn server_executable(&self, _: &str) -> Option<String> {
        Some("C:/CasparCG/casparcg.exe".into())
    }
    fn process_control(&self) -> &dyn ProcessControl {
        &NoProcesses
    }
    fn open_server_config(&mut self, _: &str) {}
    fn open_server_download(&mut self, _: &str) {}
}

impl ActivityHost for Mock {
    fn now_ms(&self) -> i64 {
        now_ms()
    }
    fn save_setting(&mut self, _: &str, _: &str) {}
    fn set_big_bold_mode(&mut self, _: bool) {}
}

impl PerformanceHost for Mock {
    fn now_ms(&self) -> i64 {
        now_ms()
    }
    fn sheets_usage(&self) -> Vec<SheetsKeyUsage> {
        vec![SheetsKeyUsage {
            key_id: "3f1c9e0a7b2d".into(),
            project: "Election night".into(),
            client_reads: 31,
            template_reads: 9,
            external_reads: 0,
        }]
    }
    fn sheets_quota_limit(&self) -> i32 {
        60
    }
    fn save_collapsed(&mut self, _: bool) {}
}

impl HttpLogHost for Mock {
    fn save_setting(&mut self, _: &str, _: &str) {}
    fn save_collapsed(&mut self, _: bool) {}
}

impl ClockHost for Mock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
    fn save_setting(&mut self, _: &str, _: &str) {}
    fn save_collapsed(&mut self, _: bool) {}
}

impl LogViewerHost for Mock {
    fn now_ms(&self) -> i64 {
        now_ms()
    }
    fn today(&self) -> NaiveDate {
        Utc::now().date_naive()
    }
    fn open_folder(&mut self, _: &Path) {}
}

struct App {
    mock: Mock,
    server: ServerStatusPanel,
    activity: ActivityPanel,
    performance: PerformancePanel,
    http: HttpLogPanel,
    clock: ClockPanel,
    status: StatusBar,
    duration: Duration,
    osc: OscTime,
    log: Option<LogViewer>,
    log_folder: std::path::PathBuf,
    started: i64,
}

impl App {
    fn new() -> Self {
        let now = now_ms();
        let mut server = ServerStatusPanel::new(ServerStatusSettings::default());
        server.model.listing_succeeded("Main", "CLS", now);
        server
            .model
            .command_failed("Backup", 501, "501 CLS FAILED", now);

        let mut activity = ActivityPanel::new(ActivitySettings::default());
        activity.model.channel_activity(
            &ChannelActivity {
                channel: 1,
                videolayer: 20,
                label: "Lower third - Jane Doe".into(),
                item_type: "TEMPLATE".into(),
                active: true,
            },
            now,
        );

        let mut http = HttpLogPanel::new(HttpLog::from_config("false", "true"), false);
        http.log.response(
            "09:00:01",
            "GET",
            "http://graphics.local/api/score",
            200,
            "{\"home\": 2, \"away\": 1}",
        );
        http.log
            .playout_action("09:00:03", "PLAY", "Opener", "Main", 1, 10);

        let mut status = StatusBar::default();
        status.model.message(
            &Statusbar {
                message: "Connected to Main".into(),
                timeout: 0,
                is_error: false,
            },
            "09:00:00",
            now,
        );

        let mut duration = Duration::new(false);
        duration.duration_changed(DurationChanged { duration: 90_000 }, now);
        let mut osc = OscTime::new(false, false);
        osc.set_frames_per_second(25.0);
        osc.set_in_out_time(0.0, 30.0);

        let log_folder = std::env::temp_dir().join("caspar-panel-status-example");
        let _ = std::fs::create_dir_all(&log_folder);
        let today = Utc::now().date_naive();
        let _ = std::fs::write(
            log_folder.join(caspar_panel_status::log_viewer::file_name_for(today)),
            "[2026-12-10 09:00:00.000] [1] [I] Starting CasparCG Client\n[2026-12-10 09:00:02.500] [1] [W] Server Backup refused CLS\n",
        );

        App {
            mock: Mock {
                connected: [true, false],
                locks: BTreeSet::new(),
                global_locks: BTreeSet::new(),
                timed: None,
                preview: false,
                autostep: true,
                bypass: false,
                relay_checked: None,
            },
            server,
            activity,
            performance: PerformancePanel::new(false),
            http,
            clock: ClockPanel::new(
                ClockSettings::from_config("", "", "", "", "", [None; 3]),
                false,
            ),
            status,
            duration,
            osc,
            log: None,
            log_folder,
            started: now,
        }
    }

    /// A clip that plays for 30 s on channel 1, layer 10, then loops, and an
    /// auto-loop counting down on channel 2.
    fn feed(&mut self, now: i64) {
        let elapsed = (now - self.started) as f64 / 1000.0;
        let t = elapsed % 30.0;
        self.activity.model.playback_progress(
            &PlaybackProgress {
                channel: 1,
                videolayer: 10,
                label: "Opener.mov".into(),
                item_type: "MOVIE".into(),
                time: t,
                total_clip: 30.0,
                fps: 25.0,
                looping: true,
                ..Default::default()
            },
            now,
        );
        self.activity.model.auto_loop_countdown(
            &AutoLoopCountdown {
                channel: 2,
                videolayer: 10,
                label: "Sponsor loop".into(),
                item_type: "MOVIE".into(),
                remaining_seconds: 20 - (elapsed as i32 % 20),
                total_seconds: 20,
                active: true,
            },
            now,
        );
        self.osc.set_time(t, now);
        self.osc.set_progress(t);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = now_ms();
        self.feed(now);
        let ctx = ui.ctx().clone();
        egui::Panel::bottom("status").show(ui, |ui| self.status.ui(ui, now));
        egui::Panel::right("right")
            .default_size(380.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show_qt(ui, |ui| {
                    self.server.ui(ui, &mut self.mock);
                    ui.separator();
                    self.activity.ui(ui, &mut self.mock);
                });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            self.clock.ui(ui, &mut self.mock);
            ui.separator();
            ui.strong("Duration");
            self.duration.ui(
                ui,
                now,
                &caspar_panel_status::duration::DurationStyle::default(),
            );
            ui.separator();
            ui.strong("OSC time (a rundown row's)");
            self.osc.ui(ui, now);
            ui.separator();
            self.performance.ui(ui, &mut self.mock);
            ui.separator();
            if ui.button("Help > Show Log").clicked() && self.log.is_none() {
                self.log = Some(LogViewer::new(
                    self.log_folder.clone(),
                    Utc::now().date_naive(),
                ));
            }
            ui.separator();
            self.http.ui(ui, &mut self.mock);
        });
        if let Some(log) = self.log.as_mut() {
            log.show(&ctx, &mut self.mock);
            if !log.open {
                self.log = None;
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "caspar-panel-status",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]),
            // glow, as the visual parity pictures expect: with wgpu also
            // enabled, eframe would default to wgpu (docs/software-rendering.md).
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(|_| Ok(Box::new(App::new()))),
    )
}
