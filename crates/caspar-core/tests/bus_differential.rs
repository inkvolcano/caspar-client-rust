//! Random sequences of bus events and server replies, run through the
//! managers here and through the original's (work item 350).
//!
//! Each case is a random run of what reaches `EventManager`,
//! `DeviceManager` and `LibraryManager`: servers that accept, refuse, drop
//! the connection and answer CLS/TLS/DATA LIST/THUMBNAIL LIST/INFO/VERSION
//! with random listings; servers added, edited and removed in Settings;
//! refreshes with and without a delay; automatic refresh on and off; channel
//! locks, global locks and timed locks; and time passing. After every step
//! the transcript says what each server read, what the device manager and
//! the event bus said, what the managers hold, and what is in the database.
//!
//! `oracle/bus_differential/build.sh` runs the same cases through the
//! original's managers, unchanged, against servers in its process on a
//! virtual clock, and commits the transcripts as
//! `tests/golden/bus_differential.{cases,transcript}.gz`. This test holds the
//! port to them without Qt.
//!
//! Here the server connection is a stand-in for `CasparDevice` that behaves
//! as the original's `AmcpDevice` does towards the managers (connect at once
//! or be refused in silence, try again five seconds after a connect or a
//! dropped connection, "down" said on every disconnect), and reads its
//! replies through caspar-amcp's own line decoder, reply parser and
//! `interpret`. Time is tokio's paused clock.
//!
//! * `cargo test -p caspar-core --test bus_differential` compares with the
//!   committed transcripts.
//! * `BUS_DIFF_WRITE=<file> ... -- --ignored --exact write_the_cases` writes
//!   the committed cases (fixed seed).
//! * `BUS_DIFF_ORACLE=oracle/bus_differential/build/bus_oracle
//!   [BUS_DIFF_SEED=<hex>] [BUS_DIFF_CASES=N] [BUS_DIFF_DUMP=<dir>] ...
//!   live_random_cases` runs fresh random cases against the C++ binary (the
//!   oracle nightly does, 2,000 a night); `BUS_DIFF_DUMP` keeps both
//!   transcripts of every case that differs.

use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use caspar_amcp::{commands, notify::interpret, LineDecoder, ReplyParser};
use caspar_core::bus::{Bus, Subscription};
use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::device_manager::{DeviceManager, DeviceManagerEvent};
use caspar_core::event_manager::EventManager;
use caspar_core::events::{AutoRefreshLibraryEvent, Event, RefreshLibraryEvent};
use caspar_core::interfaces::{CasparDevice, DeviceEvent, DeviceModel, SharedDevice, Store};
use caspar_core::library_manager::{LibraryManager, Services};
use caspar_db::ConfigurationModel;
use tokio::time::Instant;

// ---------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------

/// One case: the server names it may lock, and its steps as written in the
/// cases file (tab-separated, fields escaped).
#[derive(Clone, Debug)]
struct Case {
    name: String,
    names: Vec<String>,
    steps: Vec<String>,
}

fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(field: &str) -> String {
    let mut out = String::new();
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn write_cases(cases: &[Case]) -> String {
    let mut out = String::new();
    for case in cases {
        out.push_str(&format!("case {}\n", case.name));
        let names: Vec<String> = case.names.iter().map(|n| esc(n)).collect();
        out.push_str(&format!("names\t{}\n", names.join("\t")));
        for step in &case.steps {
            out.push_str(step);
            out.push('\n');
        }
        out.push_str("end\n");
    }
    out
}

fn read_cases(text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut current: Option<Case> = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("case ") {
            current = Some(Case {
                name: name.to_string(),
                names: Vec::new(),
                steps: Vec::new(),
            });
        } else if line == "end" {
            cases.extend(current.take());
        } else if let Some(case) = current.as_mut() {
            if let Some(names) = line.strip_prefix("names\t") {
                case.names = names.split('\t').map(unescape).collect();
            } else if !line.is_empty() {
                case.steps.push(line.to_string());
            }
        }
    }
    cases
}

// ---------------------------------------------------------------------------
// The generator
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const SERVER_NAMES: &[&str] = &["Studio A", "studio a", "Backup", "Ström", "B", "Main"];
const CLIP_NAMES: &[&str] = &[
    "AMB",
    "amb",
    "CG1080I50",
    "GO1080P25",
    "folder/clip one",
    "FOLDER/CLIP ONE",
    "Ström",
    "a  b",
    "x",
    "lower/third",
];
const TEMPLATE_NAMES: &[&str] = &[
    "CASPAR_TEXT",
    "caspar_text",
    "lower/third",
    "folder\\inner",
    "Ström",
    "t",
];

fn media_line(rng: &mut Rng) -> String {
    let name = rng.pick(CLIP_NAMES);
    let kind = rng.pick(&["MOVIE", "STILL", "AUDIO"]);
    let size = rng.pick(&["6445960", "0", "123", "99999999999"]);
    let stamp = rng.pick(&["20170413102415", "20240101000000", "20170413102416"]);
    let frames = rng.pick(&["268 1/25", "0 0/1", "250 1001/30000", "1 1/50"]);
    match rng.below(6) {
        0 => format!("\"{name}\" {kind} {size}"),
        1 => format!("\"{name}\" {kind}"),
        _ => format!("\"{name}\" {kind} {size} {stamp} {frames}"),
    }
}

fn listing_line(rng: &mut Rng, kind: &str) -> String {
    match kind {
        "media" => media_line(rng),
        "templates" => {
            let name = rng.pick(TEMPLATE_NAMES);
            match rng.below(3) {
                0 => format!("\"{name}\" 1234 20170101120000 HTML"),
                1 => format!("\"{name}\""),
                _ => format!("\"{name}\" 5 20200101000000 FLASH"),
            }
        }
        "data" => {
            let name = rng.pick(TEMPLATE_NAMES);
            format!("\"{name}\" 12 20200101000000")
        }
        "thumbs" => {
            let name = rng.pick(CLIP_NAMES);
            let stamp = rng.pick(&["20170413T102415", "20240101T000000"]);
            let size = rng.pick(&["1234", "999"]);
            format!("\"{name}\" {stamp} {size}")
        }
        "info" => {
            let format = rng.pick(&["1080i5000", "720p5000", "PAL", "1080p2500"]);
            format!("{} {format} PLAYING", rng.below(3) + 1)
        }
        _ => unreachable!(),
    }
}

