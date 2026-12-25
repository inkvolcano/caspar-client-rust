//! Item 199: a Shotbox copy plays as the same row does in a rundown, for
//! every item type the Shotbox takes. The original keeps each copy as a
//! hidden rundown widget and calls its `executeCommand`; here the copy
//! keeps the row ([`CommandFactory`]) and the on-air engine plays it.
//!
//! For each type the factory makes (all but the group) and the Shotbox
//! accepts (all but the three gateways), the row is played with Play, Next
//! and Stop once from a rundown and once from the Shotbox, against the same
//! fake server, and the AMCP written must be the same, command for command.
//!
//! A Shotbox movie also listens to its server's OSC, as the hidden widget
//! does from its constructor: its progress and a freeze reach the window.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use caspar_commands::item_factory::{self, FactorySettings, LibraryItem};
use caspar_commands::rundown_xml::ItemData as Row;
use caspar_common::shotbox_rules;
use caspar_onair::{Env, Settings};
use caspar_ops::host::{ConfigStore, DeviceInfo, MemoryConfig, PlayoutType as OpsPlayoutType};
use caspar_ops::mock::MockDevices;
use caspar_ops::shotbox::{CommandFactory, ShotItem, ShotPlayout, Shotbox, SETTING};
use caspar_osc::{OscSubscriptionRegistry, OscValue};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, Place, PlayoutType, Rundown};
use caspar_ui::onair_host::ShotReport;
use caspar_ui::onair_host::{Offline, OnAirHost, Outside, Servers};

const SERVER: &str = "main";

/// The `MIXER c-l CLEAR` that every item sends ahead of its content.
/// A Reset item sends the same.
fn is_reset(line: &str) -> bool {
    let address = line.trim_end().strip_suffix(" CLEAR");
    let address = address.and_then(|line| line.strip_prefix("MIXER "));
    address.is_some_and(|address| address.contains('-'))
}

#[derive(Clone, Default)]
struct FakeServers {
    sent: Rc<RefCell<Vec<String>>>,
}

impl FakeServers {
    /// What was sent, without the layer resets.
    fn take(&self) -> Vec<String> {
        let mut sent = self.take_all();
        sent.retain(|line| !is_reset(line));
        sent
    }

    fn take_all(&self) -> Vec<String> {
        self.sent.borrow_mut().drain(..).collect()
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
        (!device.is_empty()).then(|| vec![25.0; 10])
    }

    fn settings(&self) -> Settings {
        Settings {
            delay_type: "Milliseconds".into(),
            duration_unit: "Milliseconds".into(),
            ..Settings::default()
        }
    }
}

impl Servers for FakeServers {
    fn send(&self, _device: &str, command: &str) {
        self.sent.borrow_mut().push(command.to_string());
    }

    fn address_of(&self, name: &str) -> Option<String> {
        (name == SERVER).then(|| "127.0.0.1".to_string())
    }
}

