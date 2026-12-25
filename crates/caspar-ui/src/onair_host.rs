//! Rundown items on air from the window: the playout layer
//! (`caspar-onair`) joined to the rundown the shell has open, the servers of
//! the running core, the GPI box and the OSC registry.
//!
//! In the C++ client all of this runs on the GUI thread: a key press, a menu
//! entry, a GPI pulse or an OSC message reaches `RundownTreeWidget`, which
//! calls the item widgets, which write to their devices and start
//! `QTimer`s that call back on the same thread. [`OnAirHost`] does the same
//! from the window's frame. It keeps a [`Playout`] (the items' timers and
//! auto-loops) beside the rundown, which stays where the rundown panel keeps
//! it; every call takes the rundown it plays. The window calls
//! [`OnAirHost::frame`] once a frame with the rundown's effects, asks egui
//! for a repaint when the next timer is due ([`OnAirHost::next_due`]), and
//! does so from `App::logic` too, which eframe still calls while the window
//! is minimized, so the timers keep running then.
//!
//! What it does itself:
//!
//! * `Effect::Execute` and the rest of the rundown's playout effects go to the
//!   items; the AMCP commands they decide are written to the servers by name
//!   (`CasparDevice::writeMessage`), shadows included.
//! * The control items' GPO pulses (GPI Output) go to the GPI box, their OSC
//!   messages are sent (OSC Output), HTTP GET and POST requests are sent
//!   (`caspar_web::HttpRequest`, replies to `HttpResponseLog`), Shell Command
//!   programs run (`caspar_playout::control::shell_command`), "Go to
//!   top/bottom" and the Playout Command item's key press act on the
//!   rundown (the key is passed on as well, for the Duration panel), and
//!   "Stop all auto-loops" is handed to the window, which stops them in
//!   every tab and the Shotbox ([`OnAirHost::take_stop_all`]).
//! * The Shotbox's copies play on an engine of their own
//!   ([`OnAirHost::execute_shot`]); their movies listen to OSC too and
//!   report progress and freezes ([`OnAirHost::take_shot_reports`]).
//! * A movie row listens to its server's OSC for its channel and layer
//!   ([`caspar_onair::osc::filters`]), which is how a movie with AutoPlay
//!   hands over to the next row.
//! * An item's transforms wait for its picture ([`caspar_onair::SharedTakes`])
//!   and go out when the server is about to draw a frame: on the task that
//!   hears its reports, not with the window's next frame.
//!
//! Everything else comes back as [`Event`]s for the panels.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_core::{ClientCore, GpiHandle};
use caspar_onair::{
    CoreEnv, CoreHost, Env, Event, MovieOscMessage, Output, Playout, PlayoutSource, ReportLink,
};
use caspar_osc::{
    OscSender, OscSubscription, OscSubscriptionRegistry, OscValue, ReportSubscription,
};
use caspar_playout::control::shell_command::{self, ShellProcess};
use caspar_playout::control::ControlEffect;
use caspar_rundown::{ActionSource, Effect, Host, ItemId, PlayoutType, PlayoutTypeExt, Rundown};

use crate::services::Services;

/// The servers as an item sees them, and the way to write to one.
pub trait Servers: Env {
    /// `CasparDevice::writeMessage` on the server of that name.
    fn send(&self, device: &str, command: &str);

    /// The same from any thread and for as long as it is kept; `None` when
    /// these servers cannot do that.
    fn sender(&self) -> Option<caspar_onair::takes::Sender> {
        None
    }

    /// `DeviceManager::getDeviceByName(name)->getAddress()`, `None` when
    /// there is no server by that name.
    fn address_of(&self, _name: &str) -> Option<String> {
        None
    }

    /// `CasparDevice::resolveIpAddress()` on the server of that name: the
    /// address its OSC comes from. `None` when there is no such server, or
    /// while its name is still being looked up: this is asked on the
    /// window's thread every pass, so it must never wait for DNS.
    fn osc_address_of(&self, name: &str) -> Option<String> {
        self.address_of(name)
            .map(|address| caspar_repository::resolve::resolve_ip_address(&address))
    }
}

impl Servers for CoreEnv {
    fn send(&self, device: &str, command: &str) {
        CoreEnv::send(self, device, command);
    }

    fn sender(&self) -> Option<caspar_onair::takes::Sender> {
        let env = self.clone();
        Some(Arc::new(move |device, command| {
            CoreEnv::send(&env, device, command);
        }))
    }

    fn address_of(&self, name: &str) -> Option<String> {
        self.devices
            .device_by_name(name)
            .map(|device| device.address())
    }

    /// The device's own cached resolver (`caspar_amcp::resolve`), asked
    /// without waiting.
    fn osc_address_of(&self, name: &str) -> Option<String> {
        self.devices
            .device_by_name(name)
            .and_then(|device| device.try_resolve_ip_address())
    }
}

/// No servers: the window without a database (the example, tests). Items
/// see no server, so nothing is sent.
#[derive(Debug, Clone, Copy, Default)]
pub struct Offline;

impl Env for Offline {
    fn targets(&self, _device: &str) -> caspar_playout::Targets {
        caspar_playout::Targets {
            primary: None,
            shadows: Vec::new(),
        }
    }

    fn channel_fps(&self, _device: &str) -> Option<Vec<f64>> {
        None
    }

    fn settings(&self) -> caspar_onair::Settings {
        caspar_onair::Settings::default()
    }
}

impl Servers for Offline {
    fn send(&self, _device: &str, _command: &str) {}
}

impl Host for Offline {
    fn preview_channel(&self, _device: &str) -> i32 {
        0
    }

    fn is_channel_locked(&self, _device: &str, _channel: i32) -> bool {
        false
    }

    fn in_library(&self, _device: &str, _name: &str) -> bool {
        true
    }

    fn is_caspar_device(&self, _device: &str) -> bool {
        false
    }

    fn show_last_action(&self) -> bool {
        false
    }

    fn active_indicator_per_channel(&self) -> bool {
        true
    }

    fn autostep_mode(&self) -> bool {
        false
    }

    fn time_of_day_ms(&self) -> u32 {
        0
    }
}

/// What the playout layer talks to on one call: the servers, the client,
/// the GPI box.
pub struct Outside {
    /// The servers the items play on.
    pub servers: Box<dyn Servers>,
    /// The client side: rundowns, status and preview.
    pub host: Box<dyn Host>,
    /// `GpiManager::getGpiDevice()->trigger(port)`; `None` without a GPI
    /// box, and the pulse goes nowhere.
    pub gpo: Option<Arc<dyn Fn(i32) + Send + Sync>>,
    /// `shouldPreviewRedirect()`: the PVW toggle is on or the preview
    /// modifier is held. A Playout Command item's key press is executed
    /// with it, as the rundown's own key handler does.
    pub preview_redirect: bool,
    /// The runtime HTTP GET and POST items send on (the core's); without
    /// one they send nothing.
    pub runtime: Option<tokio::runtime::Handle>,
}

impl Outside {
    /// No servers, no client, no GPI box.
    pub fn offline() -> Self {
        Outside {
            servers: Box::new(Offline),
            host: Box::new(Offline),
            gpo: None,
            preview_redirect: false,
            runtime: None,
        }
    }

    /// The running core: its device manager and database for the servers
    /// and settings, its event manager for autostep, and the GPI box.
    pub fn core(core: &ClientCore, gpi: Option<GpiHandle>) -> Self {
        let mut env = CoreEnv::new(core.database.clone(), core.devices.clone());
        if let Some(handle) = gpi.clone() {
            env.gpi_connected = Arc::new(move || handle.is_connected());
        }
        Outside {
            servers: Box::new(env.clone()),
            host: Box::new(CoreHost::new(env, core.events.clone())),
            gpo: gpi.map(|handle| -> Arc<dyn Fn(i32) + Send + Sync> {
                Arc::new(move |port| handle.trigger(port))
            }),
            preview_redirect: false,
            runtime: core.handle(),
        }
    }

