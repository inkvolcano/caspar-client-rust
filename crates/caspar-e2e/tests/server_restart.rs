//! Item 325: a server dies and comes back in the middle of a show, end to
//! end over real sockets and through the parts the window uses
//! (`ClientCore`, `OnAirHost`, the Server Status feed).
//!
//! While the server is gone an AutoPlay chain with an autoplay gateway, a
//! Duration STOP, an Auto-Loop and a timed channel lock are all running. What
//! the C++ client does, and so what this expects (the timelines are pinned
//! against the original itself, to the millisecond, by
//! `crates/caspar-onair/tests/timeline_oracle.rs`'s restart cases; this test
//! proves the real connection and window path behave the same):
//!
//! - the client's timers run on whatever the server does: the chain moves on,
//!   the STOP comes due, the Auto-Loop counts down, the lock runs out;
//! - a command that comes due while the server is down is not sent
//!   (`AmcpDevice::writeMessage` drops it while `connected` is false, and
//!   every row's `executePlay`/`executeStop` checks `isConnected()` first),
//!   and nothing is kept to be sent later: after the reconnect there is no
//!   burst of what was missed, and nothing is sent twice;
//! - the drop is seen at once and the client tries again 5 s later, then
//!   every 5 s (`AmcpDevice::scheduleReconnect`), and on reconnect asks its
//!   usual questions (`VERSION`, `INFO`, `CLS`, `TLS`, `DATA LIST`,
//!   `THUMBNAIL LIST`) and nothing else;
//! - what the operator sees: the Server Status row turns red and its button
//!   says "Connect", its media light goes out, and both come back
//!   ("Disconnect", media light on once `CLS` is answered) when the server
//!   does (`ServerStatusPanelWidget::deviceConnectionStateChanged`,
//!   `deviceMediaChanged`). No status bar line is shown for either: the
//!   original has none.

use std::time::{Duration, Instant};

use caspar_core::ClientCore;
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_panel_status::server_status::{ServerStatusModel, ServerStatusSettings};
use caspar_resilience::{Behaviour, FakeServer, Line, GREETING};
use caspar_rundown::{ActionSource, CommandRundown, Effect, ItemId, PlayoutType, TriggerBanks};
use caspar_ui::onair_host::{OnAirHost, Outside};
use caspar_ui::server_status_feed::ServerStatusFeed;

const SERVER: &str = "A";
/// One still of the chain to the next.
const STEP_MS: u64 = 1_700;
/// How early a command may look. The engine's clock counts whole milliseconds,
/// as the C++ client's does, so a delay runs from the start of the millisecond
/// the key press or report fell in: up to 1 ms before the moment noted here.
const EARLY: u64 = 1;
const CHAIN: [&str; 6] = ["C1", "C2", "C3", "C4", "C5", "C6"];
/// When the server goes, and when it listens again: the client sees the
/// drop at once and is back one reconnect interval later (about 7,500).
const DOWN_AT: u64 = 2_500;
const UP_AT: u64 = 3_000;
/// The client's reconnect interval (`AmcpDevice::scheduleReconnect`).
const RECONNECT_MS: u64 = 5_000;
/// The Hold row's Duration: its STOP comes due while the server is down.
const HOLD_MS: u64 = 4_000;
/// A timed lock on channel 2, set as the server goes: it runs out while
/// the server is down (the lock is the client's own; its countdown does
/// not care about the server).
const LOCK_SECS: i32 = 2;
const END_MS: u64 = 13_000;
/// The longest one frame of the client may take, here with the time a busy
/// machine takes away in the middle of it.
const FRAME_MS: u64 = 250;