fn outside(servers: &FakeServers) -> Outside {
    Outside {
        servers: Box::new(servers.clone()),
        host: Box::new(Offline),
        gpo: None,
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

/// A row as a Library drop makes it, with a duration so timed items stop
/// on their own within the run.
fn new_row(item_type: &str) -> Row {
    let mut row = item_factory::create(
        &LibraryItem {
            item_type: item_type.into(),
            device_name: SERVER.into(),
            label: format!("{item_type} label"),
            name: "CLIP".into(),
            timecode: String::new(),
        },
        FactorySettings::default(),
    )
    .expect("the factory makes it");
    row.command.base_mut().set_duration(1000);
    if let caspar_commands::Command::Custom(custom) = &mut row.command {
        custom.set_play_command("PLAY 1-10 RED");
        custom.set_stop_command("CLEAR 1-10");
    }
    row.command.take_signals();
    row
}

const ACTIONS: [PlayoutType; 4] = [
    PlayoutType::Play,
    PlayoutType::Next,
    PlayoutType::Stop,
    PlayoutType::Play,
];

/// Runs the frames for three seconds, in 100 ms steps.
fn run(step: &mut dyn FnMut(&mut OnAirHost), onair: &mut OnAirHost) {
    for _ in 0..30 {
        step(onair);
        onair.advance(100);
    }
}

/// The AMCP a rundown row writes for each action.
fn from_rundown(row: &Row) -> Vec<Vec<String>> {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut rundown: Rundown<caspar_commands::Command> = Rundown::default();
    let item = caspar_rundown::ItemData::from(row.clone()).item;
    rundown.insert_item(item, Place::AfterCurrent);
    let id = rundown.tree().top_level()[0];
    let _ = rundown.take_effects();
    ACTIONS
        .iter()
        .map(|&action| {
            onair.execute(
                &mut rundown,
                &outside,
                action,
                ActionSource::KeyPress,
                Some(id),
                false,
            );
            run(
                &mut |onair| {
                    let effects = rundown.take_effects();
                    onair.frame(&mut rundown, &outside, effects);
                },
                &mut onair,
            );
            servers.take_all()
        })
        .collect()
}

/// The AMCP the same row writes from the Shotbox.
fn from_shotbox(row: &Row) -> Vec<Vec<String>> {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    ACTIONS
        .iter()
        .map(|&action| {
            onair.execute_shot(row, action, &outside);
            run(
                &mut |onair| {
                    onair.frame(&mut nothing, &outside, Vec::new());
                },
                &mut onair,
            );
            servers.take_all()
        })
        .collect()
}

fn shotbox_types() -> Vec<&'static str> {
    item_factory::types()
        .filter(|t| shotbox_rules::accepts(t))
        .collect()
}

#[test]
fn the_shotbox_takes_every_type_but_groups_and_gateways() {
    // 45 types the factory makes, 3 of them gateways.
    assert_eq!(item_factory::types().count(), 45);
    assert_eq!(shotbox_types().len(), 42);
}

// difference: ui/shotbox-copy-keeps-row
#[test]
fn every_item_type_plays_from_the_shotbox_as_from_a_rundown() {
    let mut silent = Vec::new();
    for item_type in shotbox_types() {
        let row = new_row(item_type);
        let rundown = from_rundown(&row);
        let shotbox = from_shotbox(&row);
        assert_eq!(shotbox, rundown, "{item_type}");
        if rundown.iter().all(Vec::is_empty) {
            silent.push(item_type);
        }
    }
    // The ones that write no AMCP: control items (GPI, OSC, HTTP, a
    // program, a key press, stop auto-loops) and the separator.
    assert_eq!(
        silent,
        [
            "GPIOUTPUT",
            "SEPARATOR",
            "OSCOUTPUT",
            "PLAYOUTCOMMAND",
            "HTTPGET",
            "HTTPPOST",
            "STOPAUTOLOOPS",
            "SHELLCOMMAND",
        ]
    );
}

#[test]
fn a_still_from_the_shotbox_stops_after_its_duration() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let mut row = new_row("STILL");
    row.command.base_mut().set_videolayer(30);
    onair.execute_shot(&row, PlayoutType::Play, &outside);
    onair.frame(&mut nothing, &outside, Vec::new());
    let sent = servers.take();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].starts_with("PLAY 1-30 \"CLIP\""), "{sent:?}");
    onair.advance(1000);
    onair.frame(&mut nothing, &outside, Vec::new());
    assert_eq!(servers.take(), ["STOP 1-30"]);
}

/// A copy's Auto-Loop reports its countdown for the Activity panel, as
/// the hidden widget's `AutoLoopController` fires
/// `AutoLoopCountdownEvent`; a clear on its channel stops it and reports
/// that too. A Clear Output copy's clear comes out for the rundowns.
#[test]
fn a_shotbox_copys_auto_loop_reports_its_countdown_and_a_clear_stops_it() {
    use caspar_onair::Event;
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let mut row = new_row("STILL");
    if let caspar_commands::Command::Still(still) = &mut row.command {
        still.set_auto_loop(true);
    }
    // The countdowns wait as Shotbox reports for the next frame (only the
    // latest per layer is kept, #302), which the window gives the Activity
    // panel.
    let countdowns = |onair: &mut caspar_ui::onair_host::OnAirHost| -> Vec<bool> {
        onair
            .take_shot_reports()
            .into_iter()
            .filter_map(|r| match r {
                caspar_ui::onair_host::ShotReport::AutoLoopCountdown(c) => Some(c.active),
                _ => None,
            })
            .collect()
    };
    let _ = onair.execute_shot(&row, PlayoutType::Play, &outside);
    let _ = onair.frame(&mut nothing, &outside, Vec::new());
    assert_eq!(countdowns(&mut onair), [true]);
    let _ = onair.shot_channel_cleared(&outside, SERVER, 1, -1);
    assert_eq!(countdowns(&mut onair), [false]);

    let mut clear = new_row("CLEAROUTPUT");
    if let caspar_commands::Command::ClearOutput(c) = &mut clear.command {
        c.set_clear_channel(true);
    }
    let mut events = onair.execute_shot(&clear, PlayoutType::Play, &outside);
    events.extend(onair.frame(&mut nothing, &outside, Vec::new()));
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Rundown(caspar_rundown::Effect::ChannelCleared {
            channel: 1,
            videolayer: -1,
            ..
        })
    )));
}

