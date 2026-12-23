//! The soak run: the client's managers started as `Shell/Main.cpp` starts
//! them, a rundown playing on them, and a sampler watching the process.
//!
//! ```text
//!   fake server (child process)                 this process
//!   ───────────────────────────                 ────────────
//!   AMCP  <── PLAY / LOADBG AUTO / PING ─────── AmcpDevice <── rundown thread
//!   OSC   ── 50 Hz bundles ──> monitor listener ──> registry ──> subscriptions
//!                                 GPI box (in-memory serial) ──> GpiRuntime
//!                                 LibraryManager <── RefreshLibraryEvent
//! ```
//!
//! The rundown plays on the client's own on-air engine
//! ([`caspar_onair::OnAir`]) over `Rundown<Command>`, opened from rundown
//! XML: the engine decides every AMCP line, owns the delay, duration and
//! AutoPlay timers, and writes to the server through `CoreEnv`. The
//! `soak-rundown` thread stands in for the window's frame loop: once per
//! frame it hands the movie rows the OSC their widgets subscribe to
//! ([`caspar_onair::osc::filters`]), passes GPI pulses on as the rundown
//! widget does, and drains what the engine reports. The frame watchdog
//! ([`caspar_log::watchdog`]) times each of those frames; one over 50 ms
//! is logged with the part that ran long and counted for the verdict.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command as Process, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_commands::Command;
use caspar_core::events::{Event, RefreshLibraryEvent};
use caspar_core::interfaces::{CasparDevice, DeviceEvent, SharedDevice, Store};
use caspar_core::library_manager::Services;
use caspar_core::osc::{OscListeners, WebSocketListener};
use caspar_core::{
    AmcpDevice, DeviceManager, EventManager, GpiRuntime, GpiUpdate, LibraryManager,
    OscDeviceManager, OscWebSocketManager,
};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_log::watchdog::{FrameWatchdog, Options};
use caspar_onair::osc::filters;
use caspar_onair::{CoreEnv, CoreHost, Event as OnAirEvent, MovieOscMessage, OnAir, OnAirEvents};
use caspar_osc::{OscSubscription, OscSubscriptionRegistry, OscValue};
use caspar_rundown::item::ItemKind;
use caspar_rundown::{
    ActionSource, CommandRundown, ItemId, PlayoutType, RundownCommand, TriggerBanks,
};

use crate::gpi_box::GpiBox;
use crate::metrics::{percentiles, read_process};
use crate::verdict::{judge, Limits, Sample, Verdict};

/// How a run is set up.
#[derive(Debug, Clone)]
pub struct Config {
    /// How long to run (`--duration`).
    pub duration: Duration,
    /// How often to sample (`--sample`).
    pub sample_every: Duration,
    /// How often to time an AMCP round trip (`--probe`).
    pub probe_every: Duration,
    /// How often the GPI box toggles an input (`--gpi`).
    pub gpi_every: Duration,
    /// How often the Library is refreshed (`--refresh`).
    pub refresh_every: Duration,
    /// How much growth is allowed.
    pub limits: Limits,
    /// Where to write every sample, if anywhere.
    pub csv: Option<PathBuf>,
    /// Where to write the Markdown verdict, if anywhere.
    pub summary: Option<PathBuf>,
    /// The program to start as `<program> fake-server --osc-port N`.
    pub server_program: PathBuf,
    /// Print a line per sample.
    pub verbose: bool,
}

impl Config {
    /// The defaults of the command line for a run of `duration`, starting
    /// `server_program` as the fake server.
    pub fn new(duration: Duration, server_program: PathBuf) -> Self {
        Config {
            duration,
            sample_every: Duration::from_secs(10),
            probe_every: Duration::from_millis(250),
            gpi_every: Duration::from_secs(2),
            refresh_every: Duration::from_secs(30),
            limits: Limits::default(),
            csv: None,
            summary: None,
            server_program,
            verbose: true,
        }
    }
}

/// What a run measured and what it made of it.
pub struct Report {
    /// Every sample, oldest first.
    pub samples: Vec<Sample>,
    /// What the samples add up to.
    pub verdict: Verdict,
}

