//! The window's on-air host ([`caspar_ui::onair_host`]) against fake servers:
//! a playout action writes the item's commands to its server, a timer due
//! later is run by the frame, a GPI Output item pulses the GPI box, a
//! Playout Command item presses its key on the rundown, and movie, audio
//! and File Recorder rows hear their server's OSC. Shotbox copies:
//! tests/shotbox_types.rs.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use caspar_onair::{Env, Event, Output, PlayItem, PlayoutSource, Settings};
use caspar_osc::{OscSubscriptionRegistry, OscValue};
use caspar_playout::control::gpi_output::GpiOutputItem;
use caspar_playout::control::playout_command::PlayoutCommandItem;
use caspar_playout::control::ItemBase;
use caspar_playout::media::movie::{Movie, MovieCommand};
use caspar_playout::media::still::{Still, StillCommand};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{
    ActionSource, BasicCommand, GatewayProps, Item, ItemId, Place, PlayoutType, Rundown,
    RundownCommand,
};
use caspar_ui::onair_host::{Offline, OnAirHost, Outside, Servers};

#[derive(Clone, Debug, PartialEq, Default)]
struct TestCommand {
    pub basic: BasicCommand,
    pub play: Option<PlayItem>,
}

impl RundownCommand for TestCommand {
    fn channel(&self) -> i32 {
        self.basic.channel()
    }
    fn set_channel_override(&mut self, channel: i32) {
        self.basic.set_channel_override(channel)
    }
    fn clear_channel_override(&mut self) {
        self.basic.clear_channel_override()
    }
    fn videolayer(&self) -> i32 {
        self.basic.videolayer()
    }
    fn duration(&self) -> i32 {
        self.basic.duration()
    }
    fn allow_gpi(&self) -> bool {
        self.basic.allow_gpi()
    }
    fn disabled(&self) -> bool {
        self.basic.disabled()
    }
    fn set_disabled(&mut self, disabled: bool) {
        self.basic.set_disabled(disabled)
    }
    fn clone_group_id(&self) -> &str {
        self.basic.clone_group_id()
    }
    fn set_clone_group_id(&mut self, id: &str) {
        self.basic.set_clone_group_id(id)
    }
    fn trigger_bank(&self) -> i32 {
        self.basic.trigger_bank()
    }
    fn set_trigger_bank(&mut self, bank: i32) {
        self.basic.set_trigger_bank(bank)
    }
    fn story_id(&self) -> &str {
        self.basic.story_id()
    }
    fn auto_play(&self) -> bool {
        self.basic.auto_play()
    }
    fn set_auto_play(&mut self, auto_play: bool) {
        self.basic.set_auto_play(auto_play)
    }
    fn group_loop(&self) -> bool {
        self.basic.group_loop()
    }
    fn treat_as_dropdown(&self) -> bool {
        self.basic.treat_as_dropdown()
    }
    fn dropdown_index(&self) -> i32 {
        self.basic.dropdown_index()
    }
    fn gateway(&self) -> Option<&GatewayProps> {
        self.basic.gateway()
    }
    fn gateway_mut(&mut self) -> Option<&mut GatewayProps> {
        self.basic.gateway_mut()
    }
}

impl PlayoutSource for TestCommand {
    fn play_item(item: &Item<Self>) -> Option<PlayItem> {
        item.command.play.clone()
    }
}

const SERVER: &str = "main";

/// The `MIXER c-l CLEAR` that every item sends ahead of its content, which
/// these tests leave out.
fn is_reset(line: &str) -> bool {
    let address = line.trim_end().strip_suffix(" CLEAR");
    let address = address.and_then(|line| line.strip_prefix("MIXER "));
    address.is_some_and(|address| address.contains('-'))
}

fn row(
    type_name: &str,
    label: &str,
    channel: i32,
    videolayer: i32,
    play: PlayItem,
) -> Item<TestCommand> {
    let basic = BasicCommand {
        channel,
        videolayer,
        ..BasicCommand::default()
    };
    Item::new(
        type_name,
        label,
        label,
        SERVER,
        TestCommand {
            basic,
            play: Some(play),
        },
    )
}

fn still(name: &str, duration: i32) -> Item<TestCommand> {
    let command = StillCommand {
        image_name: name.to_string(),
        channel: 1,
        videolayer: 20,
        duration,
        ..StillCommand::default()
    };
    let mut still = Still::new(command);
    still.label = name.to_string();
    let mut item = row("STILL", name, 1, 20, still.into());
    item.command.basic.duration = duration;
    item
}

