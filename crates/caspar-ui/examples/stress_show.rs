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

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_db::DeviceModel;
use caspar_perf::stress;
use caspar_ui::{CasparApp, Options};
use eframe::egui;

const AMCP_PORT: u16 = 5250;
/// Typed into the Library's filter box.
const FILTER_WORD: &str = "OPENER";
/// Typed into the rundown's "Find in all rundowns..." field.
const SEARCH_WORD: &str = "opener 00";
/// Find and Replace: found, and replaced with the other.
const FIND_WORD: &str = "OPENER";
const REPLACE_WORD: &str = "OPENR";

/// Changes the label of the first row of `tab`, as an operator's edit
/// in the Inspector does: the tab has unsaved changes.
fn edit_first_label(app: &mut CasparApp, tab: caspar_rundown_tabs::TabId, n: usize) {
    let model = &mut app.hosted().rundown.model;
    if let Some(rundown) = model.rundown_of_mut(tab) {
        if let Some(&first) = rundown.tree().top_level().first() {
            let item = &mut rundown.tree_mut().node_mut(first).item;
            let base = item.label.split(" (edit ").next().unwrap_or("").to_string();
            item.label = format!("{base} (edit {n})");
        }
    }
}

fn main() {
    let mut seconds = 12.0f64;
    let mut out: Option<String> = None;
    let mut serve: Option<String> = None;
    let mut hold = false;
    let mut budget = false;
    let mut phases: Vec<String> = Vec::new();
    let mut probe: Option<String> = None;
    let mut crash: Option<String> = None;
    let mut recover: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => seconds = args.next().and_then(|s| s.parse().ok()).unwrap_or(seconds),
            "--out" => out = args.next(),
            "--serve" => serve = args.next(),
            "--hold" => hold = true,
            "--budget" => budget = true,
            "--probe" => probe = args.next(),
            "--crash" => crash = args.next(),
            "--recover" => recover = args.next(),
            "--phases" => {
                phases = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .collect()
            }
            _ => eprintln!("unknown argument {arg}"),
        }
    }

    let home = match &serve {
        Some(dir) => dir.clone(),
        None => std::env::var("HOME").unwrap_or_default(),
    };
    let db_path = std::path::Path::new(&home).join("stress.s3db");
    // `--recover` starts again on the database (and the recovery copies) the
    // `--crash` run left in the same home.
    let osc_port = if recover.is_some() {
        open_database(&DatabaseSource::File(db_path.clone()))
            .expect("database")
            .get_configuration_by_name("OscMonitorPort")
            .value
            .parse()
            .unwrap_or(6250)
    } else {
        let _ = std::fs::remove_file(&db_path);
        prepare_database(&db_path)
    };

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
        // glow, as the shipped client draws where OpenGL works: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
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
            if let Some(dir) = recover.clone() {
                return Ok(Box::new(CrashCheck::new(
                    app,
                    Opener::new(Vec::new()),
                    Check::Recover(dir),
                )));
            }
            let opener = Opener::new(paths);
            if let Some(dir) = crash.clone() {
                return Ok(Box::new(CrashCheck::new(app, opener, Check::Crash(dir))));
            }
            if hold {
                // `--hold`: the show and nothing else, for an outside probe
                // (tools/perf/stress-compare.py) to drive with real X input.
                return Ok(Box::new(Held(app, opener)));
            }
            let mut stress = Stress::new(app, seconds, report_out, &cc.egui_ctx);
            stress.opener = opener;
            stress.out = out.clone();
            stress.budget = budget;
            stress.only = phases.clone();
            stress.probe = probe.clone();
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

// --- kill -9 and recovery (item 288) -----------------------------------------

enum Check {
    /// Edit every tab, let the auto-save write its copies, write what each
    /// tab holds to `<dir>/expected-<n>.xml`, then `kill -9` this process.
    Crash(String),
    /// Start again in the same home, answer Open in "Recover Rundowns", and
    /// compare what the recovered tabs hold with those files.
    Recover(String),
}

struct CrashCheck {
    app: CasparApp,
    opener: Opener,
    check: Check,
    stage: u8,
    frames: u32,
    started: Instant,
}

impl CrashCheck {
    fn new(app: CasparApp, opener: Opener, check: Check) -> Self {
        Self {
            app,
            opener,
            check,
            stage: 0,
            frames: 0,
            started: Instant::now(),
        }
    }