#[test]
fn a_playout_command_copy_asks_the_rundowns_for_its_key() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    for item_type in ["PLAYOUTCOMMAND", "STOPAUTOLOOPS"] {
        let row = new_row(item_type);
        onair.execute_shot(&row, PlayoutType::Play, &outside);
        onair.frame(&mut nothing, &outside, Vec::new());
    }
    let requests = onair.take_shot_requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert!(matches!(
        requests[0],
        caspar_playout::control::ControlEffect::ExecutePlayoutCommand(_)
    ));
    assert_eq!(
        requests[1],
        caspar_playout::control::ControlEffect::StopAllAutoLoops
    );
}

/// The Shotbox's playout: hands the row to the on-air host as the window
/// does.
struct Hand<'a> {
    onair: &'a mut OnAirHost,
    outside: &'a Outside,
}

impl ShotPlayout for Hand<'_> {
    fn execute(&mut self, item: &mut ShotItem, kind: OpsPlayoutType) {
        let row = item.row.as_deref().expect("the factory keeps the row");
        self.onair.execute_shot(row, kind, self.outside);
    }
}

#[test]
fn the_panel_fires_the_stored_copy_with_its_settings_and_preview_channel() {
    // A template with data and a preview channel: saved, read back, fired.
    // (Its template name is the row's name, read last.)
    let mut template = new_row("TEMPLATE");
    let mut pt = caspar_commands::ptree::Ptree::new();
    let mut data = caspar_commands::ptree::Ptree::new();
    let mut component = caspar_commands::ptree::Ptree::new();
    component.put("id", "f0");
    component.put("value", "Hello");
    data.children.push(("componentdata".into(), component));
    pt.children.push(("templatedata".into(), data));
    template.command.read_properties(&pt).expect("reads");
    template.command.base_mut().set_channel(2);
    template.command.base_mut().set_videolayer(20);
    template.command.take_signals();

    let mut writer = caspar_commands::xml_writer::XmlWriter::to_string_target();
    template.write(&mut writer);
    let element = writer.into_string();
    let stored = format!("<?xml version=\"1.0\"?><items>{element}</items>\n");

    let mut config = MemoryConfig::default();
    config.set(SETTING, &stored);
    let factory = CommandFactory::from_config(&config);
    let mut shotbox = Shotbox::load(&config, &factory);
    assert_eq!(shotbox.rows.len(), 1);
    // Saved again byte for byte, nested template data included.
    shotbox.save(&mut config, &factory);
    assert_eq!(config.get(SETTING), stored);

    let mut devices = MockDevices::default();
    devices.devices.push(DeviceInfo {
        id: 1,
        name: SERVER.into(),
        address: "127.0.0.1".into(),
        preview_channel: 9,
        ..Default::default()
    });
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let mut events = Vec::new();
    let mut hand = Hand {
        onair: &mut onair,
        outside: &outside,
    };
    shotbox.fire(
        0,
        OpsPlayoutType::Play,
        true,
        &devices,
        &mut hand,
        &mut events,
    );
    onair.frame(&mut nothing, &outside, Vec::new());
    let sent = servers.take();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].starts_with("CG 9-20 ADD"), "{sent:?}");
    assert!(
        sent[0].contains("CLIP") && sent[0].contains("Hello"),
        "{sent:?}"
    );

    // Without preview the override goes again.
    let mut hand = Hand {
        onair: &mut onair,
        outside: &outside,
    };
    shotbox.fire(
        0,
        OpsPlayoutType::Stop,
        false,
        &devices,
        &mut hand,
        &mut events,
    );
    onair.frame(&mut nothing, &outside, Vec::new());
    assert_eq!(servers.take(), ["CG 2-20 STOP 1"]);
}