/// A still on channel 1 (the only one the fake server reports, so the only
/// one with a frame rate: a row on a channel without one is not scheduled,
/// as in the original) and `layer`.
fn still(label: &str, layer: i32, duration: u64, auto_play: bool, auto_loop_delay: i32) -> String {
    format!(
        "<item><type>STILL</type><devicename>{SERVER}</devicename><label>{label}</label>\
         <name>{label}</name><channel>1</channel><videolayer>{layer}</videolayer>\
         <delay>0</delay><duration>{duration}</duration><allowgpi>false</allowgpi>\
         <allowremotetriggering>false</allowremotetriggering><remotetriggerid></remotetriggerid>\
         <storyid></storyid><triggerbank>0</triggerbank><transition>CUT</transition>\
         <transitionDuration>1</transitionDuration><tween>Linear</tween>\
         <direction>RIGHT</direction><useauto>false</useauto><triggeronnext>false</triggeronnext>\
         <autoplay>{auto_play}</autoplay><autoloop>false</autoloop>\
         <autoloopdelay>{auto_loop_delay}</autoloopdelay><color>Transparent</color></item>"
    )
}

fn gateway(exit: bool) -> String {
    let (label, exit_label) = if exit {
        ("G Exit A", "Exit A")
    } else {
        ("G entrance", "")
    };
    format!(
        "<item><type>AUTOPLAYGATEWAY</type><label>{label}</label><channel>1</channel>\
         <videolayer>10</videolayer><delay>0</delay><duration>0</duration>\
         <allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>\
         <gatewayid>G</gatewayid><isexit>{exit}</isexit><exitlabel>{exit_label}</exitlabel>\
         <selectedexitlabel>Exit A</selectedexitlabel><conditionenabled>false</conditionenabled>\
         <conditionoperator>0</conditionoperator><conditionhour>0</conditionhour>\
         <conditionminute>0</conditionminute><conditionsecond>0</conditionsecond>\
         <conditionexitlabel></conditionexitlabel></item>"
    )
}

/// An AutoPlay chain on 1-10 whose gateway jumps over "Skipped", a still
/// on 1-20 that stops itself, and one on 1-30 for Auto-Loop.
fn rundown_xml() -> String {
    let step = STEP_MS;
    let chain = [
        still("C1", 10, step, true, 5),
        still("C2", 10, step, true, 5),
        gateway(false),
        still("Skipped", 10, step, true, 5),
        gateway(true),
        still("C3", 10, step, true, 5),
        still("C4", 10, step, true, 5),
        still("C5", 10, step, true, 5),
        still("C6", 10, step, true, 5),
    ]
    .concat();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\
         <allowremotetriggering>false</allowremotetriggering>\
         <item><type>GROUP</type><label>Chain</label><expanded>true</expanded>\
         <channel>1</channel><videolayer>10</videolayer><delay>0</delay>\
         <duration>0</duration><allowgpi>false</allowgpi>\
         <allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid>\
         <triggerbank>0</triggerbank><notes></notes><autoplay>true</autoplay>\
         <loop>false</loop><autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>\
         <color>Transparent</color><items>{chain}</items></item>{hold}{looper}</items>",
        hold = still("Hold", 20, HOLD_MS, false, 5),
        looper = still("Looper", 30, 0, false, 2),
    )
}

struct Client {
    core: ClientCore,
    rundown: CommandRundown,
    on_air: OnAirHost,
    feed: ServerStatusFeed,
    status: ServerStatusModel,
    zero: Instant,
    /// When the client saw its connection go (`false`) or come (`true`), in
    /// ms from `zero`.
    states: Vec<(u64, bool)>,
    /// When the Server Status media light changed, the same way.
    media: Vec<(u64, bool)>,
    /// Status bar lines the playout reported.
    status_lines: Vec<String>,
    /// When each frame began and ended, the same way.
    frames: Vec<(u64, u64)>,
}

impl Client {
    fn ms(&self) -> u64 {
        self.zero.elapsed().as_millis() as u64
    }

    fn item(&self, label: &str) -> ItemId {
        let tree = self.rundown.tree();
        tree.all()
            .into_iter()
            .find(|&id| tree.item(id).label == label)
            .unwrap_or_else(|| panic!("no row {label}"))
    }

    fn report(&mut self, events: Vec<caspar_onair::Event>) {
        for event in events {
            if let caspar_onair::Event::Rundown(Effect::Statusbar { message, .. }) = event {
                self.status_lines.push(message);
            }
        }
    }

