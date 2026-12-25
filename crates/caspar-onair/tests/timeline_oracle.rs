//! The autoplay timeline oracle (work item 205): random rundowns - groups,
//! AutoPlay chains, group loops, Auto-Loop, delays and durations in frames
//! and in milliseconds, autoplay gateways - played by the original C++
//! rundown and by this crate's [`Player`], and the AMCP each server receives
//! compared command for command and millisecond for millisecond.
//!
//! The C++ side is `oracle/autoplay` (`autoplay_oracle`): the original
//! `RundownTreeWidget` and its item widgets, unchanged, built headless, on a
//! clock the oracle moves, against two servers in the same process. The
//! server that plays ("Studio A") reports what it plays over OSC every
//! 200 ms, the way the client's OSC listener hands it on. The oracle writes a
//! transcript: each step it took (`do`), each OSC message it dispatched
//! (`osc`) and each command a server read (`amcp`), in the order they
//! happened. See `oracle/autoplay/README.md`.
//!
//! This test replays the transcript's steps and OSC messages on the
//! [`Player`] at the same milliseconds - the timers due by then first, as the
//! oracle's event loop runs them - and compares what the player sends with
//! the transcript's `amcp` lines, server by server. The OSC is the oracle's,
//! not simulated again here: as long as both clients have sent the same
//! commands, the server reports the same things to both, and the first
//! command that differs is the failure.
//!
//! Two runs:
//!
//! - `golden_timelines_match_the_original`: `tests/golden/timeline.cases`
//!   and the transcript the oracle wrote for them
//!   (`tests/golden/timeline.transcript`, original commit in
//!   `tests/golden/timeline.ORIGINAL_COMMIT`). Always runs.
//! - `random_timelines_match_the_oracle`: fresh random cases through the
//!   compiled oracle. Without one it says so and passes:
//!
//! ```text
//! oracle/autoplay/build.sh /path/to/casparcg-client
//! AUTOPLAY_ORACLE=oracle/autoplay/build/autoplay_oracle \
//!     cargo test -p caspar-onair --test timeline_oracle
//! ```
//!
//! The same two runs again with servers restarting mid-show (work item 325):
//! `golden_restarts_match_the_original` (`tests/golden/restart.*`) and
//! `random_restarts_match_the_oracle`. The oracle's `down`/`up` steps stop
//! and restart a server; its `state` lines say when the original saw the
//! connection go and come back, which the replay gives the player as each
//! target's `connected`, and `check_reconnects` holds against the reconnect
//! rule the port's connection follows.
//!
//! `DIFF_CASES` sets the number of cases (default 40), `DIFF_SEED` replays a
//! run (printed on failure), `AUTOPLAY_CASES=<file>` runs the cases in a
//! file instead (a failure prints each case's text) and `DIFF_REQUIRE_ORACLE=1` turns a missing
//! oracle into a failure (CI). `regenerate_golden` (ignored; build.sh runs
//! it) rewrites the golden files from the oracle.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use caspar_commands::Command;

#[path = "timeline_oracle/edits.rs"]
mod edits;
use caspar_onair::{osc, Env, Event, MovieOscMessage, Player, Settings};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{
    ActionSource, CommandRundown, Host, ItemId, PlayoutType, RundownCommand, TriggerBanks,
};

/// Wider random shows and the shrinker (work item 348).
#[path = "timeline_oracle/shows.rs"]
mod shows;

const MAIN: &str = "Studio A";
const BACKUP: &str = "Backup";
/// Both servers' address, as the client resolves it.
const ADDRESS: &str = "127.0.0.1";

// ---------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------

/// One case: a rundown, the settings, what the operator does and when.
#[derive(Clone, Debug, Default)]
struct Case {
    name: String,
    delay_type: String,
    duration_unit: String,
    /// The rundown file, on one line.
    xml: String,
    /// `(ms, action, row)`; a row is its path of indexes, `"1.0"`.
    steps: Vec<(u64, String, String)>,
    end: u64,
}

impl Case {
    fn write(&self, out: &mut String) {
        let _ = writeln!(out, "case {}", self.name);
        let _ = writeln!(out, "units {} {}", self.delay_type, self.duration_unit);
        let _ = writeln!(out, "xml {}", self.xml);
        for (at, action, row) in &self.steps {
            let _ = writeln!(out, "at {at} {action} {row}");
        }
        let _ = writeln!(out, "end {}", self.end);
    }
}

fn parse_cases(text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut current = Case::default();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "case" => {
                current = Case {
                    name: rest.trim().to_string(),
                    ..Case::default()
                }
            }
            "units" => {
                let mut units = rest.split(' ');
                current.delay_type = units.next().unwrap_or_default().to_string();
                current.duration_unit = units.next().unwrap_or_default().to_string();
            }
            "xml" => current.xml = rest.to_string(),
            "at" => {
                // The row and, for an edit, what follows it.
                let mut words = rest.splitn(3, ' ');
                let at = words.next().unwrap().parse().unwrap();
                let action = words.next().unwrap().to_string();
                let row = words.next().unwrap_or_default().to_string();
                current.steps.push((at, action, row));
            }
            "end" => {
                current.end = rest.trim().parse().unwrap();
                cases.push(std::mem::take(&mut current));
            }
            _ => {}
        }
    }
    cases
}

// ---------------------------------------------------------------------------
// Random rundowns
// ---------------------------------------------------------------------------

/// splitmix64: small, seedable, the same on every platform.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// `lo..=hi`.
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo + 1)
    }
    /// True `percent` times in a hundred.
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() % items.len() as u64) as usize]
    }
}

const COMMON: &str =
    "<allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>\
<remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>";

/// A number of frames or milliseconds, whichever `unit` says, for about
/// `frames` frames at 25 fps.
fn amount(unit: &str, frames: u64, rng: &mut Rng) -> u64 {
    if unit == "Frames" {
        frames
    } else {
        // Not always a whole frame.
        frames * 40 + rng.range(0, 39)
    }
}

struct Generator<'a> {
    rng: &'a mut Rng,
    delay_type: String,
    duration_unit: String,
    serial: u32,
    /// The paths of every row, for the steps.
    rows: Vec<String>,
    /// The paths of the top-level rows.
    top: Vec<String>,
}