fn content_step(rng: &mut Rng, server: usize) -> String {
    let kind = *rng.pick(&[
        "media",
        "media",
        "templates",
        "data",
        "thumbs",
        "info",
        "version",
    ]);
    let value = if kind == "version" {
        rng.pick(&["2.4.3 Stable", "2.3.0 Stable", "2.0.7.e9fc25a Stable"])
            .to_string()
    } else {
        let count = rng.below(5);
        (0..count)
            .map(|_| listing_line(rng, kind))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!("content\t{server}\t{kind}\t{}", esc(&value))
}

/// A case: servers in the process, servers in Settings, the managers
/// started, then random steps.
fn generate(rng: &mut Rng, name: String) -> Case {
    let mut steps = Vec::new();
    let mut names: Vec<String> = Vec::new();

    for _ in 0..rng.below(3) {
        let (key, value) = match rng.below(3) {
            0 => ("AutoRefreshLibrary", *rng.pick(&["true", "false"])),
            1 => (
                "RefreshLibraryInterval",
                *rng.pick(&["1", "2", "5", " 7", "60"]),
            ),
            _ => ("StoreThumbnailsInDatabase", *rng.pick(&["true", "false"])),
        };
        steps.push(format!("config\t{key}\t{}", esc(value)));
    }

    // Every address at most one server and one Settings row ever: what a
    // server reads is from one client at a time, and no two connections
    // write the library rows of one address (whose replies are handled
    // first is a race between two sockets, not something the managers
    // decide).
    let mut pairs: Vec<(String, usize)> = Vec::new();
    for address in 1..=6 {
        for port in 0..3 {
            pairs.push((format!("127.0.0.{address}"), port));
        }
    }
    let mut free = pairs.clone();
    let take = |rng: &mut Rng, free: &mut Vec<(String, usize)>| {
        let i = rng.below(free.len());
        let pair = free.remove(i);
        free.retain(|(address, _)| *address != pair.0);
        pair
    };

    let server_count = rng.below(3) + 1;
    let mut servers: Vec<(String, usize)> = Vec::new();
    for index in 0..server_count {
        let pair = take(rng, &mut free);
        steps.push(format!("server\t{}\t{}", pair.0, pair.1));
        servers.push(pair);
        for _ in 0..rng.below(5) + 1 {
            steps.push(content_step(rng, index));
        }
    }
    // Pairs no server listens on: the client is refused there.
    let mut unused: Vec<(String, usize)> = servers.clone();
    let mut rows: Vec<String> = Vec::new();

    let add = |rng: &mut Rng,
               rows: &mut Vec<String>,
               names: &mut Vec<String>,
               unused: &mut Vec<(String, usize)>,
               free: &mut Vec<(String, usize)>|
     -> Option<String> {
        let pair = if !unused.is_empty() && rng.chance(80) {
            let i = rng.below(unused.len());
            unused.remove(i)
        } else if !free.is_empty() {
            let i = rng.below(free.len());
            let pair = free.remove(i);
            free.retain(|(address, _)| *address != pair.0);
            pair
        } else {
            return None;
        };
        let name = if !rows.is_empty() && rng.chance(5) {
            rng.pick(rows).clone()
        } else {
            let fresh: Vec<&&str> = SERVER_NAMES
                .iter()
                .filter(|n| !rows.iter().any(|r| r == **n))
                .collect();
            if fresh.is_empty() {
                return None;
            }
            (**rng.pick(&fresh)).to_string()
        };
        let shadow = if rng.chance(15) { "Yes" } else { "No" };
        if !names.contains(&name) {
            names.push(name.clone());
        }
        rows.push(name.clone());
        Some(format!(
            "add\t{}\t{}\t{}\t{shadow}",
            esc(&name),
            pair.0,
            pair.1
        ))
    };

    for _ in 0..rng.below(3) + 1 {
        if let Some(step) = add(rng, &mut rows, &mut names, &mut unused, &mut free) {
            steps.push(step);
        }
    }
    steps.push("start".to_string());
    // Something to lock that is no server at all.
    names.push("Nowhere".to_string());

    let count = rng.below(25) + 10;
    for _ in 0..count {
        let step = match rng.below(20) {
            0..=2 => format!("refresh\t{}", rng.pick(&[0, 0, 0, 100, 1500])),
            3 => {
                if rng.chance(50) {
                    format!("auto\t1\t{}", rng.pick(&[1000, 2000, 3000, 5000]))
                } else {
                    format!("auto\t0\t{}", rng.pick(&[0, 1000, 60000]))
                }
            }
            4 => format!("lock\t{}\t{}", esc(rng.pick(&names)), rng.below(4) + 1),
            5 => format!("glock\t{}", rng.below(4) + 1),
            6 => format!(
                "timed\t{}\t{}\t{}",
                esc(rng.pick(&names)),
                rng.below(4) + 1,
                rng.pick(&[-1, 0, 1, 2, 3, 5])
            ),
            7 if !servers.is_empty() => {
                let op = rng.pick(&["up", "down", "drop"]);
                format!("{op}\t{}", rng.below(servers.len()))
            }
            8 | 9 if !servers.is_empty() => {
                let server = rng.below(servers.len());
                content_step(rng, server)
            }
            10 => match add(rng, &mut rows, &mut names, &mut unused, &mut free) {
                Some(step) => step,
                None => continue,
            },
            11 if !rows.is_empty() => {
                let i = rng.below(rows.len());
                let name = rows.remove(i);
                // Every row of that name goes, one at a time; keep the rest.
                rows.retain(|r| *r != name);
                format!("remove\t{}", esc(&name))
            }
            12 if !rows.is_empty() => {
                let name = rng.pick(&rows).clone();
                // A move to a pair nobody used, or only the shadow flag.
                let shadow = if rng.chance(30) { "Yes" } else { "No" };
                if !free.is_empty() && rng.chance(50) {
                    let i = rng.below(free.len());
                    let pair = free.remove(i);
                    free.retain(|(address, _)| *address != pair.0);
                    format!("edit\t{}\t{}\t{}\t{shadow}", esc(&name), pair.0, pair.1)
                } else {
                    format!("shadow\t{}\t{shadow}", esc(&name))
                }
            }
            _ => format!(
                "wait\t{}",
                rng.pick(&[1, 100, 500, 999, 1000, 2000, 2500, 5000, 7000])
            ),
        };
        steps.push(step);
    }
    // Long enough for whatever the last steps started to play out.
    steps.push("wait\t6000".to_string());

    Case { name, names, steps }
}

fn generate_cases(seed: u64, count: usize) -> Vec<Case> {
    let mut rng = Rng(seed);
    (0..count)
        .map(|i| generate(&mut rng, format!("{seed:x}-{i}")))
        .collect()
}

// ---------------------------------------------------------------------------
// The servers and the stand-in for CasparDevice
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ServerSim {
    address: String,
    port: i32,
    listening: bool,
    content: BTreeMap<String, Vec<String>>,
    log: Vec<String>,
    connections: Vec<Weak<FakeDevice>>,
}

impl ServerSim {
    fn listing(&self, header: &str, kind: &str) -> String {
        let mut reply = format!("{header}\r\n");
        for line in self.content.get(kind).into_iter().flatten() {
            reply.push_str(line);
            reply.push_str("\r\n");
        }
        reply + "\r\n"
    }

    /// What the server answers to one line.
    fn answer(&self, line: &str) -> String {
        match line {
            "VERSION SERVER" => format!(
                "201 VERSION OK\r\n{}\r\n",
                self.content
                    .get("version")
                    .and_then(|v| v.first())
                    .map(String::as_str)
                    .unwrap_or("")
            ),
            "INFO" => self.listing("200 INFO OK", "info"),
            "CLS" => self.listing("200 CLS OK", "media"),
            "TLS" => self.listing("200 TLS OK", "templates"),
            "DATA LIST" => self.listing("200 DATA LIST OK", "data"),
            "THUMBNAIL LIST" => self.listing("200 THUMBNAIL LIST OK", "thumbs"),
            _ => match line.strip_prefix("THUMBNAIL RETRIEVE ") {
                Some(name) => {
                    let hex: String = name.bytes().map(|b| format!("{b:02x}")).collect();
                    format!("201 THUMBNAIL RETRIEVE OK\r\n{hex}\r\n")
                }
                None => "400 ERROR\r\n".to_string(),
            },
        }
    }
}

enum Delivery {
    /// A connection attempt has its answer.
    Connect(Weak<FakeDevice>, u64),
    /// A server's reply arrives on a connection.
    Reply(Weak<FakeDevice>, u64, Vec<u8>),
    /// The server closed the connection.
    PeerClosed(Weak<FakeDevice>, u64),
    /// A server notices the client closed its connection.
    ServerSeesClose(usize),
}

#[derive(Default)]
struct Hub {
    servers: Vec<ServerSim>,
    queue: VecDeque<Delivery>,
    /// `AmcpDevice::reconnectTimer`s that run, with when each was started
    /// (`seq`).
    reconnects: Vec<(Instant, u64, Weak<FakeDevice>)>,
    /// Numbers timer starts in the order the harness sees them.
    seq: u64,
}

impl Hub {
    fn number(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }
}

struct DevState {
    connected: bool,
    connecting: bool,
    /// Moves on with each connection attempt and each cancelled one.
    attempt: u64,
    /// Moves on with each connection made or lost; replies of an earlier one
    /// are lost with it.
    connection: u64,
    server: Option<usize>,
    disabled: bool,
    reconnect_active: bool,
    decoder: LineDecoder,
    parser: ReplyParser,
}

/// `CasparDevice` as the managers see it, over the servers above.
struct FakeDevice {
    me: Weak<FakeDevice>,
    address: String,
    port: i32,
    hub: Arc<Mutex<Hub>>,
    state: Mutex<DevState>,
    signals: Bus<DeviceEvent>,
}

impl FakeDevice {
    fn new(hub: Arc<Mutex<Hub>>, address: &str, port: i32) -> Arc<Self> {
        Arc::new_cyclic(|me| FakeDevice {
            me: me.clone(),
            address: address.to_string(),
            port,
            hub,
            state: Mutex::new(DevState {
                connected: false,
                connecting: false,
                attempt: 0,
                connection: 0,
                server: None,
                disabled: false,
                reconnect_active: false,
                decoder: LineDecoder::new(),
                parser: ReplyParser::new(),
            }),
            signals: Bus::new(),
        })
    }

    /// `AmcpDevice::scheduleReconnect`: one pending retry at most.
    fn schedule_reconnect(&self) {
        let mut state = self.state.lock().unwrap();
        if !state.reconnect_active {
            state.reconnect_active = true;
            drop(state);
            let mut hub = self.hub.lock().unwrap();
            let seq = hub.number();
            hub.reconnects.push((
                Instant::now() + Duration::from_millis(5000),
                seq,
                self.me.clone(),
            ));
        }
    }

    /// The socket goes without a word to the device's listeners: closed by
    /// `disconnectFromHost` with its signals blocked, or destroyed with the
    /// device. A connection the server has, it sees close. An attempt still
    /// under way was already taken by the server's kernel on loopback, so
    /// the server sees it come and go.
    fn let_go(&self, state: &mut DevState) {
        if state.connecting {
            state.connecting = false;
            state.attempt += 1;
            let mut hub = self.hub.lock().unwrap();
            let found = hub
                .servers
                .iter()
                .position(|s| s.listening && s.address == self.address && s.port == self.port);
            if let Some(index) = found {
                hub.servers[index].log.push("accept".to_string());
                hub.queue.push_back(Delivery::ServerSeesClose(index));
            }
        }
        if state.connected {
            if let Some(index) = state.server {
                let mut hub = self.hub.lock().unwrap();
                let me = self.me.clone();
                hub.servers[index]
                    .connections
                    .retain(|c| !Weak::ptr_eq(c, &me) && c.strong_count() > 0);
                hub.queue.push_back(Delivery::ServerSeesClose(index));
            }
        }
        state.connected = false;
        state.connection += 1;
        state.server = None;
    }

    fn reconnect_fired(&self) {
        self.state.lock().unwrap().reconnect_active = false;
        self.connect_device();
    }

    fn connected_to(&self, server: usize) {
        let connection = {
            let mut state = self.state.lock().unwrap();
            if !state.connecting {
                return;
            }
            state.connecting = false;
            state.connected = true;
            state.connection += 1;
            state.server = Some(server);
            state.decoder = LineDecoder::new();
            state.parser = ReplyParser::new();
            state.connection
        };
        let _ = connection;
        self.signals
            .publish(DeviceEvent::ConnectionStateChanged { connected: true });
    }

    fn deliver(&self, delivery: Delivery, hub: &Arc<Mutex<Hub>>) {
        match delivery {
            Delivery::Connect(_, attempt) => {
                {
                    let state = self.state.lock().unwrap();
                    if !state.connecting || state.attempt != attempt {
                        return;
                    }
                }
                let server = {
                    let mut hub = hub.lock().unwrap();
                    let found = hub.servers.iter().position(|s| {
                        s.listening && s.address == self.address && s.port == self.port
                    });
                    if let Some(index) = found {
                        hub.servers[index].log.push("accept".to_string());
                        hub.servers[index].connections.push(self.me.clone());
                    }
                    found
                };
                match server {
                    Some(index) => self.connected_to(index),
                    // Refused: the socket goes back to unconnected, and the
                    // device says nothing.
                    None => self.state.lock().unwrap().connecting = false,
                }
            }
            Delivery::Reply(_, connection, bytes) => {
                let events = {
                    let mut state = self.state.lock().unwrap();
                    if !state.connected || state.connection != connection {
                        return;
                    }
                    let mut events = Vec::new();
                    let state = &mut *state;
                    for line in state.decoder.push(&bytes) {
                        if let Some(reply) = state.parser.feed_line(&line) {
                            events.extend(interpret(&reply));
                        }
                    }
                    events
                };
                for event in events {
                    self.signals.publish(event);
                }
            }
            Delivery::PeerClosed(_, connection) => {
                {
                    let mut state = self.state.lock().unwrap();
                    if !state.connected || state.connection != connection {
                        return;
                    }
                    state.connected = false;
                    state.connection += 1;
                    state.server = None;
                }
                self.signals
                    .publish(DeviceEvent::ConnectionStateChanged { connected: false });
                self.schedule_reconnect();
            }
            Delivery::ServerSeesClose(_) => unreachable!(),
        }
    }
}

impl Drop for FakeDevice {
    /// The original's device is destroyed with its last `QSharedPointer`,
    /// and its socket with it.
    fn drop(&mut self) {
        let mut state = std::mem::replace(
            self.state.get_mut().unwrap(),
            DevState {
                connected: false,
                connecting: false,
                attempt: 0,
                connection: 0,
                server: None,
                disabled: false,
                reconnect_active: false,
                decoder: LineDecoder::new(),
                parser: ReplyParser::new(),
            },
        );
        self.let_go(&mut state);
    }
}

impl CasparDevice for FakeDevice {
    fn address(&self) -> String {
        self.address.clone()
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn is_connected(&self) -> bool {
        self.state.lock().unwrap().connected
    }

    fn connect_device(&self) {
        {
            let mut state = self.state.lock().unwrap();
            if state.connected {
                return;
            }
            if !state.connecting {
                state.connecting = true;
                state.attempt += 1;
                let attempt = state.attempt;
                drop(state);
                self.hub
                    .lock()
                    .unwrap()
                    .queue
                    .push_back(Delivery::Connect(self.me.clone(), attempt));
            }
        }
        self.schedule_reconnect();
    }

    fn disconnect_device(&self) {
        {
            let mut state = self.state.lock().unwrap();
            self.let_go(&mut state);
        }
        self.signals
            .publish(DeviceEvent::ConnectionStateChanged { connected: false });
    }

    fn refresh_server_version(&self) {
        self.write(&commands::refresh_server_version());
    }

    fn refresh_channels(&self) {
        self.write(&commands::refresh_channels());
    }

    fn refresh_media(&self) {
        self.write(&commands::refresh_media());
    }

    fn refresh_template(&self) {
        self.write(&commands::refresh_template());
    }

    fn refresh_data(&self) {
        self.write(&commands::refresh_data());
    }

    fn refresh_thumbnail(&self) {
        self.write(&commands::refresh_thumbnail());
    }

    fn retrieve_thumbnail(&self, name: &str) {
        self.write(&commands::retrieve_thumbnail(name));
    }

    fn set_disable_commands(&self, disable: bool) {
        self.state.lock().unwrap().disabled = disable;
    }

    fn write(&self, command: &str) {
        let (server, connection) = {
            let state = self.state.lock().unwrap();
            if !state.connected || state.disabled {
                return;
            }
            (state.server, state.connection)
        };
        let Some(index) = server else { return };
        let line = command.trim();
        let mut hub = self.hub.lock().unwrap();
        hub.servers[index].log.push(format!("> {line}"));
        let reply = hub.servers[index].answer(line);
        hub.queue.push_back(Delivery::Reply(
            self.me.clone(),
            connection,
            reply.into_bytes(),
        ));
    }

    fn subscribe(&self) -> Subscription<DeviceEvent> {
        self.signals.subscribe()
    }
}

// ---------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------

struct Sim {
    hub: Arc<Mutex<Hub>>,
    database: Arc<caspar_db::Database>,
    dump: rusqlite::Connection,
    events: Arc<EventManager>,
    devices: DeviceManager,
    library: LibraryManager,
    bus: Subscription<Event>,
    manager: Subscription<DeviceManagerEvent>,
    /// The library's refresh timer deadline and when it was started.
    refresh_mark: (Option<Instant>, u64),
    dm: Vec<String>,
    names: Vec<String>,
}

fn utf16_sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    names
}

impl Sim {
    fn new(dir: &Path, names: Vec<String>) -> Self {
        let path = dir.join("Database.s3db");
        let database = Arc::new(open_database(&DatabaseSource::File(path.clone())).unwrap());
        for existing in database.get_devices() {
            database.delete_device(existing.id);
        }
        let store: Arc<dyn Store> = database.clone();
        let hub = Arc::new(Mutex::new(Hub::default()));
        let factory_hub = hub.clone();
        let events = Arc::new(EventManager::new());
        let devices = DeviceManager::new(store.clone(), move |address: &str, port: i32| {
            FakeDevice::new(factory_hub.clone(), address, port) as SharedDevice
        });
        // Built before anything starts, as Main.cpp builds the managers.
        let library = LibraryManager::new(Services {
            events: events.clone(),
            devices: devices.clone(),
            database: store,
        });
        let bus = events.subscribe();
        let manager = devices.subscribe();
        Sim {
            hub,
            database,
            dump: rusqlite::Connection::open(path).unwrap(),
            events,
            devices,
            library,
            bus,
            manager,
            refresh_mark: (None, 0),
            dm: Vec::new(),
            names,
        }
    }

    /// Let the clock's tasks (the timed-lock ticker) run.
    async fn yield_a_while() {
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
    }

    /// Everything due at this moment, until nothing is left.
    async fn settle(&mut self) {
        loop {
            Self::yield_a_while().await;
            // Of a server's retry and the library's refresh timer due at one
            // moment, Qt fires the one started first.
            let mut worked = self.fire_reconnects(true);
            worked |= self.library.pump();
            self.observe_refresh_timer();
            // Read as they come, so no event holds on to a server the
            // manager let go of (the original's is destroyed there and then).
            self.collect_dm();

            let delivery = self.hub.lock().unwrap().queue.pop_front();
            if let Some(delivery) = delivery {
                worked = true;
                match delivery {
                    Delivery::ServerSeesClose(index) => {
                        self.hub.lock().unwrap().servers[index]
                            .log
                            .push("closed".to_string());
                    }
                    Delivery::Connect(ref device, _)
                    | Delivery::Reply(ref device, _, _)
                    | Delivery::PeerClosed(ref device, _) => {
                        if let Some(device) = device.upgrade() {
                            device.deliver(delivery, &self.hub);
                        }
                    }
                }
            }

            worked |= self.fire_reconnects(false);

            if !worked {
                break;
            }
        }
    }

    /// Number the library's refresh timer when it was (re)started.
    fn observe_refresh_timer(&mut self) {
        let deadline = self.library.auto_refresh_deadline();
        if self.refresh_mark.0 != deadline {
            let seq = self.hub.lock().unwrap().number();
            self.refresh_mark = (deadline, seq);
        }
    }

    /// Fire the server retries that are due. With `only_earlier`, only those
    /// started before the library's refresh timer, when that is due too.
    fn fire_reconnects(&mut self, only_earlier: bool) -> bool {
        self.observe_refresh_timer();
        let now = Instant::now();
        let refresh_due = self.refresh_mark.0.is_some_and(|at| at <= now);
        if only_earlier && !refresh_due {
            return false;
        }
        let refresh_seq = self.refresh_mark.1;
        let due: Vec<Weak<FakeDevice>> = {
            let mut hub = self.hub.lock().unwrap();
            let (due, later): (Vec<_>, Vec<_>) = hub
                .reconnects
                .drain(..)
                .partition(|(at, seq, _)| *at <= now && (!only_earlier || *seq < refresh_seq));
            hub.reconnects = later;
            due.into_iter().map(|(_, _, device)| device).collect()
        };
        let worked = !due.is_empty();
        for device in due {
            if let Some(device) = device.upgrade() {
                device.reconnect_fired();
            }
        }
        worked
    }

    fn timed_locks_running(&self) -> bool {
        self.names
            .iter()
            .any(|name| (1..=4).any(|channel| self.devices.is_timed_lock(name, channel)))
    }

    /// Let `ms` pass, everything due on the way happening when it is due.
    async fn wait(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            self.settle().await;
            let now = Instant::now();
            if now >= until {
                break;
            }
            let mut next = until;
            if let Some(at) = self.library.next_deadline() {
                next = next.min(at);
            }
            if let Some(at) = self
                .hub
                .lock()
                .unwrap()
                .reconnects
                .iter()
                .map(|r| r.0)
                .min()
            {
                next = next.min(at);
            }
            if self.timed_locks_running() {
                next = next.min(now + Duration::from_millis(1));
            }
            let next = next.max(now);
            tokio::time::advance(next - now).await;
        }
    }

    fn device_model(&self, fields: &[String], id: i32) -> DeviceModel {
        DeviceModel {
            id,
            name: fields[1].clone(),
            address: fields[2].clone(),
            port: fields[3].parse().unwrap(),
            shadow: fields[4].clone(),
            ..DeviceModel::default()
        }
    }

    async fn step(&mut self, step: &str) -> (Vec<String>, bool) {
        let fields: Vec<String> = step.split('\t').map(unescape).collect();
        let field = |i: usize| fields.get(i).cloned().unwrap_or_default();
        let int = |i: usize| field(i).parse::<i32>().unwrap();
        let mut timed = false;
        match fields[0].as_str() {
            "config" => {
                self.database
                    .update_configuration(&ConfigurationModel::new(0, field(1), field(2)))
            }
            "server" => {
                let mut hub = self.hub.lock().unwrap();
                hub.servers.push(ServerSim {
                    address: field(1),
                    port: int(2),
                    listening: true,
                    ..ServerSim::default()
                });
            }
            "content" => {
                let lines = if field(3).is_empty() {
                    Vec::new()
                } else {
                    field(3).split('\n').map(str::to_string).collect()
                };
                self.hub.lock().unwrap().servers[int(1) as usize]
                    .content
                    .insert(field(2), lines);
            }
            "add" => {
                let _ = self.database.insert_device(&self.device_model(&fields, 0));
            }
            "remove" => {
                let id = self.database.get_device_by_name(&field(1)).id;
                self.database.delete_device(id);
            }
            "edit" => {
                let id = self.database.get_device_by_name(&field(1)).id;
                let model = self.device_model(&fields, id);
                self.database.update_device(&model);
            }
            "shadow" => {
                let mut model = self.database.get_device_by_name(&field(1));
                model.shadow = field(2);
                self.database.update_device(&model);
            }
            "start" => {
                self.events.initialize();
                self.library.initialize();
                self.devices.initialize();
            }
            "refresh" => self.events.fire(RefreshLibraryEvent::new(int(1))),
            "auto" => self
                .events
                .fire(AutoRefreshLibraryEvent::new(field(1) == "1", int(2))),
            "lock" => self.devices.toggle_channel_lock(&field(1), int(2)),
            "glock" => self.devices.toggle_global_channel_lock(int(1)),
            "timed" => self
                .devices
                .set_timed_channel_lock(&field(1), int(2), int(3)),
            "up" => self.hub.lock().unwrap().servers[int(1) as usize].listening = true,
            "down" | "drop" => {
                let index = int(1) as usize;
                let connections =
                    std::mem::take(&mut self.hub.lock().unwrap().servers[index].connections);
                let devices: Vec<Arc<FakeDevice>> =
                    connections.iter().filter_map(Weak::upgrade).collect();
                let closed: Vec<Delivery> = devices
                    .iter()
                    .map(|device| {
                        let connection = device.state.lock().unwrap().connection;
                        Delivery::PeerClosed(Arc::downgrade(device), connection)
                    })
                    .collect();
                let mut hub = self.hub.lock().unwrap();
                hub.queue.extend(closed);
                if fields[0] == "down" {
                    hub.servers[index].listening = false;
                }
                hub.servers[index].log.push(fields[0].clone());
                drop(hub);
                drop(devices);
            }
            "wait" => timed = true,
            other => panic!("unknown step {other}"),
        }
        if timed {
            self.wait(field(1).parse().unwrap()).await;
        } else {
            self.settle().await;
        }

        let mut lines = Vec::new();
        let mut hub = self.hub.lock().unwrap();
        for (i, server) in hub.servers.iter_mut().enumerate() {
            for line in server.log.drain(..) {
                lines.push(format!("io {i} {}", esc(&line)));
            }
        }
        drop(hub);
        (lines, timed)
    }

    fn take_dm(&mut self) -> Vec<String> {
        self.collect_dm();
        std::mem::take(&mut self.dm)
    }

    fn collect_dm(&mut self) {
        while let Some(event) = self.manager.try_recv() {
            self.dm.push(match event {
                DeviceManagerEvent::DeviceAdded(device) => {
                    format!("added {}:{}", device.address(), device.port())
                }
                DeviceManagerEvent::DeviceRemoved => "removed".to_string(),
                DeviceManagerEvent::ChannelLockChanged {
                    device_name,
                    channel,
                    locked,
                } => format!("lock {} {channel} {}", esc(&device_name), i32::from(locked)),
                DeviceManagerEvent::TimedLockTick {
                    device_name,
                    channel,
                    remaining_secs,
                } => format!("tick {} {channel} {remaining_secs}", esc(&device_name)),
            });
        }
    }

    fn take_ev(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(event) = self.bus.try_recv() {
            lines.push(match event {
                Event::Statusbar(e) => format!(
                    "statusbar {} {} {}",
                    e.timeout,
                    i32::from(e.is_error),
                    esc(&e.message)
                ),
                Event::MediaChanged(_) => "media".to_string(),
                Event::TemplateChanged(_) => "template".to_string(),
                Event::DataChanged(_) => "data".to_string(),
                Event::RefreshLibrary(e) => format!("refresh {}", e.delay),
                Event::AutoRefreshLibrary(e) => {
                    format!("autorefresh {} {}", i32::from(e.auto_refresh), e.interval)
                }
                _ => continue,
            });
        }
        lines
    }

    fn state_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for model in self.devices.device_models() {
            let up = self
                .devices
                .device_by_name(&model.name)
                .is_some_and(|d| d.is_connected());
            lines.push(format!(
                "device {} {}:{} {} {}",
                esc(&model.name),
                model.address,
                model.port,
                esc(&model.shadow),
                if up { "up" } else { "down" }
            ));
        }
        for name in utf16_sorted(self.names.clone()) {
            let locked = self.devices.locked_channels(&name);
            if locked.is_empty() {
                continue;
            }
            let parts: Vec<String> = locked
                .iter()
                .map(|&channel| {
                    if self.devices.is_timed_lock(&name, channel) {
                        format!(
                            "{channel}/{}s",
                            self.devices.remaining_lock_seconds(&name, channel)
                        )
                    } else {
                        channel.to_string()
                    }
                })
                .collect();
            lines.push(format!("locked {} {}", esc(&name), parts.join(",")));
        }
        let global = self.devices.global_locked_channels();
        if !global.is_empty() {
            let parts: Vec<String> = global.iter().map(i32::to_string).collect();
            lines.push(format!("global {}", parts.join(",")));
        }
        lines.push(format!(
            "timer {} {} workers {}",
            if self.library.auto_refresh_active() {
                "on"
            } else {
                "off"
            },
            self.library.auto_refresh_interval(),
            self.library.thumbnail_workers().len()
        ));
        lines
    }

    fn db_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut query = self
            .dump
            .prepare("SELECT Port, quote(Name), quote(Address), quote(Shadow), quote(Version), quote(Channels), quote(coalesce(ChannelFormats, '')) FROM Device ORDER BY Id")
            .unwrap();
        let rows = query
            .query_map([], |row| {
                let mut fields = vec![row.get::<_, i64>(0)?.to_string()];
                for i in 1..7 {
                    fields.push(row.get::<_, String>(i)?);
                }
                Ok(fields.join(" | "))
            })
            .unwrap();
        for row in rows {
            lines.push(format!("device {}", esc(&row.unwrap())));
        }
        let mut query = self
            .dump
            .prepare(
                "SELECT quote(d.Name), quote(l.Name), quote(t.Value), quote(coalesce(l.Timecode, '')), quote(l.Size), quote(l.Timestamp), \
                 quote(th.Timestamp), quote(th.Size), quote(th.Data) \
                 FROM Library l LEFT JOIN Device d ON d.Id = l.DeviceId LEFT JOIN Type t ON t.Id = l.TypeId \
                 LEFT JOIN Thumbnail th ON th.Id = l.ThumbnailId ORDER BY l.DeviceId, l.Id",
            )
            .unwrap();
        let rows = query
            .query_map([], |row| {
                (0..9)
                    .map(|i| row.get::<_, String>(i))
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map(|fields| fields.join(" | "))
            })
            .unwrap();
        for row in rows {
            lines.push(format!("library {}", esc(&row.unwrap())));
        }
        let count: i64 = self
            .dump
            .query_row("SELECT count(*) FROM Thumbnail", [], |row| row.get(0))
            .unwrap();
        lines.push(format!("thumbnails {count}"));
        lines
    }
}