    fn play(&mut self, label: &str) {
        // The operator selects the row and presses F2.
        let item = self.item(label);
        self.rundown.set_current(Some(item));
        let outside = Outside::core(&self.core, None);
        let events = self.on_air.execute(
            &mut self.rundown,
            &outside,
            PlayoutType::Play,
            ActionSource::KeyPress,
            None,
            false,
        );
        self.report(events);
    }

    /// One frame of the window, about every 10 ms, until `until` ms.
    fn run_until(&mut self, until: u64) {
        while self.ms() < until {
            let start = self.ms();
            let effects = self.rundown.take_effects();
            let outside = Outside::core(&self.core, None);
            let events = self.on_air.frame(&mut self.rundown, &outside, effects);
            self.report(events);
            let now = self.ms();
            self.feed
                .pump(&self.core.devices, &mut self.status, now as i64);
            let connected = self.connected();
            if self.states.last().map(|(_, up)| *up) != Some(connected) {
                self.states.push((now, connected));
            }
            let media = self.status.media_received(SERVER);
            if self.media.last().map(|(_, on)| *on) != Some(media) {
                self.media.push((now, media));
            }
            self.frames.push((start, self.ms()));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// When the frames came that could send each still of the chain. A still
    /// starts the next one's timer, so each is due one step after the frame
    /// that sent the one before, and a machine that pauses between frames
    /// (a macOS runner lost 375 ms over the chain) delays all that follow.
    fn chain_could_go_out(&self) -> Vec<u64> {
        let mut due = 0;
        CHAIN
            .iter()
            .map(|_| {
                let sent = self.frames.iter().find(|(start, _)| *start >= due);
                let sent = sent.expect("a frame after each still was due").0;
                due = sent + STEP_MS;
                sent
            })
            .collect()
    }

    fn connected(&self) -> bool {
        self.core
            .devices
            .device_by_name(SERVER)
            .is_some_and(|device| device.is_connected())
    }
}

fn rundown() -> CommandRundown {
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&rundown_xml()).expect("the rundown opens");
    rundown.take_effects();
    rundown
}

fn on_air() -> OnAirHost {
    OnAirHost::with_registry(std::sync::Arc::clone(ClientCore::osc_registry()))
}

/// What was played, by connection: `(connection, ms from zero, line)`,
/// without what the client asks on connect.
fn heard(lines: &[Line], zero: Instant) -> Vec<(usize, u64, String)> {
    lines
        .iter()
        .filter(|line| !GREETING.contains(&line.text.as_str()))
        .map(|line| {
            (
                line.connection,
                line.at.saturating_duration_since(zero).as_millis() as u64,
                line.text.clone(),
            )
        })
        .collect()
}

fn plays(heard: &[(usize, u64, String)], target: &str) -> Vec<(usize, u64, String)> {
    heard
        .iter()
        .filter(|(_, _, text)| text.split_whitespace().nth(1) == Some(target))
        .cloned()
        .collect()
}

#[test]
fn a_server_restart_mid_show_loses_what_was_due_and_replays_nothing() {
    let servers = tokio::runtime::Runtime::new().unwrap();
    let mut server = servers.block_on(FakeServer::start(Behaviour::Answer));

    let folder = tempfile::tempdir().unwrap();
    let database = caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap();
    database.initialize().unwrap();
    for existing in database.get_devices() {
        database.delete_device(existing.id);
    }
    database
        .insert_device(&DeviceModel::new(
            0,
            SERVER,
            "127.0.0.1",
            i32::from(server.port()),
            "",
            "",
            "",
            "",
            "No",
            3,
            "1080i5000,1080i5000,1080i5000",
            0,
            0,
        ))
        .unwrap();
    for (name, value) in [
        ("DurationUnit", "Milliseconds"),
        ("DelayType", "Milliseconds"),
        ("OscControlPort", "0"),
        ("OscMonitorPort", "0"),
        ("OscWebSocketPort", "0"),
    ] {
        database.update_configuration(&ConfigurationModel::new(0, name, value));
    }

    let mut core = ClientCore::open(database).unwrap();
    // The panel listens before any server connects, as the original builds
    // it before the device manager starts.
    let feed = ServerStatusFeed::new(&core.devices);
    core.start();
    let handle = core.handle().unwrap();
    let _runtime = handle.enter();

    let mut client = Client {
        on_air: on_air(),
        core,
        rundown: rundown(),
        feed,
        status: ServerStatusModel::new(ServerStatusSettings::default()),
        zero: Instant::now(),
        states: Vec::new(),
        media: Vec::new(),
        status_lines: Vec::new(),
        frames: Vec::new(),
    };

    // Connected, asked its questions, the media light on.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.connected() {
        assert!(Instant::now() < deadline, "the client never connected");
        std::thread::sleep(Duration::from_millis(5));
    }
    let connected_at = Instant::now();
    while !client.status.media_received(SERVER) {
        assert!(
            Instant::now() < deadline,
            "the client never listed the media"
        );
        client
            .feed
            .pump(&client.core.devices, &mut client.status, 0);
        std::thread::sleep(Duration::from_millis(10));
    }
    // A rehearsal, with a rundown and playout of its own: the first two stills
    // of the chain. A program's code is read from disk when it first runs, and
    // a runner's slow disk held the show's first still up for 0.9 s.
    client.zero = Instant::now();
    client.play("Chain");
    client.run_until(STEP_MS + 200);
    client.rundown = rundown();
    client.on_air = on_air();
    // The show starts once the reconnect timer started with the connecting
    // attempt has run out (it fires while connected and does nothing), so
    // the drop below is retried one interval after the drop itself. A drop
    // within that first interval is retried sooner, when the timer runs out
    // (tests/resilience/tests/reconnect_timer.rs).
    std::thread::sleep(
        (connected_at + Duration::from_millis(RECONNECT_MS + 300))
            .saturating_duration_since(Instant::now()),
    );
    server.drain();

