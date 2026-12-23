//! `src/Widgets/ServerStatusPanelWidget`: which servers are answering, which
//! channels are locked, and whether the things that quietly stop working (the
//! hosted sheet cache, the template relay) still are.
//!
//! [`ServerStatusModel`] holds the panel's own state and every text and rule;
//! [`ServerStatusPanel`] draws it over a [`ServerStatusHost`].

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use caspar_common::tool_tip::QtToolTip;
use std::collections::{BTreeMap, BTreeSet};

use egui::{Color32, RichText};

use crate::style::{self, rgba};
use caspar_common::standing_failures::{command_of, StandingFailures};
use caspar_updater::process_control::{availability_for, Running};

/// Standing refusals are asked about again this often.
pub const RECHECK_MS: i64 = 30_000;
/// A frozen channel's lock button flashes at this half-period.
pub const FROZEN_FLASH_MS: i64 = 500;
/// A stopping process is polled this often, for at most [`STOP_WAIT_MS`].
pub const STOP_POLL_MS: i64 = 200;
/// A stop gives up after this long.
pub const STOP_WAIT_MS: i64 = 10_000;

/// The server name button's tooltip.
pub const PROCESS_TOOLTIP: &str = "Start, stop or restart this server and its scanner";

/// One configured server with a live device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    /// The server's name.
    pub name: String,
    /// How many channels it has.
    pub channels: i32,
    /// Whether it is connected.
    pub connected: bool,
    /// The version it reported, empty before it has.
    pub version: String,
}

/// The hosted sheet cache, as `SheetCacheServer` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStatus {
    /// Whether this client hosts the cache.
    pub enabled: bool,
    /// Whether it is listening.
    pub listening: bool,
    /// Whether reads bypass it.
    pub bypassing: bool,
    /// Its port.
    pub port: i32,
}

/// The template relay, as `RelayClient` reports it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RelayStatus {
    /// Whether templates come from a relay.
    pub enabled: bool,
    /// Whether a check is running.
    pub busy: bool,
    /// Whether the source is GitHub.
    pub is_github: bool,
    /// Seconds since the last check, `None` when none has run.
    pub seconds_since_last_run: Option<i64>,
    /// Whether the last check worked.
    pub last_check_ok: bool,
    /// How the source is described.
    pub source_label: String,
    /// What the last check did.
    pub last_summary: String,
}

/// A row's light, text, tooltip and button, worked out from a status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRow {
    /// The light.
    pub light: Light,
    /// The text.
    pub label: String,
    /// The tooltip.
    pub tooltip: String,
    /// The button's text.
    pub button: String,
    /// Whether the button can be pressed.
    pub button_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// A status light.
pub enum Light {
    /// All good.
    Green,
    /// Working, or a warning.
    Amber,
    /// A problem.
    Red,
    /// Off.
    Grey,
}

impl Light {
    /// The light's colour.
    pub fn colour(self) -> Color32 {
        match self {
            Light::Green => style::GREEN,
            Light::Amber => style::AMBER,
            Light::Red => style::RED,
            Light::Grey => style::GREY,
        }
    }
}

/// The sheet cache's row, or `None` when this client is not hosting one.
pub fn cache_row(status: CacheStatus) -> Option<StatusRow> {
    if !status.enabled {
        return None;
    }
    let port = status.port;
    if !status.listening {
        return Some(StatusRow {
            light: Light::Red,
            label: format!("Cache {port}"),
            tooltip: format!(
                "The sheet cache is enabled but not listening on port {port}.\nAnother service probably has the port \u{2014} the PHP server uses 3000 too."
            ),
            button: "Off".into(),
            button_enabled: false,
        });
    }
    if status.bypassing {
        // Amber, not red: it is doing exactly what was asked of it.
        return Some(StatusRow {
            light: Light::Amber,
            label: format!("Cache {port}  bypass"),
            tooltip: format!(
                "Serving nothing on purpose: reads answer 404 so graphics go live to the sheet,\nwhile writes still land and keep the cache warm.\nListening on port {port}."
            ),
            button: "Serve".into(),
            button_enabled: true,
        });
    }
    Some(StatusRow {
        light: Light::Green,
        label: format!("Cache {port}"),
        tooltip: format!(
            "Serving cached sheet rows on port {port}.\nTemplates pointed here (local = true) read from the cache first."
        ),
        button: "Bypass".into(),
        button_enabled: true,
    })
}

/// "just now", "9m ago", "2h ago".
pub fn ago(seconds: i64) -> String {
    if seconds < 60 {
        "just now".into()
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else {
        format!("{}h ago", seconds / 3600)
    }
}

/// The relay's row, or `None` when this client does not pull.
pub fn relay_row(status: &RelayStatus) -> Option<StatusRow> {
    if !status.enabled {
        return None;
    }
    let source = if status.is_github { "GitHub" } else { "Relay" };
    if status.busy {
        return Some(StatusRow {
            light: Light::Amber,
            label: format!("{source} checking"),
            tooltip: "Reading the source now.".into(),
            button: "Check".into(),
            button_enabled: false,
        });
    }
    let Some(seconds) = status.seconds_since_last_run else {
        // Grey rather than red: nothing has gone wrong yet.
        return Some(StatusRow {
            light: Light::Grey,
            label: format!("{source} not checked yet"),
            tooltip: format!(
                "Pulling from {}.\nNothing has been checked since this client started.",
                status.source_label
            ),
            button: "Check".into(),
            button_enabled: true,
        });
    };
    let ago = ago(seconds);
    Some(StatusRow {
        light: if status.last_check_ok {
            Light::Green
        } else {
            Light::Red
        },
        label: format!("{source} {ago}"),
        tooltip: format!(
            "Pulling from {}.\nLast check {}: {}.",
            status.source_label, ago, status.last_summary
        ),
        button: "Check".into(),
        button_enabled: true,
    })
}

/// How a lock button looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockLook {
    /// The text.
    pub text: String,
    /// The fill.
    pub fill: Color32,
    /// The text's colour.
    pub text_colour: Color32,
    /// The border's colour.
    pub border: Color32,
    /// The font size in points.
    pub font_size: u8,
}

/// `updateLockButtonStyle`: a timed lock counts down in amber, a lock is red,
/// an open channel grey.
pub fn lock_look(locked: bool, timed: bool, remaining_secs: i32) -> LockLook {
    if locked && timed && remaining_secs > 0 {
        LockLook {
            text: format!("{}:{:02}", remaining_secs / 60, remaining_secs % 60),
            fill: rgba(200, 150, 30, 200),
            text_colour: Color32::WHITE,
            border: rgba(220, 170, 50, 200),
            font_size: 8,
        }
    } else if locked {
        LockLook {
            text: "\u{1F512}".into(),
            fill: rgba(198, 40, 40, 200),
            text_colour: Color32::WHITE,
            border: rgba(220, 60, 60, 200),
            font_size: 9,
        }
    } else {
        LockLook {
            text: "\u{1F513}".into(),
            fill: rgba(50, 50, 50, 200),
            text_colour: rgba(100, 100, 100, 200),
            border: rgba(70, 70, 70, 200),
            font_size: 9,
        }
    }
}

/// A frozen channel's lock button, alternating while the clip stays frozen.
pub fn frozen_look(channel: i32, on: bool) -> (LockLook, String) {
    let look = if on {
        LockLook {
            text: "!".into(),
            fill: Color32::from_rgb(235, 40, 40),
            text_colour: Color32::WHITE,
            border: Color32::from_rgb(255, 90, 90),
            font_size: 10,
        }
    } else {
        LockLook {
            text: "!".into(),
            fill: rgba(90, 20, 20, 220),
            text_colour: Color32::from_rgb(255, 120, 120),
            border: Color32::from_rgb(160, 40, 40),
            font_size: 10,
        }
    };
    (
        look,
        format!("A clip on channel {channel} is frozen: its time has not moved for three seconds."),
    )
}

/// `lightenColor`.
pub fn lighten(colour: Color32, amount: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        colour.r().saturating_add(amount),
        colour.g().saturating_add(amount),
        colour.b().saturating_add(amount),
        colour.a(),
    )
}

/// The PVW button's colour when none is configured.
pub const PVW_DEFAULT: Color32 = Color32::from_rgb(200, 150, 0);
/// The STEP button's colour when none is configured.
pub const STEP_DEFAULT: Color32 = Color32::from_rgb(100, 60, 160);
const INACTIVE_FILL: Color32 = rgba(50, 50, 50, 200);
const INACTIVE_TEXT: Color32 = rgba(100, 100, 100, 200);

/// PVW's fill and text colour: the PVW colour when on, brighter while the
/// preview modifier is held, grey otherwise.
pub fn pvw_look(on: bool, modifier_held: bool, configured: Option<Color32>) -> (Color32, Color32) {
    let colour = configured.unwrap_or(PVW_DEFAULT);
    if on {
        (colour.to_opaque_with_alpha(200), Color32::WHITE)
    } else if modifier_held {
        (
            lighten(colour, 55).to_opaque_with_alpha(200),
            Color32::WHITE,
        )
    } else {
        (INACTIVE_FILL, INACTIVE_TEXT)
    }
}

/// STEP's fill and text colour.
pub fn step_look(on: bool, configured: Option<Color32>) -> (Color32, Color32) {
    if on {
        (
            configured.unwrap_or(STEP_DEFAULT).to_opaque_with_alpha(200),
            Color32::WHITE,
        )
    } else {
        (INACTIVE_FILL, INACTIVE_TEXT)
    }
}

trait WithAlpha {
    fn to_opaque_with_alpha(self, alpha: u8) -> Color32;
}