/// The transcript of one case, as the oracle writes it.
fn run_case(case: &Case) -> String {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.block_on(async {
        let mut sim = Sim::new(dir.path(), case.names.clone());
        let mut out = String::new();
        let mut last_db: Option<Vec<String>> = None;
        for (number, step) in case.steps.iter().enumerate() {
            // Nothing from the step before is left over.
            let _ = sim.take_dm();
            let _ = sim.take_ev();
            let (io, timed) = sim.step(step).await;
            out.push_str(&format!("[{number}] {}\n", esc(step)));
            for line in io {
                out.push_str(&line);
                out.push('\n');
            }
            let mut dm = sim.take_dm();
            if timed {
                dm.sort();
            }
            for line in dm {
                out.push_str(&format!("dm {line}\n"));
            }
            let mut ev = sim.take_ev();
            ev.sort();
            for line in ev {
                out.push_str(&format!("ev {line}\n"));
            }
            for line in sim.state_lines() {
                out.push_str(&format!("st {line}\n"));
            }
            let db = sim.db_lines();
            if last_db.as_ref() == Some(&db) {
                out.push_str("db same\n");
            } else {
                for line in &db {
                    out.push_str(&format!("db {line}\n"));
                }
            }
            last_db = Some(db);
        }
        out
    })
}

