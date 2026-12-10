//! The large-show stress run in the real window (work item 149).
//!
//! ```text
//! HOME=$(mktemp -d) xvfb-run -s "-screen 0 1920x1080x24" \
//!     cargo run --release -p caspar-ui --example stress_show -- [--seconds 12] [--out report.md] [--budget]
//! ```
//!
//! `--budget` exits 1 when a phase goes over its budget (window ui p95 over
//! a 60 Hz frame with only OSC, over two with input; input latency p95 over
//! 50 ms; 250 ms for the Library filter; arrow keys that move nothing). `--serve <dir>` runs only the servers, for the C++ client;
//! `--hold` opens the show and waits, for `tools/perf/stress-compare.py`.
//!
//! It opens the client window on a fresh database with eight servers
//! (`caspar_perf::stress`), each a fake CasparCG on its own loopback address
//! (127.0.0.2 to 127.0.0.9) that lists its share of 50,000 clips and sends
//! OSC at 50 bundles a second on four channels of four playing layers. The
//! rundown holds 2,000 items with 100 linked clones and inner groups (items two deep, as deep as the original reads),
//! and nine more such rundowns are kept loaded beside it as the other tabs.
//!
//! The window is driven from inside, between frames, the way winit hands it
//! input: an event "arrives" at a random moment, the window is woken, and the
//! event goes into the next frame's input. Input latency is the time from
//! that moment to the end of the frame that handled it (layout and the
//! panels; tessellation and painting are the frame CPU column). Phases:
//!
//! 1. `library`: from start until the Library lists all 50,000 clips.
//! 2. `osc`: nothing touched, all servers sending OSC.
//! 3. `keys`: Down arrow in the rundown every 120 ms (plus OSC).
//! 4. `filter`: a Library filter applied (Enter in the filter box) every
//!    400 ms, alternating between a word and nothing (plus OSC).
//! 5. `tabs`: a different 2,000-item rundown shown every 400 ms (plus OSC).
//! 6. `collapse`: a top-level group collapsed or expanded every 200 ms.
//!
//! Per phase: frames a second, the window's ui time per frame (median, p95,
//! max), eframe's CPU per frame, input latency (median, p95, max), process
//! CPU and resident memory. Linux only for CPU and memory (`/proc`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_db::DeviceModel;
use caspar_perf::stress;
use caspar_ui::{CasparApp, Options};
use eframe::egui;

const AMCP_PORT: u16 = 5250;

fn main() {
    let mut seconds = 12.0f64;
    let mut out: Option<String> = None;
    let mut serve: Option<String> = None;
    let mut hold = false;
    let mut budget = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => seconds = args.next().and_then(|s| s.parse().ok()).unwrap_or(seconds),
            "--out" => out = args.next(),
            "--serve" => serve = args.next(),
            "--hold" => hold = true,
            "--budget" => budget = true,
            _ => eprintln!("unknown argument {arg}"),
        }
    }

    let home = match &serve {
        Some(dir) => dir.clone(),
        None => std::env::var("HOME").unwrap_or_default(),
    };
    let db_path = std::path::Path::new(&home).join("stress.s3db");
    let _ = std::fs::remove_file(&db_path);
    let osc_port = prepare_database(&db_path);

    // The servers and their OSC, on a runtime of their own.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let osc_on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    for server in 0..stress::SERVERS {
        runtime.spawn(fake_server(server));
        if std::env::var_os("STRESS_NO_OSC").is_none() {
            runtime.spawn(osc_sender(server, osc_port, osc_on.clone()));
        }
    }

    // `--serve <dir>`: only the servers, the database and the rundown files,
    // for another client (the C++ one) to run against. Ends when stdin
    // closes.
    if let Some(dir) = &serve {
        for tab in 0..stress::TABS {
            let path = std::path::Path::new(dir).join(format!("tab-{tab}.xml"));
            std::fs::write(path, stress::rundown_xml(tab)).expect("rundown file");
        }
        println!("READY {} {osc_port}", db_path.display());
        let mut line = String::new();
        while std::io::stdin()
            .read_line(&mut line)
            .map(|n| n > 0)
            .unwrap_or(false)
        {
            line.clear();
        }
        return;
    }

    // The rundowns are files, opened as File > Open opens them, like the C++
    // client in tools/perf/stress-compare.py.
    let files = std::env::temp_dir().join(format!("caspar-stress-{}", std::process::id()));
    std::fs::create_dir_all(&files).expect("rundown dir");
    let paths: Vec<String> = (0..stress::TABS)
        .map(|tab| {
            let path = files.join(format!("tab-{tab}.xml"));
            std::fs::write(&path, stress::rundown_xml(tab)).expect("rundown file");
            path.display().to_string()
        })
        .collect();

    let report = Arc::new(Mutex::new(String::new()));
    let report_out = report.clone();
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(caspar_ui::window::DEFAULT_SIZE),
        ..Default::default()
    };
    eframe::run_native(
        "CasparCG Client (stress)",
        native,
        Box::new(move |cc| {
            let app = CasparApp::new(
                cc,
                Options {
                    database: Some(DatabaseSource::File(db_path.clone())),
                    ..Default::default()
                },
            );
            let opener = Opener::new(paths);
            if hold {
                // `--hold`: the show and nothing else, for an outside probe
                // (tools/perf/stress-compare.py) to drive with real X input.
                return Ok(Box::new(Held(app, opener)));
            }
            let mut stress = Stress::new(app, seconds, report_out, &cc.egui_ctx);
            stress.opener = opener;
            stress.out = out.clone();
            stress.budget = budget;
            Ok(Box::new(stress))
        }),
    )
    .expect("window");
    osc_on.store(false, std::sync::atomic::Ordering::Relaxed);
    // The run ends in Stress::advance; a window closed before that is a
    // failed run.
    let _ = report;
    if budget {
        eprintln!("the window closed before the run finished");
        std::process::exit(1);
    }
}