impl WithAlpha for Color32 {
    // The style sheet writes rgba(r, g, b, 200) whatever the colour's own alpha.
    fn to_opaque_with_alpha(self, alpha: u8) -> Color32 {
        let [r, g, b, _] = self.to_srgba_unmultiplied();
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }
}

/// What a refusal says, with the one piece of advice worth giving.
pub fn refusal_text(code: i32, line: &str) -> String {
    let upper = line.to_uppercase();
    let advice = if code == 501
        && (upper.contains("CLS") || upper.contains("TLS") || upper.contains("THUMBNAIL"))
    {
        " - the server cannot scan its media or template folder, so the Library will be empty. Usually a stale _media cache: stop the server, delete _media from its folder, and start it again."
    } else {
        ""
    };
    format!("{}{}", line.trim(), advice)
}

/// The per-server menu's actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessAction {
    /// Start the server.
    StartServer,
    /// Stop the server.
    StopServer,
    /// Stop the server, then start it.
    RestartServer,
    /// Start the scanner.
    StartScanner,
    /// Stop the scanner.
    StopScanner,
    /// Stop the scanner, then start it.
    RestartScanner,
}

/// One line of the per-server menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// A line of text that cannot be clicked.
    Note(String),
    /// A process action.
    Action {
        /// The menu text.
        label: &'static str,
        /// What it does.
        action: ProcessAction,
        /// Whether it can be chosen.
        enabled: bool,
    },
    /// A separator.
    Separator,
    /// Edit the server's config.
    EditConfig,
    /// Download a server build.
    Download {
        /// Whether it can be chosen.
        enabled: bool,
    },
}

/// The question asked before an action, as (title, text); none for Start Scanner.
pub fn confirmation(
    action: ProcessAction,
    server: &str,
    native_server_path: &str,
) -> Option<(&'static str, String)> {
    match action {
        ProcessAction::StartServer => Some((
            "Start Server",
            format!("Start CasparCG server '{server}'?\n\n{native_server_path}\n\nIts scanner is started with it if it is not running."),
        )),
        ProcessAction::StopServer => Some(("Stop Server", format!("Stop CasparCG server '{server}'?\n\nEvery output of this server stops."))),
        ProcessAction::RestartServer => Some((
            "Restart Server",
            format!("Restart CasparCG server '{server}'?\n\nEvery output of this server stops until it is back."),
        )),
        ProcessAction::StartScanner => None,
        ProcessAction::StopScanner => Some((
            "Stop Scanner",
            format!("Stop the scanner of '{server}'?\n\nThe server lists no media, templates or thumbnails until it runs again."),
        )),
        ProcessAction::RestartScanner => Some(("Restart Scanner", format!("Restart the scanner of '{server}'?"))),
    }
}

/// "The server did not stop. ..."
pub fn refused_to_stop(what: &str) -> String {
    format!("{what} did not stop. It may be running as administrator or as a Windows service, which a client running as a normal user cannot stop.")
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// `updateReleaseMarks`: the process button's tooltip, naming a newer stable release when one is out.
pub fn process_tooltip(newer: Option<&str>, running: &str) -> String {
    match newer {
        None => PROCESS_TOOLTIP.to_string(),
        Some(newer) => format!(
            "Start, stop or restart this server and its scanner.\n\nCasparCG Server {newer} is out; this server runs {running}."
        ),
    }
}

/// `fillProcessMenu`: what the menu offers for one server now.
pub fn process_menu(
    control: &dyn ProcessControl,
    busy: bool,
    server_executable: Option<&str>,
    newer: Option<(&str, &str)>,
) -> Vec<MenuItem> {
    let mut menu = Vec::new();
    let download = |menu: &mut Vec<MenuItem>| {
        menu.push(MenuItem::Separator);
        if let Some((newer, running)) = newer {
            menu.push(MenuItem::Note(format!(
                "CasparCG Server {newer} is out (this server runs {running})"
            )));
        }
        menu.push(MenuItem::EditConfig);
        menu.push(MenuItem::Download {
            enabled: control.supported(),
        });
    };

    if busy {
        menu.push(MenuItem::Note("Working on it...".into()));
        return menu;
    }

    let server = server_executable.unwrap_or("");
    if server.is_empty() {
        menu.push(MenuItem::Note(
            "No server executable is set for this server.".into(),
        ));
        menu.push(MenuItem::Note(
            "Set it in Settings \u{2192} Servers.".into(),
        ));
        download(&mut menu);
        return menu;
    }

    let can_find = control.supported();
    let scanner = control.scanner_path_for(server);

    // Processes of this executable, and ones whose path cannot be read.
    let count = |executable: &str| -> (usize, usize) {
        if executable.is_empty() || !can_find {
            return (0, 0);
        }
        let mut running = 0;
        let mut unreadable = 0;
        for process in control.running_named(file_name(executable)) {
            if process.path.is_empty() {
                unreadable += 1;
            } else if control.same_path(&process.path, executable) {
                running += 1;
            }
        }
        (running, unreadable)
    };

    let (server_running, server_unreadable) = count(server);
    let (scanner_running, scanner_unreadable) = count(&scanner);
    let server_exists = control.is_file(server);
    let scanner_exists = control.is_file(&scanner);
    let server_state = availability_for(
        "The server",
        server_exists,
        can_find,
        server_running,
        server_unreadable,
    );
    let scanner_state = availability_for(
        "The scanner",
        scanner_exists,
        can_find,
        scanner_running,
        scanner_unreadable,
    );

    menu.push(MenuItem::Note(if server_exists {
        server_state.note.clone()
    } else {
        format!("Not found: {}", control.native_separators(server))
    }));
    menu.push(MenuItem::Action {
        label: "Start Server",
        action: ProcessAction::StartServer,
        enabled: server_state.can_start,
    });
    menu.push(MenuItem::Action {
        label: "Restart Server",
        action: ProcessAction::RestartServer,
        enabled: server_state.can_stop,
    });
    menu.push(MenuItem::Action {
        label: "Stop Server",
        action: ProcessAction::StopServer,
        enabled: server_state.can_stop,
    });
    menu.push(MenuItem::Separator);
    menu.push(MenuItem::Note(if scanner_exists {
        scanner_state.note.clone()
    } else {
        "No scanner.exe beside the server".into()
    }));
    menu.push(MenuItem::Action {
        label: "Start Scanner",
        action: ProcessAction::StartScanner,
        enabled: scanner_state.can_start,
    });
    menu.push(MenuItem::Action {
        label: "Restart Scanner",
        action: ProcessAction::RestartScanner,
        enabled: scanner_state.can_stop,
    });
    menu.push(MenuItem::Action {
        label: "Stop Scanner",
        action: ProcessAction::StopScanner,
        enabled: scanner_state.can_stop,
    });
    download(&mut menu);
    menu
}

/// The panel's settings, read once at start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerStatusSettings {
    /// Whether the PVW button is shown.
    pub show_pvw: bool,
    /// Whether server rows are shown.
    pub show_servers: bool,
    /// Whether channel lock buttons are shown.
    pub show_channel_locks: bool,
    /// Whether the STEP button is shown.
    pub show_step: bool,
    /// "hidden", "direct" or "ask".
    pub disconnect_mode: String,
}

impl ServerStatusSettings {
    /// From the stored values of ShowPVWButton, ShowServers, ShowChannelLocks,
    /// ShowSTEPButton and DisconnectMode; an empty value is the default.
    pub fn from_config(
        show_pvw: &str,
        show_servers: &str,
        show_channel_locks: &str,
        show_step: &str,
        disconnect_mode: &str,
    ) -> Self {
        let on = |v: &str| v.is_empty() || v == "true";
        ServerStatusSettings {
            show_pvw: on(show_pvw),
            show_servers: on(show_servers),
            show_channel_locks: on(show_channel_locks),
            show_step: on(show_step),
            disconnect_mode: if disconnect_mode.is_empty() {
                "ask".into()
            } else {
                disconnect_mode.into()
            },
        }
    }
}

impl Default for ServerStatusSettings {
    fn default() -> Self {
        Self::from_config("", "", "", "", "")
    }
}

/// What happens once a stop is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterStop {
    Nothing,
    StartServer,
    StartScanner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingStop {
    server: String,
    stopping: Vec<u32>,
    refused: usize,
    started: i64,
    last_poll: i64,
    what: &'static str,
    then: AfterStop,
}

/// A message the panel shows in a dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// The dialog title.
    pub title: String,
    /// The message.
    pub text: String,
}

/// The Server Status panel's own state: everything it knows that the host does
/// not.
#[derive(Debug, Clone, Default)]
pub struct ServerStatusModel {
    /// The panel's settings.
    pub settings: ServerStatusSettings,
    /// Whether the panel is anywhere in the layout.
    pub placed: bool,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    media_received: BTreeSet<String>,
    standing: StandingFailures,
    recheck_since: Option<i64>,
    busy: BTreeMap<String, String>,
    stops: Vec<PendingStop>,
    frozen: Vec<(String, i32)>,
    frozen_since: Option<i64>,
    /// Warnings waiting to be shown, oldest first.
    pub warnings: Vec<Warning>,
}

impl ServerStatusModel {
    /// A model with `settings`.
    pub fn new(settings: ServerStatusSettings) -> Self {
        ServerStatusModel {
            settings,
            placed: true,
            ..Default::default()
        }
    }

    /// Whether `server` has sent its media listing.
    pub fn media_received(&self, server: &str) -> bool {
        self.media_received.contains(server)
    }

    /// Whether a process action is running for `server`.
    pub fn is_busy(&self, server: &str) -> bool {
        self.busy.contains_key(server)
    }

    /// What the busy indicator says for `server`.
    pub fn busy_text(&self, server: &str) -> Option<&str> {
        self.busy.get(server).map(String::as_str)
    }