fn movie(name: &str) -> Item<TestCommand> {
    let command = MovieCommand {
        video_name: name.to_string(),
        channel: 1,
        videolayer: 10,
        ..MovieCommand::default()
    };
    let mut movie = Movie::new(command);
    movie.label = name.to_string();
    row("MOVIE", name, 1, 10, movie.into())
}

/// One connected server, "main" at 127.0.0.1, delays in milliseconds; what
/// is written to it is kept.
#[derive(Clone, Default)]
struct FakeServers {
    sent: Rc<RefCell<Vec<(String, String)>>>,
    /// Where the OSC output "out" points.
    osc_port: i32,
    /// The server's name is still being looked up; counts the asks.
    resolving: Rc<std::cell::Cell<Option<usize>>>,
    /// What was written past the window, when a report arrived.
    released: Arc<std::sync::Mutex<Vec<String>>>,
}

impl FakeServers {
    fn take(&self) -> Vec<String> {
        self.sent.borrow_mut().drain(..).map(|(_, c)| c).collect()
    }
}

impl Env for FakeServers {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == SERVER).then(|| DeviceTarget::new(SERVER, true, 0)),
            shadows: Vec::new(),
        }
    }

    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| vec![25.0])
    }

    fn settings(&self) -> Settings {
        Settings {
            delay_type: "Milliseconds".into(),
            duration_unit: "Milliseconds".into(),
            allow_shell_commands: true,
            ..Settings::default()
        }
    }

    fn gpi_connected(&self) -> bool {
        true
    }

    fn osc_output(&self, name: &str) -> caspar_playout::control::osc_output::OscOutputTarget {
        caspar_playout::control::osc_output::OscOutputTarget {
            address: if name == "out" {
                "127.0.0.1".into()
            } else {
                String::new()
            },
            port: self.osc_port,
        }
    }
}

impl Servers for FakeServers {
    fn send(&self, device: &str, command: &str) {
        if is_reset(command) {
            return;
        }
        self.sent
            .borrow_mut()
            .push((device.to_string(), command.to_string()));
    }

    fn sender(&self) -> Option<caspar_onair::takes::Sender> {
        let released = Arc::clone(&self.released);
        Some(Arc::new(move |_, command| {
            released.lock().unwrap().push(command.to_string());
        }))
    }

    fn address_of(&self, name: &str) -> Option<String> {
        (name == SERVER).then(|| "127.0.0.1".to_string())
    }

    fn osc_address_of(&self, name: &str) -> Option<String> {
        if let Some(asked) = self.resolving.get() {
            self.resolving.set(Some(asked + 1));
            return None;
        }
        self.address_of(name)
    }
}

fn outside(servers: &FakeServers, gpo: Option<Arc<dyn Fn(i32) + Send + Sync>>) -> Outside {
    Outside {
        servers: Box::new(servers.clone()),
        host: Box::new(Offline),
        gpo,
        preview_redirect: false,
        runtime: None,
    }
}

fn host() -> OnAirHost {
    host_with(Arc::new(OscSubscriptionRegistry::new()))
}

/// A host whose clock only `advance` moves.
fn host_with(registry: Arc<OscSubscriptionRegistry>) -> OnAirHost {
    let mut host = OnAirHost::with_registry(registry);
    host.stop_clock();
    host
}

fn rundown(items: Vec<Item<TestCommand>>) -> (Rundown<TestCommand>, Vec<ItemId>) {
    let mut rundown = Rundown::default();
    for item in items {
        rundown.insert_item(item, Place::AfterCurrent);
    }
    let ids = rundown.tree().top_level().to_vec();
    let _ = rundown.take_effects();
    (rundown, ids)
}

// difference: ui/item-timers-run-window-s-thread
#[test]
fn play_writes_to_the_server_and_the_duration_stops_later() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![still("LOGO", 2000)]);
    rundown.select(Some(ids[0]), &ids[..1]);

    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        None,
        false,
    );
    // The item's Delay of 0 is a timer too, run on the next pass of the
    // event loop: the window's next frame.
    assert!(servers.take().is_empty());
    assert_eq!(onair.next_due(), Some(std::time::Duration::ZERO));
    onair.frame(&mut rundown, &outside, Vec::new());
    let sent = servers.take();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].starts_with("PLAY 1-20 \"LOGO\""), "{sent:?}");
    assert!(onair.next_due().is_some(), "the Duration timer runs");

    // Not due yet.
    onair.advance(1999);
    onair.frame(&mut rundown, &outside, Vec::new());
    assert!(servers.take().is_empty());

    onair.advance(1);
    onair.frame(&mut rundown, &outside, Vec::new());
    let sent = servers.take();
    assert_eq!(sent, ["STOP 1-20"], "the Duration ran out");
    assert_eq!(onair.next_due(), None);
}