    /// [`core`](Self::core) when the window runs with a database, else
    /// [`offline`](Self::offline).
    pub fn of(services: Option<&Services>) -> Self {
        match services {
            Some(services) => Self::core(&services.core, services.gpi_handle()),
            None => Self::offline(),
        }
    }
}

/// Whose program or HTTP connection: a rundown row's, or a Shotbox copy's
/// (keyed as the Shotbox engine keys it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Row(ItemId),
    Shot(u64),
}

/// What a Shotbox copy's movie reported that the window shows: its hidden
/// widget's `PlaybackProgressEvent` (the Activity panel) and `setFrozen`
/// (`FrozenOutputs` and the status line).
#[derive(Debug, Clone, PartialEq)]
pub enum ShotReport {
    /// `firePlaybackProgressEvent` from `updateOscWidget`.
    Progress {
        /// `command.getChannel()`.
        channel: i32,
        /// `command.getVideolayer()`.
        videolayer: i32,
        /// The label, or the name when it has none.
        shown: String,
        /// What the server said.
        update: caspar_onair::osc::MovieOscUpdate,
    },
    /// An audio copy's `fireProgressEvent`: its `PlaybackProgressEvent`.
    AudioProgress {
        /// `command.getChannel()`.
        channel: i32,
        /// `command.getVideolayer()`.
        videolayer: i32,
        /// The label, or the name when it has none.
        shown: String,
        /// What the server said.
        update: caspar_onair::osc::MovieOscUpdate,
    },
    /// A File Recorder copy's `updateOscWidget`: its
    /// `PlaybackProgressEvent` (layer 0).
    RecorderProgress {
        /// `command.getChannel()`.
        channel: i32,
        /// The label, or the file name when it has none.
        shown: String,
        /// What the server said.
        update: caspar_onair::RecorderOscUpdate,
    },
    /// The hidden widget's `AutoLoopController` tick
    /// (`AutoLoopCountdownEvent`), for the Activity panel.
    AutoLoopCountdown(caspar_rundown::autoloop::AutoLoopCountdown),
    /// `setFrozen(on)`.
    Frozen {
        /// The copy's key, unique among the Shotbox's copies.
        key: u64,
        /// The label, or the name when it has none.
        shown: String,
        /// `model.getDeviceName()`.
        device: String,
        /// `command.getChannel()`.
        channel: i32,
        /// Frozen, or moving again.
        on: bool,
    },
}

/// What the window shows of a Shotbox copy: its label and where it plays.
#[derive(Debug, Clone)]
struct ShotInfo {
    shown: String,
    /// `command.getChannel()`, the preview override included.
    channel: i32,
    videolayer: i32,
}

/// A Shotbox movie's, audio's or recorder's OSC subscription: its server,
/// base channel and layer, and what it listens for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShotMovie {
    key: u64,
    device: String,
    channel: i32,
    videolayer: i32,
    listens: Listens,
}

/// Which addresses a row listens on, by its type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Listens {
    /// `RundownMovieWidget`: time, clip, frame rate, name and loop.
    Movie,
    /// `RundownAudioWidget`: the movie's five and paused.
    Audio,
    /// `RundownFileRecorderWidget`: frame, frame rate and path of the
    /// consumer writing this file.
    Recorder { output: String },
}

impl Listens {
    /// What `item` listens for, if anything.
    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "item types, not events: only movie, audio and recorder rows listen"
    )]
    fn of(item: &caspar_onair::PlayItem) -> Option<Listens> {
        match item {
            caspar_onair::PlayItem::Movie(_) => Some(Listens::Movie),
            caspar_onair::PlayItem::Audio(_) => Some(Listens::Audio),
            caspar_onair::PlayItem::FileRecorder(recorder) => Some(Listens::Recorder {
                output: recorder.command.output.clone(),
            }),
            _ => None,
        }
    }
}

/// One rundown's items on air.
pub struct OnAirHost {
    playout: Playout,
    /// What keeps embedded transforms inside their items, shared by every
    /// host of the window ([`sibling`](OnAirHost::sibling)).
    takes: caspar_onair::SharedTakes,
    /// Hands the servers' reports to `takes`; as shared as they are.
    reports: Arc<ReportSubscription>,
    /// When the clock started; `None` once [`stop_clock`](OnAirHost::stop_clock)
    /// stopped it.
    started: Option<Instant>,
    /// Added to the clock by [`advance`](OnAirHost::advance).
    offset_ms: u64,
    movies: MovieOsc,
    /// See [`OnAirHost::set_rows_generation`].
    rows_generation: Option<u64>,
    /// The Shotbox's items: not rundown rows, so on an engine of their own,
    /// keyed by server, channel, layer and name.
    shots: caspar_onair::Engine<u64>,
    shot_keys: BTreeMap<(String, String, i32, i32, String), u64>,
    /// What the Shotbox's items asked of the rundowns (a Playout Command's
    /// key, Go to top/bottom, Stop all auto-loops): in the original these
    /// are `EventManager` signals every rundown hears. The window takes
    /// them with [`take_shot_requests`](OnAirHost::take_shot_requests).
    shot_requests: Vec<ControlEffect>,
    /// The Shotbox's copies as the window shows them, by key.
    shot_info: BTreeMap<u64, ShotInfo>,
    /// The Shotbox's movies, which listen to their servers' OSC from the
    /// moment they are in the Shotbox, as the hidden widgets do.
    shot_movies: Vec<ShotMovie>,
    /// What the Shotbox's movies reported, for
    /// [`take_shot_reports`](OnAirHost::take_shot_reports).
    shot_reports: Vec<ShotReport>,
    /// Shotbox movies no longer in the Shotbox, for
    /// [`take_gone_shots`](OnAirHost::take_gone_shots).
    shots_gone: Vec<u64>,
    /// A Stop Auto-Loops row of this rundown fired
    /// `EventManager::stopAllAutoLoops`, which every rundown and the
    /// Shotbox hear: see [`take_stop_all`](OnAirHost::take_stop_all).
    stop_all: bool,
    /// When the movie subscriptions were last brought up to date.
    movies_synced: Option<Instant>,
    /// Each HTTP item's `HttpRequest`: made on first use and kept, so its
    /// connections are reused, as the widget's member is.
    http: BTreeMap<Owner, caspar_web::HttpRequest>,
    /// Each Shell Command item's program still running (`this->process`),
    /// with its command line.
    shells: BTreeMap<Owner, (String, ShellProcess)>,
    /// Programs a newer run of their item replaced: still reported when
    /// they end, as their `finished` handlers still run.
    orphans: Vec<(Owner, ShellProcess)>,
    /// What programs that ended reported, found outside a frame by
    /// [`poll_programs`](OnAirHost::poll_programs), for the next frame.
    ended: Vec<Event>,
    /// The rundown the rows belong to: another one (the tab's file was
    /// opened again) has rows of its own, so the old rows' programs go.
    rundown: Option<caspar_rundown::RundownId>,
}

impl Default for OnAirHost {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for OnAirHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnAirHost")
            .field("next_deadline", &self.playout.next_deadline())
            .finish_non_exhaustive()
    }
}

/// How often the movie subscriptions follow the rundown's rows when nothing
/// was played: an edited channel or layer is heard within this time. Every
/// playout action brings them up to date at once.
const MOVIE_RESYNC: Duration = Duration::from_millis(500);

impl OnAirHost {
    /// An on-air host over the client's OSC registry.
    pub fn new() -> Self {
        Self::with_registry(ClientCore::osc_registry().clone())
    }

    /// A host for another rundown of the same window: on the same clock, and
    /// what plays there plays through the same [`caspar_onair::SharedTakes`],
    /// so that an item starts clean whichever rundown the last one was in.
    pub fn sibling(&self) -> Self {
        let mut host = Self::new();
        host.started = self.started;
        host.offset_ms = self.offset_ms;
        host.takes = self.takes.clone();
        host.reports = Arc::clone(&self.reports);
        host.playout.share_takes(&host.takes);
        host.shots.share_takes(&host.takes);
        host
    }