/// A fresh database the client made, with the eight servers in it. Returns
/// the client's OSC monitor port.
fn prepare_database(path: &std::path::Path) -> u16 {
    let db = open_database(&DatabaseSource::File(path.to_path_buf())).expect("database");
    for server in 0..stress::SERVERS {
        let formats = vec!["1080p5000"; stress::OSC_CHANNELS as usize].join(",");
        db.insert_device(&DeviceModel::new(
            0,
            stress::server_name(server),
            stress::server_address(server),
            i32::from(AMCP_PORT),
            "",
            "",
            "",
            "2.4.0",
            "No",
            stress::OSC_CHANNELS,
            formats,
            0,
            0,
        ))
        .expect("device");
    }
    // What's New would cover the window.
    let mut hide = db.get_configuration_by_name("HideWhatsNew");
    hide.value = "true".into();
    db.update_configuration(&hide);
    db.get_configuration_by_name("OscMonitorPort")
        .value
        .parse()
        .unwrap_or(6250)
}

/// Opens the rundown files one a frame, as File > Open does with the file
/// chosen (the tab named after the file), and says how long until every
/// tab held its rows.
struct Opener {
    pending: VecDeque<String>,
    started: Instant,
    took: Option<std::time::Duration>,
    /// The empty tab the window starts with is closed once the first file
    /// is open: the window holds ten tabs at most, as the C++ client does.
    empty_closed: bool,
}

impl Opener {
    fn new(paths: Vec<String>) -> Self {
        Opener {
            pending: paths.into(),
            started: Instant::now(),
            took: None,
            empty_closed: false,
        }
    }

    /// Before each frame.
    fn step(&mut self, app: &mut CasparApp, ctx: &egui::Context) {
        use caspar_panel_rundown::RundownViewModel;
        if self.took.is_some() {
            return;
        }
        if !self.empty_closed && self.pending.len() + 1 == stress::TABS {
            let model = &mut app.hosted().rundown.model;
            if model.tab_ids().len() < 2 {
                ctx.request_repaint();
                return;
            }
            model.apply(caspar_panel_rundown::model::RundownAction::CloseTab { pane: 0, index: 0 });
            self.empty_closed = true;
            ctx.request_repaint();
            return;
        }
        if let Some(path) = self.pending.pop_front() {
            app.open_rundown_file(&path);
            ctx.request_repaint();
            return;
        }
        let model = &mut app.hosted().rundown.model;
        let full = model
            .tab_ids()
            .into_iter()
            .filter(|&tab| {
                model
                    .rundown_of(tab)
                    .is_some_and(|r| r.tree().len() >= stress::ITEMS_PER_TAB)
            })
            .count();
        if full < stress::TABS {
            ctx.request_repaint();
            return;
        }
        let took = self.started.elapsed();
        self.took = Some(took);
        eprintln!(
            "opened {} rundowns of {} items in {} ms",
            stress::TABS,
            stress::ITEMS_PER_TAB,
            took.as_millis()
        );
        // The first file's tab, as the operator would start.
        model.apply(caspar_panel_rundown::model::RundownAction::SelectTab { pane: 0, index: 0 });
    }
}