// difference: ui/file-dialogs-do-not-stop-playout
#[test]
fn a_file_dialog_left_open_does_not_move_a_timer() {
    use caspar_ui::picker::{Picker, Request};
    // A dialog the operator leaves up for longer than the item's Duration:
    // the native dialog blocks a thread of its own, never the window's.
    let mut picker = Picker::new(Box::new(|_: &Request| {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = send.send(None);
        });
        receive
    }));
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![still("LOGO", 500)]);
    rundown.select(Some(ids[0]), &ids[..1]);
    // The host's clock is the real one plus what `advance` adds, so times
    // are read from it, not counted from the frames.
    let earliest = onair.now_ms() + 500;
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        None,
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    let latest = onair.now_ms() + 500;
    assert!(servers.take()[0].starts_with("PLAY 1-20"));
    let request = Request::open_file("Open Rundown");
    let mut stopped = false;
    let mut frame_before = onair.now_ms();
    // Frames every 10 ms, each asking again for the dialog, as the window does.
    for _ in 0..100 {
        let asked = std::time::Instant::now();
        assert!(picker.ask(&request).is_pending());
        assert!(asked.elapsed() < std::time::Duration::from_millis(50));
        onair.advance(10);
        let this_frame = onair.now_ms();
        onair.frame(&mut rundown, &outside, Vec::new());
        if servers.take().iter().any(|c| c == "STOP 1-20") {
            stopped = true;
            assert!(onair.now_ms() >= earliest, "the Duration ran out early");
            assert!(frame_before < latest, "a frame passed after the Duration");
            break;
        }
        frame_before = this_frame;
    }
    assert!(picker.is_open(), "the dialog is still up");
    assert!(stopped, "the Duration ran out");
}

/// An item's transforms wait for its picture, and the server's report sets
/// them free without the window (known issue 118).
#[test]
fn a_report_sends_transforms_without_a_frame() {
    use caspar_playout::media::transform::TransformData;
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let mut onair = host_with(registry.clone());
    let mut dim = still("B", 0);
    if let Some(caspar_onair::PlayItem::Still(still)) = &mut dim.command.play {
        still.command.transform = TransformData {
            opacity: Some(0.5),
            ..TransformData::default()
        };
    }
    let (mut rundown, ids) = rundown(vec![still("A", 0), dim]);
    for id in ids {
        onair.execute(
            &mut rundown,
            &outside,
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(id),
            false,
        );
        onair.frame(&mut rundown, &outside, Vec::new());
    }
    let sent = servers.take();
    assert!(sent[0].starts_with("PLAY 1-20 \"A\""), "{sent:?}");
    assert!(sent[1].starts_with("LOADBG 1-20 \"B\""), "{sent:?}");
    assert_eq!(sent.len(), 2);
    let report = |address: &str| {
        use std::collections::BTreeMap;
        let behind = BTreeMap::from([(1, BTreeMap::from([(20, "image".to_string())]))]);
        registry.report(address, &behind);
        std::mem::take(&mut *servers.released.lock().unwrap())
    };
    assert!(report("127.0.0.2").is_empty(), "another server's");
    let released = report("127.0.0.1");
    assert!(
        released.iter().any(|c| c.contains(" OPACITY 0.5 ")),
        "{released:?}"
    );
    assert_eq!(released.last().unwrap(), "PLAY 1-20");
    // Nothing is left for the timer.
    onair.advance(2000);
    onair.frame(&mut rundown, &outside, Vec::new());
    assert!(servers.take().is_empty());
}

#[test]
fn effects_taken_by_someone_else_are_played() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![still("LOGO", 0)]);
    rundown.select(Some(ids[0]), &ids[..1]);
    // The panel's model ran the rundown and took its effects.
    rundown.execute_command(
        &Offline,
        PlayoutType::Load,
        ActionSource::KeyPress,
        None,
        false,
    );
    let effects = rundown.take_effects();
    assert!(!effects.is_empty());

    let mut events = onair.frame(&mut rundown, &outside, effects);
    events.extend(onair.frame(&mut rundown, &outside, Vec::new()));
    let sent = servers.take();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].starts_with("LOADBG 1-20 \"LOGO\""), "{sent:?}");
    assert!(events.iter().any(|e| matches!(e, Event::Send { .. })));
}