    /// Every tab's rows as the rundown file would hold them, in tab order.
    fn tabs_xml(&mut self) -> Vec<Vec<u8>> {
        let model = &self.app.hosted().rundown.model;
        model
            .tab_ids()
            .into_iter()
            .filter_map(|tab| model.rundown_of(tab))
            .map(|rundown| rundown.save_xml(false, ""))
            .filter(|xml| !xml.is_empty())
            .collect()
    }

    fn fail(&self, why: &str) -> ! {
        eprintln!("RECOVERY FAILED: {why}");
        std::process::exit(1);
    }

    fn step(&mut self, ctx: &egui::Context) {
        ctx.request_repaint();
        self.frames += 1;
        if self.started.elapsed() > Duration::from_secs(180) {
            self.fail("timed out");
        }
        match (&self.check, self.stage) {
            (Check::Crash(_), 0) if self.opener.took.is_some() => {
                // Every tab changed: a label at the top and one at the end.
                for (n, tab) in self
                    .app
                    .hosted()
                    .rundown
                    .model
                    .tab_ids()
                    .into_iter()
                    .enumerate()
                {
                    edit_first_label(&mut self.app, tab, 7000 + n);
                    let model = &mut self.app.hosted().rundown.model;
                    if let Some(rundown) = model.rundown_of_mut(tab) {
                        if let Some(&last) = rundown.tree().top_level().last() {
                            rundown.tree_mut().node_mut(last).item.label =
                                format!("crash check {n}");
                        }
                    }
                }
                self.app.hosted().rundown.model.settle();
                self.stage = 1;
                self.frames = 0;
            }
            (Check::Crash(_), 1) if self.frames > 2 => {
                self.app.auto_save_soon();
                self.stage = 2;
                self.frames = 0;
            }
            (Check::Crash(dir), 2) if self.frames > 2 && !self.app.auto_save_busy() => {
                let dir = dir.clone();
                let expected = self.tabs_xml();
                std::fs::create_dir_all(&dir).expect("check dir");
                for (n, xml) in expected.iter().enumerate() {
                    std::fs::write(
                        std::path::Path::new(&dir).join(format!("expected-{n}.xml")),
                        xml,
                    )
                    .expect("expected file");
                }
                eprintln!("{} tabs auto-saved; kill -9", expected.len());
                let _ = std::process::Command::new("kill")
                    .args(["-9", &std::process::id().to_string()])
                    .status();
                std::thread::sleep(Duration::from_secs(5));
                self.fail("kill -9 did not end the process");
            }
            (Check::Recover(_), 0) if self.app.recovery_offered() => {
                self.app.recover_auto_saves();
                self.stage = 1;
                self.frames = 0;
            }
            (Check::Recover(dir), 1) if self.frames > 10 => {
                let dir = dir.clone();
                let mut expected: Vec<Vec<u8>> = (0..)
                    .map(|n| std::path::Path::new(&dir).join(format!("expected-{n}.xml")))
                    .map_while(|path| std::fs::read(path).ok())
                    .collect();
                if expected.is_empty() {
                    self.fail("no expected-<n>.xml from the --crash run");
                }
                let mut recovered = self.tabs_xml();
                if recovered.len() < expected.len() {
                    // Still opening: more frames.
                    if self.frames < 600 {
                        return;
                    }
                }
                let in_order = recovered == expected;
                expected.sort();
                recovered.sort();
                if recovered != expected {
                    let same = recovered.iter().filter(|r| expected.contains(r)).count();
                    self.fail(&format!(
                        "{} tabs recovered, {same} of the {} the crash left match exactly",
                        recovered.len(),
                        expected.len()
                    ));
                }
                println!(
                    "RECOVERED: all {} tabs restored exactly{} after kill -9",
                    expected.len(),
                    if in_order {
                        ", in order"
                    } else {
                        " (in another order)"
                    }
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
}

impl eframe::App for CrashCheck {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.opener.step(&mut self.app, &ctx);
        self.app.ui(ui, frame);
        self.step(&ctx);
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
    Typing,
    Filter,
    Search,
    Tabs,
    Collapse,
    Find,
    Replace,
    Autosave,
    Done,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Library => "library",
            Phase::Osc => "osc",
            Phase::Keys => "keys",
            Phase::Typing => "typing",
            Phase::Filter => "filter",
            Phase::Search => "search",
            Phase::Tabs => "tabs",
            Phase::Collapse => "collapse",
            Phase::Find => "find",
            Phase::Replace => "replace",
            Phase::Autosave => "autosave",
            Phase::Done => "done",
        }
    }

    fn next(self) -> Phase {
        match self {
            Phase::Library => Phase::Osc,
            Phase::Osc => Phase::Keys,
            Phase::Keys => Phase::Typing,
            Phase::Typing => Phase::Filter,
            Phase::Filter => Phase::Search,
            Phase::Search => Phase::Tabs,
            Phase::Tabs => Phase::Collapse,
            Phase::Collapse => Phase::Find,
            Phase::Find => Phase::Replace,
            Phase::Replace => Phase::Autosave,
            Phase::Autosave | Phase::Done => Phase::Done,
        }
    }

    /// How often an input arrives in this phase.
    fn input_every(self) -> Option<Duration> {
        match self {
            Phase::Keys => Some(Duration::from_millis(120)),
            // A fast typist: a key every 150 ms.
            Phase::Typing | Phase::Search => Some(Duration::from_millis(150)),
            Phase::Filter | Phase::Tabs => Some(Duration::from_millis(400)),
            Phase::Collapse => Some(Duration::from_millis(200)),
            Phase::Find | Phase::Replace => Some(Duration::from_millis(1000)),
            Phase::Autosave => Some(Duration::from_millis(2000)),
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
    /// Most rows a rundown search matched.
    search_hits: usize,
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
    /// `--phases a,b`: only these (after the library phase).
    only: Vec<String>,
    /// `--probe <file>`: once the show is up, the same searches, Find and
    /// Replace and Library filter as oracle/stress_probe runs in the C++
    /// client, written in its format; then the window closes.
    probe: Option<String>,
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
    /// Characters typed of the current word (Library filter, rundown search).
    typed: usize,
    /// Find and Replace runs so far.
    finds: usize,
    /// Auto-save ticks asked for so far.
    saves: usize,
    /// Time spent in this frame's input delivery (a Find All, a filter):
    /// work the frame does for its input, added to its ui time.
    delivered: Duration,
    /// The auto-save timer fires in the next frame.
    tick_after: u8,
    /// Find All and Replace All, each click timed alone (µs).
    clicks: (Vec<u64>, Vec<u64>),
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
            only: Vec::new(),
            probe: None,
            budget: false,
            arrived: Arc::new(Mutex::new(VecDeque::new())),
            in_frame: Vec::new(),
            pacer: None,
            pacer_stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            filter_on: false,
            collapsed: false,
            rss_peak: 0.0,
            typed: 0,
            finds: 0,
            saves: 0,
            delivered: Duration::ZERO,
            tick_after: 0,
            clicks: Default::default(),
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
            // A button that walks every row of ten 2,000-item tabs: well
            // under the C++ client's figure for the same (see
            // docs/performance-stress.md), and a person waits for it.
            Phase::Find | Phase::Replace => (250.0, 250.0),
            // The tick must not stall the window: two frames.
            Phase::Autosave => (33.3, 50.0),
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
            if self.phase == Phase::Search && m.search_hits == 0 {
                self.over
                    .push("search: no row matched the search text".into());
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
        self.clicks = Default::default();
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
        if self.phase == Phase::Library {
            if let Some(path) = self.probe.take() {
                let text = probe(&mut self.app);
                std::fs::write(&path, text).expect("probe output");
                eprintln!("probe written to {path}");
                std::process::exit(0);
            }
        }
        self.stop_pacer();
        self.finish_phase();
        self.phase = self.phase.next();
        // `--phases`: the others are skipped (the library phase always runs).
        while self.phase != Phase::Done
            && !self.only.is_empty()
            && !self.only.iter().any(|p| p == self.phase.name())
        {
            self.phase = self.phase.next();
        }
        self.phase_started = Instant::now();
        if self.phase == Phase::Keys {
            if let Some(tab) = self.app.hosted().rundown.model.active_tab() {
                ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("rundown-tree", tab.0))));
            }
        }
        if matches!(self.phase, Phase::Search | Phase::Typing) {
            self.typed = 0;
        }
        if self.phase == Phase::Filter {
            use caspar_ui::hosted::Library;
            if let Library::Db { panel, .. } = &mut self.app.hosted().library {
                panel.set_filter_text("");
            }
        }
        if self.phase == Phase::Autosave {
            // Find and Replace closed; every tab edited once, so all ten are
            // unsaved and each tick serialises and writes ten rundowns. Not
            // measured: the phase starts after this frame.
            self.app.hosted().ops.find = None;
            for (n, tab) in self
                .app
                .hosted()
                .rundown
                .model
                .tab_ids()
                .into_iter()
                .enumerate()
            {
                edit_first_label(&mut self.app, tab, 1000 + n);
            }
            self.app.hosted().rundown.model.settle();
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
    fn deliver(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let arrived: Vec<Instant> = self.arrived.lock().unwrap().drain(..).collect();
        if arrived.is_empty() {
            return;
        }
        let started = Instant::now();
        match self.phase {
            Phase::Typing => {
                // Keystrokes in the Library's filter box: the text changes,
                // nothing is filtered until Enter (`returnPressed`).
                use caspar_ui::hosted::Library;
                for _ in &arrived {
                    self.typed = (self.typed + 1) % (FILTER_WORD.len() + 1);
                }
                let text = &FILTER_WORD[..self.typed];
                if let Library::Db { panel, .. } = &mut self.app.hosted().library {
                    panel.set_filter_text(text);
                }
            }
            Phase::Search => {
                // Keystrokes in "Find in all rundowns...": every one searches
                // every row of every tab (`searchTextChanged`), then Escape.
                for _ in &arrived {
                    if self.typed == 0 {
                        ctx.memory_mut(|m| {
                            m.request_focus(caspar_panel_rundown::panel::search_field_id())
                        });
                    }
                    if self.typed < SEARCH_WORD.len() {
                        let c = &SEARCH_WORD[self.typed..self.typed + 1];
                        raw.events.push(egui::Event::Text(c.to_string()));
                        self.typed += 1;
                    } else {
                        for pressed in [true, false] {
                            raw.events.push(egui::Event::Key {
                                key: egui::Key::Escape,
                                physical_key: Some(egui::Key::Escape),
                                pressed,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                        self.typed = 0;
                    }
                }
            }
            Phase::Find | Phase::Replace => {
                // Edit > Find and Replace, "All open rundowns": Find All, or
                // Find All then Replace All, as the buttons run them.
                let replace = self.phase == Phase::Replace;
                let (find, with) = if self.finds.is_multiple_of(2) {
                    (FIND_WORD, REPLACE_WORD)
                } else if replace {
                    (REPLACE_WORD, FIND_WORD)
                } else {
                    ("lower third", "")
                };
                self.finds += 1;
                let hosted = self.app.hosted();
                let window = hosted
                    .ops
                    .find
                    .get_or_insert_with(caspar_ops::ui::dialogs::FindReplaceWindow::default);
                window.model.find = find.to_string();
                window.model.replace = with.to_string();
                window.model.all_rundowns = true;
                window.model.settings_changed();
                let started = Instant::now();
                hosted.ops.find_all(&mut hosted.rundown.model);
                self.clicks.0.push(started.elapsed().as_micros() as u64);
                if replace {
                    let started = Instant::now();
                    hosted.ops.replace_all(&mut hosted.rundown.model);
                    self.clicks.1.push(started.elapsed().as_micros() as u64);
                }
                let summary = hosted
                    .ops
                    .find
                    .as_ref()
                    .map(|w| w.model.summary.clone())
                    .unwrap_or_default();
                let ms = |v: &Vec<u64>| {
                    let mut v = v.clone();
                    v.sort_unstable();
                    v.get(v.len() / 2).map_or(0.0, |&us| us as f64 / 1000.0)
                };
                let clicks = if replace {
                    format!(
                        "Find All {:.0} ms, Replace All {:.0} ms (median)",
                        ms(&self.clicks.0),
                        ms(&self.clicks.1)
                    )
                } else {
                    format!("Find All {:.0} ms (median)", ms(&self.clicks.0))
                };
                self.measured.note = format!("{clicks}; {find:?}: {summary}");
            }
            Phase::Autosave => {
                // An edit in one tab, then the auto-save timer's tick: every
                // tab is serialised, the changed ones written.
                let tabs = self.app.hosted().rundown.model.tab_ids();
                if let Some(&tab) = tabs.get(self.saves % tabs.len().max(1)) {
                    edit_first_label(&mut self.app, tab, self.saves);
                }
                self.saves += 1;
                // The tick runs on the next frame, timed on its own: the
                // edit's own cost (its tab's rows built again) is not the
                // auto-save's.
                self.tick_after = 2;
            }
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
        self.delivered += started.elapsed();
        if self.phase == Phase::Autosave {
            return;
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
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.deliver(ctx, raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.opener.step(&mut self.app, &ctx);
        if self.tick_after > 0 {
            self.tick_after -= 1;
            if self.tick_after == 0 {
                self.app.auto_save_soon();
                self.in_frame.push(Instant::now());
            } else {
                ctx.request_repaint();
            }
        }
        let start = Instant::now();
        self.app.ui(ui, frame);
        let ui_time = start.elapsed() + std::mem::take(&mut self.delivered);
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
        if self.phase == Phase::Search {
            let label = self.app.hosted().rundown.search_count_label();
            if !label.is_empty() {
                let hits = self.app.hosted().rundown.search_hits().len();
                self.measured.search_hits = self.measured.search_hits.max(hits);
                if hits >= self.measured.search_hits {
                    self.measured.note =
                        format!("{hits} rows match {:?} (most)", &SEARCH_WORD[..self.typed]);
                }
            }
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

/// `--probe`: what oracle/stress_probe/StressProbe.cpp writes for the C++
/// client, from the same calls the window makes (the search bar's
/// `search::find`, Find All / Replace All, the Library filter). Times are of
/// the call alone; the phases time whole frames.
fn probe(app: &mut CasparApp) -> String {
    use caspar_panel_rundown::RundownViewModel;
    use std::fmt::Write as _;
    let mut out = String::new();
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;
    let tab_name = |path: &str| {
        std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let model = &app.hosted().rundown.model;
    let _ = writeln!(out, "tabs {}", model.view().panes[0].tabs.len());
    for word in ["opener 3.00", "Café", "über", "ロッ", "final v2 7", "0042"] {
        let view = app.hosted().rundown.model.view();
        let mut keys = Vec::new();
        let mut hits = Vec::new();
        let chars: Vec<char> = word.chars().collect();
        for typed in 1..=chars.len() {
            let text: String = chars[..typed].iter().collect();
            let started = Instant::now();
            hits = caspar_panel_rundown::search::find(&view.panes, &text);
            keys.push(ms(started));
        }
        keys.sort_by(f64::total_cmp);
        let _ = writeln!(
            out,
            "search {word}: {} hits, key median {:.1} ms, max {:.1} ms",
            hits.len(),
            keys[keys.len() / 2],
            keys[keys.len() - 1]
        );
        for hit in &hits {
            let Some(tab) = view.panes[hit.pane].tabs.iter().find(|t| t.id == hit.tab) else {
                continue;
            };
            let label = tab
                .walk()
                .into_iter()
                .find(|(row, _)| row.id == hit.item)
                .map(|(row, _)| row.label.clone())
                .unwrap_or_default();
            let _ = writeln!(out, "  {}\t{label}", tab_name(&tab.path));
        }
    }
    for (find, with, replace) in [
        ("lower third", "", false),
        (FIND_WORD, REPLACE_WORD, true),
        (REPLACE_WORD, FIND_WORD, true),
    ] {
        let hosted = app.hosted();
        let window = hosted
            .ops
            .find
            .get_or_insert_with(caspar_ops::ui::dialogs::FindReplaceWindow::default);
        window.model.find = find.to_string();
        window.model.replace = with.to_string();
        window.model.all_rundowns = true;
        window.model.settings_changed();
        let started = Instant::now();
        hosted.ops.find_all(&mut hosted.rundown.model);
        let found = ms(started);
        let model = &hosted.ops.find.as_ref().unwrap().model;
        let _ = writeln!(
            out,
            "find {find}: {} (Find All {found:.0} ms)",
            model.summary
        );
        for row in &model.rows {
            let _ = writeln!(
                out,
                "  {}\t{}\t{}\t{}",
                row.rundown, row.item, row.location, row.text
            );
        }
        if replace {
            let started = Instant::now();
            hosted.ops.replace_all(&mut hosted.rundown.model);
            let replaced = ms(started);
            let summary = &hosted.ops.find.as_ref().unwrap().model.summary;
            let _ = writeln!(
                out,
                "replace {find} -> {with}: {summary} (Replace All {replaced:.0} ms)"
            );
        }
    }
    for text in ["OPENER", ""] {
        use caspar_ui::hosted::Library;
        let events = app.services().map(|s| s.core.events.clone());
        let started = Instant::now();
        if let (
            Library::Db {
                panel,
                bus,
                devices,
                ..
            },
            Some(events),
        ) = (&mut app.hosted().library, &events)
        {
            panel.set_filter_text(text);
            panel.filter_library();
            // As the frames after Return do: the bus, then the read.
            caspar_panel_library::bridge::pump(panel, events, bus, devices);
            while panel.media_pending() {
                std::thread::sleep(Duration::from_millis(1));
                panel.poll_media();
            }
        }
        let took = ms(started);
        let clips = app.hosted().library.listed_clips();
        // The C++ probe counts the video list (its treeWidgetVideo).
        let movies = match &app.hosted().library {
            Library::Db { panel, .. } => panel.tree(caspar_panel_library::Page::Movie).rows.len(),
            Library::Mock(_) => 0,
        };
        let _ = writeln!(
            out,
            "filter {text}: {movies} clips ({took:.0} ms; {clips} with stills and audio)"
        );
    }
    out
}