/// The window and nothing else.
struct Held(CasparApp, Opener);

impl eframe::App for Held {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.1.step(&mut self.0, ui.ctx());
        self.0.ui(ui, frame);
    }
}

// --- the fake servers ---------------------------------------------------------

async fn fake_server(server: usize) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let address = format!("{}:{AMCP_PORT}", stress::server_address(server));
    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .unwrap_or_else(|e| panic!("bind {address}: {e}"));
    let cls = Arc::new(stress::cls_reply(server));
    loop {
        let Ok((socket, _)) = listener.accept().await else {
            return;
        };
        let cls = cls.clone();
        tokio::spawn(async move {
            let (read, mut write) = socket.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                let channels: String = (1..=stress::OSC_CHANNELS)
                    .map(|c| format!("{c} 1080p5000 PLAYING\r\n"))
                    .collect();
                let reply: Vec<u8> = match line.as_str() {
                    "VERSION SERVER" | "VERSION" => b"201 VERSION OK\r\n2.4.0 Stable\r\n".to_vec(),
                    "INFO" => format!("200 INFO OK\r\n{channels}\r\n").into_bytes(),
                    "CLS" => cls.as_ref().clone(),
                    "TLS" => b"200 TLS OK\r\n\r\n".to_vec(),
                    "DATA LIST" => b"200 DATA LIST OK\r\n\r\n".to_vec(),
                    "THUMBNAIL LIST" => b"200 THUMBNAIL LIST OK\r\n\r\n".to_vec(),
                    "" => continue,
                    _ => b"202 OK\r\n".to_vec(),
                };
                if write.write_all(&reply).await.is_err() {
                    return;
                }
            }
        });
    }
}

async fn osc_sender(server: usize, port: u16, on: Arc<std::sync::atomic::AtomicBool>) {
    let from = format!("{}:0", stress::server_address(server));
    let socket = tokio::net::UdpSocket::bind(&from)
        .await
        .expect("osc socket");
    let to = format!("127.0.0.1:{port}");
    let mut tick = tokio::time::interval(Duration::from_millis(1000 / stress::OSC_RATE_HZ as u64));
    let mut frame = 0u32;
    while on.load(std::sync::atomic::Ordering::Relaxed) {
        tick.tick().await;
        for bundle in stress::osc_frame(server, frame) {
            let _ = socket.send_to(&bundle, &to).await;
        }
        frame += 1;
    }
}