#[test]
fn a_library_drop_puts_the_copy_on_the_drop_channel_and_layer() {
    let mut config = MemoryConfig::default();
    let factory = CommandFactory::from_config(&config);
    let mut shotbox = Shotbox::new();
    let mut events = Vec::new();
    shotbox.drop_items(
        None,
        Some("<treeWidgetVideo>,,AMB,,7,,Amb,,main,,MOVIE,,0,,00:00:10:00"),
        &factory,
        3,
        40,
        &mut config,
        &mut events,
    );
    assert_eq!(shotbox.rows.len(), 1);
    let row = shotbox.rows[0].row.as_deref().expect("a row");
    assert_eq!(row.command.base().base_channel(), 3);
    assert_eq!(row.command.base().videolayer(), 40);
    assert_eq!(row.timecode, "00:00:10:00");
    assert_eq!(shotbox.rows[0].data.videolayer, 40);
    // What was saved reads back the same.
    let back = Shotbox::load(&config, &factory);
    assert_eq!(back.rows[0].row, shotbox.rows[0].row);
}

#[test]
fn a_shotbox_movie_hears_its_server_and_reports_progress_and_a_freeze() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let row = new_row("MOVIE");
    let still = new_row("STILL");
    // In the Shotbox, not played yet: it listens already, a still does not.
    onair.sync_shots([&row, &still]);
    onair.frame(&mut nothing, &outside, Vec::new());
    let filters = caspar_onair::osc::filters("127.0.0.1", 1, 10);
    let looping = caspar_onair::osc::loop_filter("127.0.0.1", 1, 10);
    let mut listening = onair.movie_addresses();
    listening.sort();
    let mut want = filters.to_vec();
    want.push(looping.clone());
    want.sort();
    assert_eq!(listening, want);

    // Played from anywhere: what the layer reports is its progress. The
    // clip was cut 4 s into its file and the server loops it.
    let [time, clip, fps, name] = &filters;
    registry.dispatch(&looping, &[OscValue::Bool(true)]);
    registry.dispatch(fps, &[OscValue::Double(25.0)]);
    registry.dispatch(clip, &[OscValue::Double(4.0), OscValue::Double(6.0)]);
    registry.dispatch(name, &[OscValue::String("CLIP.mov".into())]);
    registry.dispatch(time, &[OscValue::Double(6.0), OscValue::Double(10.0)]);
    onair.frame(&mut nothing, &outside, Vec::new());
    let reports = onair.take_shot_reports();
    let progress = reports.iter().find_map(|r| match r {
        ShotReport::Progress {
            channel,
            videolayer,
            shown,
            update,
        } => Some((
            *channel,
            *videolayer,
            shown.clone(),
            update.total_time,
            update.progress_time(),
            update.looping,
        )),
        _ => None,
    });
    // `PlaybackProgressEvent`'s time is `getTime() - getClip()`: 2 s
    // played of the 6 s that play, not 6 s.
    assert_eq!(
        progress,
        Some((1, 10, "MOVIE label".to_string(), 10.0, 2.0, true))
    );

    // The time stops moving: three seconds on, it is frozen.
    onair.advance(3000);
    onair.frame(&mut nothing, &outside, Vec::new());
    let reports = onair.take_shot_reports();
    assert!(
        reports.contains(&ShotReport::Frozen {
            key: 0,
            shown: "MOVIE label".into(),
            device: SERVER.into(),
            channel: 1,
            on: true,
        }),
        "{reports:?}"
    );

    // Out of the Shotbox: it stops listening.
    onair.sync_shots([]);
    onair.frame(&mut nothing, &outside, Vec::new());
    assert!(onair.movie_addresses().is_empty());
    assert_eq!(onair.take_gone_shots(), [0]);
}

/// Item 321: a channel cleared elsewhere (F12 in a rundown) stops a looping
/// Shotbox still's loop as it stops a row's; a clear on another server
/// leaves it running.
#[test]
fn a_looping_shot_stops_when_its_channel_is_cleared() {
    let countdowns = |onair: &mut OnAirHost| -> Vec<bool> {
        onair
            .take_shot_reports()
            .into_iter()
            .filter_map(|report| match report {
                ShotReport::AutoLoopCountdown(c) => Some(c.active),
                _ => None,
            })
            .collect()
    };
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut row = new_row("STILL");
    row.command.base_mut().set_videolayer(30);
    if let caspar_commands::Command::Still(still) = &mut row.command {
        still.set_auto_loop(true);
    }
    row.command.take_signals();
    onair.sync_shots([&row]);
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    onair.execute_shot(&row, PlayoutType::Play, &outside);
    for _ in 0..20 {
        onair.advance(100);
        onair.frame(&mut nothing, &outside, Vec::new());
    }
    assert!(countdowns(&mut onair).contains(&true));
    // Another server's channel: nothing stops.
    onair.shot_channel_cleared(&outside, "other", 1, -1);
    assert!(countdowns(&mut onair).is_empty());
    onair.shot_channel_cleared(&outside, SERVER, 1, -1);
    assert_eq!(countdowns(&mut onair), [false]);
}