    /// A server's connection changed; a lost connection loses its media light.
    pub fn connection_changed(&mut self, server: &str, connected: bool) {
        if !connected {
            self.media_received.remove(server);
        }
    }

    /// A server answered a listing (CLS, TLS, DATA LIST, THUMBNAIL LIST).
    pub fn listing_succeeded(&mut self, server: &str, command: &str, now: i64) {
        if command == "CLS" {
            self.media_received.insert(server.to_string());
        }
        if self.standing.listing_succeeded(server, command) {
            self.standing_changed(now);
        }
    }

    /// A server refused a command.
    pub fn command_failed(&mut self, server: &str, code: i32, line: &str, now: i64) {
        if code < 400 {
            return;
        }
        let key = command_of(line);
        self.standing
            .record(server, &key, &refusal_text(code, line));
        self.standing_changed(now);
    }

    /// The configured servers changed: a removed server takes its refusals,
    /// its media light and its re-checking with it.
    pub fn servers_changed(&mut self, names: &[String], now: i64) {
        self.media_received.retain(|n| names.contains(n));
        self.standing.keep_only(names);
        self.standing_changed(now);
    }

    fn standing_changed(&mut self, now: i64) {
        if self.standing.is_empty() {
            self.recheck_since = None;
        } else if self.recheck_since.is_none() {
            self.recheck_since = Some(now);
        }
    }

    /// The banner and its tooltip, while any refusal stands.
    pub fn failure_banner(&self, name_servers: bool) -> Option<(String, String)> {
        (!self.standing.is_empty()).then(|| {
            (
                self.standing.banner(name_servers),
                self.standing.tooltip(name_servers),
            )
        })
    }

    /// The (server, listing) pairs due to be asked again, every 30 s while
    /// anything stands.
    pub fn due_rechecks(&mut self, now: i64) -> Vec<(String, String)> {
        match self.recheck_since {
            Some(since) if now - since >= RECHECK_MS => {
                self.recheck_since = Some(now);
                self.standing.to_recheck()
            }
            _ => Vec::new(),
        }
    }

    /// The channels with a frozen clip, as `FrozenOutputs` reports them.
    pub fn set_frozen(&mut self, frozen: Vec<(String, i32)>, now: i64) {
        if frozen.is_empty() {
            self.frozen_since = None;
        } else if self.frozen_since.is_none() {
            self.frozen_since = Some(now);
        }
        self.frozen = frozen;
    }

    /// Whether this lock button is flashing, and if so which half.
    pub fn frozen_phase(&self, server: &str, channel: i32, now: i64) -> Option<bool> {
        let since = self.frozen_since?;
        if !self
            .frozen
            .iter()
            .any(|(s, c)| s == server && *c == channel)
        {
            return None;
        }
        let ticks = (now - since) / FROZEN_FLASH_MS;
        // The first half-period passes before the first flash.
        (ticks > 0).then_some(ticks % 2 == 1)
    }

    /// Whether frozen outputs make the panel flash.
    pub fn is_flashing(&self) -> bool {
        self.frozen_since.is_some()
    }

    fn set_busy(&mut self, server: &str, busy: bool, what: &str) {
        if busy {
            self.busy.insert(server.to_string(), what.to_string());
        } else {
            self.busy.remove(server);
        }
    }

    /// `runProcessAction`, after any confirmation was answered Yes.
    pub fn run_process_action(
        &mut self,
        control: &dyn ProcessControl,
        server_name: &str,
        server_executable: Option<&str>,
        action: ProcessAction,
        now: i64,
    ) -> RunOutcome {
        let mut outcome = RunOutcome::default();
        if self.is_busy(server_name) {
            return outcome;
        }
        let Some(server) = server_executable.filter(|s| !s.is_empty()) else {
            return outcome;
        };
        let scanner = control.scanner_path_for(server);
        match action {
            ProcessAction::StartServer => self.start_server(control, server, &mut outcome),
            ProcessAction::StopServer => self.stop_then(
                control,
                server_name,
                control.running_from(server),
                "The server",
                AfterStop::Nothing,
                now,
                &mut outcome,
            ),
            ProcessAction::RestartServer => self.stop_then(
                control,
                server_name,
                control.running_from(server),
                "The server",
                AfterStop::StartServer,
                now,
                &mut outcome,
            ),
            ProcessAction::StartScanner => {
                if let Some(problem) = start_scanner_if_stopped(control, &scanner) {
                    self.warnings.push(Warning {
                        title: "Not Started".into(),
                        text: problem,
                    });
                }
            }
            ProcessAction::StopScanner => self.stop_then(
                control,
                server_name,
                control.running_from(&scanner),
                "The scanner",
                AfterStop::Nothing,
                now,
                &mut outcome,
            ),
            ProcessAction::RestartScanner => self.stop_then(
                control,
                server_name,
                control.running_from(&scanner),
                "The scanner",
                AfterStop::StartScanner,
                now,
                &mut outcome,
            ),
        }
        if outcome.reconnect {
            outcome.reconnect_server = Some(server_name.to_string());
        }
        outcome
    }

    fn start_server(
        &mut self,
        control: &dyn ProcessControl,
        server: &str,
        outcome: &mut RunOutcome,
    ) {
        let mut problems = Vec::new();
        let scanner = control.scanner_path_for(server);
        if let Some(problem) = start_scanner_if_stopped(control, &scanner) {
            problems.push(problem);
        }
        // Something else may have started it again while the old one stopped.
        if (!control.supported() || control.running_from(server).is_empty())
            && !control.start_detached(server)
        {
            problems.push(format!(
                "casparcg.exe did not start: {}",
                control.native_separators(server)
            ));
        }
        if !problems.is_empty() {
            self.warnings.push(Warning {
                title: "Not Started".into(),
                text: problems.join("\n"),
            });
        }
        outcome.reconnect = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn stop_then(
        &mut self,
        control: &dyn ProcessControl,
        server_name: &str,
        pids: Vec<u32>,
        what: &'static str,
        then: AfterStop,
        now: i64,
        outcome: &mut RunOutcome,
    ) {
        let stopping: Vec<u32> = pids
            .iter()
            .copied()
            .filter(|pid| control.terminate(*pid))
            .collect();
        if stopping.is_empty() {
            let stopped = pids.is_empty();
            self.after_stop(control, server_name, stopped, what, then, outcome);
            return;
        }
        self.set_busy(server_name, true, "Stopping...");
        self.stops.push(PendingStop {
            server: server_name.to_string(),
            refused: pids.len() - stopping.len(),
            stopping,
            started: now,
            last_poll: now,
            what,
            then,
        });
    }

    fn after_stop(
        &mut self,
        control: &dyn ProcessControl,
        server_name: &str,
        stopped: bool,
        what: &str,
        then: AfterStop,
        outcome: &mut RunOutcome,
    ) {
        if !stopped {
            self.warnings.push(Warning {
                title: "Not Stopped".into(),
                text: refused_to_stop(what),
            });
            return;
        }
        match then {
            AfterStop::Nothing => {}
            AfterStop::StartServer => {
                // The server path is the scanner's folder's casparcg; the host gave
                // it when the action started, kept in the outcome's request.
                outcome.start_server_for = Some(server_name.to_string());
            }
            AfterStop::StartScanner => outcome.start_scanner_for = Some(server_name.to_string()),
        }
        let _ = control;
    }

    /// Polls stops under way. Returns what to do for any that finished.
    pub fn poll_stops(&mut self, control: &dyn ProcessControl, now: i64) -> RunOutcome {
        let mut outcome = RunOutcome::default();
        let mut finished = Vec::new();
        for (index, stop) in self.stops.iter_mut().enumerate() {
            if now - stop.last_poll < STOP_POLL_MS {
                continue;
            }
            stop.last_poll = now;
            let alive = stop.stopping.iter().any(|pid| control.is_running(*pid));
            if alive && now - stop.started < STOP_WAIT_MS {
                continue;
            }
            finished.push((index, !alive && stop.refused == 0));
        }
        for (index, stopped) in finished.into_iter().rev() {
            let stop = self.stops.remove(index);
            self.set_busy(&stop.server, false, "");
            self.after_stop(
                control,
                &stop.server,
                stopped,
                stop.what,
                stop.then,
                &mut outcome,
            );
        }
        outcome
    }

    /// Finishes a restart: starts the server (and its scanner), or the scanner.
    pub fn finish_restart(
        &mut self,
        control: &dyn ProcessControl,
        server_executable: &str,
        scanner_only: bool,
    ) -> bool {
        if scanner_only {
            let scanner = control.scanner_path_for(server_executable);
            if let Some(problem) = start_scanner_if_stopped(control, &scanner) {
                self.warnings.push(Warning {
                    title: "Not Started".into(),
                    text: problem,
                });
            }
            false
        } else {
            let mut outcome = RunOutcome::default();
            self.start_server(control, server_executable, &mut outcome);
            outcome.reconnect
        }
    }

    /// Whether any stop is still being waited for.
    pub fn has_pending_stops(&self) -> bool {
        !self.stops.is_empty()
    }
}

/// What the host has to do after a process action.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOutcome {
    reconnect: bool,
    /// Connect this server again if it is not connected (it retries by itself
    /// every five seconds once asked).
    pub reconnect_server: Option<String>,
    /// A restart's stop finished: start this server now.
    pub start_server_for: Option<String>,
    /// A scanner restart's stop finished: start its scanner now.
    pub start_scanner_for: Option<String>,
}

fn start_scanner_if_stopped(control: &dyn ProcessControl, scanner: &str) -> Option<String> {
    if !control.is_file(scanner) {
        return None;
    }
    if control.supported() && !control.running_from(scanner).is_empty() {
        return None;
    }
    (!control.start_detached(scanner)).then(|| {
        format!(
            "scanner.exe did not start: {}",
            control.native_separators(scanner)
        )
    })
}