// ---------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn read_gz(path: &Path) -> String {
    let file = std::fs::File::open(path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (run oracle/bus_differential/build.sh)",
            path.display()
        )
    });
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// `=== name` sections of a transcript file.
fn read_transcripts(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut name: Option<String> = None;
    let mut body = String::new();
    for line in text.lines() {
        if let Some(next) = line.strip_prefix("=== ") {
            if let Some(name) = name.take() {
                out.insert(name, std::mem::take(&mut body));
            }
            name = Some(next.to_string());
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(name) = name {
        out.insert(name, body);
    }
    out
}

/// Where two transcripts part, with the step it happened in.
fn first_difference(case: &Case, expected: &str, actual: &str) -> Option<String> {
    if expected == actual {
        return None;
    }
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let at = e
        .iter()
        .zip(a.iter())
        .position(|(x, y)| x != y)
        .unwrap_or(e.len().min(a.len()));
    let step_start = e[..at.min(e.len())]
        .iter()
        .rposition(|l| l.starts_with('['))
        .unwrap_or(0);
    let mut report = format!(
        "case {} parts at line {}\n  C++:  {}\n  Rust: {}\n",
        case.name,
        at + 1,
        e.get(at).unwrap_or(&"(end)"),
        a.get(at).unwrap_or(&"(end)")
    );
    report.push_str("--- steps\n");
    report.push_str(&case.steps.join("\n"));
    report.push_str("\n--- C++ (from the step that differs)\n");
    for line in e.iter().skip(step_start).take(at - step_start + 12) {
        report.push_str(line);
        report.push('\n');
    }
    report.push_str("--- Rust\n");
    for line in a.iter().skip(step_start).take(at - step_start + 12) {
        report.push_str(line);
        report.push('\n');
    }
    Some(report)
}

/// Whether the transcripts part because the original started a second
/// thumbnail worker for a server whose first one was still fetching: in the
/// step where they first differ, the original ends with more workers than
/// the port. From there the retrieves and the worker count part on purpose.
// difference: core/one-thumbnail-worker-per-server
fn second_thumbnail_worker(expected: &str, actual: &str) -> bool {
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let Some(at) = e.iter().zip(a.iter()).position(|(x, y)| x != y) else {
        return false;
    };
    let step_start = e[..at]
        .iter()
        .rposition(|l| l.starts_with('['))
        .unwrap_or(0);
    // The step's "workers" count, after its io and events.
    let workers = |lines: &[&str]| {
        lines
            .iter()
            .skip(step_start + 1)
            .take_while(|l| !l.starts_with('['))
            .find_map(|l| l.strip_prefix("st timer "))
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|n| n.parse::<usize>().ok())
    };
    matches!((workers(&e), workers(&a)), (Some(c), Some(r)) if c > r)
}

/// Cases where the original started a second thumbnail worker for a server
/// whose first one was still fetching. Here the newer list joins the running
/// worker, so the retrieves and the worker count part from the C++ transcript
/// from that list on.
// difference: core/one-thumbnail-worker-per-server
const SECOND_THUMBNAIL_WORKER: &[&str] = &["350-15", "350-104", "350-188"];

// difference: core/kept-channel-formats-null-when-no-channels
#[test]
fn cases_match_the_original() {
    let cases = read_cases(&read_gz(&golden_dir().join("bus_differential.cases.gz")));
    let transcripts = read_transcripts(&read_gz(
        &golden_dir().join("bus_differential.transcript.gz"),
    ));
    assert!(cases.len() >= 100, "only {} cases", cases.len());
    let mut failures = Vec::new();
    for case in &cases {
        let expected = transcripts
            .get(&case.name)
            .unwrap_or_else(|| panic!("no C++ transcript for {}", case.name));
        let differs = first_difference(case, expected, &run_case(case));
        if SECOND_THUMBNAIL_WORKER.contains(&case.name.as_str()) {
            assert!(
                differs.is_some(),
                "{} now matches: take it off SECOND_THUMBNAIL_WORKER",
                case.name
            );
            // The test live_random_cases relies on to excuse such cases.
            assert!(
                second_thumbnail_worker(expected, &run_case(case)),
                "{} is not recognised as a second thumbnail worker",
                case.name
            );
            continue;
        }
        if let Some(report) = differs {
            failures.push(report);
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from the original; first:\n{}",
        failures.len(),
        cases.len(),
        failures[0]
    );
}

/// The committed cases: a fixed seed.
const SEED: u64 = 0x350;
const CASES: usize = 200;

#[test]
#[ignore = "writes the cases file for oracle/bus_differential/build.sh"]
fn write_the_cases() {
    let path = std::env::var("BUS_DIFF_WRITE").expect("BUS_DIFF_WRITE=<file>");
    let count = std::env::var("BUS_DIFF_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(CASES);
    std::fs::write(path, write_cases(&generate_cases(SEED, count))).unwrap();
}

/// Runs one case through the C++ oracle binary.
fn run_oracle(oracle: &Path, cases_file: &Path, case: &Case) -> String {
    let output = std::process::Command::new(oracle)
        .arg(cases_file)
        .arg(&case.name)
        .env("QT_QPA_PLATFORM", "offscreen")
        .output()
        .expect("the oracle to run");
    assert!(
        output.status.success(),
        "oracle failed on {}: {}",
        case.name,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Fresh random cases against the built oracle; skipped unless
/// `BUS_DIFF_ORACLE` is set (the oracle nightly sets it).
#[test]
fn live_random_cases() {
    let Some(oracle) = std::env::var_os("BUS_DIFF_ORACLE").map(PathBuf::from) else {
        eprintln!("BUS_DIFF_ORACLE not set; skipped");
        return;
    };
    if !oracle.exists() {
        eprintln!("BUS_DIFF_ORACLE {oracle:?} was not built; skipped");
        return;
    }
    let seed = std::env::var("BUS_DIFF_SEED")
        .ok()
        .and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    let count = std::env::var("BUS_DIFF_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(200);
    eprintln!("bus differential: seed {seed:x}, {count} cases");
    let cases = generate_cases(seed, count);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("live.cases");
    std::fs::File::create(&file)
        .unwrap()
        .write_all(write_cases(&cases).as_bytes())
        .unwrap();

    let next = Mutex::new(0usize);
    let failures = Mutex::new(Vec::new());
    let excused = Mutex::new(Vec::<String>::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            scope.spawn(|| loop {
                let i = {
                    let mut next = next.lock().unwrap();
                    let i = *next;
                    *next += 1;
                    i
                };
                let Some(case) = cases.get(i) else { return };
                let expected = run_oracle(&oracle, &file, case);
                let actual = run_case(case);
                if let Ok(dump) = std::env::var("BUS_DIFF_DUMP") {
                    if expected != actual {
                        let dump = Path::new(&dump);
                        std::fs::create_dir_all(dump).unwrap();
                        std::fs::write(dump.join(format!("{}.cpp", case.name)), &expected).unwrap();
                        std::fs::write(dump.join(format!("{}.rust", case.name)), &actual).unwrap();
                    }
                }
                if second_thumbnail_worker(&expected, &actual) {
                    excused.lock().unwrap().push(case.name.clone());
                } else if let Some(report) = first_difference(case, &expected, &actual) {
                    failures.lock().unwrap().push(report);
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    let excused = excused.into_inner().unwrap();
    if !excused.is_empty() {
        eprintln!(
            "{} cases part where the original starts a second thumbnail worker \
             (difference core/one-thumbnail-worker-per-server): {}",
            excused.len(),
            excused.join(" ")
        );
    }
    assert!(
        failures.is_empty(),
        "seed {seed:x}: {} of {count} cases differ; first:\n{}",
        failures.len(),
        failures[0]
    );
}

/// The case reader and writer agree, and every step the generator makes is
/// one the runner knows.
#[test]
fn generated_cases_round_trip() {
    let cases = generate_cases(1, 20);
    let again = read_cases(&write_cases(&cases));
    assert_eq!(cases.len(), again.len());
    for (a, b) in cases.iter().zip(&again) {
        assert_eq!(a.steps, b.steps);
        assert_eq!(a.names, b.names);
    }
    for case in cases.iter().take(5) {
        assert!(run_case(case).contains("[0] "));
    }
}

fn case_of(steps: &[&str]) -> Case {
    Case {
        name: "hand".to_string(),
        names: vec!["A".to_string()],
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

/// A thumbnail worker started before the refresh timer, and due at the same
/// moment, asks for its thumbnail before the refresh clears it, as Qt fires
/// the timer started first. Both were started at the same moment here, the
/// worker by the refresh's THUMBNAIL LIST reply and the timer by the step
/// after it.
// difference: core/fixed-library-timers-due-at-once-fire-in-qt-order
#[test]
fn timers_due_at_once_fire_in_the_order_they_were_started() {
    let transcript = run_case(&case_of(&[
        "config\tStoreThumbnailsInDatabase\ttrue",
        "server\t127.0.0.1\t0",
        "content\t0\tmedia\t\"AMB\" MOVIE 1 20170413102415 250 1/25",
        "content\t0\tthumbs\t\"AMB\" 20170413T102415 1234",
        "add\tA\t127.0.0.1\t0\tNo",
        "start",
        "auto\t1\t2000",
        "wait\t2000",
    ]));
    let last = transcript.rsplit("\n[7] ").next().unwrap();
    let retrieve = last.find("> THUMBNAIL RETRIEVE").expect("the worker asked");
    let refresh = last.find("> VERSION SERVER").expect("the refresh asked");
    assert!(retrieve < refresh, "{last}");
}

/// A server that reports no channels: the original joins an empty list into
/// a null string, which SQLite stores as NULL; the port stores ''.
// difference: core/kept-channel-formats-null-when-no-channels
#[test]
fn no_channels_store_empty_channel_formats() {
    let case = case_of(&[
        "server\t127.0.0.1\t0",
        "content\t0\tinfo\t",
        "add\tA\t127.0.0.1\t0\tNo",
        "start",
    ]);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    runtime.block_on(async {
        let mut sim = Sim::new(dir.path(), case.names.clone());
        for step in &case.steps {
            sim.step(step).await;
        }
        let formats: Option<String> = sim
            .dump
            .query_row("SELECT ChannelFormats FROM Device", [], |row| row.get(0))
            .unwrap();
        assert_eq!(formats.as_deref(), Some(""));
    });
}