#[test]
fn a_gpi_output_item_pulses_the_gpi_box() {
    let servers = FakeServers::default();
    let pulses = Arc::new(Mutex::new(Vec::new()));
    let seen = pulses.clone();
    let outside = outside(
        &servers,
        Some(Arc::new(move |port| seen.lock().unwrap().push(port))),
    );
    let mut onair = host();
    let gpo = GpiOutputItem {
        base: ItemBase::default(),
        gpo_port: 3,
        trigger_on_next: false,
    };
    let (mut rundown, ids) = rundown(vec![row("GPIOUTPUT", "GPO 3", 1, 10, gpo.into())]);

    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    assert_eq!(*pulses.lock().unwrap(), [3]);
    // Done here, not passed on to the panels.
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::Item(Output::Control { .. }))));
}

#[test]
fn a_playout_command_item_presses_its_key_on_the_current_row() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let mut onair = host();
    let stop = PlayoutCommandItem {
        base: ItemBase::default(),
        playout_command: "Stop".into(),
    };
    let (mut rundown, ids) = rundown(vec![
        still("LOGO", 0),
        row("PLAYOUTCOMMAND", "Stop", 1, 10, stop.into()),
    ]);
    rundown.select(Some(ids[0]), &ids[..1]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        None,
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    assert_eq!(servers.take().len(), 1);

    // The Stop row, executed by id while the still stays current.
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(ids[1]),
        false,
    );
    // The item's own Delay, then the Stop it fires on the still, which has
    // a Delay of its own.
    onair.frame(&mut rundown, &outside, Vec::new());
    onair.frame(&mut rundown, &outside, Vec::new());
    assert_eq!(servers.take(), ["STOP 1-20"]);
}

#[test]
fn a_movie_row_hears_its_server() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let (mut rundown, ids) = rundown(vec![movie("AMB")]);
    rundown.select(Some(ids[0]), &ids[..1]);

    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        None,
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    let sent = servers.take();
    assert!(sent[0].starts_with("PLAY 1-10 \"AMB\""), "{sent:?}");
    let filters = caspar_onair::osc::filters("127.0.0.1", 1, 10);
    assert_eq!(onair.movie_addresses(), {
        // The four of a set, and `foreground/loop` (`loopSubscription`).
        let mut f = filters.to_vec();
        f.push(caspar_onair::osc::loop_filter("127.0.0.1", 1, 10));
        f.sort();
        f
    });

    registry.dispatch(&filters[2], &[OscValue::Double(25.0)]);
    registry.dispatch(
        &filters[0],
        &[OscValue::Double(1.0), OscValue::Double(10.0)],
    );
    registry.dispatch(&filters[3], &[OscValue::String("amb.mp4".into())]);
    assert!(onair.due());
    let events = onair.frame(&mut rundown, &outside, Vec::new());
    let progress = events.iter().find_map(|e| match e {
        Event::Item(Output::MovieProgress { item, update }) => Some((*item, *update)),
        _ => None,
    });
    let (item, update) = progress.expect("a complete set of values is a progress update");
    assert_eq!(item, ids[0]);
    assert_eq!((update.time, update.total_time), (1.0, 10.0));

    // The row is gone: nothing listens any more.
    rundown.select(Some(ids[0]), &ids[..1]);
    rundown.remove_selected_items();
    let effects = rundown_effects(&mut rundown);
    onair.frame(&mut rundown, &outside, effects);
    assert!(onair.movie_addresses().is_empty());
}

fn audio(name: &str) -> Item<TestCommand> {
    use caspar_playout::media::audio::{Audio, AudioCommand};
    let command = AudioCommand {
        audio_name: name.to_string(),
        channel: 1,
        videolayer: 30,
        ..AudioCommand::default()
    };
    row("AUDIO", name, 1, 30, Audio::new(command).into())
}

fn recorder(output: &str) -> Item<TestCommand> {
    use caspar_playout::media::file_recorder::{FileRecorder, FileRecorderCommand};
    let command = FileRecorderCommand {
        output: output.to_string(),
        channel: 2,
        ..FileRecorderCommand::default()
    };
    row(
        "FILERECORDER",
        "Rec",
        2,
        0,
        FileRecorder::new(command).into(),
    )
}