/// The process functions the Server Status panel calls: `caspar_updater`'s
/// `process_control` (`ServerProcessControl`), behind a trait so the panel
/// can be tested with pretend processes. The shell's `SystemProcesses`
/// (`caspar-ui`) is this machine.
pub trait ProcessControl {
    /// Whether servers can be stopped and started here.
    fn supported(&self) -> bool;
    /// The scanner executable beside a server.
    fn scanner_path_for(&self, server_executable: &str) -> String;
    /// Running processes with this file name.
    fn running_named(&self, file_name: &str) -> Vec<Running>;
    /// Ids of processes running this executable.
    fn running_from(&self, executable: &str) -> Vec<u32>;
    /// Whether two paths name the same file.
    fn same_path(&self, left: &str, right: &str) -> bool;
    /// Whether a file exists.
    fn is_file(&self, path: &str) -> bool;
    /// Whether a process is still running.
    fn is_running(&self, pid: u32) -> bool;
    /// Asks a process to stop; whether that was sent.
    fn terminate(&self, pid: u32) -> bool;
    /// Starts an executable on its own; whether it started.
    fn start_detached(&self, executable: &str) -> bool;
    /// `QDir::toNativeSeparators`.
    fn native_separators(&self, path: &str) -> String {
        caspar_updater::platform::to_native_separators(path)
    }
}

/// What the Server Status panel asks of the rest of the client.
pub trait ServerStatusHost {
    /// The time now, in milliseconds.
    fn now_ms(&self) -> i64;
    /// The configured servers that have a device, in configuration order.
    fn servers(&self) -> Vec<ServerInfo>;

    /// Whether a channel is locked.
    fn is_channel_locked(&self, server: &str, channel: i32) -> bool;
    /// Whether a channel's lock is timed.
    fn is_timed_lock(&self, server: &str, channel: i32) -> bool;
    /// Seconds left on a timed lock.
    fn remaining_lock_seconds(&self, server: &str, channel: i32) -> i32;
    /// Whether a channel is locked on every server.
    fn is_global_locked(&self, channel: i32) -> bool;
    /// Locks or unlocks a channel.
    fn toggle_channel_lock(&mut self, server: &str, channel: i32);
    /// Locks a channel for `seconds`.
    fn set_timed_channel_lock(&mut self, server: &str, channel: i32, seconds: i32);
    /// Locks or unlocks a channel on every server.
    fn toggle_global_channel_lock(&mut self, channel: i32);

    /// Connects to a server.
    fn connect(&mut self, server: &str);
    /// Disconnects from a server.
    fn disconnect(&mut self, server: &str);
    /// Asks a connected server for a listing again (CLS, TLS, DATA LIST, THUMBNAIL LIST).
    fn refresh_listing(&mut self, server: &str, command: &str);

    /// Whether PVW mode is on.
    fn preview_mode(&self) -> bool;
    /// Turns PVW mode on or off.
    fn set_preview_mode(&mut self, on: bool);
    /// Whether the PVW modifier key is held.
    fn preview_modifier_held(&self) -> bool;
    /// Whether STEP mode is on.
    fn autostep_mode(&self) -> bool;
    /// Turns STEP mode on or off.
    fn set_autostep_mode(&mut self, on: bool);
    /// The configured PVW and STEP colours (`ColorCache`), when set.
    fn pvw_colour(&self) -> Option<Color32>;
    /// The configured STEP colour, when set.
    fn step_colour(&self) -> Option<Color32>;

    /// The sheet cache's state.
    fn cache_status(&self) -> CacheStatus;
    /// Turns the cache bypass on or off.
    fn set_cache_bypassing(&mut self, bypassing: bool);
    /// The template relay's state.
    fn relay_status(&self) -> RelayStatus;
    /// Asks the relay to check now.
    fn relay_check_now(&mut self);

    /// `FrozenOutputs::frozenChannels`.
    fn frozen_channels(&self) -> Vec<(String, i32)>;

    /// The newest stable server release seen, if any.
    fn latest_stable_release(&self) -> Option<String>;
    /// `ServerReleases::isNewerVersion`.
    fn is_newer_version(&self, candidate: &str, running: &str) -> bool;

    /// `ServerProcessControl::serverExecutableFor` of the server's configured path.
    fn server_executable(&self, server: &str) -> Option<String>;
    /// Finds, stops and starts server processes.
    fn process_control(&self) -> &dyn ProcessControl;

    /// Opens the server's config for editing.
    fn open_server_config(&mut self, server: &str);
    /// Opens the Download CasparCG Server dialog for the server.
    fn open_server_download(&mut self, server: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    Disconnect(String),
    Process(String, ProcessAction),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Dialog {
    Confirm {
        title: String,
        text: String,
        then: Pending,
    },
    TimedLock {
        server: String,
        channel: i32,
        minutes: i32,
    },
}

/// The Server Status panel.
pub struct ServerStatusPanel {
    /// The panel's state.
    pub model: ServerStatusModel,
    /// The lock grid's button sizes, as the theme leaves them.
    pub lock_sizes: LockSizes,
    /// The width the lock grid needs, as last drawn (0 without one): the
    /// grid's minimum size, which the C++ column never goes below.
    grid_min_width: f32,
    dialog: Option<Dialog>,
}

/// The lock grid's buttons: the code fixes them at 28 x 20 (lock) and 28 x 16
/// (stopwatch), but the theme's `QPushButton` rule, applied when the button
/// is polished, wins over a fixed size (Flat: `min-width: 55px`,
/// `min-height` = `max-height` = `14px`, 10/10/3/4 px padding and a 1 px
/// border make both 77 x 23; Curve and Light set none and keep 28 x 20 and
/// 28 x 16; measured in docs/visual/status).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LockSizes {
    /// The lock button.
    pub lock: egui::Vec2,
    /// The stopwatch button under it.
    pub timer: egui::Vec2,
    /// The rule's padding and border: the text is centred and clipped
    /// inside it.
    pub inset: egui::Margin,
    /// The PVW and STEP buttons' height: fixed at 24 by the code, 23 under
    /// Flat's rule.
    pub mode_height: f32,
}

impl Default for LockSizes {
    fn default() -> Self {
        LockSizes {
            lock: egui::vec2(28.0, 20.0),
            timer: egui::vec2(28.0, 16.0),
            inset: egui::Margin::ZERO,
            mode_height: 24.0,
        }
    }
}

/// The `QPushButton` rule's box properties, in px (`None`: not set).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PushButtonRule {
    /// `min-width`.
    pub min_width: Option<f32>,
    /// `max-width`.
    pub max_width: Option<f32>,
    /// `min-height`.
    pub min_height: Option<f32>,
    /// `max-height`.
    pub max_height: Option<f32>,
    /// `padding-left`, `padding-right`, `padding-top`, `padding-bottom`.
    pub padding: [f32; 4],
    /// `border-width`.
    pub border: f32,
}

impl PushButtonRule {
    /// A button fixed at `fixed` once the rule is applied: the rule's
    /// lengths are for the content box, so padding and border are added;
    /// a maximum caps the size and a minimum (applied last, as Qt lets a
    /// minimum win over a maximum) raises it.
    pub fn size(&self, fixed: egui::Vec2) -> egui::Vec2 {
        let side = |fixed: f32, min: Option<f32>, max: Option<f32>, extra: f32| {
            let mut v = fixed;
            if let Some(max) = max {
                v = v.min(max + extra);
            }
            if let Some(min) = min {
                v = v.max(min + extra);
            }
            v
        };
        let has_box = self.min_width.is_some()
            || self.max_width.is_some()
            || self.min_height.is_some()
            || self.max_height.is_some();
        let (ex, ey) = if has_box {
            (
                self.padding[0] + self.padding[1] + 2.0 * self.border,
                self.padding[2] + self.padding[3] + 2.0 * self.border,
            )
        } else {
            (0.0, 0.0)
        };
        egui::vec2(
            side(fixed.x, self.min_width, self.max_width, ex),
            side(fixed.y, self.min_height, self.max_height, ey),
        )
    }
}

impl LockSizes {
    /// The sizes under the theme's `QPushButton` rule.
    pub fn for_rule(rule: &PushButtonRule) -> LockSizes {
        let plain = LockSizes::default();
        LockSizes {
            lock: rule.size(plain.lock),
            timer: rule.size(plain.timer),
            mode_height: rule.size(egui::vec2(0.0, plain.mode_height)).y,
            inset: egui::Margin {
                left: (rule.padding[0] + rule.border) as i8,
                right: (rule.padding[1] + rule.border) as i8,
                top: (rule.padding[2] + rule.border) as i8,
                bottom: (rule.padding[3] + rule.border) as i8,
            },
        }
    }
}

impl ServerStatusPanel {
    /// The panel's minimum width from its lock grid as last drawn: the
    /// panel's 5 px margins each side, the name column and every channel
    /// column at its minimum (Flat's 77 px buttons make four channels about
    /// 360 px). The window keeps the panel's column at least this wide, as
    /// the original's QSplitter keeps a pane at its `minimumSizeHint`; 0
    /// while no grid is shown.
    pub fn min_width(&self) -> f32 {
        self.grid_min_width
    }

    /// A panel with `settings`.
    pub fn new(settings: ServerStatusSettings) -> Self {
        ServerStatusPanel {
            model: ServerStatusModel::new(settings),
            lock_sizes: LockSizes::default(),
            grid_min_width: 0.0,
            dialog: None,
        }
    }

    fn newer_release(host: &dyn ServerStatusHost, server: &ServerInfo) -> Option<String> {
        let latest = host.latest_stable_release().filter(|l| !l.is_empty())?;
        host.is_newer_version(&latest, &server.version)
            .then_some(latest)
    }

