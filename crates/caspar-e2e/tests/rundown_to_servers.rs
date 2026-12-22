//! A rundown file saved by the C++ client, opened and played: its group with
//! AutoPlay goes to air on two servers, and what reaches them is compared
//! command for command and moment for moment.
//!
//! `fixtures/show.xml` was written by the original's own command classes
//! (`oracle/e2e/build.sh` has them read `fixtures/show.cases` and save it as
//! File > Save does; `fixtures/ORIGINAL_COMMIT` names the checkout). The
//! show:
//!
//! ```text
//! Opener (group, AutoPlay)
//!   Title strap    template, layer 20, two data fields
//!   Bumper         movie, MIX 12, AutoPlay
//!   Sponsor card   still, MIX 6, delay 5, duration 50, AutoPlay
//!   Dim strap      opacity 0.5 on layer 20, delay 10
//!   Headlines      movie, loop, AutoPlay
//! Holding slide    still, no AutoPlay
//! ```
//!
//! Play on the group, with delays in frames on a 25 fps channel, is in the
//! original: everything that does not wait in the AutoPlay chain is played
//! at once (the Bumper as the head of the chain straight away, the strap
//! from its zero-length timer, the opacity ten frames later). When the
//! Bumper is two frames from its end the Sponsor card is started - five
//! frames later, its delay - and when its fifty frames are up it does not
//! stop but hands over to Headlines. The chain ends there: the Holding slide
//! has no AutoPlay.
//!
//! The expected lines were worked out from that reading of
//! `RundownTreeWidget.cpp` and the item widgets; each part on its own is
//! held to the original by an oracle (the file format by `oracle/commands`,
//! each item's commands by `oracle/playout` and `oracle/playout-control`,
//! the timers by `oracle/caspar-onair`). This test is what holds them
//! together. Two things stand in for the outside: the test is the servers'
//! AMCP side on local sockets, and it hands the movies' OSC reports (which a
//! server sends over UDP) to the player directly.

use std::sync::Arc;
use std::time::Duration;

use caspar_commands::Command;
use caspar_core::interfaces::{DeviceModel, Store};
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::ConfigurationModel;
use caspar_onair::{CoreEnv, CoreHost, Env, Event, MovieOscMessage, OnAir, Player, Settings};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{
    ActionSource, CommandRundown, Host, ItemId, PlayoutType, RundownCommand, TriggerBanks,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::Instant;

const SHOW: &str = include_str!("fixtures/show.xml");

const MAIN: &str = "Studio A";
const BACKUP: &str = "Backup";

const STRAP: &str = "CG 1-20 ADD 1 \"STRAPS/LOWER_THIRD\" 1 \"<templateData>\
<componentData id=\\\"f0\\\"><data id=\\\"text\\\" value=\\\"Evening News\\\"/></componentData>\
<componentData id=\\\"f1\\\"><data id=\\\"text\\\" value=\\\"Live &amp; &quot;direct&quot;\\\"/></componentData>\
</templateData>\"";
const BUMPER: &str = "PLAY 1-10 \"BUMPERS/OPEN_25\" MIX 12 Linear RIGHT";
const DIM: &str = "MIXER 1-20 OPACITY 0.5 25 EaseOutSine";
const SPONSOR: &str = "PLAY 1-10 \"CARDS/SPONSOR\" MIX 6 Linear RIGHT";
const HEADLINES: &str = "PLAY 1-10 \"NEWS/HEADLINES\" CUT 0 Linear RIGHT   LOOP";

/// The rows of the show by label.
struct Show {
    group: ItemId,
    bumper: ItemId,
    headlines: ItemId,
}

fn open_show() -> (CommandRundown, Show) {
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(SHOW).expect("the C++ client's file opens");
    // Opening is not playing: what it reported (the remote triggering
    // switch, the changed rows) is for the window.
    rundown.take_effects();

    let tree = rundown.tree();
    let group = tree.top_level()[0];
    let by_label = |label: &str| {
        *tree
            .children(Some(group))
            .iter()
            .find(|&&row| tree.item(row).label == label)
            .unwrap_or_else(|| panic!("no row {label}"))
    };
    let show = Show {
        group,
        bumper: by_label("Bumper"),
        headlines: by_label("Headlines"),
    };
    (rundown, show)
}

/// One complete set of what a server reports about a playing clip, in the
/// order the reports arrive: `file/clip`, `framerate`, `file/name`,
/// `file/time`.
fn osc_reports(file: &str, time: f64, total: f64) -> [MovieOscMessage; 4] {
    [
        MovieOscMessage::Clip {
            clip_in: 0.0,
            length: total,
        },
        MovieOscMessage::FramesPerSecond(25.0),
        MovieOscMessage::Name(file.to_string()),
        MovieOscMessage::Time { time, total },
    ]
}

// ---------------------------------------------------------------------------
// The file itself
// ---------------------------------------------------------------------------

#[test]
fn the_file_opens_into_real_commands_and_saves_back_byte_for_byte() {
    let (rundown, show) = open_show();
    let tree = rundown.tree();

    assert_eq!(tree.top_level().len(), 2);
    let labels: Vec<&str> = tree
        .children(Some(show.group))
        .iter()
        .map(|&row| tree.item(row).label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Title strap",
            "Bumper",
            "Sponsor card",
            "Dim strap",
            "Headlines"
        ]
    );

    // The rows hold the commands of Core/Commands, not a stand-in.
    let group = tree.item(show.group);
    assert!(matches!(group.command, Command::Group(_)));
    assert!(group.command.auto_play());
    let bumper = tree.item(show.bumper);
    let Command::Movie(movie) = &bumper.command else {
        panic!("the Bumper is not a movie command");
    };
    assert_eq!(movie.video_name(), "BUMPERS/OPEN_25");
    assert_eq!(movie.transition(), "MIX");
    assert_eq!(movie.transition_duration(), 12);
    assert!(movie.auto_play());
    assert_eq!(bumper.device_name, MAIN);
    assert_eq!(bumper.color, "#336699");
    assert_eq!(bumper.timecode, "00:00:10:00");

    // What the C++ client saved is what this client saves.
    assert_eq!(String::from_utf8(rundown.save_xml(true, "")).unwrap(), SHOW);
}