#[test]
fn an_audio_row_hears_its_server_with_its_paused_and_loop_flags() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let (mut rundown, ids) = rundown(vec![audio("BED")]);
    rundown.select(Some(ids[0]), &ids[..1]);
    // Listening starts with the rundown, before any play
    // (`configureOscSubscriptions` from the constructor).
    onair.frame(&mut rundown, &outside, Vec::new());
    let filters = caspar_onair::osc::filters("127.0.0.1", 1, 30);
    assert_eq!(onair.movie_addresses(), {
        let mut f = filters.to_vec();
        f.push(caspar_onair::osc::paused_filter("127.0.0.1", 1, 30));
        f.push(caspar_onair::osc::loop_filter("127.0.0.1", 1, 30));
        f.sort();
        f
    });

    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        None,
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    assert!(servers.take()[0].starts_with("PLAY 1-30 \"BED\""));

    let set = |time: f64| {
        registry.dispatch(&filters[2], &[OscValue::Int(50), OscValue::Int(1)]);
        registry.dispatch(&filters[1], &[OscValue::Double(2.0), OscValue::Double(8.0)]);
        registry.dispatch(
            &filters[0],
            &[OscValue::Double(time), OscValue::Double(12.0)],
        );
        registry.dispatch(&filters[3], &[OscValue::String("bed.wav".into())]);
    };
    registry.dispatch(
        &caspar_onair::osc::loop_filter("127.0.0.1", 1, 30),
        &[OscValue::Bool(true)],
    );
    registry.dispatch(
        &caspar_onair::osc::paused_filter("127.0.0.1", 1, 30),
        &[OscValue::Int(1)],
    );
    set(5.0);
    // Another file on the layer completes nothing.
    registry.dispatch(&filters[3], &[OscValue::String("other.wav".into())]);
    let events = onair.frame(&mut rundown, &outside, Vec::new());
    let heard: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Item(Output::AudioProgress {
                item,
                update,
                playing,
                paused,
            }) => Some((*item, *update, *playing, *paused)),
            Event::Item(Output::MovieProgress { .. }) => panic!("an audio row is no movie"),
            _ => None,
        })
        .collect();
    assert_eq!(heard.len(), 1, "{events:?}");
    let (item, update, playing, paused) = heard[0];
    assert_eq!(item, ids[0]);
    assert!(playing && !paused, "the row's own state");
    assert_eq!((update.time, update.total_time), (5.0, 12.0));
    // `oscTime - oscClip` for the Activity panel.
    assert_eq!(update.progress_time(), 3.0);
    assert!(update.paused && update.looping, "the server's flags");
    assert_eq!(update.frames_per_second, 50.0);
}

#[test]
fn a_file_recorder_row_hears_its_file_and_turns_red_while_it_records() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let (mut rundown, ids) = rundown(vec![recorder("Show.mxf")]);
    rundown.select(Some(ids[0]), &ids[..1]);
    onair.frame(&mut rundown, &outside, Vec::new());
    let filters = caspar_onair::osc::recorder_filters("127.0.0.1", 2, "Show.mxf");
    let port = caspar_amcp::commands::file_recorder_index("Show.mxf");
    assert_eq!(
        filters[0],
        format!("127.0.0.1/channel/2/output/port/{port}/file/frame")
    );
    assert_eq!(onair.movie_addresses(), {
        let mut f = filters.to_vec();
        f.sort();
        f
    });

    let recording = |events: &[Event]| {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Item(Output::Recording { on, .. }) => Some(*on),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        None,
        false,
    );
    assert_eq!(recording(&events), [true]);
    assert!(servers.take()[0].starts_with(&format!("ADD 2-{port} FILE \"Show.mxf\"")));

    registry.dispatch(&filters[1], &[OscValue::Double(25.0)]);
    registry.dispatch(&filters[0], &[OscValue::LongLong(250)]);
    // Another recorder's file on the same port number would not count.
    registry.dispatch(&filters[2], &[OscValue::String("other.mxf".into())]);
    registry.dispatch(&filters[2], &[OscValue::String("SHOW.MXF".into())]);
    let events = onair.frame(&mut rundown, &outside, Vec::new());
    let heard: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Item(Output::RecorderProgress { item, update }) => Some((*item, *update)),
            _ => None,
        })
        .collect();
    assert_eq!(heard.len(), 1, "{events:?}");
    assert_eq!(heard[0].0, ids[0]);
    assert_eq!(
        (heard[0].1.frames, heard[0].1.frames_per_second),
        (250, 25.0)
    );

    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        None,
        false,
    );
    assert_eq!(recording(&events), [false]);
    // Stopping again changes nothing.
    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        None,
        false,
    );
    assert_eq!(recording(&events), Vec::<bool>::new());
}