    fn apply_outcome(&mut self, host: &mut dyn ServerStatusHost, outcome: RunOutcome) {
        if let Some(server) = outcome.start_server_for {
            if let Some(exe) = host.server_executable(&server) {
                if self
                    .model
                    .finish_restart(host.process_control(), &exe, false)
                {
                    Self::reconnect(host, &server);
                }
            }
        }
        if let Some(server) = outcome.start_scanner_for {
            if let Some(exe) = host.server_executable(&server) {
                self.model
                    .finish_restart(host.process_control(), &exe, true);
            }
        }
        if let Some(server) = outcome.reconnect_server {
            Self::reconnect(host, &server);
        }
    }

    fn reconnect(host: &mut dyn ServerStatusHost, server: &str) {
        if host
            .servers()
            .iter()
            .any(|s| s.name == server && !s.connected)
        {
            host.connect(server);
        }
    }

    fn run(&mut self, host: &mut dyn ServerStatusHost, server: &str, action: ProcessAction) {
        let exe = host.server_executable(server);
        let now = host.now_ms();
        let outcome = self.model.run_process_action(
            host.process_control(),
            server,
            exe.as_deref(),
            action,
            now,
        );
        self.apply_outcome(host, outcome);
    }

    fn ask(&mut self, host: &mut dyn ServerStatusHost, server: &str, action: ProcessAction) {
        if self.model.is_busy(server) {
            return;
        }
        let Some(exe) = host.server_executable(server).filter(|e| !e.is_empty()) else {
            return;
        };
        let native = host.process_control().native_separators(&exe);
        match confirmation(action, server, &native) {
            Some((title, text)) => {
                self.dialog = Some(Dialog::Confirm {
                    title: title.into(),
                    text,
                    then: Pending::Process(server.into(), action),
                })
            }
            None => self.run(host, server, action),
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn ServerStatusHost) {
        let now = host.now_ms();
        let servers = host.servers();
        let outcome = self.model.poll_stops(host.process_control(), now);
        self.apply_outcome(host, outcome);
        self.model.set_frozen(host.frozen_channels(), now);
        for (server, command) in self.model.due_rechecks(now) {
            // A server that is not connected cannot answer; it reconnects by itself.
            if servers.iter().any(|s| s.name == server && s.connected) {
                host.refresh_listing(&server, &command);
            }
        }

        style::panel_header(ui, "Server", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "ServerStatus");
            if ui
                .button(if self.model.collapsed {
                    "Expand"
                } else {
                    "Collapse"
                })
                .clicked()
            {
                self.model.collapsed = !self.model.collapsed;
            }
        });

        // Collapse hides the grid's parent: it no longer counts toward the
        // panel's minimum width (content() sets it again when drawn).
        self.grid_min_width = 0.0;
        if !self.model.collapsed {
            self.content(ui, host, &servers, now);
        }

        self.dialogs(ui, host);