    // The show: the chain, Hold (stops itself after 4 s) and Looper with
    // Auto-Loop on (2 s), all from zero.
    client.zero = Instant::now();
    client.states.clear();
    client.media.clear();
    client.frames.clear();
    client.play("Chain");
    client.play("Hold");
    let looper = client.item("Looper");
    client.rundown.set_item_auto_loop(looper, true);
    client.play("Looper");

    client.run_until(DOWN_AT);
    let down_at = client.ms();
    server.stop();
    // The operator locks channel 2 as the server goes; the lock runs out
    // while it is still down.
    client
        .core
        .devices
        .set_timed_channel_lock(SERVER, 2, LOCK_SECS);
    assert!(client.core.devices.is_channel_locked(SERVER, 2));
    client.run_until(UP_AT);
    servers.block_on(server.restart());

    // Back, one interval after the drop; then Hold is played again by hand.
    let deadline = down_at + RECONNECT_MS + 2_000;
    while !client.connected() {
        assert!(client.ms() < deadline, "the client did not reconnect");
        client.run_until(client.ms() + 10);
    }
    assert!(
        !client.core.devices.is_channel_locked(SERVER, 2),
        "the timed lock ran out while the server was down"
    );
    let back = client.ms() + 500;
    client.run_until(back);
    client.play("Hold");
    client.run_until(END_MS);

    let lines = server.drain();
    let heard = heard(&lines, client.zero);

    // The connection: gone when the server went, back one interval later.
    let seen_down = client.states.iter().find(|(_, up)| !up).map(|(at, _)| *at);
    let seen_up = client
        .states
        .iter()
        .rev()
        .find(|(_, up)| *up)
        .map(|(at, _)| *at);
    let (seen_down, seen_up) = (seen_down.unwrap(), seen_up.unwrap());
    assert!(
        seen_down >= down_at && seen_down <= down_at + 300,
        "the drop was seen at {seen_down} ms, the server went at {down_at}: {:?}",
        client.states
    );
    assert!(
        seen_up >= seen_down + RECONNECT_MS - 100 && seen_up <= seen_down + RECONNECT_MS + 600,
        "back at {seen_up} ms, {} after the drop was seen: {:?}",
        seen_up - seen_down,
        client.states
    );
    assert_eq!(server.accepted(), 2, "one reconnect");
    // On the new connection the client asked its questions again, in order.
    let greeting: Vec<&str> = lines
        .iter()
        .filter(|line| line.connection == 2 && GREETING.contains(&line.text.as_str()))
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(greeting, GREETING, "what the client asked on reconnect");