fn rundown_effects(rundown: &mut Rundown<TestCommand>) -> Vec<caspar_rundown::Effect> {
    rundown.take_effects()
}

/// Every response logged from now on whose request is `request`.
fn responses_for(
    log: &std::sync::mpsc::Receiver<caspar_web::HttpResponse>,
    request: &str,
    within: std::time::Duration,
) -> Option<caspar_web::HttpResponse> {
    let end = std::time::Instant::now() + within;
    while std::time::Instant::now() < end {
        if let Ok(response) = log.recv_timeout(std::time::Duration::from_millis(20)) {
            if response.url == request {
                return Some(response);
            }
        }
    }
    None
}

// difference: ui/http-item-s-reply-logged-url
#[test]
fn an_http_get_item_sends_its_query_and_the_reply_is_logged() {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" || line.is_empty() {
                break;
            }
        }
        let mut stream = stream;
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
        first
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let servers = FakeServers::default();
    let mut outside = outside(&servers, None);
    outside.runtime = Some(runtime.handle().clone());
    let log = caspar_web::HttpResponseLog::instance().subscribe();
    let url = format!("http://127.0.0.1:{port}/cue");
    let get = caspar_playout::control::http::HttpItem {
        method: caspar_playout::control::http::Method::Get,
        base: ItemBase::default(),
        url: url.clone(),
        http_data: vec![
            ("scene".into(), "two words".into()),
            ("go".into(), "1".into()),
        ],
        trigger_on_next: false,
    };
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![row("HTTPGET", "Cue", 1, 10, get.into())]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    let request_line = server.join().unwrap();
    assert_eq!(request_line, "GET /cue?scene=two%20words&go=1 HTTP/1.1\r\n");
    let sent = format!("{url}?scene=two words&go=1");
    let response = responses_for(&log, &sent, std::time::Duration::from_secs(5))
        .expect("the reply reaches HttpResponseLog");
    assert_eq!(
        (
            response.method.as_str(),
            response.status_code,
            response.body.as_str()
        ),
        ("GET", 200, "ok")
    );
}

#[cfg(unix)]
fn shell_row(command_line: &str, wait: bool) -> Item<TestCommand> {
    let shell = caspar_playout::control::shell_command::ShellCommandItem {
        base: ItemBase::default(),
        command_line: command_line.into(),
        working_directory: String::new(),
        wait_for_finish: wait,
        timeout: 5,
        trigger_on_next: false,
    };
    row("SHELLCOMMAND", "Shell", 1, 10, shell.into())
}

// difference: ui/shell-command-item-set-wait-blocks
#[cfg(unix)]
#[test]
fn a_shell_command_runs_and_its_end_is_logged() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let log = caspar_web::HttpResponseLog::instance().subscribe();
    let line = "sh -c \"echo ran-$0; exit 3\" probe";
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![shell_row(line, true)]);
    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    // Waited for: done when execute returns.
    let response = responses_for(&log, line, std::time::Duration::from_secs(2)).expect("logged");
    assert_eq!(
        (
            response.method.as_str(),
            response.status_code,
            response.body.as_str()
        ),
        ("SHELL", 3, "ran-probe")
    );
    assert!(
        events.iter().any(|e| matches!(e,
        Event::Rundown(caspar_rundown::Effect::Statusbar { message, .. })
            if message == &format!("Shell: \"{line}\" exited 3"))),
        "{events:?}"
    );
}

#[cfg(unix)]
#[test]
fn stop_kills_a_shell_command_that_is_still_running() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let log = caspar_web::HttpResponseLog::instance().subscribe();
    let line = "sleep 30";
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![shell_row(line, false)]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    let killed = events
        .iter()
        .filter(|e| {
            matches!(e,
        Event::Rundown(caspar_rundown::Effect::Statusbar { message, .. })
            if message == "Shell: killed \"sleep 30\"")
        })
        .count();
    assert_eq!(killed, 1, "said once: {events:?}");
    // Its finished handler reports the kill.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < end {
        onair.frame(&mut rundown, &outside, Vec::new());
        if let Some(response) = responses_for(&log, line, std::time::Duration::from_millis(50)) {
            assert_eq!(response.body, "The program was killed or crashed.");
            return;
        }
    }
    panic!("the killed program was never reported");
}