    /// With the movie subscriptions in `registry` instead of the client's.
    pub fn with_registry(registry: Arc<OscSubscriptionRegistry>) -> Self {
        let takes = caspar_onair::SharedTakes::default();
        let mut playout = Playout::new();
        playout.share_takes(&takes);
        let mut shots = caspar_onair::Engine::new();
        shots.share_takes(&takes);
        OnAirHost {
            playout,
            reports: Arc::new(takes.hear_reports(&registry)),
            takes,
            started: Some(Instant::now()),
            offset_ms: 0,
            movies: MovieOsc::new(registry),
            rows_generation: None,
            shots,
            shot_keys: BTreeMap::new(),
            shot_requests: Vec::new(),
            shot_info: BTreeMap::new(),
            shot_movies: Vec::new(),
            shot_reports: Vec::new(),
            shots_gone: Vec::new(),
            stop_all: false,
            movies_synced: None,
            http: BTreeMap::new(),
            shells: BTreeMap::new(),
            orphans: Vec::new(),
            ended: Vec::new(),
            rundown: None,
        }
    }

    /// The playout actions items ran since the last call
    /// ([`Playout::take_executed`]): the live run sheet's on-air feed.
    pub fn take_executed(&mut self) -> Vec<(ItemId, PlayoutType)> {
        self.playout.take_executed()
    }

    /// The milliseconds the timers run on.
    pub fn now_ms(&self) -> u64 {
        let running = self.started.map_or(0, |at| at.elapsed().as_millis() as u64);
        running + self.offset_ms
    }

    /// Stops the clock where it is, so that only
    /// [`advance`](OnAirHost::advance) moves it: for tests, whose results then
    /// do not depend on how fast the machine is.
    pub fn stop_clock(&mut self) {
        self.offset_ms = self.now_ms();
        self.started = None;
    }

    /// Moves this host's clock on by `ms`, as if that much time had passed:
    /// for tests, which then need not wait for an item's Delay.
    pub fn advance(&mut self, ms: u64) {
        self.offset_ms += ms;
    }

    /// The playout engine.
    pub fn playout(&self) -> &Playout {
        &self.playout
    }