// ---------------------------------------------------------------------------
// Exact commands at exact times, on a counted clock
// ---------------------------------------------------------------------------

/// Two connected servers: the rows' own, and a shadow that gets everything
/// too. One PAL channel each; delays and durations in frames.
struct Studio;

impl Env for Studio {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == MAIN).then(|| DeviceTarget::new(MAIN, true, 0)),
            shadows: vec![DeviceTarget::new(BACKUP, true, 0)],
        }
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| vec![25.0])
    }
    fn settings(&self) -> Settings {
        Settings {
            delay_type: "Frames".into(),
            duration_unit: "Frames".into(),
            ..Settings::default()
        }
    }
}

struct Desk;

impl Host for Desk {
    fn preview_channel(&self, _: &str) -> i32 {
        0
    }
    fn is_channel_locked(&self, _: &str, _: i32) -> bool {
        false
    }
    fn in_library(&self, _: &str, _: &str) -> bool {
        true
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

/// The player on a clock the test counts: every command with the
/// millisecond it was sent at.
struct Counted {
    player: Player<Command>,
    sent: Vec<(u64, String, String)>,
}

impl Counted {
    fn record(&mut self, at: u64, events: Vec<Event>) {
        for event in events {
            if let Event::Send { device, command } = event {
                // The connection trims a command before it writes it.
                self.sent.push((at, device, command.trim().to_string()));
            }
        }
    }

    /// Runs every timer due up to and including `until`, each at its own
    /// moment.
    fn run_until(&mut self, until: u64) {
        while let Some(due) = self.player.next_deadline().filter(|&due| due <= until) {
            let events = self.player.poll(&Desk, &Studio, due);
            self.record(due, events);
        }
    }

    fn osc(&mut self, at: u64, item: ItemId, file: &str, time: f64, total: f64) {
        self.run_until(at);
        for message in osc_reports(file, time, total) {
            let events = self.player.movie_osc(&Desk, &Studio, at, item, message);
            self.record(at, events);
        }
    }
}

#[test]
fn the_group_plays_as_the_original_plays_it_command_for_command() {
    let (rundown, show) = open_show();
    let mut run = Counted {
        player: Player::new(rundown),
        sent: Vec::new(),
    };

    // F2 on the group.
    let events = run.player.execute(
        &Desk,
        &Studio,
        0,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(show.group),
        false,
    );
    run.record(0, events);

    // The Bumper is ten seconds long. The server reports its first frame,
    // the middle, and the frame two from the end.
    run.osc(40, show.bumper, "BUMPERS/OPEN_25.mov", 0.04, 10.0);
    run.osc(5_000, show.bumper, "BUMPERS/OPEN_25.mov", 5.0, 10.0);
    run.osc(9_960, show.bumper, "BUMPERS/OPEN_25.mov", 9.96, 10.0);
    // Headlines starts at 12 160 and loops; its reports change nothing.
    run.osc(12_200, show.headlines, "NEWS/HEADLINES.mov", 0.04, 30.0);
    run.osc(42_120, show.headlines, "NEWS/HEADLINES.mov", 29.96, 30.0);
    run.run_until(120_000);

    let both = |at: u64, command: &str| {
        [
            (at, MAIN.to_string(), command.to_string()),
            (at, BACKUP.to_string(), command.to_string()),
        ]
    };
    let expected: Vec<(u64, String, String)> = [
        // At the key press: the head of the AutoPlay chain, at once.
        both(0, BUMPER),
        // The strap's zero delay is still a timer: after the key press.
        both(0, STRAP),
        // Ten frames at 25 fps.
        both(400, DIM),
        // Two frames before the Bumper's end, plus the card's five frames.
        both(9_960 + 200, SPONSOR),
        // The card's fifty frames later it hands over instead of stopping.
        both(9_960 + 200 + 2_000, HEADLINES),
    ]
    .concat();
    let mut sent = run.sent;
    sent.retain(|(_, _, line)| !is_reset(line));
    assert_eq!(sent, expected);

    // The chain is finished and nothing is left to fire.
    assert!(run.player.rundown().auto_play_queues().is_empty());
    assert_eq!(run.player.next_deadline(), None);
}

// ---------------------------------------------------------------------------
// The same on sockets and a real clock
// ---------------------------------------------------------------------------

/// One command as a server received it.
#[derive(Debug)]
struct Received {
    at: Instant,
    line: String,
}

/// The `MIXER c-l CLEAR` that every item sends ahead of its content, which
/// this test leaves out of what it compares.
fn is_reset(line: &str) -> bool {
    let address = line.trim_end().strip_suffix(" CLEAR");
    let address = address.and_then(|line| line.strip_prefix("MIXER "));
    address.is_some_and(|address| address.contains('-'))
}

/// A CasparCG server as far as this test needs one: it accepts the client,
/// answers what the client asks when it connects, acknowledges the rest and
/// reports every line with the moment it arrived.
fn serve(listener: TcpListener) -> mpsc::UnboundedReceiver<Received> {
    let (heard, receiver) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let Ok((socket, _)) = listener.accept().await else {
            return;
        };
        let (reader, mut writer) = socket.into_split();
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let at = Instant::now();
            let reply = match line.split(' ').next().unwrap_or_default() {
                "VERSION" => "201 VERSION OK\r\n2.4.0 Stable\r\n".to_string(),
                "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".to_string(),
                "CLS" | "TLS" | "DATA" | "THUMBNAIL" => {
                    format!("200 {} OK\r\n\r\n", line.trim_end())
                }
                verb => format!("202 {verb} OK\r\n"),
            };
            if !is_reset(&line) {
                let _ = heard.send(Received { at, line });
            }
            if writer.write_all(reply.as_bytes()).await.is_err() {
                return;
            }
        }
    });
    receiver
}

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), future)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