impl Generator<'_> {
    fn delay(&mut self) -> u64 {
        if self.rng.chance(30) {
            let frames = self.rng.range(1, 40);
            amount(&self.delay_type.clone(), frames, self.rng)
        } else {
            0
        }
    }

    fn duration(&mut self, percent: u64, frames: (u64, u64)) -> u64 {
        if self.rng.chance(percent) {
            let frames = self.rng.range(frames.0, frames.1);
            amount(&self.duration_unit.clone(), frames, self.rng)
        } else {
            0
        }
    }

    /// The file's Auto-Loop: always off. The original arms the Auto-Loop of
    /// every row read from a file with it on (`autoLoopChanged` is emitted
    /// while the row is read), so opening such a rundown plays those rows
    /// on its own; that is pinned apart in
    /// `opening_a_rundown_with_auto_loop_rows`. Auto-Loop is switched on here
    /// by an `autoloop` step instead, as the row's context menu does.
    fn auto_loop(&mut self) -> String {
        format!(
            "<autoloop>false</autoloop><autoloopdelay>{}</autoloopdelay>",
            self.rng.range(1, 4)
        )
    }

    fn movie(&mut self) -> String {
        self.serial += 1;
        let frames = self.rng.range(30, 220);
        let layer = if self.rng.chance(80) { 10 } else { 20 };
        let (transition, length) = if self.rng.chance(50) {
            ("CUT", 0)
        } else {
            ("MIX", self.rng.range(1, 15))
        };
        let delay = self.delay();
        let duration = self.duration(10, (25, 150));
        let looped = self.rng.chance(12);
        let auto_play = self.rng.chance(75);
        let auto_loop = self.auto_loop();
        format!(
            "<item><type>MOVIE</type><devicename>{MAIN}</devicename><label>Movie {n}</label>\
             <name>CLIPS/M{n}_{frames}</name><channel>1</channel><videolayer>{layer}</videolayer>\
             <delay>{delay}</delay><duration>{duration}</duration>{COMMON}\
             <transition>{transition}</transition><transitionDuration>{length}</transitionDuration>\
             <tween>Linear</tween><direction>RIGHT</direction><seek>0</seek><length>0</length>\
             <loop>{looped}</loop><freezeonload>false</freezeonload><triggeronnext>false</triggeronnext>\
             <autoplay>{auto_play}</autoplay>{auto_loop}<color>Transparent</color><timecode></timecode></item>",
            n = self.serial
        )
    }

    fn still(&mut self) -> String {
        self.serial += 1;
        let delay = self.delay();
        let duration = self.duration(70, (15, 120));
        let (transition, length) = if self.rng.chance(50) {
            ("CUT", 0)
        } else {
            ("MIX", self.rng.range(1, 15))
        };
        let auto_play = self.rng.chance(65);
        let auto_loop = self.auto_loop();
        format!(
            "<item><type>STILL</type><devicename>{MAIN}</devicename><label>Still {n}</label>\
             <name>STILLS/S{n}</name><channel>1</channel><videolayer>10</videolayer>\
             <delay>{delay}</delay><duration>{duration}</duration>{COMMON}\
             <transition>{transition}</transition><transitionDuration>{length}</transitionDuration>\
             <tween>Linear</tween><direction>RIGHT</direction><useauto>false</useauto>\
             <triggeronnext>false</triggeronnext><autoplay>{auto_play}</autoplay>{auto_loop}\
             <color>Transparent</color></item>",
            n = self.serial
        )
    }

    fn template(&mut self) -> String {
        self.serial += 1;
        let delay = self.delay();
        let duration = self.duration(60, (15, 120));
        let auto_play = self.rng.chance(50);
        let auto_loop = self.auto_loop();
        format!(
            "<item><type>TEMPLATE</type><devicename>{MAIN}</devicename><label>Strap {n}</label>\
             <name>STRAPS/LOWER_THIRD</name><channel>1</channel><videolayer>20</videolayer>\
             <delay>{delay}</delay><duration>{duration}</duration>{COMMON}\
             <flashlayer>1</flashlayer><invokes><invoke></invoke></invokes>\
             <invokehotkeyindex>0</invokehotkeyindex><invokelabels><invokelabel></invokelabel></invokelabels>\
             <usestoreddata>false</usestoreddata><useuppercasedata>false</useuppercasedata>\
             <triggeronnext>false</triggeronnext><autoplay>{auto_play}</autoplay>\
             <sendasjson>false</sendasjson><newlinebehavior>2</newlinebehavior>{auto_loop}\
             <templatedata><componentdata><id>f0</id><value>Strap {n}</value></componentdata></templatedata>\
             <color>Transparent</color></item>",
            n = self.serial
        )
    }

    /// An autoplay gateway entrance (`exit` None) or exit.
    fn gateway(&mut self, id: &str, exit: Option<&str>) -> String {
        let label = match exit {
            Some(exit) => format!("{id} {exit}"),
            None => format!("{id} entrance"),
        };
        format!(
            "<item><type>AUTOPLAYGATEWAY</type><label>{label}</label><channel>1</channel>\
             <videolayer>10</videolayer><delay>0</delay><duration>0</duration>{COMMON}\
             <gatewayid>{id}</gatewayid><isexit>{is_exit}</isexit><exitlabel>{exit_label}</exitlabel>\
             <selectedexitlabel>Exit A</selectedexitlabel><conditionenabled>false</conditionenabled>\
             <conditionoperator>0</conditionoperator><conditionhour>0</conditionhour>\
             <conditionminute>0</conditionminute><conditionsecond>0</conditionsecond>\
             <conditionexitlabel></conditionexitlabel></item>",
            is_exit = exit.is_some(),
            exit_label = exit.unwrap_or_default(),
        )
    }

    fn leaf(&mut self) -> String {
        match self.rng.range(0, 99) {
            0..=54 => self.movie(),
            55..=84 => self.still(),
            _ => self.template(),
        }
    }

    fn group(&mut self, path: &str, depth: u32) -> String {
        self.serial += 1;
        let n = self.serial;
        let count = self.rng.range(1, 5) as usize;
        let mut children: Vec<String> = Vec::new();
        for _ in 0..count {
            if depth == 0 && self.rng.chance(12) {
                children.push(String::new()); // an inner group, filled below
            } else {
                children.push(self.leaf());
            }
        }
        // A gateway pair: the entrance somewhere, its exit somewhere else.
        if self.rng.chance(20) && children.len() >= 2 {
            let id = format!("G{n}");
            let entrance = self.rng.range(0, children.len() as u64) as usize;
            let entrance_row = self.gateway(&id, None);
            children.insert(entrance, entrance_row);
            let exit = self.rng.range(0, children.len() as u64) as usize;
            let exit_row = self.gateway(&id, Some("Exit A"));
            children.insert(exit, exit_row);
        }
        let mut rows = String::new();
        for (i, child) in children.into_iter().enumerate() {
            let child_path = format!("{path}.{i}");
            if child.is_empty() {
                rows.push_str(&self.group(&child_path, depth + 1));
            } else {
                rows.push_str(&child);
                self.rows.push(child_path);
            }
        }
        self.rows.push(path.to_string());
        let auto_play = self.rng.chance(75);
        let looped = self.rng.chance(25);
        let expanded = self.rng.chance(75);
        format!(
            "<item><type>GROUP</type><label>Group {n}</label><expanded>{expanded}</expanded>\
             <channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration>{COMMON}\
             <notes></notes><autoplay>{auto_play}</autoplay><loop>{looped}</loop>\
             <autoloop>false</autoloop><autoloopdelay>5</autoloopdelay><color>Transparent</color>\
             <items>{rows}</items></item>"
        )
    }
}

const UNITS: &[(&str, &str)] = &[
    ("Frames", "Frames"),
    ("Milliseconds", "Milliseconds"),
    ("Frames", "Milliseconds"),
    ("Milliseconds", "Frames"),
];