    /// `RundownTreeWidget::executeCommand`: a playout action on `item`, or
    /// on the current row. `preview_active` is `allowPreview &&
    /// shouldPreviewRedirect()`.
    #[allow(clippy::too_many_arguments)]
    pub fn execute<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        outside: &Outside,
        playout: PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) -> Vec<Event> {
        self.drop_programs_of_gone_rows(rundown);
        let now = self.now_ms();
        self.playout.set_preview_redirect(outside.preview_redirect);
        let events = self.playout.execute(
            rundown,
            outside.host.as_ref(),
            outside.servers.as_ref(),
            now,
            playout,
            source,
            item,
            preview_active,
        );
        self.movies_synced = None;
        self.finish(rundown, outside, events)
    }

    /// Once a frame: acts on `effects` (the rundown's, as the panel's model
    /// took them) and anything the rundown reported since, runs the timers
    /// that are due and hands each movie row what its server said.
    pub fn frame<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        outside: &Outside,
        effects: Vec<Effect>,
    ) -> Vec<Event> {
        let now = self.now_ms();
        self.playout.set_preview_redirect(outside.preview_redirect);
        let (host, env) = (outside.host.as_ref(), outside.servers.as_ref());
        if !effects.is_empty() {
            self.movies_synced = None;
        }
        let mut events = self.playout.settle(rundown, host, env, now, effects);
        self.drop_programs_of_gone_rows(rundown);
        // What the servers said while the window was held up (a file
        // dialog, a program waited for) is heard before the timers run, as
        // Qt delivers posted events before timers: otherwise every playing
        // clip's frozen check would find its time standing still.
        let mut shot_outputs = Vec::new();
        let mut rows = Vec::new();
        for (owner, message) in self.movies.take() {
            match (owner, message) {
                // A row's copy is brought up to date once a pass, below.
                (Owner::Row(item), Heard::Layer(message)) => rows.push((item, message)),
                (Owner::Row(item), Heard::Recorder(message)) => {
                    events.extend(self.playout.recorder_osc(rundown, item, message))
                }
                (Owner::Shot(key), Heard::Layer(message)) => {
                    shot_outputs.extend(self.shots.movie_osc(key, message, env, now))
                }
                (Owner::Shot(key), Heard::Recorder(message)) => {
                    shot_outputs.extend(self.shots.recorder_osc(key, message))
                }
            }
        }
        events.extend(self.playout.movie_osc_all(
            rundown,
            host,
            env,
            now,
            self.rows_generation,
            rows,
        ));
        events.extend(self.playout.poll(rundown, host, env, now));
        events.append(&mut self.ended);
        events.extend(self.finished_programs());
        shot_outputs.extend(self.shots.poll(env, now));
        let mut events = self.finish(rundown, outside, events);
        events.extend(self.shot_outputs(outside, shot_outputs));
        let stale = self
            .movies_synced
            .is_none_or(|at| at.elapsed() >= MOVIE_RESYNC);
        if stale {
            self.movies
                .sync(rundown, outside, &self.shot_movies, self.rows_generation);
            if let Some(send) = outside.servers.sender() {
                let link = ReportLink {
                    send,
                    started: self.started,
                    offset_ms: self.offset_ms,
                };
                self.takes
                    .connect(link, |device| outside.servers.osc_address_of(device));
            }
            self.movies_synced = Some(Instant::now());
        }
        events
    }

    /// The rundown's [`CoreRundownVm::tab_rows_generation`](crate::rundown_vm::CoreRundownVm::tab_rows_generation)
    /// before a [`frame`](Self::frame): the same number as last time means
    /// the movie rows have not changed. Not set, every resync walks the rows.
    /// `None` while the tab has edits its rows were not built from yet.
    pub fn set_rows_generation(&mut self, generation: Option<u64>) {
        self.rows_generation = generation;
    }

    /// Whether [`frame`](Self::frame) has work now with no effects given:
    /// a timer due or a movie message waiting.
    pub fn due(&self) -> bool {
        self.next_deadline().is_some_and(|due| due <= self.now_ms())
            || self.movies.waiting()
            || !self.ended.is_empty()
            || self
                .movies_synced
                .is_none_or(|at| at.elapsed() >= MOVIE_RESYNC)
    }

    /// Looks whether a program a Shell Command started has ended, without
    /// touching the rundown; what it reported waits for the next
    /// [`frame`](Self::frame), which [`due`](Self::due) then asks for.
    pub fn poll_programs(&mut self) {
        if self.shells.is_empty() && self.orphans.is_empty() {
            return;
        }
        let ended = self.finished_programs();
        self.ended.extend(ended);
    }

    /// How long until the next timer of any item, to ask for a repaint then.
    pub fn next_due(&self) -> Option<Duration> {
        let due = self.next_deadline()?;
        Some(Duration::from_millis(due.saturating_sub(self.now_ms())))
    }

    fn next_deadline(&self) -> Option<u64> {
        match (self.playout.next_deadline(), self.shots.next_deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// A Shotbox row's copy of an item, played as its hidden widget is
    /// (`playout->executeCommand(type)` in `ShotboxPanelWidget::fire`): Play,
    /// Stop or Next on the item, whatever its type, its commands written to
    /// its server now and its timers run by [`frame`](Self::frame). `row` is
    /// the copy's row with its channel override set. A type that does
    /// nothing when executed (a separator) does nothing here either.
    /// Returns what the item reported (the commands written, control
    /// items' status lines, a caught panic); what it asked of the rundowns
    /// waits in [`take_shot_requests`](Self::take_shot_requests).
    pub fn execute_shot(
        &mut self,
        row: &caspar_commands::rundown_xml::ItemData,
        playout: PlayoutType,
        outside: &Outside,
    ) -> Vec<Event> {
        let item = caspar_rundown::ItemData::from(row.clone()).item;
        let Some(play) = <caspar_commands::Command as PlayoutSource>::play_item(&item) else {
            return Vec::new();
        };
        let key = self.shot_key(row);
        let now = self.now_ms();
        let outputs = self.shots.execute(
            key,
            &row.device_name,
            play,
            playout,
            outside.servers.as_ref(),
            now,
        );
        self.shot_outputs(outside, outputs)
    }

    /// The engine's key for a copy, and what the window shows of it as it
    /// is now.
    fn shot_key(&mut self, row: &caspar_commands::rundown_xml::ItemData) -> u64 {
        let base = row.command.base();
        let identity = (
            row.item_type.clone(),
            row.device_name.clone(),
            base.base_channel(),
            base.videolayer(),
            row.name.clone(),
        );
        let next = self.shot_keys.len() as u64;
        let key = *self.shot_keys.entry(identity).or_insert(next);
        let shown = if row.label.is_empty() {
            row.name.clone()
        } else {
            row.label.clone()
        };
        self.shot_info.insert(
            key,
            ShotInfo {
                shown,
                channel: base.channel(),
                videolayer: base.videolayer(),
            },
        );
        key
    }

    /// The Shotbox's copies as they are now. Each movie listens to its
    /// server's OSC for its channel and layer, as the hidden widget's
    /// `configureOscSubscriptions` has it from its constructor: its
    /// progress goes to the Activity panel and its freeze is reported,
    /// whether the Shotbox or a rundown played the clip there.
    pub fn sync_shots<'a>(
        &mut self,
        rows: impl IntoIterator<Item = &'a caspar_commands::rundown_xml::ItemData>,
    ) {
        let mut movies = Vec::new();
        let mut present = std::collections::BTreeSet::new();
        for row in rows {
            present.insert(self.shot_key(row));
            let item = caspar_rundown::ItemData::from(row.clone()).item;
            let Some(play) = <caspar_commands::Command as PlayoutSource>::play_item(&item) else {
                continue;
            };
            let Some(listens) = Listens::of(&play) else {
                continue;
            };
            let key = self.shot_key(row);
            if self.shots.item(key).is_none() {
                self.shots.set_item(key, &row.device_name, play);
            }
            let base = row.command.base();
            movies.push(ShotMovie {
                key,
                device: row.device_name.clone(),
                channel: base.base_channel(),
                videolayer: base.videolayer(),
                listens,
            });
        }
        // A deleted cell's hidden widget is destroyed with it, timers and
        // auto-loop included (`clearDelayedCommands`): its slot goes, so a
        // waiting STOP or the next loop PLAY never fires. Nothing is sent.
        self.shots.retain(|key| present.contains(&key));
        if movies != self.shot_movies {
            for old in &self.shot_movies {
                if !movies.iter().any(|movie| movie.key == old.key) {
                    self.shots_gone.push(old.key);
                }
            }
            self.shot_movies = movies;
            self.movies_synced = None;
        }
    }

    /// The Shotbox movies that left the Shotbox since the last call: as
    /// their widgets were destroyed, `FrozenOutputs` forgets them.
    pub fn take_gone_shots(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.shots_gone)
    }

    /// What the Shotbox's movies reported since the last call, in order.
    pub fn take_shot_reports(&mut self) -> Vec<ShotReport> {
        std::mem::take(&mut self.shot_reports)
    }

    /// Whether a Stop Auto-Loops row of this rundown fired since the last
    /// call. The window then stops the auto-loops of every rundown and of
    /// the Shotbox, as every widget hears `stopAllAutoLoops`.
    pub fn take_stop_all(&mut self) -> bool {
        std::mem::take(&mut self.stop_all)
    }

    /// What the Shotbox's items asked of the rundowns since the last call,
    /// in order.
    pub fn take_shot_requests(&mut self) -> Vec<ControlEffect> {
        std::mem::take(&mut self.shot_requests)
    }

    /// `EventManager::stopAllAutoLoops` as the Shotbox's hidden widgets
    /// hear it.
    pub fn stop_shot_auto_loops(&mut self, outside: &Outside) -> Vec<Event> {
        let outputs = self.shots.stop_all_auto_loops();
        self.shot_outputs(outside, outputs)
    }

    /// `EventManager::channelCleared` as the Shotbox's hidden widgets hear
    /// it, fired by a rundown.
    pub fn shot_channel_cleared(
        &mut self,
        outside: &Outside,
        device: &str,
        channel: i32,
        videolayer: i32,
    ) -> Vec<Event> {
        let outputs = self.shots.channel_cleared(device, channel, videolayer);
        self.shot_outputs(outside, outputs)
    }

    /// `EventManager::channelCleared` as this rundown's widgets hear it,
    /// fired by another rundown or the Shotbox.
    pub fn channel_cleared<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        outside: &Outside,
        device: &str,
        channel: i32,
        videolayer: i32,
    ) -> Vec<Event> {
        let events = self.playout.channel_cleared(device, channel, videolayer);
        self.finish(rundown, outside, events)
    }

    /// `EventManager::stopAllAutoLoops` as this rundown's widgets hear it.
    pub fn stop_all_auto_loops<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        outside: &Outside,
    ) -> Vec<Event> {
        let events = self.playout.stop_all_auto_loops();
        self.finish(rundown, outside, events)
    }

    /// Keeps a report for the window, in order. Every report is kept, not
    /// only the newest of a layer: the Activity panel turns a looping
    /// clip's bar blue only when it sees the report from the clip's last
    /// frame followed by one from the next loop, as the C++ panel sees every
    /// `PlaybackProgressEvent`. The queue does not grow while the window is
    /// minimized, because the hidden pass (`CasparApp::hidden_pass`) pumps
    /// the panels then too.
    fn push_shot_report(&mut self, report: ShotReport) {
        self.shot_reports.push(report);
    }

    /// Writes a Shotbox item's commands, does what its control effects ask
    /// and keeps a movie's progress and freeze for the window
    /// ([`take_shot_reports`](Self::take_shot_reports)). The rest of the
    /// row's own displays (progress bar, used mark, autoplay hand-over)
    /// belong to a rundown the copy is not in, so nothing hears them, as
    /// nothing hears the hidden widget's.
    fn shot_outputs(&mut self, outside: &Outside, outputs: Vec<Output<u64>>) -> Vec<Event> {
        let mut events = Vec::new();
        for output in outputs {
            match output {
                Output::Send { device, command } => {
                    outside.servers.send(&device, &command);
                    events.push(Event::Send { device, command });
                }
                Output::Control { item, effect } => match effect {
                    ControlEffect::ExecutePlayoutCommand(_)
                    | ControlEffect::RundownGoTo { .. }
                    | ControlEffect::StopAllAutoLoops => self.shot_requests.push(effect),
                    effect @ ControlEffect::GpoTrigger { .. }
                    | effect @ ControlEffect::Osc(_)
                    | effect @ ControlEffect::HttpGet { .. }
                    | effect @ ControlEffect::HttpPost { .. }
                    | effect @ ControlEffect::ShellRun(_)
                    | effect @ ControlEffect::ShellKill
                    | effect @ ControlEffect::Statusbar(_)
                    | effect @ ControlEffect::LogResponse { .. } => {
                        events.extend(self.local_control(Owner::Shot(item), outside, &effect))
                    }
                    // Ignored: the engine turns it into
                    // `Output::ChannelCleared` (below).
                    ControlEffect::ChannelCleared { .. } => {}
                },
                Output::TimerFailed { message, .. } => {
                    events.push(Event::Fault {
                        item: None,
                        message,
                    });
                }
                Output::AutoLoopCountdown(countdown) => {
                    self.push_shot_report(ShotReport::AutoLoopCountdown(countdown));
                }
                Output::MovieProgress { item, update } => {
                    if let Some(info) = self.shot_info.get(&item) {
                        self.push_shot_report(ShotReport::Progress {
                            channel: info.channel,
                            videolayer: info.videolayer,
                            shown: info.shown.clone(),
                            update,
                        });
                    }
                }
                // A Shotbox Clear Output's `fireChannelClearedEvent`: the
                // copies' own loops stopped; the rundowns hear it too.
                Output::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                } => events.push(Event::Rundown(Effect::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                })),
                // `fireDurationChangedEvent` goes through the EventManager,
                // so a Shotbox copy's group reaches the Duration panel too.
                Output::DurationChanged { duration } => {
                    events.push(Event::Rundown(Effect::DurationChanged { duration }))
                }
                Output::AudioProgress { item, update, .. } => {
                    if let Some(info) = self.shot_info.get(&item) {
                        self.push_shot_report(ShotReport::AudioProgress {
                            channel: info.channel,
                            videolayer: info.videolayer,
                            shown: info.shown.clone(),
                            update,
                        });
                    }
                }
                Output::RecorderProgress { item, update } => {
                    if let Some(info) = self.shot_info.get(&item) {
                        self.push_shot_report(ShotReport::RecorderProgress {
                            channel: info.channel,
                            shown: info.shown.clone(),
                            update,
                        });
                    }
                }
                Output::Frozen {
                    item,
                    device,
                    channel,
                    on,
                } => {
                    let shown = self
                        .shot_info
                        .get(&item)
                        .map(|info| info.shown.clone())
                        .unwrap_or_default();
                    self.shot_reports.push(ShotReport::Frozen {
                        key: item,
                        shown,
                        device,
                        channel,
                        on,
                    });
                }
                // Ignored: the row's own displays and the autoplay hand-over
                // belong to a rundown the copy is not in.
                Output::AutoPlay { .. }
                | Output::GroupPlay { .. }
                | Output::MarkUsed { .. }
                | Output::Progress { .. }
                | Output::Recording { .. } => {}
            }
        }
        events
    }

    /// The addresses the movie rows listen on now.
    pub fn movie_addresses(&self) -> Vec<String> {
        self.movies.addresses()
    }

    /// Writes the commands, does what the control items ask that needs no
    /// panel, and passes the rest on, in order.
    fn finish<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        outside: &Outside,
        events: Vec<Event>,
    ) -> Vec<Event> {
        let mut queue: std::collections::VecDeque<Event> = events.into();
        let mut out = Vec::new();
        while let Some(event) = queue.pop_front() {
            match &event {
                Event::Send { device, command } => outside.servers.send(device, command),
                Event::Item(Output::Control { item, effect }) => {
                    let more = self.control(rundown, outside, *item, effect);
                    match more {
                        Control::Done(more) => {
                            // What the effect started runs before what
                            // followed it, as a direct call would.
                            for e in more.into_iter().rev() {
                                queue.push_front(e);
                            }
                            continue;
                        }
                        Control::PassOnThen(more) => {
                            out.push(event);
                            for e in more.into_iter().rev() {
                                queue.push_front(e);
                            }
                            continue;
                        }
                    }
                }
                // Passed on to the window as they are.
                Event::Rundown(_) | Event::Item(_) | Event::Fault { .. } => {}
            }
            out.push(event);
        }
        out
    }

    fn control<C: PlayoutSource>(
        &mut self,
        rundown: &mut Rundown<C>,
        outside: &Outside,
        item: ItemId,
        effect: &ControlEffect,
    ) -> Control {
        let now = self.now_ms();
        let (host, env) = (outside.host.as_ref(), outside.servers.as_ref());
        match effect {
            // fireStopAllAutoLoopsEvent: every rundown's widgets and the
            // Shotbox's hear it, so the window stops them all.
            ControlEffect::StopAllAutoLoops => {
                self.stop_all = true;
                Control::Done(Vec::new())
            }
            ControlEffect::RundownGoTo { bottom } => {
                rundown.select_edge_item(*bottom);
                Control::Done(Vec::new())
            }
            // fireExecutePlayoutCommandEvent: the active rundown handles it
            // as the key (executeCommand(type, KeyPress, nullptr, true)).
            ControlEffect::ExecutePlayoutCommand(key) => {
                let Some(playout) = PlayoutType::from_function_key(key.key.0, key.shift) else {
                    return Control::Done(Vec::new());
                };
                let events = self.playout.execute(
                    rundown,
                    host,
                    env,
                    now,
                    playout,
                    ActionSource::KeyPress,
                    None,
                    outside.preview_redirect,
                );
                // The Duration panel hears the key too (it resets on F1,
                // F10, F11, F12).
                Control::PassOnThen(events)
            }
            effect @ ControlEffect::GpoTrigger { .. }
            | effect @ ControlEffect::Osc(_)
            | effect @ ControlEffect::HttpGet { .. }
            | effect @ ControlEffect::HttpPost { .. }
            | effect @ ControlEffect::ShellRun(_)
            | effect @ ControlEffect::ShellKill
            | effect @ ControlEffect::Statusbar(_)
            | effect @ ControlEffect::LogResponse { .. } => {
                Control::Done(self.local_control(Owner::Row(item), outside, effect))
            }
            // The engine turns it into `Output::ChannelCleared`; it never
            // comes out as a control effect.
            ControlEffect::ChannelCleared { .. } => Control::Done(Vec::new()),
        }
    }

    /// The control effects that need no rundown: GPO, OSC, HTTP, programs,
    /// status lines and the HTTP log, for a row or a Shotbox copy.
    #[allow(
        clippy::disallowed_methods,
        reason = "a Shell Command row with Wait for finish blocks the window on purpose, as the original blocks its GUI thread; without it the program runs on and is polled"
    )]
    fn local_control(
        &mut self,
        owner: Owner,
        outside: &Outside,
        effect: &ControlEffect,
    ) -> Vec<Event> {
        match effect {
            // GpiManager::getGpiDevice()->trigger(port).
            ControlEffect::GpoTrigger { port } => {
                if let Some(gpo) = &outside.gpo {
                    gpo(*port);
                }
                Vec::new()
            }
            ControlEffect::Osc(send) => {
                use caspar_playout::control::osc_output::OscValue as V;
                let value = match &send.value {
                    V::Bool(b) => OscValue::Bool(*b),
                    V::Double(d) => OscValue::Double(*d),
                    V::Float(f) => OscValue::Float(*f),
                    V::Int(i) => OscValue::Int(*i),
                    V::String(s) => OscValue::String(s.clone()),
                };
                // Resolving the address can block on DNS, so the sending
                // happens on a thread of its own, in the order decided.
                let queued = osc_output(OscOut {
                    address: send.address.clone(),
                    port: send.port,
                    path: send.path.clone(),
                    value,
                    use_bundle: send.use_bundle,
                });
                match queued {
                    Ok(()) => Vec::new(),
                    // The original sends from the item itself, so every cue
                    // is tried; here the operator is told this one was not.
                    Err(error) => {
                        log::error!(
                            "OSC Output to {}:{} not sent: {error}",
                            send.address,
                            send.port
                        );
                        vec![Event::Rundown(Effect::Statusbar {
                            message: format!(
                                "OSC Output to {}:{} not sent: {error}",
                                send.address, send.port
                            ),
                            timeout_ms: 3000,
                            error: true,
                        })]
                    }
                }
            }
            ControlEffect::Statusbar(message) => vec![Event::Rundown(control_status(message))],
            // request.sendGet(url, httpData) / sendPost: the reply goes to
            // HttpResponseLog when it comes, whatever happened meanwhile.
            ControlEffect::HttpGet { url, data } | ControlEffect::HttpPost { url, data } => {
                let Some(runtime) = &outside.runtime else {
                    log::debug!("HTTP item {url}: no network runtime, nothing sent");
                    return Vec::new();
                };
                let mut query = caspar_web::UrlQuery::new();
                for (key, value) in data {
                    query.add_query_item(key, value);
                }
                let request = self.http.entry(owner).or_default();
                let _inside = runtime.enter();
                // The reply is logged by the request itself; its handle is
                // not needed.
                drop(if matches!(effect, ControlEffect::HttpGet { .. }) {
                    request.send_get(url, &query)
                } else {
                    request.send_post(url, &query)
                });
                Vec::new()
            }
            // executePlay's QProcess. With "wait for finish" this blocks the
            // window until the program ends or its timeout, as the original
            // blocks its GUI thread on purpose.
            ControlEffect::ShellRun(run) => {
                let (effects, process) = shell_command::run(run);
                if let Some(process) = process {
                    self.set_shell_running(owner, true);
                    if let Some((_, older)) = self
                        .shells
                        .insert(owner, (run.command_line.clone(), process))
                    {
                        self.orphans.push((owner, older));
                    }
                }
                self.owner_events(owner, effects)
            }
            // executeStop on an item whose program is still going kills it.
            // Its status line is the item's own Statusbar effect, right
            // after this one. A program already seen to end (its output
            // still being read) is not killed: its `finished` handler is
            // reported when the output is in.
            ControlEffect::ShellKill => {
                if let Some((_, process)) = self.shells.get_mut(&owner) {
                    if !process.has_ended() {
                        process.kill();
                    }
                }
                Vec::new()
            }
            // HttpResponseLog::getInstance().logResponse(...): the HTTP log
            // panel shows it.
            ControlEffect::LogResponse {
                kind,
                request,
                code,
                text,
            } => {
                caspar_web::HttpResponseLog::instance().log_response(kind, request, *code, text);
                Vec::new()
            }
            // Rundown effects: only reach here for a Shotbox copy, which
            // passes them to the window before calling.
            ControlEffect::StopAllAutoLoops
            | ControlEffect::RundownGoTo { .. }
            | ControlEffect::ExecutePlayoutCommand(_) => Vec::new(),
            // The engine turns it into `Output::ChannelCleared`; it never
            // comes out as a control effect.
            ControlEffect::ChannelCleared { .. } => Vec::new(),
        }
    }

    /// A row that is gone (deleted, or rebuilt by Undo, Redo or Reload
    /// Rundown, which make every row new) takes its programs with it: the
    /// widget's `QProcess` children are destroyed with it, killed with
    /// Qt's "Destroyed while process" warning, and their `finished`
    /// handlers never run. Kept, they would run on with no row left whose
    /// Stop reaches them.
    fn drop_programs_of_gone_rows<C: PlayoutSource>(&mut self, rundown: &Rundown<C>) {
        // Another rundown in the tab (its file opened again) numbers its
        // rows afresh: none of the old rows' programs are its rows'.
        let same = self
            .rundown
            .replace(rundown.id())
            .is_none_or(|old| old == rundown.id());
        let gone = |owner: &Owner| matches!(owner, Owner::Row(item) if !same || !rundown.tree().contains(*item));
        // Its HTTP client goes with the widget too.
        self.http.retain(|owner, _| !gone(owner));
        let dropped: Vec<Owner> = self.shells.keys().copied().filter(gone).collect();
        for owner in dropped {
            self.shells.remove(&owner);
            self.set_shell_running(owner, false);
        }
        self.orphans.retain(|(owner, _)| !gone(owner));
    }

    fn set_shell_running(&mut self, owner: Owner, running: bool) {
        match owner {
            Owner::Row(item) => self.playout.set_shell_running(item, running),
            Owner::Shot(key) => self.shots.set_shell_running(key, running),
        }
    }

    /// An item's own effects (its program's end): a row's as the events
    /// the engine would report for it, a Shotbox copy's done at once (they
    /// are status lines and HTTP log entries).
    fn owner_events(&mut self, owner: Owner, effects: Vec<caspar_playout::Effect>) -> Vec<Event> {
        match owner {
            Owner::Row(item) => playout_events(item, effects),
            Owner::Shot(_) => {
                let mut events = Vec::new();
                for effect in effects {
                    if let caspar_playout::Effect::Control(effect) = effect {
                        events.extend(self.local_control(owner, &Outside::offline(), &effect));
                    }
                }
                events
            }
        }
    }

    /// The `finished` handlers of the programs that ended since the last
    /// call: their log lines and status bar text, in the order they are
    /// found.
    fn finished_programs(&mut self) -> Vec<Event> {
        let mut finished = Vec::new();
        let mut stopped = Vec::new();
        let ended: Vec<Owner> = self
            .shells
            .iter_mut()
            .filter_map(|(&owner, (_, process))| {
                // Seen to end: no longer running for Stop
                // (`state() == NotRunning`), even while its output is read.
                if process.has_ended() {
                    stopped.push(owner);
                }
                process.try_finish().map(|effects| {
                    finished.push((owner, effects));
                    owner
                })
            })
            .collect();
        for owner in stopped {
            self.set_shell_running(owner, false);
        }
        for owner in ended {
            self.shells.remove(&owner);
            self.set_shell_running(owner, false);
        }
        self.orphans
            .retain_mut(|(owner, process)| match process.try_finish() {
                Some(effects) => {
                    finished.push((*owner, effects));
                    false
                }
                None => true,
            });
        let mut events = Vec::new();
        for (owner, effects) in finished {
            events.extend(self.owner_events(owner, effects));
        }
        events
    }
}