/// Stop on a program that has ended, while a program it started still holds
/// the output pipe, kills nothing and says nothing: the C++ kills only while
/// `state() != NotRunning`.
#[cfg(unix)]
#[test]
fn stop_after_the_program_ended_kills_nothing() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let log = caspar_web::HttpResponseLog::instance().subscribe();
    let line = "sh -c \"sleep 5 & echo stop-after-end\"";
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![shell_row(line, false)]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    // Let the shell end; one frame sees it, before the output grace is over.
    std::thread::sleep(std::time::Duration::from_millis(300));
    onair.frame(&mut rundown, &outside, Vec::new());
    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    assert!(
        !events.iter().any(|e| matches!(e,
        Event::Rundown(caspar_rundown::Effect::Statusbar { message, .. })
            if message.starts_with("Shell: killed"))),
        "{events:?}"
    );
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < end {
        onair.frame(&mut rundown, &outside, Vec::new());
        if let Some(response) = responses_for(&log, line, std::time::Duration::from_millis(50)) {
            assert_eq!(
                (response.status_code, response.body.as_str()),
                (0, "stop-after-end")
            );
            return;
        }
    }
    panic!("the program's end was never reported");
}

/// A program whose row is gone is killed with it (`~QProcess` when the
/// widget goes), and its end is not reported; one whose row stays is left
/// alone. The ending of a running program is found without a frame.
#[cfg(unix)]
#[test]
fn a_program_goes_with_its_row() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let log = caspar_web::HttpResponseLog::instance().subscribe();
    let mark = std::env::temp_dir().join(format!("caspar-gone-row-{}", std::process::id()));
    let _ = std::fs::remove_file(&mark);
    let gone_line = format!("sh -c \"sleep 1; touch {}\"", mark.display());
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![
        shell_row(&gone_line, false),
        shell_row("sleep 0", false),
    ]);
    for id in &ids {
        onair.execute(
            &mut rundown,
            &outside,
            PlayoutType::PlayNow,
            ActionSource::KeyPress,
            Some(*id),
            false,
        );
    }
    // `sleep 0` ends: polling finds it and asks for a frame.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        onair.poll_programs();
        if onair.due() {
            break;
        }
        assert!(std::time::Instant::now() < end, "the end was never found");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    rundown.tree_mut().remove(ids[0]);
    onair.frame(&mut rundown, &outside, Vec::new());
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!mark.exists(), "the deleted row's program was killed");
    assert!(responses_for(&log, &gone_line, std::time::Duration::from_millis(100)).is_none());
}

#[test]
fn a_print_item_adds_an_image_consumer() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let print =
        caspar_playout::media::print::Print::new(caspar_playout::media::print::PrintCommand {
            channel: 2,
            output: "Shot".into(),
            ..Default::default()
        });
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![row("PRINT", "Print", 2, 0, print.into())]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    let sent = servers.take();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].starts_with("ADD 2 IMAGE"), "{sent:?}");
}

#[test]
fn an_osc_output_item_sends_off_the_window_thread() {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let servers = FakeServers {
        osc_port: i32::from(socket.local_addr().unwrap().port()),
        ..FakeServers::default()
    };
    let outside = outside(&servers, None);
    let item = caspar_playout::control::osc_output::OscOutputItem {
        base: ItemBase::default(),
        output: "out".into(),
        path: "/cue/go".into(),
        message: "7".into(),
        message_type: "Integer".into(),
        use_bundle: false,
        trigger_on_next: false,
    };
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![row("OSCOUTPUT", "Go", 1, 10, item.into())]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    let mut packet = [0u8; 64];
    let size = socket.recv(&mut packet).expect("the OSC message arrives");
    // "/cue/go" padded, ",i" padded, then 7 big-endian.
    assert_eq!(&packet[..size], b"/cue/go\0,i\0\0\0\0\0\x07");
}

/// Whether `events` mark the row frozen (`on`) or moving again.
fn frozen_marks(events: &[Event]) -> Vec<bool> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Item(Output::Frozen { on, .. }) => Some(*on),
            _ => None,
        })
        .collect()
}

