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
//! The rundown thread stands in for the window's frame loop: it drains the
//! OSC its items subscribed to, the GPI box's pulses and the library's
//! events, tells the rundown what happened, and turns what the rundown asks
//! for ([`Effect::Execute`]) into AMCP. That last step is a small stand-in
//! for the item widgets: `PLAY` for a movie played directly or a still,
//! `LOADBG ... AUTO` for a movie that follows one still running, and a timer
//! for a still's duration. A movie reports when OSC shows it running, and
//! again near its end when the rundown asked for that.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::deps::{CasparDevice, DeviceEvent, SharedDevice, Store};
use caspar_core::events::{Event, RefreshLibraryEvent};
use caspar_core::library_manager::Services;
use caspar_core::osc::{OscListeners, WebSocketListener};
use caspar_core::{
    AmcpDevice, DeviceManager, EventManager, GpiRuntime, GpiUpdate, LibraryManager,
    OscDeviceManager, OscWebSocketManager,
};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_osc::{OscSubscription, OscSubscriptionRegistry, OscValue};
use caspar_rundown::basic::{make, BasicCommand};
use caspar_rundown::item::ItemKind;
use caspar_rundown::{ActionSource, Effect, Host, ItemData, ItemId, PlayoutType, Rundown};

use crate::gpi_box::GpiBox;
use crate::metrics::{percentiles, read_process};
use crate::verdict::{judge, Limits, Sample, Verdict};

/// How a run is set up.
#[derive(Debug, Clone)]
pub struct Config {
    pub duration: Duration,
    pub sample_every: Duration,
    pub probe_every: Duration,
    pub gpi_every: Duration,
    pub refresh_every: Duration,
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
    pub samples: Vec<Sample>,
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
        let mut child = Command::new(program)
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

/// The rundown: two groups on AutoPlay and Loop, one with a collapsed group
/// inside played as a batch, and a still the GPI box fires.
pub fn soak_rundown() -> (Rundown<BasicCommand>, Vec<ItemId>, ItemId) {
    let on = |mut item: caspar_rundown::Item<BasicCommand>, channel: i32, layer: i32| {
        item.command.channel = channel;
        item.command.videolayer = layer;
        ItemData::leaf(item)
    };
    let looping = |label: &str| {
        let mut group = make::group(label);
        group.command.auto_play = true;
        group.command.group_loop = true;
        group
    };
    let named = |mut item: caspar_rundown::Item<BasicCommand>, name: &str| {
        item.name = name.to_string();
        item
    };

    let show = ItemData::group(
        looping("Show"),
        true,
        vec![
            on(named(make::auto_movie("Opener"), "SOAK/OPENER"), 1, 10),
            on(named(make::auto_movie("Package"), "SOAK/PACKAGE"), 1, 10),
            on(named(make::still("Slate", 700, true), "SOAK/SLATE"), 1, 10),
            on(named(make::auto_movie("Closer"), "SOAK/CLOSER"), 1, 10),
        ],
    );
    let graphics = ItemData::group(
        make::group("Graphics"),
        false,
        vec![
            on(named(make::still("Lower", 400, true), "SOAK/LOWER"), 2, 21),
            on(named(make::still("Bug", 400, true), "SOAK/BUG"), 2, 22),
        ],
    );
    let filler = ItemData::group(
        looping("Filler"),
        true,
        vec![
            on(named(make::auto_movie("Loop"), "SOAK/LOOP"), 2, 20),
            graphics,
            on(named(make::auto_movie("Sting"), "SOAK/STING"), 2, 20),
            on(named(make::auto_movie("Bumper"), "SOAK/BUMPER"), 2, 20),
        ],
    );
    let mut gpi = named(make::still("GPI still", 0, false), "SOAK/GPI");
    gpi.command.allow_gpi = true;
    let gpi = on(gpi, 1, 30);

    let mut rundown = Rundown::new(caspar_rundown::TriggerBanks::new());
    for (at, row) in [show, filler, gpi].iter().enumerate() {
        rundown.tree_mut().insert_data(None, at, row, 2);
    }
    let top = rundown.tree().top_level().to_vec();
    (rundown, vec![top[0], top[1]], top[2])
}

/// [`Host`] over the running managers, as `caspar_ui::rundown_host` is.
struct SoakHost {
    devices: DeviceManager,
    events: Arc<EventManager>,
}

impl Host for SoakHost {
    fn preview_channel(&self, device: &str) -> i32 {
        self.devices
            .device_model_by_name(device)
            .map_or(0, |model| model.preview_channel)
    }
    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        self.devices.is_channel_locked(device, channel)
    }
    fn in_library(&self, _device: &str, _name: &str) -> bool {
        true
    }
    fn is_caspar_device(&self, device: &str) -> bool {
        self.devices.device_model_by_name(device).is_some()
    }
    fn show_last_action(&self) -> bool {
        false
    }
    fn active_indicator_per_channel(&self) -> bool {
        true
    }
    fn autostep_mode(&self) -> bool {
        self.events.autostep_mode()
    }
    fn time_of_day_ms(&self) -> u32 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        (now.as_millis() % 86_400_000) as u32
    }
}