/// Everything the threads count, read by the sampler.
#[derive(Default)]
struct Counters {
    probes_sent: AtomicU64,
    probes_answered: AtomicU64,
    loops: AtomicU64,
    osc_messages: AtomicU64,
    gpi_pulses: AtomicU64,
    library_refreshes: AtomicU64,
    amcp_commands: AtomicU64,
    /// Frames the frame loop ran, and those over the watchdog's budget.
    frames: AtomicU64,
    long_frames: AtomicU64,
    /// The longest frame since the last sample, µs.
    worst_frame_us: AtomicU64,
    /// Probe round trips since the last sample, ms.
    latencies: Mutex<Vec<f64>>,
}

/// The fake server child. Closing its stdin ends it.
struct FakeServer {
    child: Child,
    stdin: Option<ChildStdin>,
    amcp_port: u16,
}

impl FakeServer {
    fn start(program: &Path, osc_port: u16) -> Result<Self, String> {
        let mut child = Process::new(program)
            .args(["fake-server", "--osc-port", &osc_port.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("cannot start the fake server {}: {e}", program.display()))?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let amcp_port = line
            .trim()
            .strip_prefix("AMCP ")
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| format!("the fake server said {line:?}"))?;
        Ok(FakeServer {
            stdin: child.stdin.take(),
            child,
            amcp_port,
        })
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_udp_port() -> Result<u16, String> {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    socket
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
}

/// The soak rundown as the client writes it to a file: two groups on
/// AutoPlay and Loop on two channels (movies, stills, a collapsed group
/// played as a batch) and a still the GPI box fires. Delays and durations
/// are in frames, as the client stores them.
pub fn soak_rundown_xml() -> String {
    fn leaf(kind: &str, label: &str, name: &str, at: (i32, i32), extra: &str) -> String {
        format!(
            "<item><type>{kind}</type><devicename>srv</devicename><label>{label}</label>\
             <name>{name}</name><channel>{}</channel><videolayer>{}</videolayer>\
             <delay>0</delay>{extra}</item>",
            at.0, at.1
        )
    }
    let movie = |label: &str, name: &str, at| {
        leaf(
            "MOVIE",
            label,
            name,
            at,
            "<duration>0</duration><autoplay>true</autoplay>",
        )
    };
    let still = |label: &str, name: &str, at, frames: i32| {
        leaf(
            "STILL",
            label,
            name,
            at,
            &format!("<duration>{frames}</duration><autoplay>true</autoplay>"),
        )
    };
    let group = |label: &str, looping: bool, expanded: bool, rows: Vec<String>| {
        format!(
            "<item><type>GROUP</type><label>{label}</label><expanded>{expanded}</expanded>\
             <autoplay>{looping}</autoplay><loop>{looping}</loop><items>{}</items></item>",
            rows.concat()
        )
    };
    let show = group(
        "Show",
        true,
        true,
        vec![
            movie("Opener", "SOAK/OPENER", (1, 10)),
            movie("Package", "SOAK/PACKAGE", (1, 10)),
            still("Slate", "SOAK/SLATE", (1, 10), 18),
            movie("Closer", "SOAK/CLOSER", (1, 10)),
        ],
    );
    let graphics = group(
        "Graphics",
        false,
        false,
        vec![
            still("Lower", "SOAK/LOWER", (2, 21), 10),
            still("Bug", "SOAK/BUG", (2, 22), 10),
        ],
    );
    let filler = group(
        "Filler",
        true,
        true,
        vec![
            movie("Loop", "SOAK/LOOP", (2, 20)),
            graphics,
            movie("Sting", "SOAK/STING", (2, 20)),
            movie("Bumper", "SOAK/BUMPER", (2, 20)),
        ],
    );
    let gpi = leaf(
        "STILL",
        "GPI still",
        "SOAK/GPI",
        (1, 30),
        "<duration>0</duration><allowgpi>true</allowgpi><autoplay>false</autoplay>",
    );
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>{show}{filler}{gpi}</items>\n")
}

/// The soak rundown opened: the rundown, its two looping groups and the
/// GPI still.
pub fn soak_rundown() -> Result<(CommandRundown, Vec<ItemId>, ItemId), String> {
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&soak_rundown_xml())?;
    rundown.take_effects();
    let top = rundown.tree().top_level().to_vec();
    if top.len() != 3 {
        return Err(format!("the soak rundown has {} top rows", top.len()));
    }
    Ok((rundown, vec![top[0], top[1]], top[2]))
}

/// Every movie row with its channel and layer, groups included.
fn movies(rundown: &CommandRundown) -> Vec<(ItemId, i32, i32)> {
    rundown
        .tree()
        .all()
        .into_iter()
        .filter(|&id| rundown.tree().item(id).kind() == ItemKind::Movie)
        .map(|id| {
            let command = rundown.tree().command(id);
            (id, command.channel(), command.videolayer())
        })
        .collect()
}

/// One OSC message as a movie row reads it: the four filters of
/// `caspar_onair::osc::filters`, in that order.
fn movie_message(filter: usize, arguments: &[OscValue]) -> Option<MovieOscMessage> {
    let number = |value: &OscValue| match value {
        OscValue::Int(v) => Some(f64::from(*v)),
        OscValue::LongLong(v) => Some(*v as f64),
        OscValue::Float(v) => Some(f64::from(*v)),
        OscValue::Double(v) => Some(*v),
        _ => None,
    };
    let pair = || Some((number(arguments.first()?)?, number(arguments.get(1)?)?));
    match filter {
        0 => pair().map(|(time, total)| MovieOscMessage::Time { time, total }),
        1 => pair().map(|(clip_in, length)| MovieOscMessage::Clip { clip_in, length }),
        // `[rate, 1]` from a 2.x server, or one number.
        2 => Some(MovieOscMessage::FramesPerSecond(
            caspar_onair::osc::frames_per_second(
                number(arguments.first()?)?,
                arguments.get(1).and_then(number),
            ),
        )),
        _ => match arguments.first()? {
            OscValue::String(name) => Some(MovieOscMessage::Name(name.clone())),
            _ => None,
        },
    }
}

/// The window's frame loop, without the window: OSC for the movie rows,
/// GPI pulses and what the rundown reports, handed on once per frame.
struct Driver {
    on_air: OnAir<Command>,
    reports: OnAirEvents,
    osc: mpsc::Receiver<(ItemId, MovieOscMessage)>,
    /// What each movie row's widget subscribes to for as long as it exists.
    _subscriptions: Vec<OscSubscription>,
    counters: Arc<Counters>,
    /// The first clip of each looping group: sending it is a loop.
    loop_starts: Vec<String>,
}

impl Driver {
    fn new(
        rundown: CommandRundown,
        env: CoreEnv,
        host: CoreHost,
        registry: &Arc<OscSubscriptionRegistry>,
        counters: Arc<Counters>,
        loop_starts: Vec<String>,
    ) -> Self {
        let (tx, osc) = mpsc::channel();
        let mut subscriptions = Vec::new();
        for (item, channel, layer) in movies(&rundown) {
            for (filter, path) in filters("127.0.0.1", channel, layer).iter().enumerate() {
                let tx = tx.clone();
                let counters = Arc::clone(&counters);
                subscriptions.push(OscSubscription::new(registry, path, move |_, arguments| {
                    counters.osc_messages.fetch_add(1, Ordering::Relaxed);
                    if let Some(message) = movie_message(filter, arguments) {
                        let _ = tx.send((item, message));
                    }
                }));
            }
        }
        let (on_air, reports) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));
        Driver {
            on_air,
            reports,
            osc,
            _subscriptions: subscriptions,
            counters,
            loop_starts,
        }
    }

    /// One frame, its parts marked for the watchdog.
    fn frame(
        &mut self,
        gpi: &mut GpiRuntime,
        media_changed: &mut caspar_core::Subscription<Event>,
        watchdog: &mut FrameWatchdog,
    ) {
        while let Ok((item, message)) = self.osc.try_recv() {
            self.on_air.movie_osc(item, message);
        }
        watchdog.section("osc");

        for update in gpi.pump() {
            if let GpiUpdate::Pulse { playout, .. } = update {
                self.counters.gpi_pulses.fetch_add(1, Ordering::Relaxed);
                self.on_air
                    .execute(playout, ActionSource::GpiPulse, None, false);
            }
        }
        watchdog.section("gpi");

        while let Ok(report) = self.reports.try_recv() {
            if let OnAirEvent::Send { command, .. } = report {
                if self
                    .loop_starts
                    .iter()
                    .any(|clip| command.contains(clip.as_str()))
                {
                    self.counters.loops.fetch_add(1, Ordering::Relaxed);
                }
            }
        }

        watchdog.section("on-air reports");

        let refreshed = media_changed.drain().len() as u64;
        self.counters
            .library_refreshes
            .fetch_add(refreshed, Ordering::Relaxed);
        watchdog.section("library");
    }
}