// --- driving and measuring the window -----------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Library,
    Osc,
    Keys,
    Filter,
    Tabs,
    Collapse,
    Done,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Library => "library",
            Phase::Osc => "osc",
            Phase::Keys => "keys",
            Phase::Filter => "filter",
            Phase::Tabs => "tabs",
            Phase::Collapse => "collapse",
            Phase::Done => "done",
        }
    }

    fn next(self) -> Phase {
        match self {
            Phase::Library => Phase::Osc,
            Phase::Osc => Phase::Keys,
            Phase::Keys => Phase::Filter,
            Phase::Filter => Phase::Tabs,
            Phase::Tabs => Phase::Collapse,
            Phase::Collapse | Phase::Done => Phase::Done,
        }
    }

    /// How often an input arrives in this phase.
    fn input_every(self) -> Option<Duration> {
        match self {
            Phase::Keys => Some(Duration::from_millis(120)),
            Phase::Filter | Phase::Tabs => Some(Duration::from_millis(400)),
            Phase::Collapse => Some(Duration::from_millis(200)),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Measured {
    ui_us: Vec<u64>,
    cpu_us: Vec<u64>,
    latency_us: Vec<u64>,
    frames: usize,
    started: Option<Instant>,
    cpu_ticks: u64,
    note: String,
    /// How often the rundown's current row moved, and the last one seen.
    moves: usize,
    current: Option<u64>,
}

struct Stress {
    app: CasparApp,
    /// Opens the rundown files.
    opener: Opener,
    seconds: f64,
    report: Arc<Mutex<String>>,
    phase: Phase,
    phase_started: Instant,
    started: Instant,
    measured: Measured,
    rows: Vec<String>,
    /// Budgets a phase went over, for `--budget`.
    over: Vec<String>,
    /// `--out` and `--budget`.
    out: Option<String>,
    budget: bool,
    /// Inputs that have "arrived" and not been handled: when they arrived.
    arrived: Arc<Mutex<VecDeque<Instant>>>,
    /// The ones handed to the frame now running.
    in_frame: Vec<Instant>,
    pacer: Option<std::thread::JoinHandle<()>>,
    pacer_stop: Arc<std::sync::atomic::AtomicBool>,
    filter_on: bool,
    collapsed: bool,
    rss_peak: f64,
}

impl Stress {
    fn new(app: CasparApp, seconds: f64, report: Arc<Mutex<String>>, _ctx: &egui::Context) -> Self {
        Stress {
            app,
            opener: Opener::new(Vec::new()),
            seconds,
            report,
            phase: Phase::Library,
            phase_started: Instant::now(),
            started: Instant::now(),
            measured: Measured {
                started: Some(Instant::now()),
                cpu_ticks: cpu_ticks(),
                ..Default::default()
            },
            rows: Vec::new(),
            over: Vec::new(),
            out: None,
            budget: false,
            arrived: Arc::new(Mutex::new(VecDeque::new())),
            in_frame: Vec::new(),
            pacer: None,
            pacer_stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            filter_on: false,
            collapsed: false,
            rss_peak: 0.0,
        }
    }

    fn library_clips(&mut self) -> usize {
        use caspar_ui::hosted::Library;
        match &mut self.app.hosted().library {
            Library::Db { panel, .. } => {
                use caspar_panel_library::Page;
                [Page::Audio, Page::Still, Page::Movie]
                    .iter()
                    .map(|&p| panel.tree(p).rows.len())
                    .sum()
            }
            Library::Mock(_) => 0,
        }
    }

    /// Starts a thread that makes inputs arrive at random moments around
    /// `every`, and wakes the window for each.
    fn start_pacer(&mut self, ctx: &egui::Context, every: Duration) {
        self.stop_pacer();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.pacer_stop = stop.clone();
        let arrived = self.arrived.clone();
        let ctx = ctx.clone();
        self.pacer = Some(std::thread::spawn(move || {
            let mut rng = caspar_perf::Lcg::new(149);
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let jitter = every.as_micros() as u32 / 2;
                let wait = every - Duration::from_micros(u64::from(jitter / 2))
                    + Duration::from_micros(u64::from(rng.below(jitter.max(1))));
                std::thread::sleep(wait);
                arrived.lock().unwrap().push_back(Instant::now());
                ctx.request_repaint();
            }
        }));
    }

    fn stop_pacer(&mut self) {
        self.pacer_stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(pacer) = self.pacer.take() {
            let _ = pacer.join();
        }
        self.arrived.lock().unwrap().clear();
    }

    fn finish_phase(&mut self) {
        let m = std::mem::take(&mut self.measured);
        let elapsed = m.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(1.0);
        let cpu = (cpu_ticks().saturating_sub(m.cpu_ticks)) as f64 / 100.0 / elapsed * 100.0;
        let rss = rss_mb();
        self.rss_peak = self.rss_peak.max(rss);
        let ms = |v: f64| v / 1000.0;
        // The budgets `--budget` holds a run to: a frame at 60 Hz with only
        // OSC moving, two for the frames that handle input, and the input
        // latency a person does not notice (a Library filter over 50,000
        // clips gets more, it rebuilds three lists).
        let (ui_budget, latency_budget) = match self.phase {
            Phase::Filter => (250.0, 250.0),
            Phase::Osc => (16.7, 50.0),
            _ => (33.3, 50.0),
        };
        if self.phase != Phase::Library {
            if ms(pct(&m.ui_us, 95)) > ui_budget {
                self.over.push(format!(
                    "{}: window ui p95 {:.1} ms > {ui_budget} ms",
                    self.phase.name(),
                    ms(pct(&m.ui_us, 95))
                ));
            }
            if ms(pct(&m.latency_us, 95)) > latency_budget {
                self.over.push(format!(
                    "{}: input latency p95 {:.1} ms > {latency_budget} ms",
                    self.phase.name(),
                    ms(pct(&m.latency_us, 95))
                ));
            }
            if self.phase == Phase::Keys && m.moves == 0 {
                self.over
                    .push("keys: the Down arrows did not move the current row".into());
            }
        } else if !m.note.starts_with("all") {
            self.over.push(format!("library: {}", m.note));
        }
        let note = if self.phase == Phase::Keys {
            format!("current row moved {} times", m.moves)
        } else {
            m.note.clone()
        };
        let row = format!(
            "| {} | {:.1} s | {:.1} | {:.2} / {:.2} / {:.1} | {:.2} / {:.2} | {} | {:.0} % | {:.0} MB | {} |",
            self.phase.name(),
            elapsed,
            m.frames as f64 / elapsed,
            ms(pct(&m.ui_us, 50)),
            ms(pct(&m.ui_us, 95)),
            ms(pct(&m.ui_us, 100)),
            ms(pct(&m.cpu_us, 50)),
            ms(pct(&m.cpu_us, 95)),
            if m.latency_us.is_empty() {
                "-".to_string()
            } else {
                format!(
                    "{:.1} / {:.1} / {:.1} (n={})",
                    ms(pct(&m.latency_us, 50)),
                    ms(pct(&m.latency_us, 95)),
                    ms(pct(&m.latency_us, 100)),
                    m.latency_us.len()
                )
            },
            cpu,
            rss,
            note,
        );
        eprintln!("{row}");
        self.rows.push(row);
        self.measured = Measured {
            started: Some(Instant::now()),
            cpu_ticks: cpu_ticks(),
            ..Default::default()
        };
    }

    fn advance(&mut self, ctx: &egui::Context) {
        let in_phase = self.phase_started.elapsed().as_secs_f64();
        let done = match self.phase {
            Phase::Library => {
                let clips = self.library_clips();
                if clips >= stress::LIBRARY_CLIPS && self.opener.took.is_some() {
                    self.measured.note = format!(
                        "all {clips} clips listed and the rundowns open {:.1} s after start",
                        self.started.elapsed().as_secs_f64()
                    );
                    true
                } else if in_phase > 120.0 {
                    self.measured.note = format!("only {clips} clips after 120 s");
                    true
                } else {
                    false
                }
            }
            Phase::Done => false,
            _ => in_phase >= self.seconds,
        };
        if !done {
            return;
        }
        self.stop_pacer();
        self.finish_phase();
        self.phase = self.phase.next();
        self.phase_started = Instant::now();
        if self.phase == Phase::Keys {
            if let Some(tab) = self.app.hosted().rundown.model.active_tab() {
                ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("rundown-tree", tab.0))));
            }
        }
        if let Some(every) = self.phase.input_every() {
            self.start_pacer(ctx, every);
        }
        if self.phase == Phase::Done {
            self.write_report();
            // Straight out: closing the window would stop at the unsaved
            // rundown's prompt.
            let text = self.report.lock().unwrap().clone();
            println!("{text}");
            if let Some(path) = &self.out {
                std::fs::write(path, &text).expect("write report");
            }
            std::process::exit(if self.budget && !self.over.is_empty() {
                1
            } else {
                0
            });
        }
    }

    /// What arrived since the last frame goes into this one.
    fn deliver(&mut self, raw: &mut egui::RawInput) {
        let arrived: Vec<Instant> = self.arrived.lock().unwrap().drain(..).collect();
        if arrived.is_empty() {
            return;
        }
        match self.phase {
            Phase::Keys => {
                for _ in &arrived {
                    for pressed in [true, false] {
                        raw.events.push(egui::Event::Key {
                            key: egui::Key::ArrowDown,
                            physical_key: Some(egui::Key::ArrowDown),
                            pressed,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
            }
            Phase::Filter => {
                use caspar_ui::hosted::Library;
                self.filter_on = !self.filter_on;
                let text = if self.filter_on { "OPENER" } else { "" };
                if let Library::Db { panel, .. } = &mut self.app.hosted().library {
                    panel.set_filter_text(text);
                    panel.filter_library();
                }
            }
            Phase::Tabs => {
                // A click on the next tab, as the panel hands it on.
                use caspar_panel_rundown::RundownViewModel;
                let model = &mut self.app.hosted().rundown.model;
                let pane = &model.view().panes[0];
                let next = (pane.current + 1) % pane.tabs.len();
                model.apply(caspar_panel_rundown::model::RundownAction::SelectTab {
                    pane: 0,
                    index: next,
                });
            }
            Phase::Collapse => {
                self.collapsed = !self.collapsed;
                let expanded = !self.collapsed;
                // As the panel hands on a click on the groups' arrows.
                use caspar_panel_rundown::model::{
                    ItemId as ViewId, RundownAction, TabId as ViewTab,
                };
                use caspar_panel_rundown::RundownViewModel;
                let model = &mut self.app.hosted().rundown.model;
                let Some(tab) = model.active_tab() else {
                    return;
                };
                let groups: Vec<u64> = [0usize, 3, 50]
                    .iter()
                    .filter_map(|&i| model.rundown().tree().top_level().get(i).map(|id| id.raw()))
                    .collect();
                for item in groups {
                    model.apply(RundownAction::SetExpanded {
                        tab: ViewTab(tab.0),
                        item: ViewId(item),
                        expanded,
                    });
                }
            }
            _ => {}
        }
        self.in_frame.extend(arrived);
    }

    fn write_report(&mut self) {
        let mut text = String::new();
        text.push_str(&format!(
            "Show: {} tabs of {} items ({} linked clones and groups {} deep in each), {} Library clips on {} servers, OSC from every server at {} Hz ({} messages/s).\n\n",
            stress::TABS,
            stress::ITEMS_PER_TAB,
            stress::CLONES_PER_TAB,
            stress::GROUP_DEPTH,
            stress::LIBRARY_CLIPS,
            stress::SERVERS,
            stress::OSC_RATE_HZ,
            stress::osc_messages_per_second(),
        ));
        text.push_str(&format!(
            "Opening the {} rundown files into tabs (one a frame, as File > Open does) took {} ms.\n\n",
            stress::TABS,
            self.opener.took.unwrap_or_default().as_millis()
        ));
        text.push_str("| Phase | Time | Frames/s | Window ui ms (med / p95 / max) | Frame CPU ms (med / p95) | Input latency ms (med / p95 / max) | CPU | RSS | Note |\n");
        text.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---|\n");
        for row in &self.rows {
            text.push_str(row);
            text.push('\n');
        }
        text.push_str(&format!(
            "\nPeak RSS: {:.0} MB\n",
            self.rss_peak.max(rss_peak_mb())
        ));
        for over in &self.over {
            text.push_str(&format!("\nOVER BUDGET: {over}\n"));
        }
        *self.report.lock().unwrap() = text;
    }
}

impl eframe::App for Stress {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.deliver(raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.opener.step(&mut self.app, &ctx);
        let start = Instant::now();
        self.app.ui(ui, frame);
        let ui_time = start.elapsed();
        let end = Instant::now();
        for arrived in self.in_frame.drain(..) {
            self.measured
                .latency_us
                .push(end.duration_since(arrived).as_micros() as u64);
        }
        self.measured.ui_us.push(ui_time.as_micros() as u64);
        if let Some(cpu) = frame.info().cpu_usage {
            self.measured.cpu_us.push((cpu * 1e6) as u64);
        }
        self.measured.frames += 1;
        let current = self
            .app
            .hosted()
            .rundown
            .model
            .rundown()
            .current()
            .map(|id| id.raw());
        if self.measured.frames > 1 && current != self.measured.current {
            self.measured.moves += 1;
        }
        self.measured.current = current;
        if self.measured.frames.is_multiple_of(50) {
            self.rss_peak = self.rss_peak.max(rss_mb());
        }
        self.advance(&ctx);
    }
}

fn pct(values: &[u64], p: usize) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_unstable();
    let k = ((p as f64 / 100.0) * (v.len() - 1) as f64).round() as usize;
    v[k.min(v.len() - 1)] as f64
}

/// This process's user + system CPU in clock ticks (100 a second on Linux).
fn cpu_ticks() -> u64 {
    std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|s| {
            let rest = s.rsplit_once(')')?.1.to_string();
            let f: Vec<&str> = rest.split_whitespace().collect();
            Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
        })
        .unwrap_or(0)
}

fn status_kb(field: &str) -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(field))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .unwrap_or(0.0)
}

fn rss_mb() -> f64 {
    status_kb("VmRSS:") / 1024.0
}

fn rss_peak_mb() -> f64 {
    status_kb("VmHWM:") / 1024.0
}