        let mut wait = 2000;
        if self.model.is_flashing() {
            wait = FROZEN_FLASH_MS;
        }
        if self.model.has_pending_stops() {
            wait = STOP_POLL_MS;
        }
        if servers
            .iter()
            .any(|s| (1..=s.channels).any(|c| host.is_timed_lock(&s.name, c)))
        {
            wait = wait.min(1000);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(wait as u64));
    }

    fn content(
        &mut self,
        ui: &mut egui::Ui,
        host: &mut dyn ServerStatusHost,
        servers: &[ServerInfo],
        now: i64,
    ) {
        let settings = self.model.settings.clone();

        if settings.show_servers {
            for server in servers {
                self.server_row(ui, host, server);
            }
        }

        if settings.show_channel_locks {
            // Its own scope: the grid sets its spacing for itself only.
            ui.scope(|ui| self.lock_grid(ui, host, servers, now));
        }

        if settings.show_pvw {
            let on = host.preview_mode();
            let (fill, text) = pvw_look(on, host.preview_modifier_held(), host.pvw_colour());
            let button = egui::Button::new(
                RichText::new("PVW")
                    .size(10.0)
                    .family(style::bold_family(ui.ctx()))
                    .color(text),
            )
            .fill(fill);
            // Fixed at 24 px high, or what the theme's rule leaves; the text
            // centred.
            let size = egui::vec2(ui.available_width(), self.lock_sizes.mode_height);
            if ui.add_sized(size, button).clicked() {
                host.set_preview_mode(!on);
            }
        }
        if settings.show_step {
            let on = host.autostep_mode();
            let (fill, text) = step_look(on, host.step_colour());
            let button = egui::Button::new(
                RichText::new("STEP")
                    .size(10.0)
                    .family(style::bold_family(ui.ctx()))
                    .color(text),
            )
            .fill(fill);
            let size = egui::vec2(ui.available_width(), self.lock_sizes.mode_height);
            if ui.add_sized(size, button).clicked() {
                host.set_autostep_mode(!on);
            }
        }

        if let Some(row) = cache_row(host.cache_status()) {
            let bypassing = host.cache_status().bypassing;
            if status_row(ui, &row) {
                host.set_cache_bypassing(!bypassing);
            }
        }

        if let Some((banner, tooltip)) = self.model.failure_banner(servers.len() > 1) {
            egui::Frame::new()
                .fill(rgba(90, 60, 20, 140))
                .corner_radius(3)
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(banner)
                                .size(10.0)
                                .color(Color32::from_rgb(240, 190, 120)),
                        )
                        .wrap(),
                    );
                })
                .response
                .qt_tooltip(tooltip);
        }

        if let Some(row) = relay_row(&host.relay_status()) {
            if status_row(ui, &row) {
                host.relay_check_now();
            }
        }
    }

    fn server_row(
        &mut self,
        ui: &mut egui::Ui,
        host: &mut dyn ServerStatusHost,
        server: &ServerInfo,
    ) {
        let newer = Self::newer_release(host, server);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The process menu, marked when a newer stable release is out.
                let busy = self.model.busy_text(&server.name).map(str::to_string);
                let (text_colour, border) = if newer.is_some() {
                    (
                        Color32::from_rgb(255, 190, 80),
                        Color32::from_rgb(230, 160, 50),
                    )
                } else {
                    (style::ROW_TEXT, rgba(80, 80, 80, 200))
                };
                let tooltip = match (&busy, &newer) {
                    (Some(what), _) => what.clone(),
                    (None, newer) => process_tooltip(newer.as_deref(), &server.version),
                };
                ui.add_enabled_ui(busy.is_none(), |ui| {
                    let button = egui::Button::new("")
                        .min_size(egui::vec2(22.0, 20.0))
                        .fill(rgba(60, 60, 60, 200))
                        .stroke(egui::Stroke::new(1.0, border));
                    let response = egui::containers::menu::MenuButton::from_button(button)
                        .config(caspar_common::menu::config(ui.ctx()))
                        .ui(ui, |ui| {
                            let items = process_menu(
                                host.process_control(),
                                self.model.is_busy(&server.name),
                                host.server_executable(&server.name).as_deref(),
                                newer.as_deref().map(|n| (n, server.version.as_str())),
                            );
                            for item in items {
                                match item {
                                    MenuItem::Note(text) => {
                                        caspar_common::menu::Item::new(&text).enabled(false).ui(ui);
                                    }
                                    MenuItem::Separator => {
                                        caspar_common::menu::separator(ui);
                                    }
                                    MenuItem::Action {
                                        label,
                                        action,
                                        enabled,
                                    } => {
                                        if caspar_common::menu::Item::new(label)
                                            .enabled(enabled)
                                            .ui(ui)
                                            .clicked()
                                        {
                                            self.ask(host, &server.name, action);
                                        }
                                    }
                                    MenuItem::EditConfig => {
                                        // QMenu shows no action tooltips: the C++ one
                                        // ("Every setting in this server's casparcg.config.") never appears.
                                        if caspar_common::menu::entry(ui, "Edit Server Config...")
                                            .clicked()
                                        {
                                            host.open_server_config(&server.name);
                                        }
                                    }
                                    MenuItem::Download { enabled } => {
                                        let response = caspar_common::menu::Item::new(
                                            "Download Server Build...",
                                        )
                                        .enabled(enabled)
                                        .ui(ui);
                                        // The C++ tooltip ("Installing a server build is only
                                        // done on Windows.") is on a QMenu action: never shown.
                                        if response.clicked() {
                                            host.open_server_download(&server.name);
                                        }
                                    }
                                }
                            }
                        })
                        .0;
                    crate::icons::paint(
                        ui.painter(),
                        response.rect.shrink(5.0),
                        crate::icons::Icon::Menu,
                        text_colour,
                    );
                    // Named after its server: with two servers a screen reader
                    // otherwise reads the same tooltip twice (item 327).
                    response
                        .accessible_name(format!("{}: {}", server.name, tooltip))
                        .qt_tooltip(tooltip);
                });

                if self.model.settings.disconnect_mode != "hidden" {
                    let text = if server.connected {
                        "Disconnect"
                    } else {
                        "Connect"
                    };
                    let button =
                        style::small_button(text, rgba(60, 60, 60, 200), style::ROW_TEXT, 9.0);
                    if ui
                        .add(button)
                        .accessible_name(format!("{text} {}", server.name))
                        .clicked()
                    {
                        if server.connected {
                            if self.model.settings.disconnect_mode == "ask" {
                                self.dialog = Some(Dialog::Confirm {
                                    title: "Disconnect?".into(),
                                    text: format!(
                                        "Are you sure you want to disconnect from {}?",
                                        server.name
                                    ),
                                    then: Pending::Disconnect(server.name.clone()),
                                });
                            } else {
                                host.disconnect(&server.name);
                            }
                        } else {
                            host.connect(&server.name);
                        }
                    }
                }

                let media = if server.connected && self.model.media_received(&server.name) {
                    style::GREEN
                } else {
                    style::RED
                };
                style::dot(ui, media).qt_tooltip("Media Data");
                style::dot(
                    ui,
                    if server.connected {
                        style::GREEN
                    } else {
                        style::RED
                    },
                )
                .qt_tooltip("AMCP Connection");
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&server.name)
                                .size(10.0)
                                .color(style::ROW_TEXT),
                        )
                        .truncate(),
                    );
                });
            });
        });
    }

    /// `rebuildChannelLockGrid`: a `QGridLayout` (top margin 4, spacing 2)
    /// with the names in a column as wide as the widest, and every channel
    /// column stretched to an equal share of the rest (at least 30 px). Each
    /// cell centres its lock button over its stopwatch button (spacing 1),
    /// at the sizes the theme's `QPushButton` rule leaves them
    /// ([`LockSizes`]).
    fn lock_grid(
        &mut self,
        ui: &mut egui::Ui,
        host: &mut dyn ServerStatusHost,
        servers: &[ServerInfo],
        now: i64,
    ) {
        let max_channels = servers.iter().map(|s| s.channels).max().unwrap_or(0);
        if max_channels <= 0 || servers.is_empty() {
            return;
        }
        let mut names: Vec<&str> = servers.iter().map(|s| s.name.as_str()).collect();
        names.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        let show_all = names.len() > 1;

        const SPACING: f32 = 2.0;
        const MIN_CHANNEL_WIDTH: f32 = 30.0;
        // The panel's content margins, left and right (5 px each).
        const PANEL_MARGINS: f32 = 10.0;
        let sizes = self.lock_sizes;
        let regular = egui::FontId::proportional(9.0);
        let bold = egui::FontId::new(9.0, style::bold_family(ui.ctx()));
        let text_width = |text: &str, font: &egui::FontId| {
            ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE))
                .size()
                .x
        };
        let mut name_width = text_width("Lock", &regular);
        for name in &names {
            name_width = name_width.max(text_width(name, &regular));
        }
        if show_all {
            name_width = name_width.max(text_width("All", &bold));
        }
        name_width = name_width.ceil();
        let label_height = ui.fonts_mut(|f| f.row_height(&regular)).ceil();

        // The grid's own spacing only, not egui's item spacing.
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(4.0);
        let left = ui.cursor().left();
        let width = ui.available_width();
        let channels = max_channels as f32;
        let column_min = MIN_CHANNEL_WIDTH.max(sizes.lock.x).max(sizes.timer.x);
        let column = ((width - name_width - SPACING * channels) / channels).max(column_min);
        self.grid_min_width = PANEL_MARGINS + name_width + channels * (column_min + SPACING);
        let column_left =
            |ch: i32| left + name_width + SPACING + (ch - 1) as f32 * (column + SPACING);

        // The header row: "Lock" and the channel numbers, centred.
        let (row, _) =
            ui.allocate_exact_size(egui::vec2(width, label_height), egui::Sense::hover());
        painted_label(
            ui,
            egui::pos2(left, row.center().y),
            egui::Align2::LEFT_CENTER,
            "Lock",
            regular.clone(),
            style::DIM_TEXT,
        );
        for ch in 1..=max_channels {
            painted_label(
                ui,
                egui::pos2(column_left(ch) + column / 2.0, row.center().y),
                egui::Align2::CENTER_CENTER,
                &format!("Ch{ch}"),
                regular.clone(),
                style::DIM_TEXT,
            );
        }

        let cell_height = sizes.lock.y + 1.0 + sizes.timer.y;
        for name in &names {
            ui.add_space(SPACING);
            let (row, _) =
                ui.allocate_exact_size(egui::vec2(width, cell_height), egui::Sense::hover());
            painted_label(
                ui,
                egui::pos2(left, row.center().y),
                egui::Align2::LEFT_CENTER,
                name,
                regular.clone(),
                rgba(200, 200, 200, 180),
            );
            for ch in 1..=max_channels {
                let centre = column_left(ch) + column / 2.0;
                let lock_rect = egui::Rect::from_min_size(
                    egui::pos2(centre - sizes.lock.x / 2.0, row.top()),
                    sizes.lock,
                );
                let timer_rect = egui::Rect::from_min_size(
                    egui::pos2(centre - sizes.timer.x / 2.0, lock_rect.bottom() + 1.0),
                    sizes.timer,
                );
                let locked = host.is_channel_locked(name, ch);
                let timed = host.is_timed_lock(name, ch);
                let remaining = host.remaining_lock_seconds(name, ch);
                let (look, tooltip) = match self.model.frozen_phase(name, ch, now) {
                    Some(on) => {
                        let (look, tip) = frozen_look(ch, on);
                        (look, Some(tip))
                    }
                    None => (lock_look(locked, timed, remaining), None),
                };
                let mut response = lock_button(
                    ui,
                    lock_rect,
                    sizes.inset,
                    &look,
                    &format!("{name} channel {ch}"),
                );
                if let Some(tip) = tooltip {
                    response = response.qt_tooltip(tip);
                }
                if response.clicked() {
                    host.toggle_channel_lock(name, ch);
                }
                let (fill, text, border) = if timed {
                    (
                        rgba(200, 150, 30, 180),
                        Color32::WHITE,
                        rgba(220, 170, 50, 200),
                    )
                } else {
                    (
                        rgba(50, 50, 50, 180),
                        rgba(120, 120, 120, 200),
                        rgba(70, 70, 70, 200),
                    )
                };
                // `small()`: no minimum of the theme's interact height, so a
                // 16 px stopwatch stays 16 px.
                let stopwatch = egui::Button::new("")
                    .small()
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0, border))
                    .corner_radius(3);
                let stopwatch = ui
                    .put(timer_rect, stopwatch)
                    .accessible_name(format!("{name} channel {ch}: timed lock"));
                // The ⏱ at the style's 10 px, centred.
                let glyph = 10.0_f32.min(timer_rect.height() - 2.0);
                crate::icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(timer_rect.center(), egui::vec2(glyph, glyph)),
                    crate::icons::Icon::Stopwatch,
                    text,
                );
                if stopwatch.clicked() {
                    self.dialog = Some(Dialog::TimedLock {
                        server: name.to_string(),
                        channel: ch,
                        minutes: 5,
                    });
                }
            }
        }

        // The "All" row: global locks, no timed lock.
        if show_all {
            ui.add_space(SPACING);
            let (row, _) =
                ui.allocate_exact_size(egui::vec2(width, sizes.lock.y), egui::Sense::hover());
            painted_label(
                ui,
                egui::pos2(left, row.center().y),
                egui::Align2::LEFT_CENTER,
                "All",
                bold.clone(),
                rgba(200, 200, 200, 180),
            );
            for ch in 1..=max_channels {
                let look = lock_look(host.is_global_locked(ch), false, 0);
                let centre = column_left(ch) + column / 2.0;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(centre - sizes.lock.x / 2.0, row.top()),
                    sizes.lock,
                );
                if lock_button(
                    ui,
                    rect,
                    sizes.inset,
                    &look,
                    &format!("All servers channel {ch}"),
                )
                .clicked()
                {
                    host.toggle_global_channel_lock(ch);
                }
            }
        }
    }

    fn dialogs(&mut self, ui: &mut egui::Ui, host: &mut dyn ServerStatusHost) {
        let ctx = ui.ctx().clone();
        if let Some(warning) = self.model.warnings.first().cloned() {
            // QMessageBox::warning(title, text): OK, Enter and Esc close it.
            use caspar_common::button_box::MessageSpec;
            let id = ui.scope_id().with("warning");
            let w = warning.clone();
            if caspar_common::dialog::message_box(&ctx, id, || {
                MessageSpec::warning(w.title, w.text)
            })
            .is_some()
            {
                self.model.warnings.remove(0);
            }
            return;
        }

        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        match dialog {
            Dialog::Confirm { title, text, then } => {
                // QMessageBox::question(title, text, Yes | No); Esc is No.
                use caspar_common::button_box::{MessageSpec, StandardButton};
                let id = ui.scope_id().with("confirm");
                let answer = caspar_common::dialog::message_box(&ctx, id, || {
                    MessageSpec::question(
                        title,
                        text,
                        &[StandardButton::Yes, StandardButton::No],
                        None,
                    )
                })
                .map(|a| a.is(StandardButton::Yes));
                if let Some(yes) = answer {
                    self.dialog = None;
                    if yes {
                        match then {
                            Pending::Disconnect(server) => host.disconnect(&server),
                            Pending::Process(server, action) => self.run(host, &server, action),
                        }
                    }
                }
            }
            Dialog::TimedLock {
                server,
                channel,
                mut minutes,
            } => {
                // QInputDialog::getInt: the spin box has focus, Enter is OK,
                // Esc cancels.
                let answer = caspar_common::dialog::input_box(
                    &ctx,
                    ui.scope_id().with("timed-lock"),
                    "Timed Channel Lock",
                    &format!("Lock Ch{channel} for how many minutes?"),
                    |ui| {
                        let width = ui.available_width();
                        ui.add(
                            caspar_widgets::SpinBox::new(&mut minutes)
                                .range(1..=120)
                                .width(width),
                        )
                    },
                );
                match answer {
                    Some(true) => {
                        self.dialog = None;
                        host.set_timed_channel_lock(&server, channel, minutes * 60);
                    }
                    Some(false) => self.dialog = None,
                    None => {
                        self.dialog = Some(Dialog::TimedLock {
                            server,
                            channel,
                            minutes,
                        })
                    }
                }
            }
        }
    }
}