/// What OSC said about one layer.
enum OscNote {
    Name {
        layer: (i32, i32),
        name: String,
    },
    Time {
        layer: (i32, i32),
        elapsed: f32,
        total: f32,
    },
}

#[derive(Default, Clone)]
struct LayerSeen {
    name: String,
    elapsed: f32,
    total: f32,
}

impl LayerSeen {
    fn running(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name) && self.total > 0.0 && self.elapsed < self.total
    }
}

/// A movie the rundown is waiting to hear from, with the subscriptions its
/// widget would hold.
struct Tracked {
    layer: (i32, i32),
    name: String,
    started: bool,
    want_end: bool,
    _subscriptions: [OscSubscription; 2],
}

/// The window's frame loop, without the window.
struct Driver {
    rundown: Rundown<BasicCommand>,
    host: SoakHost,
    device: Arc<AmcpDevice>,
    registry: Arc<OscSubscriptionRegistry>,
    counters: Arc<Counters>,
    notes_tx: mpsc::Sender<OscNote>,
    notes: mpsc::Receiver<OscNote>,
    seen: BTreeMap<(i32, i32), LayerSeen>,
    tracked: BTreeMap<ItemId, Tracked>,
    stills_due: Vec<(Instant, ItemId)>,
    /// The first playable row of each looping group: playing it is a loop.
    loop_starts: Vec<ItemId>,
}

/// The paths a movie widget subscribes to for its layer, as
/// `Osc::VIDEOLAYER_NAME_FILTER` and `VIDEOLAYER_TIME_FILTER` give them.
fn layer_path(address: &str, (channel, layer): (i32, i32), what: &str) -> String {
    format!("{address}/channel/{channel}/stage/layer/{layer}/foreground/file/{what}")
}

impl Driver {
    fn item_layer(&self, id: ItemId) -> (i32, i32) {
        use caspar_rundown::RundownCommand;
        let command = self.rundown.tree().command(id);
        (command.channel(), command.videolayer())
    }

    fn track(&mut self, id: ItemId, layer: (i32, i32), name: &str) {
        let counters = Arc::clone(&self.counters);
        let tx = self.notes_tx.clone();
        let names = OscSubscription::new(
            &self.registry,
            &layer_path("127.0.0.1", layer, "name"),
            move |_, arguments| {
                counters.osc_messages.fetch_add(1, Ordering::Relaxed);
                if let Some(OscValue::String(name)) = arguments.first() {
                    let _ = tx.send(OscNote::Name {
                        layer,
                        name: name.clone(),
                    });
                }
            },
        );
        let counters = Arc::clone(&self.counters);
        let tx = self.notes_tx.clone();
        let times = OscSubscription::new(
            &self.registry,
            &layer_path("127.0.0.1", layer, "time"),
            move |_, arguments| {
                counters.osc_messages.fetch_add(1, Ordering::Relaxed);
                if let [OscValue::Float(elapsed), OscValue::Float(total), ..] = arguments {
                    let _ = tx.send(OscNote::Time {
                        layer,
                        elapsed: *elapsed,
                        total: *total,
                    });
                }
            },
        );
        self.tracked.insert(
            id,
            Tracked {
                layer,
                name: name.to_string(),
                started: false,
                want_end: false,
                _subscriptions: [names, times],
            },
        );
    }