/// The hidden widget's `AutoLoopController` fires `AutoLoopCountdownEvent`
/// for a Shotbox copy as for a rundown row, so the Activity panel shows its
/// countdown.
/// The Shotbox's hidden audio and File Recorder widgets subscribe from
/// their constructors too, so their `PlaybackProgressEvent`s reach the
/// Activity panel whoever played them.
#[test]
fn shotbox_audio_and_recorder_copies_report_their_progress() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let audio = new_row("AUDIO");
    let recorder = new_row("FILERECORDER");
    let (channel, layer) = (
        audio.command.base().base_channel(),
        audio.command.base().videolayer(),
    );
    let output = match &recorder.command {
        caspar_commands::Command::FileRecorder(r) => r.output().to_string(),
        other => panic!("{other:?}"),
    };
    let rec_channel = recorder.command.base().base_channel();
    onair.sync_shots([&audio, &recorder]);
    onair.frame(&mut nothing, &outside, Vec::new());
    let filters = caspar_onair::osc::filters("127.0.0.1", channel, layer);
    let rec_filters = caspar_onair::osc::recorder_filters("127.0.0.1", rec_channel, &output);
    let mut want = filters.to_vec();
    want.push(caspar_onair::osc::loop_filter("127.0.0.1", channel, layer));
    want.push(caspar_onair::osc::paused_filter(
        "127.0.0.1",
        channel,
        layer,
    ));
    want.extend(rec_filters.iter().cloned());
    want.sort();
    let mut listening = onair.movie_addresses();
    listening.sort();
    assert_eq!(listening, want);

    let [time, clip, fps, name] = &filters;
    registry.dispatch(
        &caspar_onair::osc::paused_filter("127.0.0.1", channel, layer),
        &[OscValue::Bool(true)],
    );
    registry.dispatch(fps, &[OscValue::Double(25.0)]);
    registry.dispatch(clip, &[OscValue::Double(1.0), OscValue::Double(9.0)]);
    registry.dispatch(time, &[OscValue::Double(3.0), OscValue::Double(10.0)]);
    registry.dispatch(name, &[OscValue::String("clip.wav".into())]);
    registry.dispatch(&rec_filters[0], &[OscValue::Int(40)]);
    registry.dispatch(&rec_filters[1], &[OscValue::Double(50.0)]);
    registry.dispatch(&rec_filters[2], &[OscValue::String(output.clone())]);
    onair.frame(&mut nothing, &outside, Vec::new());
    let reports = onair.take_shot_reports();
    let heard_audio = reports.iter().find_map(|r| match r {
        ShotReport::AudioProgress {
            channel,
            videolayer,
            shown,
            update,
        } => Some((
            *channel,
            *videolayer,
            shown.clone(),
            update.progress_time(),
            update.paused,
        )),
        _ => None,
    });
    assert_eq!(
        heard_audio,
        Some((channel, layer, "AUDIO label".to_string(), 2.0, true)),
        "{reports:?}"
    );
    let heard_recorder = reports.iter().find_map(|r| match r {
        ShotReport::RecorderProgress {
            channel,
            shown,
            update,
        } => Some((
            *channel,
            shown.clone(),
            update.frames,
            update.frames_per_second,
        )),
        _ => None,
    });
    assert_eq!(
        heard_recorder,
        Some((rec_channel, "FILERECORDER label".to_string(), 40, 50.0)),
        "{reports:?}"
    );

    // Two more sets of each before the window draws: both wait, in order.
    for (t, frames) in [(4.0, 80), (5.0, 120)] {
        registry.dispatch(fps, &[OscValue::Double(25.0)]);
        registry.dispatch(time, &[OscValue::Double(t), OscValue::Double(10.0)]);
        registry.dispatch(name, &[OscValue::String("clip.wav".into())]);
        registry.dispatch(&rec_filters[0], &[OscValue::Int(frames)]);
        registry.dispatch(&rec_filters[1], &[OscValue::Double(50.0)]);
        registry.dispatch(&rec_filters[2], &[OscValue::String(output.clone())]);
        onair.frame(&mut nothing, &outside, Vec::new());
    }
    let reports = onair.take_shot_reports();
    let audio: Vec<f64> = reports
        .iter()
        .filter_map(|r| match r {
            ShotReport::AudioProgress { update, .. } => Some(update.progress_time()),
            _ => None,
        })
        .collect();
    let recorder: Vec<i32> = reports
        .iter()
        .filter_map(|r| match r {
            ShotReport::RecorderProgress { update, .. } => Some(update.frames),
            _ => None,
        })
        .collect();
    assert_eq!(
        (audio, recorder),
        (vec![3.0, 4.0], vec![80, 120]),
        "{reports:?}"
    );
}