/// `what` names the server and channel for a screen reader.
fn lock_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    inset: egui::Margin,
    look: &LockLook,
    what: &str,
) -> egui::Response {
    let mut chars = look.text.chars();
    let icon = match (chars.next(), chars.next()) {
        (Some(c), None) => crate::icons::Icon::for_glyph(c),
        _ => None,
    };
    let button = egui::Button::new("")
        .small()
        .fill(look.fill)
        .stroke(egui::Stroke::new(1.0, look.border))
        .corner_radius(3);
    // Exactly the size the grid gives it: egui would grow a button to the
    // theme's interact height.
    let response = ui.put(rect, button);
    // Qt centres the text in the content box (inside the theme's padding and
    // border) and clips it there, without wrapping: a timed lock's "5:00" in
    // a 28 px button shows as ":0".
    let content = rect - inset;
    let painter = ui
        .painter()
        .with_clip_rect(content.intersect(ui.clip_rect()));
    if let Some(icon) = icon {
        let glyph = (look.font_size as f32 + 1.0).min(rect.height() - 4.0);
        crate::icons::paint(
            &painter,
            egui::Rect::from_center_size(content.center(), egui::vec2(glyph, glyph)),
            icon,
            look.text_colour,
        );
    } else {
        painter.text(
            content.center(),
            egui::Align2::CENTER_CENTER,
            &look.text,
            egui::FontId::new(look.font_size as f32, style::bold_family(ui.ctx())),
            look.text_colour,
        );
    }
    // The button shows an icon or a count down: say whose lock it is too.
    let state = match look.text.as_str() {
        "\u{1F512}" => "locked".to_string(),
        "\u{1F513}" => "unlocked".to_string(),
        other => format!("locked, {other}"),
    };
    response.accessible_name(format!("{what}: {state}"))
}