/// One OSC Output message.
struct OscOut {
    address: String,
    port: i32,
    path: String,
    value: OscValue,
    use_bundle: bool,
}

/// Sends `message` on the OSC Output thread, started on first use: one
/// thread for every item, so messages leave in the order they were decided
/// and a slow DNS lookup never holds up the window. `Err` says why the
/// message could not be queued (the thread could not start); the next
/// message tries to start it again.
fn osc_output(message: OscOut) -> Result<(), String> {
    use std::sync::mpsc::Sender;
    static QUEUE: Mutex<Option<Sender<OscOut>>> = Mutex::new(None);
    queue_osc_output(&QUEUE, message, |receiver| {
        std::thread::Builder::new()
            .name("osc-output".into())
            .spawn(move || {
                let osc = OscSender::new();
                for m in receiver {
                    // oscpack throws on a port it cannot use; the widget
                    // catches nothing, the Rust sender reports it and the
                    // item carries on.
                    let port = u16::try_from(m.port).unwrap_or(0);
                    if let Err(error) = osc.send(&m.address, port, &m.path, &m.value, m.use_bundle)
                    {
                        log::warn!("OSC Output to {}:{}: {error:?}", m.address, m.port);
                    }
                }
            })
            .map(drop)
    })
}

/// The queueing of [`osc_output`], with the thread start passed in. A start
/// that failed is not kept, and a queue whose thread is gone is replaced, so
/// a moment without threads costs only the messages sent during it.
fn queue_osc_output<T>(
    queue: &Mutex<Option<std::sync::mpsc::Sender<T>>>,
    message: T,
    start: impl Fn(std::sync::mpsc::Receiver<T>) -> std::io::Result<()>,
) -> Result<(), String> {
    let mut queue = lock(queue);
    let mut message = message;
    // Twice at most: the first send can find the old thread gone.
    for _ in 0..2 {
        if queue.is_none() {
            let (sender, receiver) = std::sync::mpsc::channel();
            start(receiver).map_err(|error| error.to_string())?;
            *queue = Some(sender);
        }
        let Some(sender) = queue.as_ref() else {
            break;
        };
        match sender.send(message) {
            Ok(()) => return Ok(()),
            Err(std::sync::mpsc::SendError(back)) => {
                message = back;
                *queue = None;
            }
        }
    }
    Err("the OSC Output thread stopped".to_string())
}