fn random_case(name: String, rng: &mut Rng) -> Case {
    let (delay_type, duration_unit) = *rng.pick(UNITS);
    let mut generator = Generator {
        rng,
        delay_type: delay_type.to_string(),
        duration_unit: duration_unit.to_string(),
        serial: 0,
        rows: Vec::new(),
        top: Vec::new(),
    };
    let top = generator.rng.range(1, 4);
    let mut rows = String::new();
    for i in 0..top {
        let path = i.to_string();
        if generator.rng.chance(55) {
            rows.push_str(&generator.group(&path, 0));
        } else {
            rows.push_str(&generator.leaf());
            generator.rows.push(path.clone());
        }
        generator.top.push(path);
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>\
         <allowremotetriggering>false</allowremotetriggering>{rows}</items>"
    );

    let end = 24_000;
    let first = generator.rng.pick(&generator.top).clone();
    let mut steps = vec![(0, "play".to_string(), first)];
    // Auto-Loop switched on for a row or two, before or while it plays.
    let loops = if generator.rng.chance(30) {
        generator.rng.range(1, 2)
    } else {
        0
    };
    // The same row may be switched on twice: a loop already counting down
    // restarts its countdown, as in the original.
    for _ in 0..loops {
        let at = generator.rng.range(0, end / 2);
        let row = generator.rng.pick(&generator.rows).clone();
        steps.push((at, "autoloop".to_string(), row));
    }
    for _ in 0..generator.rng.range(0, 3) {
        let at = generator.rng.range(1, end - 4_000);
        let action = generator
            .rng
            .pick(&["play", "play", "stop", "next", "playnow"])
            .to_string();
        let row = generator.rng.pick(&generator.rows).clone();
        steps.push((at, action, row));
    }
    steps.sort_by_key(|step| step.0);
    Case {
        name,
        delay_type: delay_type.to_string(),
        duration_unit: duration_unit.to_string(),
        xml,
        steps,
        end,
    }
}

// ---------------------------------------------------------------------------
// The transcript
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Arg {
    F(f32),
    S(String),
}

#[derive(Clone, Debug)]
enum Line {
    Do {
        at: u64,
        action: String,
        row: String,
    },
    Osc {
        at: u64,
        path: String,
        args: Vec<Arg>,
    },
    /// A server's connection went down or came back (the original's
    /// `connectionStateChanged`).
    State { at: u64, server: String, up: bool },
}

#[derive(Debug, Default)]
struct Transcript {
    /// Steps and OSC, in the order the oracle took them.
    lines: Vec<Line>,
    /// What each server read: `(ms, command)`.
    amcp: BTreeMap<String, Vec<(u64, String)>>,
    /// Commands read before the case began.
    pre: Vec<String>,
}

fn parse_transcripts(text: &str) -> BTreeMap<String, Transcript> {
    let mut all = BTreeMap::new();
    let mut name = String::new();
    let mut current = Transcript::default();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "case" => {
                name = rest.to_string();
                current = Transcript::default();
            }
            "end" => {
                all.insert(name.clone(), std::mem::take(&mut current));
            }
            "do" => {
                let mut words = rest.splitn(3, ' ');
                current.lines.push(Line::Do {
                    at: words.next().unwrap().parse().unwrap(),
                    action: words.next().unwrap().to_string(),
                    row: words.next().unwrap_or_default().to_string(),
                });
            }
            "osc" => {
                let mut words = rest.split(' ');
                let at = words.next().unwrap().parse().unwrap();
                let path = words.next().unwrap().to_string();
                let args = words
                    .map(|arg| match arg.split_once(':') {
                        Some(("f", value)) => Arg::F(value.parse().unwrap()),
                        Some((_, value)) => Arg::S(value.to_string()),
                        None => Arg::S(arg.to_string()),
                    })
                    .collect();
                current.lines.push(Line::Osc { at, path, args });
            }
            "amcp" => {
                let (at, rest) = rest.split_once(' ').unwrap();
                // The server's name has a space in it; the command follows.
                let server = if rest.starts_with(MAIN) { MAIN } else { BACKUP };
                let command = rest[server.len()..].trim_start();
                current
                    .amcp
                    .entry(server.to_string())
                    .or_default()
                    .push((at.parse().unwrap(), command.to_string()));
            }
            "pre" => current.pre.push(rest.to_string()),
            "state" => {
                let mut words = rest.split(' ');
                let at = words.next().unwrap().parse().unwrap();
                let server = match words.next() {
                    Some("backup") => BACKUP,
                    _ => MAIN,
                };
                let up = words.next() == Some("up");
                current.lines.push(Line::State {
                    at,
                    server: server.to_string(),
                    up,
                });
            }
            _ => {}
        }
    }
    all
}

// ---------------------------------------------------------------------------
// The port, on a counted clock
// ---------------------------------------------------------------------------

struct Studio {
    settings: Settings,
    /// Each server's `CasparDevice::isConnected()` as the original saw it
    /// (the transcript's `state` lines); up unless a line said otherwise.
    down: BTreeMap<String, bool>,
}

impl Studio {
    fn connected(&self, server: &str) -> bool {
        !self.down.get(server).copied().unwrap_or(false)
    }
}

impl Env for Studio {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == MAIN).then(|| DeviceTarget::new(MAIN, self.connected(MAIN), 0)),
            shadows: vec![DeviceTarget::new(BACKUP, self.connected(BACKUP), 0)],
        }
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| vec![25.0])
    }
    fn settings(&self) -> Settings {
        self.settings.clone()
    }
}

/// The oracle's window: no preview channel, an empty library.
struct Desk;

impl Host for Desk {
    fn preview_channel(&self, _: &str) -> i32 {
        0
    }
    fn is_channel_locked(&self, _: &str, _: i32) -> bool {
        false
    }
    fn in_library(&self, _: &str, _: &str) -> bool {
        false
    }
    fn is_caspar_device(&self, _: &str) -> bool {
        true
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
        12 * 3600 * 1000
    }
}

fn playout_type(action: &str) -> PlayoutType {
    match action {
        "stop" => PlayoutType::Stop,
        "playnow" => PlayoutType::PlayNow,
        "next" => PlayoutType::Next,
        "load" => PlayoutType::Load,
        "pause" => PlayoutType::PauseResume,
        "clear" => PlayoutType::Clear,
        "clearvideolayer" => PlayoutType::ClearVideoLayer,
        "clearchannel" => PlayoutType::ClearChannel,
        "update" => PlayoutType::Update,
        _ => PlayoutType::Play,
    }
}

fn find_row(rundown: &CommandRundown, path: &str) -> Option<ItemId> {
    let tree = rundown.tree();
    let mut parent = None;
    for index in path.split('.') {
        let index: usize = index.parse().ok()?;
        parent = Some(*tree.children(parent).get(index)?);
    }
    parent
}

/// Which OSC message of a movie an address is: the order of `osc::filters`.
#[derive(Clone, Copy)]
enum Kind {
    Time,
    Clip,
    Fps,
    Name,
}