/// The next playout command a server received: what the client asks on its
/// own when it connects (version, channels, lists) is passed over.
async fn next_playout(server: &mut mpsc::UnboundedReceiver<Received>, what: &str) -> Received {
    loop {
        let received = within(what, server.recv())
            .await
            .unwrap_or_else(|| panic!("the server closed before {what}"));
        let verb = received.line.split(' ').next().unwrap_or_default();
        if !matches!(
            verb,
            "VERSION" | "INFO" | "CLS" | "TLS" | "DATA" | "THUMBNAIL"
        ) {
            return received;
        }
    }
}

fn server_row(name: &str, port: u16, shadow: &str) -> DeviceModel {
    DeviceModel::new(
        0,
        name,
        "127.0.0.1",
        i32::from(port),
        "",
        "",
        "",
        "",
        shadow,
        1,
        "1080i5000",
        0,
        0,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_group_goes_to_air_on_the_server_and_its_shadow() {
    // Two servers on local sockets.
    let main_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backup_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let main_port = main_listener.local_addr().unwrap().port();
    let backup_port = backup_listener.local_addr().unwrap().port();
    let mut main = serve(main_listener);
    let mut backup = serve(backup_listener);

    // The client's database: its defaults, the two servers (the second one
    // a shadow), delays and durations in frames.
    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    for existing in database.get_devices() {
        database.delete_device(existing.id);
    }
    database
        .insert_device(&server_row(MAIN, main_port, "No"))
        .unwrap();
    database
        .insert_device(&server_row(BACKUP, backup_port, "Yes"))
        .unwrap();
    for (name, value) in [("DelayType", "Frames"), ("DurationUnit", "Frames")] {
        database.update_configuration(&ConfigurationModel::new(0, name, value));
    }

    // The client's managers, on the real connection type.
    let events = Arc::new(EventManager::new());
    events.initialize();
    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    devices.initialize();
    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::clone(&events));

    within("both servers to connect", async {
        loop {
            let connected = |name: &str| {
                devices
                    .device_by_name(name)
                    .is_some_and(|device| device.is_connected())
            };
            if connected(MAIN) && connected(BACKUP) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert_eq!(env.channel_fps(MAIN), Some(vec![25.0]));

    // The rundown, on air.
    let (rundown, show) = open_show();
    let (on_air, _events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));

    // F2 on the group.
    let pressed = Instant::now();
    on_air.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(show.group),
        false,
    );

    // Both servers get the same commands in the same order.
    for (name, server) in [(MAIN, &mut main), (BACKUP, &mut backup)] {
        let first = next_playout(server, "the Bumper").await;
        assert_eq!(first.line, BUMPER, "{name}");
        assert_eq!(
            next_playout(server, "the strap").await.line,
            STRAP,
            "{name}"
        );
        let dim = next_playout(server, "the opacity").await;
        assert_eq!(dim.line, DIM, "{name}");
        // Ten frames after the key press, not before.
        let waited = dim.at.duration_since(pressed);
        assert!(
            waited >= Duration::from_millis(400) && waited < Duration::from_millis(1_400),
            "{name}: the opacity came {waited:?} after the key press"
        );
    }

    // The Bumper's server reports its first frame, then the frame two from
    // its end. On real sockets the end cannot come before the clip has had
    // the time to play: a report that says a run has played longer than it
    // has been since its PLAY is of an earlier run (issue #194). So the
    // server here plays a 1.2 s cut of the Bumper.
    for message in osc_reports("BUMPERS/OPEN_25.mov", 0.04, 1.2) {
        on_air.movie_osc(show.bumper, message);
    }
    tokio::time::sleep_until(pressed + Duration::from_millis(1_160)).await;
    let ending = Instant::now();
    for message in osc_reports("BUMPERS/OPEN_25.mov", 1.16, 1.2) {
        on_air.movie_osc(show.bumper, message);
    }

    for (name, server) in [(MAIN, &mut main), (BACKUP, &mut backup)] {
        // The card: five frames after the Bumper said it was ending.
        let sponsor = next_playout(server, "the Sponsor card").await;
        assert_eq!(sponsor.line, SPONSOR, "{name}");
        let waited = sponsor.at.duration_since(ending);
        assert!(
            waited >= Duration::from_millis(200) && waited < Duration::from_millis(1_200),
            "{name}: the card came {waited:?} after the end of the Bumper"
        );

        // Headlines: the card's fifty frames after its five. Counted from
        // the same moment, so that a slow socket cannot make it look early.
        let headlines = next_playout(server, "Headlines").await;
        assert_eq!(headlines.line, HEADLINES.trim(), "{name}");
        let waited = headlines.at.duration_since(ending);
        assert!(
            waited >= Duration::from_millis(2_200) && waited < Duration::from_millis(3_400),
            "{name}: Headlines came {waited:?} after the end of the Bumper"
        );
        assert!(headlines.at > sponsor.at, "{name}");
    }

    // Headlines reports that it started; the chain is over and nothing
    // more is sent, the Holding slide least of all.
    for message in osc_reports("NEWS/HEADLINES.mov", 0.04, 30.0) {
        on_air.movie_osc(show.headlines, message);
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    for (name, server) in [(MAIN, &mut main), (BACKUP, &mut backup)] {
        while let Ok(extra) = server.try_recv() {
            let verb = extra.line.split(' ').next().unwrap_or_default().to_string();
            assert!(
                matches!(
                    verb.as_str(),
                    "VERSION" | "INFO" | "CLS" | "TLS" | "DATA" | "THUMBNAIL"
                ),
                "{name} was sent {:?} after the chain ended",
                extra.line
            );
        }
    }
    assert!(on_air.read(|rundown| rundown.auto_play_queues().is_empty()));

    drop(on_air);
    devices.uninitialize();
    events.uninitialize();
}