#[cfg(test)]
mod osc_output_tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::mpsc::{Receiver, Sender};

    #[test]
    fn a_thread_that_could_not_start_is_tried_again_with_the_next_message() {
        let queue: Mutex<Option<Sender<i32>>> = Mutex::new(None);
        let kept: Mutex<Option<Receiver<i32>>> = Mutex::new(None);
        let fail = Cell::new(true);
        let start = |receiver: Receiver<i32>| {
            if fail.get() {
                return Err(std::io::Error::other("no threads"));
            }
            *lock(&kept) = Some(receiver);
            Ok(())
        };
        let error = queue_osc_output(&queue, 1, start).unwrap_err();
        assert!(error.contains("no threads"), "{error}");
        assert!(lock(&queue).is_none(), "a failed start is not kept");

        fail.set(false);
        queue_osc_output(&queue, 2, start).unwrap();
        queue_osc_output(&queue, 3, start).unwrap();
        let received: Vec<i32> = lock(&kept).as_ref().unwrap().try_iter().collect();
        assert_eq!(received, [2, 3]);

        // The thread ended: the next message starts a new one.
        *lock(&kept) = None;
        queue_osc_output(&queue, 4, start).unwrap();
        let received: Vec<i32> = lock(&kept).as_ref().unwrap().try_iter().collect();
        assert_eq!(received, [4]);
    }
}