/// `OscSubscriptionRegistry` as the rows fill it when the rundown opens:
/// every movie row, in rundown order, its four addresses.
fn subscriptions(rundown: &CommandRundown) -> BTreeMap<String, Vec<(ItemId, Kind)>> {
    fn walk(
        rundown: &CommandRundown,
        parent: Option<ItemId>,
        into: &mut BTreeMap<String, Vec<(ItemId, Kind)>>,
    ) {
        for &id in rundown.tree().children(parent) {
            let item = rundown.tree().item(id);
            if let Command::Movie(_) = &item.command {
                let filters =
                    osc::filters(ADDRESS, item.command.channel(), item.command.videolayer());
                for (filter, kind) in
                    filters
                        .into_iter()
                        .zip([Kind::Time, Kind::Clip, Kind::Fps, Kind::Name])
                {
                    into.entry(filter).or_default().push((id, kind));
                }
            }
            walk(rundown, Some(id), into);
        }
    }
    let mut into = BTreeMap::new();
    walk(rundown, None, &mut into);
    into
}

fn float(args: &[Arg], index: usize) -> f64 {
    match args.get(index) {
        Some(Arg::F(value)) => f64::from(*value),
        _ => 0.0,
    }
}

struct Run {
    player: Player<Command>,
    studio: Studio,
    sent: BTreeMap<String, Vec<(u64, String)>>,
    /// The edit steps' state (edits.rs).
    edit: edits::EditState,
}

impl Run {
    fn record(&mut self, at: u64, events: Vec<Event>) {
        for event in events {
            if let Event::Send { device, command } = event {
                // The connection trims a command before it writes it.
                self.sent
                    .entry(device)
                    .or_default()
                    .push((at, command.trim().to_string()));
            }
        }
    }

    fn run_until(&mut self, until: u64) {
        if self.edit.closed {
            // The tab was closed: its rows and their timers are gone.
            return;
        }
        while let Some(due) = self.player.next_deadline().filter(|&due| due <= until) {
            let events = self.player.poll(&Desk, &self.studio, due);
            self.record(due, events);
        }
    }
}

/// Plays `case` on the port with the oracle's steps and OSC, and returns
/// what each server got.
fn replay(case: &Case, transcript: &Transcript) -> BTreeMap<String, Vec<(u64, String)>> {
    replay_with(case, transcript, true)
}

/// [`replay`], with the engine's earlier-run guard (issue #194) on or off.
fn replay_with(
    case: &Case,
    transcript: &Transcript,
    earlier_run_guard: bool,
) -> BTreeMap<String, Vec<(u64, String)>> {
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown
        .open_xml(&case.xml)
        .expect("the case's rundown opens");
    rundown.take_effects();
    let mut subscribed = subscriptions(&rundown);
    let mut run = Run {
        player: Player::new(rundown),
        studio: Studio {
            settings: Settings {
                delay_type: case.delay_type.clone(),
                duration_unit: case.duration_unit.clone(),
                ..Settings::default()
            },
            down: BTreeMap::new(),
        },
        sent: BTreeMap::new(),
        edit: edits::EditState::default(),
    };
    if !earlier_run_guard {
        run.player.without_earlier_run_guard();
    }

    // The oracle runs its event loop up to a moment once, then takes every
    // step of that moment back to back - an OSC batch is one slot, so the
    // timers its messages start wait for the next pass - and so does this.
    let mut ran_until = None;
    // How much each server had been sent once the event loop ran up to this
    // moment: what the timers sent then was written before the moment's
    // steps ran.
    let mut sent_by_timers: BTreeMap<String, usize> = BTreeMap::new();
    for line in &transcript.lines {
        let at = match line {
            Line::Do { at, .. } | Line::Osc { at, .. } | Line::State { at, .. } => *at,
        };
        if ran_until != Some(at) {
            run.run_until(at);
            ran_until = Some(at);
            sent_by_timers = run
                .sent
                .iter()
                .map(|(server, sent)| (server.clone(), sent.len()))
                .collect();
        }
        if run.edit.closed {
            continue;
        }
        match line {
            Line::State { server, up, .. } => {
                run.studio.down.insert(server.clone(), !up);
            }
            Line::Do { at, action, row } if action == "down" || action == "up" => {
                // The server itself; what the client saw of it is the
                // `state` line that follows. A server that goes down reads
                // nothing more: what the client wrote to it in this same
                // moment is still in the client's socket buffer (Qt and
                // the port write when the event loop next runs), so it
                // never arrives. What a timer sent in this moment went out
                // while the event loop ran up to it, before the server went:
                // the original's server got it (restart-251 of seed
                // 1797759381153330907, a PLAY of Auto-Loop at the moment of
                // the drop).
                if action == "down" {
                    let server = if row == "backup" { BACKUP } else { MAIN };
                    let written = sent_by_timers.get(server).copied().unwrap_or(0);
                    if let Some(sent) = run.sent.get_mut(server) {
                        while sent.len() > written
                            && sent.last().is_some_and(|(when, _)| when == at)
                        {
                            sent.pop();
                        }
                    }
                }
            }
            Line::Do { at, action, row } if edits::is_edit(action) => {
                edits::apply(&mut run, case, *at, action, row);
                // The rows (re)subscribe their OSC addresses as they are now.
                subscribed = subscriptions(run.player.rundown());
            }
            Line::Do { at, action, row } => {
                let Some(item) = find_row(run.player.rundown(), row) else {
                    continue;
                };
                if action == "autoloop" || action == "autoloopoff" {
                    // The row's context menu, Auto-Loop > Enabled.
                    run.player
                        .rundown_mut()
                        .set_item_auto_loop(item, action == "autoloop");
                    let events = run.player.settle(&Desk, &run.studio, *at);
                    run.record(*at, events);
                    continue;
                }
                let events = run.player.execute(
                    &Desk,
                    &run.studio,
                    *at,
                    playout_type(action),
                    ActionSource::KeyPress,
                    Some(item),
                    false,
                );
                run.record(*at, events);
            }
            Line::Osc { at, path, args } => {
                for &(item, kind) in subscribed.get(path).map(Vec::as_slice).unwrap_or_default() {
                    let message = match kind {
                        Kind::Time => MovieOscMessage::Time {
                            time: float(args, 0),
                            total: float(args, 1),
                        },
                        Kind::Clip => MovieOscMessage::Clip {
                            clip_in: float(args, 0),
                            length: float(args, 1),
                        },
                        Kind::Fps => MovieOscMessage::FramesPerSecond(float(args, 0)),
                        Kind::Name => MovieOscMessage::Name(match args.first() {
                            Some(Arg::S(name)) => name.clone(),
                            _ => String::new(),
                        }),
                    };
                    let events = run.player.movie_osc(&Desk, &run.studio, *at, item, message);
                    run.record(*at, events);
                }
            }
        }
    }
    run.run_until(case.end);
    run.sent
}

/// The first difference between the original's and the port's timeline of
/// one case, as a report; `None` when they are the same.
/// How a case parted from the original.
enum Parted {
    /// A difference: the report to print.
    Differs(String),
    /// The deliberate difference of issue #194 and nothing else: the port
    /// differs, and with its earlier-run guard off it matches the original
    /// exactly, on every server.
    EarlierRun,
}

fn compare(case: &Case, transcript: &Transcript) -> Option<Parted> {
    compare_with(case, transcript, &transcript.amcp)
}