#[test]
fn a_shotbox_still_with_auto_loop_reports_its_countdown() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let mut row = new_row("STILL");
    if let caspar_commands::Command::Still(still) = &mut row.command {
        still.set_auto_loop(true);
        still.set_auto_loop_delay(5);
    }
    row.command.take_signals();
    onair.sync_shots([&row]);
    onair.execute_shot(&row, PlayoutType::Play, &outside);
    onair.frame(&mut nothing, &outside, Vec::new());
    onair.advance(1000);
    onair.frame(&mut nothing, &outside, Vec::new());
    let countdowns: Vec<_> = onair
        .take_shot_reports()
        .into_iter()
        .filter_map(|report| match report {
            ShotReport::AutoLoopCountdown(c) => Some((c.label, c.item_type, c.active)),
            _ => None,
        })
        .collect();
    assert!(
        countdowns.contains(&("STILL label".to_string(), "STILL".to_string(), true)),
        "{countdowns:?}"
    );
}

/// A looping clip's last-frame report and the next loop's first can come
/// in one pass. The Activity panel turns the bar blue only when it sees
/// both (`ActivityPanelWidget::playbackProgress`, `isDone` going from true
/// to false), so both wait for the window, in order; the newer one does not
/// replace the older.
#[test]
fn a_loop_wrap_in_one_pass_keeps_the_last_frame_report() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let mut onair = host_with(registry.clone());
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let row = new_row("MOVIE");
    onair.sync_shots([&row]);
    onair.frame(&mut nothing, &outside, Vec::new());
    let [time, _clip, fps, name] = &caspar_onair::osc::filters("127.0.0.1", 1, 10);
    for at in [9.98, 0.02] {
        registry.dispatch(fps, &[OscValue::Double(50.0)]);
        registry.dispatch(name, &[OscValue::String("CLIP.mov".into())]);
        registry.dispatch(time, &[OscValue::Double(at), OscValue::Double(10.0)]);
    }
    onair.frame(&mut nothing, &outside, Vec::new());
    let progress: Vec<f64> = onair
        .take_shot_reports()
        .into_iter()
        .filter_map(|report| match report {
            ShotReport::Progress { update, .. } => Some(update.time),
            _ => None,
        })
        .collect();
    assert_eq!(progress, [9.98, 0.02]);
}

/// A cell deleted from the Shotbox takes its copy's timers with it, as the
/// hidden widget is destroyed: the still's Duration STOP never goes out,
/// and nothing is sent for the removal. A cell still there keeps its own.
#[test]
fn a_deleted_shotbox_cell_takes_its_timers_with_it() {
    let servers = FakeServers::default();
    let outside = outside(&servers);
    let mut onair = host();
    let mut nothing: Rundown<caspar_commands::Command> = Rundown::default();
    let mut gone = new_row("STILL");
    gone.command.base_mut().set_videolayer(30);
    let mut kept = new_row("STILL");
    kept.command.base_mut().set_videolayer(31);
    onair.sync_shots([&gone, &kept]);
    onair.execute_shot(&gone, PlayoutType::Play, &outside);
    onair.execute_shot(&kept, PlayoutType::Play, &outside);
    onair.frame(&mut nothing, &outside, Vec::new());
    assert_eq!(servers.take().len(), 2);

    onair.sync_shots([&kept]);
    onair.advance(1000);
    onair.frame(&mut nothing, &outside, Vec::new());
    assert_eq!(servers.take(), ["STOP 1-31"]);
    onair.advance(10_000);
    onair.frame(&mut nothing, &outside, Vec::new());
    assert!(servers.take().is_empty());
}