/// An item's own effects (the shell process's ends) as the events the
/// engine would report for it.
fn playout_events(item: ItemId, effects: Vec<caspar_playout::Effect>) -> Vec<Event> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            caspar_playout::Effect::Control(effect) => {
                Some(Event::Item(Output::Control { item, effect }))
            }
            // Ignored: a program's end reports only control effects (its
            // status line and HTTP log entry); the item's timers and sends
            // are the engine's, which made them already.
            caspar_playout::Effect::Send(_)
            | caspar_playout::Effect::Take { .. }
            | caspar_playout::Effect::Cancel(_)
            | caspar_playout::Effect::SchedulePlayAndStop { .. }
            | caspar_playout::Effect::ScheduleUpdate { .. }
            | caspar_playout::Effect::AutoLoopRestart { .. }
            | caspar_playout::Effect::AutoLoopStop
            | caspar_playout::Effect::FireAutoPlay
            | caspar_playout::Effect::MarkUsed
            | caspar_playout::Effect::StartProgress { .. }
            | caspar_playout::Effect::StopProgress
            | caspar_playout::Effect::DurationChanged { .. } => None,
        })
        .collect()
}

enum Control {
    /// Done here; these events follow in its place.
    Done(Vec<Event>),
    /// Done here and passed on to the panels as well, then these follow.
    PassOnThen(Vec<Event>),
}

/// The OSC a movie row hears (`RundownMovieWidget::configureOscSubscriptions`):
/// time, clip, frame rate and file name of its channel and layer on its
/// server. One subscription per address, shared by every row on it.
struct MovieOsc {
    registry: Arc<OscSubscriptionRegistry>,
    /// Address -> the subscription and the rows listening on it.
    subscriptions: BTreeMap<String, (OscSubscription, Listeners)>,
    queue: Arc<Mutex<Vec<(Owner, Heard)>>>,
    /// The listening rows (row, server, channel, layer, what it hears) as
    /// of a
    /// [`CoreRundownVm::tab_rows_generation`](crate::rundown_vm::CoreRundownVm::tab_rows_generation),
    /// so the twice-a-second resync does not walk every row of a large
    /// rundown when none changed.
    rows: Option<(u64, Vec<ListeningRow>)>,
    /// What the subscriptions were last made from: the rows' generation,
    /// the Shotbox movies and each server's address. A resync that finds
    /// the same leaves them as they are (making every address again cost
    /// thousands of allocations twice a second with a large show).
    made_from: Option<(u64, Vec<ShotMovie>, Addresses)>,
}

/// One message a row heard: on its layer (a movie's or an audio row's), or
/// on its file consumer (a recorder's).
#[derive(Debug, Clone, PartialEq)]
enum Heard {
    Layer(MovieOscMessage),
    Recorder(caspar_onair::RecorderOscMessage),
}

/// Each server's name and address, as the subscriptions were made with.
type Addresses = Vec<(String, Option<String>)>;

/// A listening row's row, server, channel, layer and what it hears.
type ListeningRow = (ItemId, String, i32, i32, Listens);

/// The addresses one kind of row listens on, and which part each is.
type Paths = Vec<(String, Part)>;

/// The rows (and Shotbox copies) listening on one address.
type Listeners = Arc<Mutex<Vec<Owner>>>;

/// Which address: the four of `osc::filters`, in their order,
/// `osc::loop_filter`, `osc::paused_filter` (audio rows), and the three of
/// `osc::recorder_filters`.
#[derive(Clone, Copy, Debug)]
enum Part {
    Time,
    Clip,
    Fps,
    Name,
    Loop,
    Paused,
    RecorderFrame,
    RecorderFps,
    RecorderPath,
}

/// The message a widget's slot reads from the arguments, `None` when there
/// are too few (the original would assert in `QList::at`).
fn message(part: Part, arguments: &[OscValue]) -> Option<Heard> {
    use caspar_onair::RecorderOscMessage as R;
    let at = |i: usize| arguments.get(i);
    Some(Heard::Recorder(match part {
        // `fileModel.setTime(arguments.at(0).toInt())`.
        Part::RecorderFrame => R::Frame(at(0)?.to_int()),
        // `toDouble()` of the first value: the consumer sends one.
        Part::RecorderFps => R::FramesPerSecond(at(0)?.to_double()),
        Part::RecorderPath => R::Path(at(0)?.to_qstring()),
        layer @ (Part::Time | Part::Clip | Part::Fps | Part::Name | Part::Loop | Part::Paused) => {
            return layer_message(layer, arguments).map(Heard::Layer)
        }
    }))
}