/// The client's own logger (`messageHandler`), writing `Client_<day>.log`
/// into `folder` and not to stderr, so the run writes the log a show would.
/// Installed once per process; `None` when another logger was there first.
///
/// The folder stays after the run, so the log of a failed run can be read;
/// the folders earlier runs left are removed here, so at most one is kept.
fn install_log(folder: &Path) -> Option<&'static Path> {
    static INSTALLED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    INSTALLED
        .get_or_init(|| {
            remove_earlier_logs(folder);
            let logger: &'static caspar_log::Logger = Box::leak(Box::new(caspar_log::Logger::new(
                folder.to_path_buf(),
                false,
            )));
            log::set_logger(logger).ok()?;
            log::set_max_level(log::LevelFilter::Debug);
            Some(folder.to_path_buf())
        })
        .as_deref()
}

/// The `caspar-soak-<pid>-logs` folders beside `folder` that are not it.
fn remove_earlier_logs(folder: &Path) {
    let (Some(parent), Some(own)) = (folder.parent(), folder.file_name()) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let text = name.to_string_lossy();
        // Another soak still running writes its log every second.
        if name != own
            && text.starts_with("caspar-soak-")
            && text.ends_with("-logs")
            && !written_lately(&entry.path())
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Whether a file in `folder` was written in the last ten minutes.
fn written_lately(folder: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .any(|modified| {
            modified
                .elapsed()
                .map_or(true, |age| age < Duration::from_secs(600))
        })
}

/// Bytes in the files of `folder`. The files themselves are asked: Windows'
/// folder listing gives a file still being written its length when opened.
fn folder_bytes(folder: &Path) -> Option<u64> {
    let entries = std::fs::read_dir(folder).ok()?;
    Some(
        entries
            .filter_map(Result::ok)
            .filter_map(|e| std::fs::metadata(e.path()).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum(),
    )
}

/// Start everything, run for `config.duration`, stop everything, judge.
pub fn run(config: &Config) -> Result<Report, String> {
    let log_folder =
        install_log(&std::env::temp_dir().join(format!("caspar-soak-{}-logs", std::process::id())));
    let osc_port = free_udp_port()?;
    let server = FakeServer::start(&config.server_program, osc_port)?;

    let folder = std::env::temp_dir().join(format!("caspar-soak-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let database =
        caspar_db::Database::open(folder.join("Database.s3db")).map_err(|e| format!("{e:?}"))?;
    database.initialize().map_err(|e| format!("{e:?}"))?;
    database
        .insert_device(&DeviceModel::new(
            0,
            "srv",
            "127.0.0.1",
            i32::from(server.amcp_port),
            "",
            "",
            "",
            "",
            "No",
            0,
            "",
            0,
            0,
        ))
        .map_err(|e| format!("{e:?}"))?;
    set(&database, "OscMonitorPort", &osc_port.to_string());
    set(&database, "OscControlPort", "0");
    set(&database, "OscWebSocketPort", "0");
    set(&database, "GpiSerialPort", "soak-box");
    set(&database, "AutoRefreshLibrary", "false");
    let database = Arc::new(database);
    let store = || Arc::clone(&database) as Arc<dyn Store>;

    // The runtime ClientCore makes.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("caspar-core")
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let handle = runtime.handle().clone();

    // Main.cpp: events, GPI, library, devices, OSC, OSC over WebSocket.
    let events = Arc::new(EventManager::new());
    events.initialize();
    let gpi_box = GpiBox::new();
    let mut gpi = GpiRuntime::start(&handle, store(), Arc::new(gpi_box.clone()));

    let device_slot: Arc<Mutex<Option<Arc<AmcpDevice>>>> = Arc::default();
    let devices = {
        let slot = Arc::clone(&device_slot);
        let handle = handle.clone();
        DeviceManager::new(store(), move |address: &str, port: i32| {
            let _guard = handle.enter();
            let device = AmcpDevice::spawn(address, port);
            *slot.lock().unwrap() = Some(Arc::clone(&device));
            device as SharedDevice
        })
    };
    let library = {
        let _guard = runtime.enter();
        LibraryManager::new(Services {
            events: Arc::clone(&events),
            devices: devices.clone(),
            database: store(),
        })
    };
    let mut media_changed = events.subscribe_where(|event| matches!(event, Event::MediaChanged(_)));
    library.initialize();
    let library_task = runtime.spawn(library.run());

    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (osc_devices, osc_web_socket, dispatcher_task) = {
        let _guard = runtime.enter();
        devices.initialize();
        let (listeners, dispatcher) = OscListeners::new(Arc::clone(&registry));
        let osc_devices = OscDeviceManager::new(store(), listeners.clone());
        let osc_web_socket: OscWebSocketManager<WebSocketListener> =
            OscWebSocketManager::new(store(), move || listeners.web_socket_listener());
        osc_devices.initialize();
        osc_web_socket.initialize();
        (osc_devices, osc_web_socket, runtime.spawn(dispatcher.run()))
    };

    let device = device_slot
        .lock()
        .unwrap()
        .clone()
        .ok_or("the device manager made no server")?;
    let connected_by = Instant::now() + Duration::from_secs(15);
    while !device.is_connected() {
        if Instant::now() > connected_by {
            return Err("the client did not connect to the fake server".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let counters = Arc::new(Counters::default());
    let stop = Arc::new(AtomicBool::new(false));

    // Every command the client writes.
    let written_task = {
        let mut written = device.subscribe_written();
        let counters = Arc::clone(&counters);
        runtime.spawn(async move {
            while written.recv().await.is_some() {
                counters.amcp_commands.fetch_add(1, Ordering::Relaxed);
            }
        })
    };

    // The latency probe: one PING at a time, timed to its answer.
    let probe_task = {
        let device = Arc::clone(&device);
        let counters = Arc::clone(&counters);
        let every = config.probe_every;
        runtime.spawn(async move {
            let mut replies = CasparDevice::subscribe(device.as_ref());
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            for n in 1u64..=u64::MAX {
                ticker.tick().await;
                let expected = format!("202 PING soak-{n} OK");
                // Replies to commands written before this one.
                replies.drain();
                let sent = Instant::now();
                counters.probes_sent.fetch_add(1, Ordering::Relaxed);
                device.connection().write(format!("PING soak-{n}"));
                let answered = tokio::time::timeout(Duration::from_secs(5), async {
                    while let Some(event) = replies.recv().await {
                        if matches!(&event, DeviceEvent::ResponseChanged(line) if *line == expected)
                        {
                            return true;
                        }
                    }
                    false
                })
                .await;
                if answered == Ok(true) {
                    let ms = sent.elapsed().as_secs_f64() * 1000.0;
                    counters.probes_answered.fetch_add(1, Ordering::Relaxed);
                    counters.latencies.lock().unwrap().push(ms);
                }
            }
        })
    };

    // The frame loop.
    let (rundown, groups, gpi_item) = soak_rundown()?;
    let mut env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let gpi_handle = gpi.handle();
    env.gpi_connected = Arc::new(move || gpi_handle.is_connected());
    let host = CoreHost::new(env.clone(), Arc::clone(&events));
    let mut driver = {
        let _guard = runtime.enter();
        let loop_starts = groups
            .iter()
            .filter_map(|&group| {
                let first = *rundown.tree().children(Some(group)).first()?;
                Some(format!("\"{}\"", rundown.tree().item(first).name))
            })
            .collect();
        Driver::new(
            rundown,
            env,
            host,
            &registry,
            Arc::clone(&counters),
            loop_starts,
        )
    };
    // The GPI still is the current row: a pulse fires it.
    driver
        .on_air
        .edit(|rundown| rundown.set_current(Some(gpi_item)));
    for group in groups {
        driver.on_air.execute(
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(group),
            false,
        );
    }
    let driver_thread = {
        let events = Arc::clone(&events);
        let stop = Arc::clone(&stop);
        let gpi_box = gpi_box.clone();
        let (gpi_every, refresh_every) = (config.gpi_every, config.refresh_every);
        let counters = Arc::clone(&counters);
        // Always on here, whatever the build; CASPARCG_FRAME_WATCHDOG_FILE
        // and _MS work as for the window.
        // (CASPARCG_FRAME_WATCHDOG is not read: it cannot turn it off).
        let watchdog_options = Options::from_vars(
            |name| (name != caspar_log::watchdog::ENABLE_VAR).then(|| std::env::var(name).ok())?,
            true,
        )
        .unwrap_or_default();
        let verbose = config.verbose;
        std::thread::Builder::new()
            .name("soak-rundown".into())
            .spawn(move || {
                let mut watchdog = FrameWatchdog::new("soak", watchdog_options);
                let frame = Duration::from_micros(16_667);
                let (mut next_gpi, mut next_refresh) =
                    (Instant::now() + gpi_every, Instant::now() + refresh_every);
                let mut gpi_port = 0u8;
                while !stop.load(Ordering::Relaxed) {
                    watchdog.begin_frame();
                    let now = Instant::now();
                    if now >= next_gpi {
                        // Inputs 1 (Play) and 0 (Stop) by turns.
                        gpi_port = 1 - gpi_port;
                        gpi_box.toggle(gpi_port);
                        next_gpi = now + gpi_every;
                    }
                    if now >= next_refresh {
                        events.fire(RefreshLibraryEvent::new(0));
                        next_refresh = now + refresh_every;
                    }
                    watchdog.section("inputs");
                    driver.frame(&mut gpi, &mut media_changed, &mut watchdog);
                    if let Some(long) = watchdog.end_frame() {
                        if verbose {
                            eprintln!("{long}");
                        }
                    }
                    let totals = watchdog.totals();
                    counters.frames.store(totals.frames, Ordering::Relaxed);
                    counters
                        .long_frames
                        .store(totals.long_frames, Ordering::Relaxed);
                    let us = u64::try_from(totals.last.as_micros()).unwrap_or(u64::MAX);
                    counters.worst_frame_us.fetch_max(us, Ordering::Relaxed);
                    std::thread::sleep(frame);
                }
                // The rundown's timers stop with it, on the runtime it
                // was started on.
                drop(driver);
            })
            .map_err(|e| e.to_string())?
    };

    // The sampler.
    let mut csv = match &config.csv {
        Some(path) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
            writeln!(file, "{}", Sample::CSV_HEADER).map_err(|e| e.to_string())?;
            Some(file)
        }
        None => None,
    };
    let started = Instant::now();
    let mut samples = Vec::new();
    let mut next = started;
    loop {
        next += config.sample_every;
        let finished = next >= started + config.duration;
        let wait_until = if finished {
            started + config.duration
        } else {
            next
        };
        if let Some(wait) = wait_until.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let latencies = std::mem::take(&mut *counters.latencies.lock().unwrap());
        let sample = Sample {
            elapsed_s: started.elapsed().as_secs_f64(),
            process: read_process(),
            latency_ms: percentiles(&latencies),
            probes_sent: counters.probes_sent.load(Ordering::Relaxed),
            probes_answered: counters.probes_answered.load(Ordering::Relaxed),
            loops: counters.loops.load(Ordering::Relaxed),
            osc_messages: counters.osc_messages.load(Ordering::Relaxed),
            gpi_pulses: counters.gpi_pulses.load(Ordering::Relaxed),
            library_refreshes: counters.library_refreshes.load(Ordering::Relaxed),
            amcp_commands: counters.amcp_commands.load(Ordering::Relaxed),
            frames: counters.frames.load(Ordering::Relaxed),
            long_frames: counters.long_frames.load(Ordering::Relaxed),
            worst_frame_ms: counters.worst_frame_us.swap(0, Ordering::Relaxed) as f64 / 1000.0,
            log_bytes: log_folder.and_then(folder_bytes),
        };
        if let Some(file) = csv.as_mut() {
            let _ = writeln!(file, "{}", sample.csv_row());
            let _ = file.flush();
        }
        if config.verbose {
            print_sample(&sample);
        }
        samples.push(sample);
        if finished {
            break;
        }
    }

    // Main.cpp's way out.
    stop.store(true, Ordering::Relaxed);
    let _ = driver_thread.join();
    events.uninitialize();
    {
        let _guard = runtime.enter();
        osc_web_socket.uninitialize();
        osc_devices.uninitialize();
        dispatcher_task.abort();
        devices.uninitialize();
        probe_task.abort();
        written_task.abort();
        library_task.abort();
    }
    runtime.shutdown_timeout(Duration::from_secs(1));
    drop(server);
    drop(database);
    let _ = std::fs::remove_dir_all(&folder);

    let verdict = judge(&samples, &config.limits);
    if let Some(path) = &config.summary {
        let _ = std::fs::write(path, summary_markdown(config, &samples, &verdict));
    }
    Ok(Report { samples, verdict })
}

fn print_sample(s: &Sample) {
    let opt = |v: Option<u64>| v.map_or_else(|| "-".to_string(), |v| v.to_string());
    let latency = s.latency_ms.map_or_else(
        || "-".to_string(),
        |(a, b, c)| format!("{a:.2}/{b:.2}/{c:.2}"),
    );
    println!(
        "{:>8.0}s rss {:>7} KiB  threads {:>3}  handles {:>4}  ping p50/p99/max {latency} ms  probes {}/{}  loops {}  osc {}  gpi {}  refreshes {}  amcp {}  long frames {}/{}  log {} B",
        s.elapsed_s,
        opt(s.process.rss_kib),
        opt(s.process.threads),
        opt(s.process.handles),
        s.probes_answered,
        s.probes_sent,
        s.loops,
        s.osc_messages,
        s.gpi_pulses,
        s.library_refreshes,
        s.amcp_commands,
        s.long_frames,
        s.frames,
        opt(s.log_bytes),
    );
}

/// The verdict with the run's settings above it.
pub fn summary_markdown(config: &Config, samples: &[Sample], verdict: &Verdict) -> String {
    let ran = samples.last().map_or(0.0, |s| s.elapsed_s);
    format!(
        "## Soak test: {}\n\nRan {:.0} s (warm-up {:.0} s), {} samples every {} s.\n\n{}",
        if verdict.passed() { "passed" } else { "FAILED" },
        ran,
        config.limits.warmup_s,
        samples.len(),
        config.sample_every.as_secs_f64(),
        verdict.markdown()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rundown_opens_into_real_commands() {
        let (rundown, groups, gpi) = soak_rundown().unwrap();
        assert_eq!(groups.len(), 2);
        for group in groups {
            assert!(rundown.tree().command(group).auto_play());
            assert!(rundown.tree().command(group).group_loop());
        }
        assert!(rundown.tree().command(gpi).allow_gpi());
        assert_eq!(movies(&rundown).len(), 6);
        // Every clip it plays is one the fake server knows.
        for id in rundown.tree().all() {
            let item = rundown.tree().item(id);
            match item.kind() {
                ItemKind::Movie => assert!(
                    crate::fake_server::CLIPS
                        .iter()
                        .any(|(n, _)| *n == item.name),
                    "{}",
                    item.name
                ),
                ItemKind::Still => {
                    assert!(crate::fake_server::STILLS.contains(&item.name.as_str()))
                }
                _ => {}
            }
        }
    }

    #[test]
    fn osc_values_become_movie_messages() {
        use OscValue::*;
        assert_eq!(
            movie_message(0, &[Float(1.5), Float(4.0)]),
            Some(MovieOscMessage::Time {
                time: 1.5,
                total: 4.0
            })
        );
        assert_eq!(
            movie_message(2, &[Int(50), Int(2)]),
            Some(MovieOscMessage::FramesPerSecond(25.0))
        );
        assert_eq!(
            movie_message(3, &[String("SOAK/LOOP".into())]),
            Some(MovieOscMessage::Name("SOAK/LOOP".into()))
        );
        assert_eq!(movie_message(1, &[Float(0.0)]), None);
    }
}