    fn write(&self, command: String) {
        self.device.connection().write(command);
    }

    /// Carry out what the rundown asked for.
    fn apply_effects(&mut self) {
        loop {
            let effects = self.rundown.take_effects();
            if effects.is_empty() {
                return;
            }
            for effect in effects {
                match effect {
                    Effect::Execute { item, playout } => self.execute(item, playout),
                    Effect::RequestEndOfClip { item } => {
                        if let Some(tracked) = self.tracked.get_mut(&item) {
                            tracked.want_end = true;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn execute(&mut self, id: ItemId, playout: PlayoutType) {
        if !self.rundown.tree().contains(id) || self.rundown.tree().is_group(id) {
            return;
        }
        if self.loop_starts.contains(&id) {
            self.counters.loops.fetch_add(1, Ordering::Relaxed);
        }
        let item = self.rundown.tree().item(id).clone();
        let layer = self.item_layer(id);
        let target = format!("{}-{}", layer.0, layer.1);
        match (item.kind(), playout) {
            (ItemKind::Movie, PlayoutType::Play | PlayoutType::Next) => {
                // Loaded behind a movie still running on the layer, it takes
                // over when that one ends; otherwise it plays now.
                let behind = playout == PlayoutType::Play
                    && self.tracked.values().any(|t| {
                        t.layer == layer
                            && t.started
                            && self.seen.get(&layer).is_some_and(|s| s.running(&t.name))
                    });
                if behind {
                    self.write(format!("LOADBG {target} \"{}\" AUTO", item.name));
                } else {
                    self.write(format!("PLAY {target} \"{}\"", item.name));
                    self.seen.insert(layer, LayerSeen::default());
                }
                self.track(id, layer, &item.name);
            }
            (ItemKind::Still, PlayoutType::Play | PlayoutType::Next) => {
                self.write(format!("PLAY {target} \"{}\"", item.name));
                self.seen.insert(layer, LayerSeen::default());
                let duration = self.rundown.tree().command(id).duration;
                if duration > 0 {
                    self.stills_due
                        .push((Instant::now() + Duration::from_millis(duration as u64), id));
                }
            }
            (_, PlayoutType::Stop) => self.write(format!("STOP {target}")),
            (_, PlayoutType::Clear | PlayoutType::ClearVideoLayer) => {
                self.write(format!("CLEAR {target}"))
            }
            _ => {}
        }
    }

    /// One frame.
    fn frame(
        &mut self,
        gpi: &mut GpiRuntime,
        media_changed: &mut caspar_core::Subscription<Event>,
    ) {
        // OSC the items subscribed to.
        let mut touched = Vec::new();
        while let Ok(note) = self.notes.try_recv() {
            match note {
                OscNote::Name { layer, name } => {
                    let seen = self.seen.entry(layer).or_default();
                    if !seen.name.eq_ignore_ascii_case(&name) {
                        *seen = LayerSeen {
                            name,
                            ..LayerSeen::default()
                        };
                    }
                    touched.push(layer);
                }
                OscNote::Time {
                    layer,
                    elapsed,
                    total,
                } => {
                    let seen = self.seen.entry(layer).or_default();
                    seen.elapsed = elapsed;
                    seen.total = total;
                    touched.push(layer);
                }
            }
        }
        touched.sort();
        touched.dedup();
        let end_margin = 2.0 / crate::fake_server::FPS;
        let mut reports = Vec::new();
        let mut gone = Vec::new();
        for (&id, tracked) in self.tracked.iter_mut() {
            if !touched.contains(&tracked.layer) {
                continue;
            }
            let seen = &self.seen[&tracked.layer];
            let on_air = seen.name.eq_ignore_ascii_case(&tracked.name);
            if !tracked.started {
                if on_air {
                    tracked.started = true;
                    reports.push(id);
                }
            } else if !on_air {
                gone.push(id);
            } else if tracked.want_end
                && seen.total > 0.0
                && seen.elapsed >= seen.total - end_margin
            {
                tracked.want_end = false;
                reports.push(id);
            }
        }
        for id in gone {
            self.tracked.remove(&id);
        }
        for id in reports {
            self.rundown.auto_play_item(&self.host, id);
            self.apply_effects();
        }

        // Stills whose time is up.
        let now = Instant::now();
        let due: Vec<ItemId> = self
            .stills_due
            .iter()
            .filter(|(at, _)| *at <= now)
            .map(|&(_, id)| id)
            .collect();
        self.stills_due.retain(|(at, _)| *at > now);
        for id in due {
            self.rundown.auto_play_item(&self.host, id);
            self.apply_effects();
        }

        // The GPI box.
        for update in gpi.pump() {
            if let GpiUpdate::Pulse { playout, .. } = update {
                self.counters.gpi_pulses.fetch_add(1, Ordering::Relaxed);
                let current = self.rundown.current();
                self.rundown.execute_command(
                    &self.host,
                    playout,
                    ActionSource::GpiPulse,
                    current,
                    false,
                );
                self.apply_effects();
            }
        }

        // The library.
        let refreshed = media_changed.drain().len() as u64;
        self.counters
            .library_refreshes
            .fetch_add(refreshed, Ordering::Relaxed);
    }
}

/// Start everything, run for `config.duration`, stop everything, judge.
pub fn run(config: &Config) -> Result<Report, String> {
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
    let driver_thread = {
        let devices = devices.clone();
        let events = Arc::clone(&events);
        let device = Arc::clone(&device);
        let registry = Arc::clone(&registry);
        let counters = Arc::clone(&counters);
        let stop = Arc::clone(&stop);
        let gpi_box = gpi_box.clone();
        let (gpi_every, refresh_every) = (config.gpi_every, config.refresh_every);
        std::thread::Builder::new()
            .name("soak-rundown".into())
            .spawn(move || {
                let (rundown, groups, gpi_item) = soak_rundown();
                let (notes_tx, notes) = mpsc::channel();
                let loop_starts = groups
                    .iter()
                    .filter_map(|&g| rundown.tree().children(Some(g)).first().copied())
                    .collect();
                let mut driver = Driver {
                    rundown,
                    host: SoakHost {
                        devices,
                        events: Arc::clone(&events),
                    },
                    device,
                    registry,
                    counters,
                    notes_tx,
                    notes,
                    seen: BTreeMap::new(),
                    tracked: BTreeMap::new(),
                    stills_due: Vec::new(),
                    loop_starts,
                };
                // The GPI still is the current row: a pulse fires it.
                driver.rundown.set_current(Some(gpi_item));
                for group in groups {
                    driver.rundown.execute_command(
                        &driver.host,
                        PlayoutType::Play,
                        ActionSource::KeyPress,
                        Some(group),
                        false,
                    );
                    driver.apply_effects();
                }
                let frame = Duration::from_micros(16_667);
                let (mut next_gpi, mut next_refresh) =
                    (Instant::now() + gpi_every, Instant::now() + refresh_every);
                let mut gpi_port = 0u8;
                while !stop.load(Ordering::Relaxed) {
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
                    driver.frame(&mut gpi, &mut media_changed);
                    std::thread::sleep(frame);
                }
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
        "{:>8.0}s rss {:>7} KiB  threads {:>3}  handles {:>4}  ping p50/p99/max {latency} ms  probes {}/{}  loops {}  osc {}  gpi {}  refreshes {}  amcp {}",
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
    fn the_rundown_has_two_looping_groups_and_a_gpi_still() {
        let (rundown, groups, gpi) = soak_rundown();
        assert_eq!(groups.len(), 2);
        for group in groups {
            assert!(rundown.tree().command(group).auto_play);
            assert!(rundown.tree().command(group).group_loop);
        }
        assert!(rundown.tree().command(gpi).allow_gpi);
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
}