/// A layer message (movie and audio rows).
fn layer_message(part: Part, arguments: &[OscValue]) -> Option<MovieOscMessage> {
    let at = |i: usize| arguments.get(i);
    Some(match part {
        Part::Time => MovieOscMessage::Time {
            time: at(0)?.to_double(),
            total: at(1)?.to_double(),
        },
        Part::Clip => MovieOscMessage::Clip {
            clip_in: at(0)?.to_double(),
            length: at(1)?.to_double(),
        },
        Part::Fps => MovieOscMessage::FramesPerSecond(caspar_onair::osc::frames_per_second(
            at(0)?.to_double(),
            at(1).map(|divisor| divisor.to_double()),
        )),
        Part::Name => MovieOscMessage::Name(at(0)?.to_qstring()),
        Part::Loop => MovieOscMessage::Loop(at(0)?.to_bool()),
        Part::Paused => MovieOscMessage::Paused(at(0)?.to_bool()),
        Part::RecorderFrame | Part::RecorderFps | Part::RecorderPath => return None,
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl MovieOsc {
    fn new(registry: Arc<OscSubscriptionRegistry>) -> Self {
        MovieOsc {
            registry,
            subscriptions: BTreeMap::new(),
            queue: Arc::default(),
            rows: None,
            made_from: None,
        }
    }

    fn waiting(&self) -> bool {
        !lock(&self.queue).is_empty()
    }

    fn take(&mut self) -> Vec<(Owner, Heard)> {
        std::mem::take(&mut *lock(&self.queue))
    }

    fn addresses(&self) -> Vec<String> {
        self.subscriptions.keys().cloned().collect()
    }

    /// Follows the rows: every movie row whose server the device manager
    /// has (`getDeviceByName(...) == NULL` subscribes nothing) listens on
    /// its four addresses, with the server's resolved address. So does
    /// every Shotbox movie in `shots`. Each also listens on its layer's
    /// `foreground/loop` (`loopSubscription`).
    fn sync<C: PlayoutSource>(
        &mut self,
        rundown: &Rundown<C>,
        outside: &Outside,
        shots: &[ShotMovie],
        generation: Option<u64>,
    ) {
        // The movie rows are walked again only when the tab's rows changed.
        let known = matches!(
            (&self.rows, generation),
            (Some((at, _)), Some(now)) if *at == now && now != u64::MAX
        );
        if !known {
            let tree = rundown.tree();
            let rows = tree
                .all()
                .into_iter()
                .filter_map(|id| {
                    let item = tree.item(id);
                    let listens = C::play_item(item).as_ref().and_then(Listens::of)?;
                    Some((
                        id,
                        item.device_name.clone(),
                        item.command.channel(),
                        item.command.videolayer(),
                        listens,
                    ))
                })
                .collect();
            // Without a generation the rows are walked again next time.
            self.rows = Some((generation.unwrap_or(u64::MAX), rows));
        }
        // The servers the rows and Shotbox movies play on, and where each is.
        let mut addresses: Addresses = Vec::new();
        let devices = self
            .rows
            .iter()
            .flat_map(|(_, rows)| rows.iter().map(|row| row.1.as_str()))
            .chain(shots.iter().map(|shot| shot.device.as_str()));
        for device in devices {
            if !addresses.iter().any(|(name, _)| name == device) {
                addresses.push((device.to_string(), outside.servers.address_of(device)));
            }
        }
        let at = self.rows.as_ref().map_or(u64::MAX, |(at, _)| *at);
        if at != u64::MAX
            && self
                .made_from
                .as_ref()
                .is_some_and(|(made_at, made_shots, made_addresses)| {
                    *made_at == at && made_shots == shots && *made_addresses == addresses
                })
        {
            return;
        }
        self.made_from = Some((at, shots.to_vec(), addresses));
        let mut wanted: BTreeMap<String, (Part, Vec<Owner>)> = BTreeMap::new();
        let mut ips: HashMap<String, Option<String>> = HashMap::new();
        // Many rows share a server, channel, layer and kind: their addresses
        // are made once a sync.
        let mut made: HashMap<(String, i32, i32, Listens), Paths> = HashMap::new();
        let mut listen =
            |owner: Owner, device: &str, channel: i32, videolayer: i32, listens: &Listens| {
                let key = (device.to_string(), channel, videolayer, listens.clone());
                if let Some(paths) = made.get(&key) {
                    for (path, part) in paths {
                        match wanted.get_mut(path) {
                            Some((_, owners)) => owners.push(owner),
                            None => {
                                wanted.insert(path.clone(), (*part, vec![owner]));
                            }
                        }
                    }
                    return;
                }
                // Each server is asked once a sync, and many rows share a
                // server. A name still being looked up subscribes once it
                // resolved (a later sync); the lookup never holds up the
                // window.
                let ip = ips
                    .entry(device.to_string())
                    .or_insert_with(|| outside.servers.osc_address_of(device));
                let Some(ip) = ip.clone() else {
                    return;
                };
                let paths: Vec<(String, Part)> = match listens {
                    Listens::Movie | Listens::Audio => {
                        let mut paths: Vec<(String, Part)> =
                            caspar_onair::osc::filters(&ip, channel, videolayer)
                                .into_iter()
                                .zip([Part::Time, Part::Clip, Part::Fps, Part::Name])
                                .collect();
                        if *listens == Listens::Audio {
                            paths.push((
                                caspar_onair::osc::paused_filter(&ip, channel, videolayer),
                                Part::Paused,
                            ));
                        }
                        paths.push((
                            caspar_onair::osc::loop_filter(&ip, channel, videolayer),
                            Part::Loop,
                        ));
                        paths
                    }
                    Listens::Recorder { output } => {
                        caspar_onair::osc::recorder_filters(&ip, channel, output)
                            .into_iter()
                            .zip([Part::RecorderFrame, Part::RecorderFps, Part::RecorderPath])
                            .collect()
                    }
                };
                for (path, part) in &paths {
                    wanted
                        .entry(path.clone())
                        .or_insert((*part, Vec::new()))
                        .1
                        .push(owner);
                }
                made.insert(key, paths);
            };
        for (id, device, channel, videolayer, listens) in
            self.rows.iter().flat_map(|(_, rows)| rows)
        {
            listen(Owner::Row(*id), device, *channel, *videolayer, listens);
        }
        for shot in shots {
            listen(
                Owner::Shot(shot.key),
                &shot.device,
                shot.channel,
                shot.videolayer,
                &shot.listens,
            );
        }
        self.subscriptions
            .retain(|path, _| wanted.contains_key(path));
        for (path, (part, rows)) in wanted {
            if let Some((_, listeners)) = self.subscriptions.get(&path) {
                *lock(listeners) = rows;
                continue;
            }
            let listeners = Arc::new(Mutex::new(rows));
            let queue = Arc::clone(&self.queue);
            let rows = Arc::clone(&listeners);
            let subscription =
                OscSubscription::new(&self.registry, &path, move |_path, arguments| {
                    let Some(message) = message(part, arguments) else {
                        return;
                    };
                    let rows = lock(&rows).clone();
                    let mut queue = lock(&queue);
                    for row in rows {
                        queue.push((row, message.clone()));
                    }
                });
            self.subscriptions.insert(path, (subscription, listeners));
        }
    }
}

/// A control item's `StatusbarEvent(text)` (the Shell Command item's): the
/// three-second default, not an error.
fn control_status(message: &str) -> Effect {
    Effect::Statusbar {
        message: message.to_string(),
        timeout_ms: 3000,
        error: false,
    }
}

#[cfg(test)]
mod control_status_tests {
    use super::*;

    #[test]
    fn a_shell_command_message_goes_after_three_seconds() {
        assert_eq!(
            control_status("Shell: \"x\" exited 0"),
            Effect::Statusbar {
                message: "Shell: \"x\" exited 0".into(),
                timeout_ms: 3000,
                error: false,
            }
        );
    }
}

#[cfg(test)]
mod movie_osc_tests {
    use super::*;

    #[test]
    fn the_frame_rate_divides_by_the_servers_denominator() {
        let fps = |arguments: &[OscValue]| match layer_message(Part::Fps, arguments) {
            Some(MovieOscMessage::FramesPerSecond(fps)) => fps,
            other => panic!("{other:?}"),
        };
        // 2.4 on 59.94: [60000, 1001], not 60000 frames a second.
        let ntsc = fps(&[OscValue::Int(60000), OscValue::Int(1001)]);
        assert!((ntsc - 59.94).abs() < 0.001, "{ntsc}");
        assert_eq!(fps(&[OscValue::Int(50), OscValue::Int(1)]), 50.0);
        assert_eq!(fps(&[OscValue::Int(25)]), 25.0);
        assert_eq!(layer_message(Part::Fps, &[]), None);
    }

    #[test]
    fn the_loop_flag_is_read_as_a_qvariant_bool() {
        assert_eq!(
            layer_message(Part::Loop, &[OscValue::Bool(true)]),
            Some(MovieOscMessage::Loop(true))
        );
        assert_eq!(
            layer_message(Part::Loop, &[OscValue::Int(0)]),
            Some(MovieOscMessage::Loop(false))
        );
        assert_eq!(layer_message(Part::Loop, &[]), None);
    }

    #[test]
    fn audio_rows_hear_paused_and_recorders_their_frame_rate_and_path() {
        use caspar_onair::RecorderOscMessage as R;
        assert_eq!(
            message(Part::Paused, &[OscValue::Bool(true)]),
            Some(Heard::Layer(MovieOscMessage::Paused(true)))
        );
        // `toInt()`: a double frame count rounds.
        assert_eq!(
            message(Part::RecorderFrame, &[OscValue::Double(249.6)]),
            Some(Heard::Recorder(R::Frame(250)))
        );
        assert_eq!(
            message(Part::RecorderFps, &[OscValue::Int(50)]),
            Some(Heard::Recorder(R::FramesPerSecond(50.0)))
        );
        assert_eq!(
            message(Part::RecorderPath, &[OscValue::String("Out.mxf".into())]),
            Some(Heard::Recorder(R::Path("Out.mxf".into())))
        );
        assert_eq!(message(Part::RecorderFrame, &[]), None);
    }
}