/// [`compare`], the port held to `original` instead of the transcript's
/// own AMCP (a kept difference, `edits::KEPT`).
fn compare_with(
    case: &Case,
    transcript: &Transcript,
    original: &BTreeMap<String, Vec<(u64, String)>>,
) -> Option<Parted> {
    let mut report = String::new();
    if !transcript.pre.is_empty() {
        let _ = writeln!(
            report,
            "the original sent commands before the case began: {:?}",
            transcript.pre
        );
    }
    let ours = replay(case, transcript);
    for server in [MAIN, BACKUP] {
        let expected = original.get(server).cloned().unwrap_or_default();
        let actual = ours.get(server).cloned().unwrap_or_default();
        if expected == actual {
            continue;
        }
        let first = expected
            .iter()
            .zip(&actual)
            .position(|(a, b)| a != b)
            .unwrap_or(expected.len().min(actual.len()));
        let _ = writeln!(report, "{server}: first difference at command {first}");
        let from = first.saturating_sub(3);
        let show = |list: &[(u64, String)]| {
            list.iter()
                .skip(from)
                .take(8)
                .map(|(at, command)| format!("    {at:>6} {command}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let _ = writeln!(report, "  original:\n{}", show(&expected));
        let _ = writeln!(report, "  port:\n{}", show(&actual));
    }
    // The original acts on a report of an earlier run of the same file
    // (issue #194) and the port deliberately does not. Such a case is
    // excused only when that guard is the whole difference: with it off,
    // the port must send exactly what the original sent.
    if !report.is_empty() && transcript.pre.is_empty() {
        let unguarded = replay_with(case, transcript, false);
        let same = [MAIN, BACKUP].iter().all(|server| {
            original.get(*server).map(Vec::as_slice).unwrap_or_default()
                == unguarded
                    .get(*server)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
        });
        if same {
            return Some(Parted::EarlierRun);
        }
    }
    if report.is_empty() {
        None
    } else {
        let mut case_text = String::new();
        case.write(&mut case_text);
        Some(Parted::Differs(format!(
            "case {}:\n{report}\n{case_text}",
            case.name
        )))
    }
}

/// Checks every case against its transcript; panics with the differences.
fn check_all(cases: &[Case], transcripts: &BTreeMap<String, Transcript>, seed: Option<u64>) {
    let mut failures = Vec::new();
    let mut earlier_run = Vec::new();
    let mut commands = 0;
    for case in cases {
        let transcript = transcripts
            .get(&case.name)
            .unwrap_or_else(|| panic!("no transcript for case {}", case.name));
        commands += transcript.amcp.values().map(Vec::len).sum::<usize>();
        let kept = edits::KEPT.iter().find(|(name, _, _)| *name == case.name);
        let parted = match kept {
            Some((_, twin, difference)) => {
                let twin_case = cases.iter().find(|c| c.name == *twin);
                let twin_transcript = transcripts.get(*twin);
                match (twin_case, twin_transcript) {
                    (Some(_), Some(twin_transcript)) => {
                        let expected = edits::kept_expectation(case, twin_transcript);
                        if expected == transcript.amcp {
                            failures.push(format!(
                                "case {}: the original now does what the port does; the \
                                 difference {difference} can go for it\n",
                                case.name
                            ));
                            None
                        } else {
                            compare_with(case, transcript, &expected)
                        }
                    }
                    // The case was run on its own (AUTOPLAY_CASES): it says
                    // nothing without its twin, so the run must not pass.
                    _ => {
                        failures.push(format!(
                            "case {}: is held to {twin} ({difference}), which is not in this \
                             run; add the twin's case (edits::cases) to the file\n",
                            case.name
                        ));
                        None
                    }
                }
            }
            None => compare(case, transcript),
        };
        match parted {
            Some(Parted::Differs(report)) => failures.push(report),
            Some(Parted::EarlierRun) => earlier_run.push(case.name.as_str()),
            None => {}
        }
    }
    eprintln!(
        "{} cases, {commands} commands from the original, {} differ; \
         {} part only by the earlier-run guard (issue #194; exact match with it off): {earlier_run:?}",
        cases.len(),
        failures.len(),
        earlier_run.len()
    );
    // Excused cases still have to be few, or the comparison proves little.
    assert!(
        cases.len() < 20 || earlier_run.len() * 5 <= cases.len(),
        "{} of {} cases parted on a report of an earlier run",
        earlier_run.len(),
        cases.len()
    );
    if !failures.is_empty() {
        let seed = seed
            .map(|seed| format!(" (DIFF_SEED={seed})"))
            .unwrap_or_default();
        panic!(
            "{} of {} cases differ from the original{seed}:\n\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n")
        );
    }
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn oracle() -> Option<PathBuf> {
    let path = std::env::var_os("AUTOPLAY_ORACLE").map(PathBuf::from);
    match path {
        Some(path) if path.is_file() => Some(path),
        _ => {
            assert!(
                std::env::var("DIFF_REQUIRE_ORACLE").as_deref() != Ok("1"),
                "DIFF_REQUIRE_ORACLE=1 but AUTOPLAY_ORACLE does not name the compiled oracle"
            );
            None
        }
    }
}

/// How long one case may take the oracle (its clock is virtual, so a case
/// takes well under a second unless the original never goes idle).
const ORACLE_CASE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Runs the oracle on one case and collects what it wrote; `None` when it
/// was still running after [`ORACLE_CASE_TIMEOUT`] (it is killed).
fn oracle_output(command: &mut std::process::Command) -> Option<std::process::Output> {
    use std::io::Read as _;
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the oracle runs");
    // Drained on threads so a full pipe never stalls the oracle.
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("the oracle can be waited for") {
            break status;
        }
        if started.elapsed() > ORACLE_CASE_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    Some(std::process::Output {
        status,
        stdout: out.join().unwrap(),
        stderr: err.join().unwrap(),
    })
}

/// Runs each case in its own oracle process (four at a time), so nothing
/// one case left running reaches the next, and joins the transcripts.
/// The oracle's output with each run of consecutive same-millisecond
/// `amcp` lines put in a fixed server order: Studio A, then Backup. Which
/// server's socket the oracle reads first when both get a command in the
/// same millisecond is loopback timing, different from run to run; each
/// server's own sequence (all the test compares) is left as it was, and
/// regenerated goldens come out byte-identical.
fn fixed_server_order(text: &str) -> String {
    fn amcp_ms(line: &str) -> Option<&str> {
        line.strip_prefix("amcp ")?.split(' ').next()
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < lines.len() {
        let Some(ms) = amcp_ms(lines[i]) else {
            out.push_str(lines[i]);
            out.push('\n');
            i += 1;
            continue;
        };
        let mut end = i + 1;
        while end < lines.len() && amcp_ms(lines[end]) == Some(ms) {
            end += 1;
        }
        let mut run = lines[i..end].to_vec();
        let studio = format!("amcp {ms} Studio A ");
        run.sort_by_key(|line| !line.starts_with(&studio));
        for line in run {
            out.push_str(line);
            out.push('\n');
        }
        i = end;
    }
    out
}

#[test]
fn same_millisecond_reads_come_in_a_fixed_server_order() {
    let text = "do 0 play 0\n\
        amcp 0 Backup PLAY 1-10 \"A\"\n\
        amcp 0 Studio A PLAY 1-10 \"A\"\n\
        amcp 0 Backup LOADBG 1-10 \"B\"\n\
        amcp 0 Studio A LOADBG 1-10 \"B\"\n\
        amcp 40 Backup STOP 1-10\n\
        osc 200 x\n";
    assert_eq!(
        fixed_server_order(text),
        "do 0 play 0\n\
        amcp 0 Studio A PLAY 1-10 \"A\"\n\
        amcp 0 Studio A LOADBG 1-10 \"B\"\n\
        amcp 0 Backup PLAY 1-10 \"A\"\n\
        amcp 0 Backup LOADBG 1-10 \"B\"\n\
        amcp 40 Backup STOP 1-10\n\
        osc 200 x\n"
    );
}

fn run_oracle(oracle: &Path, cases: &[Case]) -> String {
    try_run_oracle(oracle, cases)
        .into_iter()
        .zip(cases)
        .map(|(transcript, case)| {
            transcript.unwrap_or_else(|error| {
                let mut text = String::new();
                case.write(&mut text);
                panic!("{error}:\n{text}")
            })
        })
        .collect()
}

/// [`run_oracle`] without panicking: each case's transcript, or why the
/// oracle gave none (it hung or failed). For the shrinker, whose tries may
/// make a show the original cannot finish.
fn try_run_oracle(oracle: &Path, cases: &[Case]) -> Vec<Result<String, String>> {
    let folder = tempfile::tempdir().unwrap();
    let run_one = |case: &Case| -> Result<String, String> {
        let mut text = String::new();
        case.write(&mut text);
        let home = folder.path().join(&case.name);
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join("timeline.cases");
        std::fs::write(&file, &text).unwrap();
        let output = oracle_output(
            std::process::Command::new(oracle)
                .arg(&file)
                .env("QT_QPA_PLATFORM", "offscreen")
                .env("HOME", &home)
                .env("XDG_RUNTIME_DIR", &home),
        )
        .ok_or_else(|| format!("the oracle hung on case {}", case.name))?;
        if !output.status.success() {
            return Err(format!(
                "the oracle failed on case {}: {}",
                case.name,
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        Ok(fixed_server_order(
            &String::from_utf8(output.stdout).unwrap(),
        ))
    };
    let mut transcripts = vec![Ok(String::new()); cases.len()];
    for (chunk, slots) in cases.chunks(4).zip(transcripts.chunks_mut(4)) {
        std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|case| {
                    let run_one = &run_one;
                    scope.spawn(move || run_one(case))
                })
                .collect();
            for (slot, handle) in slots.iter_mut().zip(handles) {
                *slot = handle.join().unwrap();
            }
        });
    }
    transcripts
}

fn random_cases(seed: u64, count: usize) -> Vec<Case> {
    let mut rng = Rng(seed);
    (0..count)
        .map(|i| random_case(format!("random-{i}"), &mut rng))
        .collect()
}

/// A random case with server restarts in the middle (work item 325): the
/// server that plays goes down once or twice and comes back on the same
/// port with nothing playing, and now and then the shadow does too. Autoplay
/// chains, group loops, Auto-Loop, Duration STOP and gateways are running
/// while it happens.
fn restart_case(name: String, rng: &mut Rng) -> Case {
    let mut case = random_case(name, rng);
    let outages = if rng.chance(25) { 2 } else { 1 };
    let mut from = 300;
    for _ in 0..outages {
        let down = rng.range(from, from + 9_000);
        let up = down + rng.range(100, 9_000);
        case.steps
            .push((down, "down".to_string(), "main".to_string()));
        case.steps.push((up, "up".to_string(), "main".to_string()));
        from = up + 6_000;
    }
    if rng.chance(25) {
        let down = rng.range(300, 15_000);
        let up = down + rng.range(100, 6_000);
        case.steps
            .push((down, "down".to_string(), "backup".to_string()));
        case.steps
            .push((up, "up".to_string(), "backup".to_string()));
    }
    case.steps.sort_by_key(|step| step.0);
    case.end = case.end.max(from + 2_000);
    case
}

fn restart_cases(seed: u64, count: usize) -> Vec<Case> {
    let mut rng = Rng(seed);
    (0..count)
        .map(|i| restart_case(format!("restart-{i}"), &mut rng))
        .collect()
}

/// What the original's connection does across a restart, which the port's
/// `caspar_amcp` connection does too (tests/resilience): the drop is seen at
/// once; one reconnect timer, started with each attempt and not restarted
/// while it runs (`AmcpDevice::scheduleReconnect`), tries again 5 s after the
/// attempt that made the connection or 5 s after the drop, whichever is later,
/// then every 5 s.
fn expected_states(steps: &[(u64, bool)], end: u64) -> Vec<(u64, bool)> {
    let mut states = Vec::new();
    let mut server_up = true;
    let mut connected = true;
    let mut timer: Option<u64> = None;
    let mut steps = steps.iter().peekable();
    loop {
        let next_step = steps.peek().map(|(at, _)| *at);
        match (next_step, timer) {
            // The timer first when both fall on the same millisecond: the
            // oracle runs the timers due by then before it takes its steps,
            // so an `up` at the moment of an attempt comes too late for it.
            (Some(at), due) if due.is_none_or(|due| at < due) => {
                let (_, up) = *steps.next().unwrap();
                server_up = up;
                if !up && connected {
                    connected = false;
                    states.push((at, false));
                    timer.get_or_insert(at + RECONNECT_MS);
                }
            }
            (_, Some(due)) if due <= end => {
                timer = None;
                if !connected {
                    timer = Some(due + RECONNECT_MS);
                    if server_up {
                        connected = true;
                        states.push((due, true));
                    }
                }
            }
            _ => break,
        }
    }
    states
}

fn check_reconnects(case: &Case, transcript: &Transcript) {
    for server in ["main", "backup"] {
        let name = if server == "main" { MAIN } else { BACKUP };
        let steps: Vec<(u64, bool)> = case
            .steps
            .iter()
            .filter(|(_, action, row)| (action == "down" || action == "up") && row == server)
            .map(|(at, action, _)| (*at, action == "up"))
            .collect();
        let states: Vec<(u64, bool)> = transcript
            .lines
            .iter()
            .filter_map(|line| match line {
                Line::State { at, server, up } if server == name => Some((*at, *up)),
                _ => None,
            })
            .collect();
        let expected = expected_states(&steps, case.end);
        // The connect itself takes a moment of real time, which the
        // oracle's clock can only count as the next thing it does (an OSC
        // batch at most 200 ms on).
        let close = states.len() == expected.len()
            && states
                .iter()
                .zip(&expected)
                .all(|((at, up), (want, want_up))| {
                    up == want_up && *at >= *want && *at <= want + if *up { 200 } else { 0 }
                });
        assert!(
            close,
            "case {}: when the original saw {server} go and come back (steps {steps:?}):\n  \
             original {states:?}\n  expected {expected:?}",
            case.name
        );
    }
}

/// An `up` at the very moment of a retry is too late for it: the original
/// is back 5 s later (seen in the oracle: down 1000, up 6000, back at
/// 11000). A second `down` before `up` changes nothing.
#[test]
fn an_up_at_the_moment_of_a_retry_waits_for_the_next() {
    assert_eq!(
        expected_states(&[(1_000, false), (6_000, true)], 20_000),
        vec![(1_000, false), (11_000, true)]
    );
    assert_eq!(
        expected_states(&[(1_000, false), (2_000, false), (3_000, true)], 20_000),
        vec![(1_000, false), (6_000, true)]
    );
}

/// The original's reconnect timer (`AmcpDevice::scheduleReconnect`).
const RECONNECT_MS: u64 = 5_000;

/// The restart golden cases: this many, from this seed.
const RESTART_SEED: u64 = 325;
const RESTART_CASES: usize = 40;

/// Restart cases a random run found differing, kept as fixed cases:
/// (DIFF_SEED, DIFF_CASES, case name). Their cases and the oracle's
/// transcripts are in golden/restart-regressions.*.
const RESTART_REGRESSIONS: &[(u64, usize, &str)] = &[
    // A row stopped in the moment its server goes down: the STOP never
    // reaches that server, only the shadow.
    (1797002390846541721, 60, "restart-47"),
];

fn restart_regression_cases() -> Vec<Case> {
    RESTART_REGRESSIONS
        .iter()
        .map(|&(seed, count, name)| {
            let mut case = restart_cases(seed, count)
                .into_iter()
                .find(|case| case.name == name)
                .expect("the regression's case");
            case.name = format!("{name}-seed-{seed}");
            case
        })
        .collect()
}

#[test]
fn golden_restart_regressions_match_the_original() {
    let cases = parse_cases(&std::fs::read_to_string(golden("restart-regressions.cases")).unwrap());
    let transcripts = parse_transcripts(
        &std::fs::read_to_string(golden("restart-regressions.transcript")).unwrap(),
    );
    let mut text = String::new();
    for case in restart_regression_cases() {
        case.write(&mut text);
    }
    assert_eq!(
        text,
        std::fs::read_to_string(golden("restart-regressions.cases")).unwrap(),
        "the generator changed: run regenerate_restart_regressions"
    );
    for case in &cases {
        check_reconnects(case, &transcripts[&case.name]);
    }
    check_all(&cases, &transcripts, None);
}

/// Writes golden/restart-regressions.* with the oracle
/// (`AUTOPLAY_ORACLE=... cargo test -- --ignored regenerate_restart_regressions`).
#[test]
#[ignore = "needs the compiled oracle"]
fn regenerate_restart_regressions() {
    let oracle = oracle().expect("AUTOPLAY_ORACLE names the compiled oracle");
    let cases = restart_regression_cases();
    let mut text = String::new();
    for case in &cases {
        case.write(&mut text);
    }
    let transcript = run_oracle(&oracle, &cases);
    std::fs::write(golden("restart-regressions.cases"), text).unwrap();
    std::fs::write(golden("restart-regressions.transcript"), transcript).unwrap();
}

/// The golden cases: this many, from this seed.
const GOLDEN_SEED: u64 = 205;
const GOLDEN_CASES: usize = 60;

// difference: onair/movie-osc-followed-from-open
// difference: onair/autoplay-flags-written-after-handler
// difference: onair/slot-runs-to-end-before-next-timer
// difference: onair/report-earlier-run-does-not-move
#[test]
fn golden_timelines_match_the_original() {
    let cases = parse_cases(&std::fs::read_to_string(golden("timeline.cases")).unwrap());
    let transcripts =
        parse_transcripts(&std::fs::read_to_string(golden("timeline.transcript")).unwrap());
    assert_eq!(cases.len(), GOLDEN_CASES);
    check_all(&cases, &transcripts, None);
}

#[test]
fn the_golden_cases_are_the_generator_s() {
    // The generator still makes the golden cases, so a change to it is seen
    // here and the golden files are written again (build.sh).
    let mut text = String::new();
    for case in random_cases(GOLDEN_SEED, GOLDEN_CASES) {
        case.write(&mut text);
    }
    assert_eq!(
        text,
        std::fs::read_to_string(golden("timeline.cases")).unwrap(),
        "the generator changed: run oracle/autoplay/build.sh"
    );
}

#[test]
fn random_timelines_match_the_oracle() {
    let Some(oracle) = oracle() else {
        eprintln!("AUTOPLAY_ORACLE not set: no random cases (see oracle/autoplay/README.md)");
        return;
    };
    let count = std::env::var("DIFF_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(40);
    let seed = std::env::var("DIFF_SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    eprintln!("DIFF_SEED={seed}");
    // AUTOPLAY_CASES=<file>: these cases instead (a failure's case text).
    let cases = match std::env::var_os("AUTOPLAY_CASES") {
        Some(file) => parse_cases(&std::fs::read_to_string(file).unwrap()),
        None => random_cases(seed, count),
    };
    let transcripts = parse_transcripts(&run_oracle(&oracle, &cases));
    check_all(&cases, &transcripts, Some(seed));
}

#[test]
fn golden_restarts_match_the_original() {
    let cases = parse_cases(&std::fs::read_to_string(golden("restart.cases")).unwrap());
    let transcripts =
        parse_transcripts(&std::fs::read_to_string(golden("restart.transcript")).unwrap());
    assert_eq!(cases.len(), RESTART_CASES);
    for case in &cases {
        check_reconnects(case, &transcripts[&case.name]);
    }
    check_all(&cases, &transcripts, None);
}

#[test]
fn the_restart_cases_are_the_generator_s() {
    let mut text = String::new();
    for case in restart_cases(RESTART_SEED, RESTART_CASES) {
        case.write(&mut text);
    }
    assert_eq!(
        text,
        std::fs::read_to_string(golden("restart.cases")).unwrap(),
        "the generator changed: run oracle/autoplay/build.sh"
    );
}

#[test]
fn random_restarts_match_the_oracle() {
    let Some(oracle) = oracle() else {
        eprintln!(
            "AUTOPLAY_ORACLE not set: no random restart cases (see oracle/autoplay/README.md)"
        );
        return;
    };
    let count = std::env::var("DIFF_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(40);
    let seed = std::env::var("DIFF_SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    eprintln!("DIFF_SEED={seed}");
    let cases = restart_cases(seed, count);
    let transcripts = parse_transcripts(&run_oracle(&oracle, &cases));
    for case in &cases {
        check_reconnects(case, &transcripts[&case.name]);
    }
    check_all(&cases, &transcripts, Some(seed));
}

/// A deliberate difference, pinned: the original arms a row's Auto-Loop
/// while it reads the row from the file (`autoLoopChanged` is emitted from
/// `readProperties`), so opening a rundown that was saved with Auto-Loop on
/// starts playing those rows with nobody pressing anything. The port opens
/// it quietly; the operator switches Auto-Loop on, or plays the row.
// difference: onair/autoloop-on-open
#[test]
fn opening_a_rundown_with_auto_loop_rows() {
    let movie = "<item><type>MOVIE</type><devicename>Studio A</devicename><label>Movie 1</label>\
        <name>CLIPS/M1_50</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay>\
        <duration>0</duration>{COMMON}<transition>CUT</transition><transitionDuration>0</transitionDuration>\
        <tween>Linear</tween><direction>RIGHT</direction><seek>0</seek><length>0</length><loop>false</loop>\
        <freezeonload>false</freezeonload><triggeronnext>false</triggeronnext><autoplay>false</autoplay>\
        <autoloop>true</autoloop><autoloopdelay>1</autoloopdelay><color>Transparent</color><timecode></timecode></item>"
        .replace("{COMMON}", COMMON);
    let case = Case {
        name: "autoloop-on-open".into(),
        delay_type: "Frames".into(),
        duration_unit: "Frames".into(),
        xml: format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items><allowremotetriggering>false</allowremotetriggering>{movie}</items>"
        ),
        steps: Vec::new(),
        end: 6000,
    };
    // The port: nothing goes out.
    let sent = replay(&case, &Transcript::default());
    assert!(
        sent.values().all(Vec::is_empty),
        "the port played a row on open: {sent:?}"
    );
    // The original: the row plays by itself (needs the oracle).
    let Some(oracle) = oracle() else { return };
    let transcripts = parse_transcripts(&run_oracle(&oracle, std::slice::from_ref(&case)));
    let transcript = &transcripts[&case.name];
    let played: Vec<&String> = transcript
        .pre
        .iter()
        .chain(
            transcript
                .amcp
                .values()
                .flatten()
                .map(|(_, command)| command),
        )
        .collect();
    assert!(
        played.iter().any(|command| command.contains("CLIPS/M1_50")),
        "the original no longer plays Auto-Loop rows on open; the difference can go: {played:?}"
    );
}

/// Two Auto-Loop rows switched on in the same millisecond, one every second
/// and one every two: from the second round on, both are due at once. The
/// row that played (and so restarted its countdown) in the round before
/// goes first, because Qt places a timer by when it was started and the
/// other row's repeating timer is re-armed after that slot returns. (The
/// oracle used to make coarse timers precise only after the pass, which put
/// the restarted one last: a random restart case found it, seed 7.)
#[test]
fn auto_loop_rows_due_together_keep_qt_s_start_order() {
    let movie = |label: &str, layer: u32, delay: u32| {
        format!(
            "<item><type>MOVIE</type><devicename>Studio A</devicename><label>{label}</label>\
            <name>CLIPS/{label}_50</name><channel>1</channel><videolayer>{layer}</videolayer><delay>0</delay>\
            <duration>0</duration>{COMMON}<transition>CUT</transition><transitionDuration>0</transitionDuration>\
            <tween>Linear</tween><direction>RIGHT</direction><seek>0</seek><length>0</length><loop>false</loop>\
            <freezeonload>false</freezeonload><triggeronnext>false</triggeronnext><autoplay>false</autoplay>\
            <autoloop>false</autoloop><autoloopdelay>{delay}</autoloopdelay><color>Transparent</color><timecode></timecode></item>"
        )
    };
    let case = Case {
        name: "autoloop-same-ms".into(),
        delay_type: "Frames".into(),
        duration_unit: "Frames".into(),
        xml: format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items><allowremotetriggering>false</allowremotetriggering>{}{}</items>",
            movie("One", 10, 1),
            movie("Two", 20, 2)
        ),
        steps: vec![
            (1000, "autoloop".into(), "0".into()),
            (1000, "autoloop".into(), "1".into()),
        ],
        end: 5500,
    };
    // The steps alone: the rows play no movie long enough to need OSC.
    let steps = Transcript {
        lines: case
            .steps
            .iter()
            .map(|(at, action, row)| Line::Do {
                at: *at,
                action: action.clone(),
                row: row.clone(),
            })
            .collect(),
        ..Transcript::default()
    };
    let sent = replay(&case, &steps);
    let at_3000: Vec<&str> = sent["Studio A"]
        .iter()
        .filter(|(ms, command)| *ms == 3000 && command.starts_with("PLAY "))
        .map(|(_, command)| command.as_str())
        .collect();
    assert_eq!(at_3000.len(), 2, "{sent:?}");
    assert!(at_3000[0].contains("CLIPS/One_50"), "{at_3000:?}");
    assert!(at_3000[1].contains("CLIPS/Two_50"), "{at_3000:?}");
    // The original does the same, at every round (needs the oracle).
    let Some(oracle) = oracle() else { return };
    let transcripts = parse_transcripts(&run_oracle(&oracle, std::slice::from_ref(&case)));
    check_all(std::slice::from_ref(&case), &transcripts, None);
}

/// Writes the golden cases and the oracle's transcript of them.
#[test]
#[ignore = "rewrites the golden files; run by oracle/autoplay/build.sh"]
fn regenerate_golden() {
    let oracle = oracle().expect("AUTOPLAY_ORACLE names the compiled oracle");
    let cases = random_cases(GOLDEN_SEED, GOLDEN_CASES);
    let mut text = String::new();
    for case in &cases {
        case.write(&mut text);
    }
    let transcript = run_oracle(&oracle, &cases);
    std::fs::write(golden("timeline.cases"), text).unwrap();
    std::fs::write(golden("timeline.transcript"), transcript).unwrap();

    let cases = restart_cases(RESTART_SEED, RESTART_CASES);
    let mut text = String::new();
    for case in &cases {
        case.write(&mut text);
    }
    let transcript = run_oracle(&oracle, &cases);
    std::fs::write(golden("restart.cases"), text).unwrap();
    std::fs::write(golden("restart.transcript"), transcript).unwrap();

    let cases = edits::cases();
    let mut text = String::new();
    for case in &cases {
        case.write(&mut text);
    }
    let transcript = run_oracle(&oracle, &cases);
    std::fs::write(golden("edits.cases"), text).unwrap();
    std::fs::write(golden("edits.transcript"), transcript).unwrap();
}

/// Editing rows while they are on air (work item 324, edits.rs): the
/// original's AMCP for every edit of the matrix, as the oracle wrote it.
// difference: onair/moved-row-keeps-its-timers
// difference: onair/paste-properties-acts-on-changes
// difference: onair/autoloop-on-open
// difference: onair/editing-on-air-matches
#[test]
fn golden_edits_match_the_original() {
    let cases = parse_cases(&std::fs::read_to_string(golden("edits.cases")).unwrap());
    let transcripts =
        parse_transcripts(&std::fs::read_to_string(golden("edits.transcript")).unwrap());
    check_all(&cases, &transcripts, None);
}

#[test]
fn the_golden_edit_cases_are_the_matrix() {
    let mut text = String::new();
    for case in edits::cases() {
        case.write(&mut text);
    }
    assert_eq!(
        text,
        std::fs::read_to_string(golden("edits.cases")).unwrap(),
        "the edit matrix changed: run oracle/autoplay/build.sh"
    );
}

/// The edit matrix through the compiled oracle (needs AUTOPLAY_ORACLE).
#[test]
fn edits_match_the_oracle() {
    let Some(oracle) = oracle() else {
        eprintln!(
            "AUTOPLAY_ORACLE not set: the edit matrix is checked against the golden files only"
        );
        return;
    };
    let cases = match std::env::var_os("AUTOPLAY_CASES") {
        Some(file) => parse_cases(&std::fs::read_to_string(file).unwrap()),
        None => edits::cases(),
    };
    let transcripts = parse_transcripts(&run_oracle(&oracle, &cases));
    check_all(&cases, &transcripts, None);
}