#[test]
fn osc_heard_while_the_window_was_held_up_comes_before_the_frozen_check() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let (mut rundown, ids) = rundown(vec![movie("AMB")]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    let filters = caspar_onair::osc::filters("127.0.0.1", 1, 10);
    let time = |t: f64| {
        registry.dispatch(&filters[0], &[OscValue::Double(t), OscValue::Double(60.0)]);
    };
    registry.dispatch(&filters[2], &[OscValue::Double(25.0)]);
    registry.dispatch(&filters[3], &[OscValue::String("amb.mp4".into())]);
    time(1.0);
    assert!(frozen_marks(&onair.frame(&mut rundown, &outside, Vec::new())).is_empty());

    // A file dialog held the window for four seconds while the clip played
    // on and its times queued up: they are heard first, nothing froze.
    onair.advance(4_000);
    time(2.0);
    time(5.0);
    let events = onair.frame(&mut rundown, &outside, Vec::new());
    assert_eq!(frozen_marks(&events), Vec::<bool>::new(), "{events:?}");

    // The time really standing still for that long is still an alarm.
    onair.advance(4_000);
    let events = onair.frame(&mut rundown, &outside, Vec::new());
    assert_eq!(frozen_marks(&events), vec![true], "{events:?}");
}

/// Whether the process `pid` still exists (a reaped one does not).
#[cfg(unix)]
fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(unix)]
fn pid_from(file: &std::path::Path) -> String {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Ok(pid) = std::fs::read_to_string(file) {
            if pid.ends_with('\n') {
                return pid.trim().to_string();
            }
        }
        assert!(std::time::Instant::now() < end, "the program never started");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Undo, Redo and Reload Rundown build every row again, so the row that
/// started a program is gone: its program goes with it, as the widget's
/// `QProcess` children do in the original, instead of running on where no
/// Stop reaches it.
#[cfg(unix)]
#[test]
fn a_program_goes_with_its_row_when_undo_rebuilds_the_rundown() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let line = format!("sh -c \"echo $$ > {}; exec sleep 30\"", pid_file.display());
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![shell_row(&line, false)]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(ids[0]),
        false,
    );
    let pid = pid_from(&pid_file);
    assert!(alive(&pid));

    // What Edit > Undo does: the rundown emptied and read back.
    let snapshot = rundown.tree().snapshot();
    rundown.restore_from_snapshot(&snapshot);
    let effects = rundown_effects(&mut rundown);
    let new_row = rundown.tree().top_level()[0];
    assert_ne!(new_row, ids[0], "every row is new after a restore");
    let events = onair.frame(&mut rundown, &outside, effects);

    assert!(!alive(&pid), "the program outlived its row");
    assert!(!onair.due(), "nothing is left to look at");
    // Its finished handler does not run: the widget is gone.
    assert!(
        !events.iter().any(|e| matches!(e,
            Event::Rundown(caspar_rundown::Effect::Statusbar { message, .. })
                if message.starts_with("Shell:"))),
        "{events:?}"
    );
    // Stop on the rebuilt row has nothing to kill.
    let events = onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        Some(new_row),
        false,
    );
    assert!(
        !events.iter().any(|e| matches!(e,
            Event::Rundown(caspar_rundown::Effect::Statusbar { message, .. })
                if message.starts_with("Shell: killed"))),
        "{events:?}"
    );
}

#[test]
fn a_server_name_still_being_looked_up_never_holds_up_the_frame() {
    let servers = FakeServers::default();
    servers.resolving.set(Some(0));
    let outside = outside(&servers, None);
    let mut onair = host();
    let (mut rundown, ids) = rundown(vec![movie("AMB")]);
    rundown.select(Some(ids[0]), &ids[..1]);
    onair.execute(
        &mut rundown,
        &outside,
        PlayoutType::Play,
        ActionSource::KeyPress,
        None,
        false,
    );
    onair.frame(&mut rundown, &outside, Vec::new());
    // Played; the row's OSC waits for the answer instead of the window.
    assert!(servers.take()[0].starts_with("PLAY 1-10"));
    assert!(onair.movie_addresses().is_empty());
    assert!(servers.resolving.get().unwrap() > 0);
    // Answered: the next resync subscribes.
    servers.resolving.set(None);
    std::thread::sleep(std::time::Duration::from_millis(550));
    assert!(onair.due());
    onair.frame(&mut rundown, &outside, Vec::new());
    assert!(!onair.movie_addresses().is_empty());
}