/// Paints `text` at `pos` (aligned by `align`) and puts it in the
/// accessibility tree as a label, as the original's QLabel is.
fn painted_label(
    ui: &egui::Ui,
    pos: egui::Pos2,
    align: egui::Align2,
    text: &str,
    font: egui::FontId,
    colour: Color32,
) {
    let rect = ui.painter().text(pos, align, text, font, colour);
    // A text and its row: unique even for a server called "All".
    let id = ui.scope_id().with(("painted-label", text, pos.y as i32));
    ui.interact(rect, id, egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// A name, a light and a button: returns whether the button was clicked.
fn status_row(ui: &mut egui::Ui, row: &StatusRow) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = style::small_button(
                row.button.clone(),
                rgba(60, 60, 60, 200),
                style::ROW_TEXT,
                9.0,
            );
            clicked = ui.add_enabled(row.button_enabled, button).clicked();
            style::dot(ui, row.light.colour());
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(RichText::new(&row.label).size(10.0).color(style::ROW_TEXT))
                        .truncate(),
                );
            });
        });
    })
    .response
    .qt_tooltip(&row.tooltip);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn cache_row_says_what_the_cache_is_doing() {
        assert_eq!(
            cache_row(CacheStatus {
                enabled: false,
                ..Default::default()
            }),
            None
        );
        let off = cache_row(CacheStatus {
            enabled: true,
            listening: false,
            bypassing: false,
            port: 3000,
        })
        .unwrap();
        assert_eq!(
            (
                off.light,
                off.label.as_str(),
                off.button.as_str(),
                off.button_enabled
            ),
            (Light::Red, "Cache 3000", "Off", false)
        );
        assert!(off.tooltip.contains("not listening on port 3000"));
        let bypass = cache_row(CacheStatus {
            enabled: true,
            listening: true,
            bypassing: true,
            port: 3000,
        })
        .unwrap();
        assert_eq!(
            (bypass.light, bypass.label.as_str(), bypass.button.as_str()),
            (Light::Amber, "Cache 3000  bypass", "Serve")
        );
        let serving = cache_row(CacheStatus {
            enabled: true,
            listening: true,
            bypassing: false,
            port: 3001,
        })
        .unwrap();
        assert_eq!(
            (
                serving.light,
                serving.label.as_str(),
                serving.button.as_str()
            ),
            (Light::Green, "Cache 3001", "Bypass")
        );
    }

    #[test]
    fn relay_row_reads_relative_time() {
        assert_eq!(ago(0), "just now");
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(60), "1m ago");
        assert_eq!(ago(3599), "59m ago");
        assert_eq!(ago(7200), "2h ago");

        let mut status = RelayStatus {
            enabled: true,
            is_github: true,
            source_label: "owner/repo".into(),
            ..Default::default()
        };
        let never = relay_row(&status).unwrap();
        assert_eq!(
            (never.light, never.label.as_str()),
            (Light::Grey, "GitHub not checked yet")
        );
        assert_eq!(
            never.tooltip,
            "Pulling from owner/repo.\nNothing has been checked since this client started."
        );

        status.seconds_since_last_run = Some(540);
        status.last_check_ok = false;
        status.last_summary = "3 templates".into();
        let failed = relay_row(&status).unwrap();
        assert_eq!(
            (failed.light, failed.label.as_str()),
            (Light::Red, "GitHub 9m ago")
        );
        assert_eq!(
            failed.tooltip,
            "Pulling from owner/repo.\nLast check 9m ago: 3 templates."
        );

        status.busy = true;
        status.is_github = false;
        let busy = relay_row(&status).unwrap();
        assert_eq!(
            (busy.light, busy.label.as_str(), busy.button_enabled),
            (Light::Amber, "Relay checking", false)
        );
    }

    #[test]
    fn lock_sizes_follow_the_push_button_rule() {
        // Flat's rule, measured in the C++ panel: both buttons 77 x 23.
        let flat = PushButtonRule {
            min_width: Some(55.0),
            max_width: None,
            min_height: Some(14.0),
            max_height: Some(14.0),
            padding: [10.0, 10.0, 3.0, 4.0],
            border: 1.0,
        };
        let sizes = LockSizes::for_rule(&flat);
        assert_eq!(sizes.lock, egui::vec2(77.0, 23.0));
        assert_eq!(sizes.timer, egui::vec2(77.0, 23.0));
        assert_eq!(sizes.mode_height, 23.0);
        // Curve and Light: padding and border but no box lengths, so the
        // code's fixed sizes, with the text inset by the padding.
        let curve = PushButtonRule {
            padding: [10.0, 10.0, 3.0, 4.0],
            border: 1.0,
            ..PushButtonRule::default()
        };
        let sizes = LockSizes::for_rule(&curve);
        assert_eq!(sizes.lock, egui::vec2(28.0, 20.0));
        assert_eq!(sizes.timer, egui::vec2(28.0, 16.0));
        assert_eq!(sizes.inset.left, 11);
        assert_eq!(sizes.mode_height, 24.0);
    }

    #[test]
    fn lock_buttons() {
        assert_eq!(lock_look(true, true, 125).text, "2:05");
        assert_eq!(
            lock_look(true, true, 0).text,
            "\u{1F512}",
            "a timed lock at zero shows as a lock"
        );
        assert_eq!(lock_look(false, false, 0).text, "\u{1F513}");
    }

    #[test]
    fn pvw_and_step_colours() {
        assert_eq!(
            lighten(Color32::from_rgb(200, 150, 0), 55),
            Color32::from_rgb(255, 205, 55)
        );
        let (fill, _) = pvw_look(true, false, None);
        assert_eq!(fill, Color32::from_rgba_unmultiplied(200, 150, 0, 200));
        let (fill, _) = pvw_look(false, true, None);
        assert_eq!(fill, Color32::from_rgba_unmultiplied(255, 205, 55, 200));
        let (fill, _) = step_look(true, Some(Color32::from_rgb(1, 2, 3)));
        assert_eq!(fill, Color32::from_rgba_unmultiplied(1, 2, 3, 200));
        assert_eq!(pvw_look(false, false, None).0, step_look(false, None).0);
    }

    #[test]
    fn refusals_explain_an_empty_library() {
        assert!(refusal_text(501, " 501 CLS FAILED\r\n")
            .starts_with("501 CLS FAILED - the server cannot scan"));
        assert_eq!(refusal_text(404, "404 PLAY FAILED"), "404 PLAY FAILED");
        assert_eq!(refusal_text(501, "501 PLAY FAILED"), "501 PLAY FAILED");
    }

    #[test]
    fn standing_refusals_show_clear_and_recheck() {
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        m.command_failed("A", 200, "200 OK", 0);
        assert!(
            m.failure_banner(false).is_none(),
            "below 400 is not a refusal"
        );

        m.command_failed("A", 501, "501 CLS FAILED", 1000);
        let (banner, _) = m.failure_banner(true).unwrap();
        assert!(banner.starts_with("A: 501 CLS FAILED - "));
        assert!(m.due_rechecks(30_999).is_empty());
        assert_eq!(
            m.due_rechecks(31_000),
            vec![("A".to_string(), "CLS".to_string())]
        );
        assert!(
            m.due_rechecks(31_001).is_empty(),
            "and then not for another 30 s"
        );

        m.listing_succeeded("A", "CLS", 40_000);
        assert!(m.failure_banner(false).is_none());
        assert!(m.media_received("A"));
        assert!(
            m.due_rechecks(100_000).is_empty(),
            "nothing standing, nothing asked"
        );

        m.connection_changed("A", false);
        assert!(
            !m.media_received("A"),
            "a lost connection loses its media light"
        );
    }

    #[test]
    fn removed_servers_take_their_refusals() {
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        m.command_failed("A", 501, "501 TLS FAILED", 0);
        m.servers_changed(&["B".to_string()], 0);
        assert!(m.failure_banner(false).is_none());
    }

    #[test]
    fn frozen_channels_flash_after_the_first_half_period() {
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        m.set_frozen(vec![("A".into(), 2)], 1000);
        assert_eq!(m.frozen_phase("A", 2, 1000), None);
        assert_eq!(m.frozen_phase("A", 2, 1500), Some(true));
        assert_eq!(m.frozen_phase("A", 2, 2000), Some(false));
        assert_eq!(m.frozen_phase("A", 1, 1500), None);
        assert_eq!(
            frozen_look(2, true).1,
            "A clip on channel 2 is frozen: its time has not moved for three seconds."
        );
        m.set_frozen(vec![], 3000);
        assert!(!m.is_flashing());
    }

    #[test]
    fn settings() {
        let s = ServerStatusSettings::from_config("", "false", "", "false", "");
        assert!(
            s.show_pvw
                && !s.show_servers
                && s.show_channel_locks
                && !s.show_step
                && s.disconnect_mode == "ask"
        );
    }

    /// A fake process table.
    #[derive(Default)]
    struct Fake {
        supported: bool,
        files: Vec<String>,
        running: RefCell<Vec<Running>>,
        refuse: Vec<u32>,
        started: RefCell<Vec<String>>,
        start_fails: bool,
    }

    impl ProcessControl for Fake {
        fn supported(&self) -> bool {
            self.supported
        }
        fn scanner_path_for(&self, server: &str) -> String {
            format!(
                "{}/scanner.exe",
                server.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
            )
        }
        fn running_named(&self, file_name: &str) -> Vec<Running> {
            self.running
                .borrow()
                .iter()
                .filter(|r| r.path.is_empty() || r.path.ends_with(file_name))
                .cloned()
                .collect()
        }
        fn running_from(&self, executable: &str) -> Vec<u32> {
            self.running
                .borrow()
                .iter()
                .filter(|r| r.path == executable)
                .map(|r| r.pid)
                .collect()
        }
        fn same_path(&self, left: &str, right: &str) -> bool {
            left.eq_ignore_ascii_case(right)
        }
        fn is_file(&self, path: &str) -> bool {
            self.files.iter().any(|f| f == path)
        }
        fn is_running(&self, pid: u32) -> bool {
            self.running.borrow().iter().any(|r| r.pid == pid)
        }
        fn terminate(&self, pid: u32) -> bool {
            if self.refuse.contains(&pid) {
                return false;
            }
            self.running.borrow_mut().retain(|r| r.pid != pid);
            true
        }
        fn start_detached(&self, executable: &str) -> bool {
            self.started.borrow_mut().push(executable.to_string());
            !self.start_fails
        }
    }

    const SERVER: &str = "C:/caspar/casparcg.exe";
    const SCANNER: &str = "C:/caspar/scanner.exe";

    fn notes(menu: &[MenuItem]) -> Vec<String> {
        menu.iter()
            .filter_map(|i| {
                if let MenuItem::Note(n) = i {
                    Some(n.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    fn enabled(menu: &[MenuItem], action: ProcessAction) -> bool {
        menu.iter()
            .any(|i| matches!(i, MenuItem::Action { action: a, enabled: true, .. } if *a == action))
    }

    #[test]
    fn process_tooltip_names_a_newer_release() {
        assert_eq!(
            process_tooltip(None, "2.4.0"),
            "Start, stop or restart this server and its scanner"
        );
        assert_eq!(
            process_tooltip(Some("2.5.0"), "2.4.0"),
            "Start, stop or restart this server and its scanner.\n\nCasparCG Server 2.5.0 is out; this server runs 2.4.0."
        );
    }

    #[test]
    fn process_menu_without_an_executable() {
        let fake = Fake::default();
        let menu = process_menu(&fake, false, None, None);
        assert_eq!(
            notes(&menu),
            vec![
                "No server executable is set for this server.",
                "Set it in Settings \u{2192} Servers."
            ]
        );
        assert!(
            menu.contains(&MenuItem::EditConfig)
                && menu.contains(&MenuItem::Download { enabled: false })
        );
        assert_eq!(
            notes(&process_menu(&fake, true, Some(SERVER), None)),
            vec!["Working on it..."]
        );
    }

    #[test]
    fn process_menu_reports_what_is_running() {
        let fake = Fake {
            supported: true,
            files: vec![SERVER.into(), SCANNER.into()],
            running: RefCell::new(vec![
                Running {
                    pid: 1,
                    path: SERVER.into(),
                },
                Running {
                    pid: 2,
                    path: String::new(),
                },
            ]),
            ..Default::default()
        };
        let menu = process_menu(&fake, false, Some(SERVER), Some(("2.5.0", "2.4.0")));
        let notes = notes(&menu);
        assert_eq!(notes[0], "The server is running");
        assert_eq!(notes[1], "The scanner is running as another user or as a service, and cannot be controlled from here");
        assert_eq!(
            notes[2],
            "CasparCG Server 2.5.0 is out (this server runs 2.4.0)"
        );
        assert!(
            enabled(&menu, ProcessAction::StopServer)
                && !enabled(&menu, ProcessAction::StartServer)
        );
        assert!(
            !enabled(&menu, ProcessAction::StartScanner),
            "an unreadable scanner may be this one: no second start"
        );
    }

    #[test]
    fn process_menu_when_files_are_missing_or_not_findable() {
        let fake = Fake {
            supported: false,
            files: vec![SERVER.into()],
            ..Default::default()
        };
        let menu = process_menu(&fake, false, Some(SERVER), None);
        assert_eq!(
            notes(&menu),
            vec![
                "Stopping and restarting work on Windows only, for now",
                "No scanner.exe beside the server"
            ]
        );
        assert!(enabled(&menu, ProcessAction::StartServer));
        let fake = Fake {
            supported: true,
            ..Default::default()
        };
        assert_eq!(
            notes(&process_menu(&fake, false, Some(SERVER), None))[0],
            format!("Not found: {}", fake.native_separators(SERVER))
        );
    }

    // difference: panel-status/process-menu-actions
    #[test]
    fn confirmations() {
        assert_eq!(confirmation(ProcessAction::StartScanner, "A", SERVER), None);
        let (title, text) =
            confirmation(ProcessAction::StartServer, "A", "C:\\caspar\\casparcg.exe").unwrap();
        assert_eq!(title, "Start Server");
        assert_eq!(text, "Start CasparCG server 'A'?\n\nC:\\caspar\\casparcg.exe\n\nIts scanner is started with it if it is not running.");
        assert_eq!(
            confirmation(ProcessAction::RestartScanner, "A", "")
                .unwrap()
                .1,
            "Restart the scanner of 'A'?"
        );
    }

    // difference: panel-status/no-stand-ins-left
    #[test]
    fn starting_a_server_starts_its_scanner_too() {
        let fake = Fake {
            supported: true,
            files: vec![SERVER.into(), SCANNER.into()],
            ..Default::default()
        };
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        let outcome = m.run_process_action(&fake, "A", Some(SERVER), ProcessAction::StartServer, 0);
        assert_eq!(
            *fake.started.borrow(),
            vec![SCANNER.to_string(), SERVER.to_string()]
        );
        assert_eq!(outcome.reconnect_server.as_deref(), Some("A"));
        assert!(m.warnings.is_empty());
    }

    #[test]
    fn a_failed_start_is_reported() {
        let fake = Fake {
            supported: true,
            files: vec![SERVER.into(), SCANNER.into()],
            start_fails: true,
            ..Default::default()
        };
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        m.run_process_action(&fake, "A", Some(SERVER), ProcessAction::StartServer, 0);
        assert_eq!(m.warnings[0].title, "Not Started");
        assert_eq!(
            m.warnings[0].text,
            // QDir::toNativeSeparators.
            format!("scanner.exe did not start: {SCANNER}\ncasparcg.exe did not start: {SERVER}")
                .replace('/', std::path::MAIN_SEPARATOR_STR)
        );
    }

    #[test]
    fn restart_waits_for_the_stop_then_starts() {
        let fake = Fake {
            supported: true,
            files: vec![SERVER.into(), SCANNER.into()],
            running: RefCell::new(vec![
                Running {
                    pid: 1,
                    path: SERVER.into(),
                },
                Running {
                    pid: 5,
                    path: SCANNER.into(),
                },
            ]),
            ..Default::default()
        };
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        let outcome =
            m.run_process_action(&fake, "A", Some(SERVER), ProcessAction::RestartServer, 0);
        assert_eq!(outcome, RunOutcome::default());
        assert_eq!(m.busy_text("A"), Some("Stopping..."));
        assert_eq!(
            m.run_process_action(&fake, "A", Some(SERVER), ProcessAction::StopServer, 10),
            RunOutcome::default(),
            "a second click waits"
        );

        assert_eq!(
            m.poll_stops(&fake, 100),
            RunOutcome::default(),
            "polled every 200 ms"
        );
        let outcome = m.poll_stops(&fake, 200);
        assert_eq!(outcome.start_server_for.as_deref(), Some("A"));
        assert!(!m.is_busy("A"));
        assert!(m.finish_restart(&fake, SERVER, false));
        assert_eq!(
            *fake.started.borrow(),
            vec![SERVER.to_string()],
            "the scanner was still running"
        );
    }

    #[test]
    fn a_process_that_will_not_stop_is_reported_and_nothing_starts() {
        let fake = Fake {
            supported: true,
            files: vec![SERVER.into()],
            running: RefCell::new(vec![Running {
                pid: 1,
                path: SERVER.into(),
            }]),
            refuse: vec![1],
            ..Default::default()
        };
        let mut m = ServerStatusModel::new(ServerStatusSettings::default());
        let outcome =
            m.run_process_action(&fake, "A", Some(SERVER), ProcessAction::RestartServer, 0);
        assert_eq!(outcome.start_server_for, None);
        assert_eq!(
            m.warnings[0],
            Warning {
                title: "Not Stopped".into(),
                text: refused_to_stop("The server")
            }
        );
    }
}