    // The chain: each still due while connected went out once, on the
    // connection that was up; the ones due while it was down are gone; the
    // gateway jumped over Skipped.
    let chain = plays(&heard, "1-10");
    let mut expected = Vec::new();
    for (i, name) in CHAIN.iter().enumerate() {
        let due = i as u64 * STEP_MS;
        let margin = 250;
        assert!(
            due + margin < seen_down || due > seen_down + margin,
            "test timing: {name} is due at the drop"
        );
        assert!(
            due + margin < seen_up || due > seen_up + margin,
            "test timing: {name} is due at the reconnect"
        );
        if due < seen_down {
            expected.push((1, name.to_string()));
        } else if due > seen_up {
            expected.push((2, name.to_string()));
        }
    }
    let got: Vec<(usize, String)> = chain
        .iter()
        .map(|(connection, _, text)| {
            let name = text.split('"').nth(1).unwrap_or(text).to_string();
            (*connection, name)
        })
        .collect();
    assert_eq!(got, expected, "the chain, by connection: {chain:?}");
    let could = client.chain_could_go_out();
    for (_, at, text) in &chain {
        let name = text.split('"').nth(1).unwrap_or_default();
        let i = CHAIN.iter().position(|n| *n == name).unwrap();
        let (due, could) = (i as u64 * STEP_MS, could[i]);
        assert!(
            *at + EARLY >= due && *at <= could + 300,
            "{name} went out at {at} ms, due at {due}, in a frame at {could}: \
             the chain's timers slipped"
        );
    }

    // No frame of the client's waited for the server, up or down.
    let longest = client.frames.iter().map(|(start, end)| end - start).max();
    assert!(
        longest.unwrap() <= FRAME_MS,
        "a frame took {longest:?} ms: {:?}",
        client.states
    );

    // Hold: PLAY before the drop; its STOP came due while the server was
    // down and was not sent then or later; played again after the reconnect
    // (the lock had run out) it went out once, and its STOP after it.
    let hold: Vec<(usize, String)> = plays(&heard, "1-20")
        .into_iter()
        .map(|(connection, _, text)| {
            (
                connection,
                text.split_whitespace().next().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        hold,
        vec![
            (1, "PLAY".to_string()),
            (2, "PLAY".to_string()),
            (2, "STOP".to_string())
        ],
        "Hold, by connection: {:?}",
        plays(&heard, "1-20")
    );

    // Looper: Auto-Loop went on counting while the server was down; nothing
    // was sent then, and no catching up after: two plays are never closer
    // than the loop's delay.
    let loops = plays(&heard, "1-30");
    assert!(
        loops.iter().any(|(connection, _, _)| *connection == 1)
            && loops.iter().any(|(connection, _, _)| *connection == 2),
        "Looper played on both connections: {loops:?}"
    );
    for (_, at, _) in &loops {
        assert!(
            *at < seen_down || *at >= seen_up,
            "Looper went out at {at} ms while the server was down: {loops:?}"
        );
    }
    for pair in loops.windows(2) {
        assert!(
            pair[1].1 - pair[0].1 >= 1_800,
            "Looper caught up after the reconnect: {loops:?}"
        );
    }

    // Nothing else went out: no stray commands, nothing twice.
    let other: Vec<_> = heard
        .iter()
        .filter(|(_, _, text)| {
            !matches!(
                text.split_whitespace().nth(1),
                Some("1-10" | "1-20" | "1-30")
            )
        })
        .collect();
    assert!(other.is_empty(), "unexpected commands: {other:?}");

    // What the operator saw: the media light went out with the connection
    // and came back once CLS was answered; no status bar line either way.
    assert_eq!(
        client.media.iter().map(|(_, on)| *on).collect::<Vec<_>>(),
        vec![true, false, true],
        "the Server Status media light: {:?}",
        client.media
    );
    assert!(
        client.status_lines.is_empty(),
        "status bar lines: {:?}",
        client.status_lines
    );

    client.core.shutdown();
}
