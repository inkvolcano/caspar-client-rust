//! The window's on-air host ([`caspar_ui::onair_host`]) against fake servers:
//! a playout action writes the item's commands to its server, a timer due
//! later is run by the frame, a GPI Output item pulses the GPI box, a
//! Playout Command item presses its key on the rundown, and a movie row
//! hears its server's OSC.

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
            ..Settings::default()
        }
    }

    fn gpi_connected(&self) -> bool {
        true
    }
}

impl Servers for FakeServers {
    fn send(&self, device: &str, command: &str) {
        self.sent
            .borrow_mut()
            .push((device.to_string(), command.to_string()));
    }

    fn address_of(&self, name: &str) -> Option<String> {
        (name == SERVER).then(|| "127.0.0.1".to_string())
    }
}

fn outside(servers: &FakeServers, gpo: Option<Arc<dyn Fn(i32) + Send + Sync>>) -> Outside {
    Outside {
        servers: Box::new(servers.clone()),
        host: Box::new(Offline),
        gpo,
        preview_redirect: false,
    }
}

fn host() -> OnAirHost {
    OnAirHost::with_registry(Arc::new(OscSubscriptionRegistry::new()))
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
    let mut onair = OnAirHost::with_registry(registry.clone());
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
        let mut f = filters.to_vec();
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

fn rundown_effects(rundown: &mut Rundown<TestCommand>) -> Vec<caspar_rundown::Effect> {
    rundown.take_effects()
}

#[test]
fn a_shotbox_item_plays_on_its_own_and_stops_again() {
    let servers = FakeServers::default();
    let outside = outside(&servers, None);
    let mut onair = host();
    let (mut rundown, _) = rundown(Vec::new());
    let shot = caspar_ops::deps::ItemData {
        item_type: "STILL".into(),
        name: "LOGO".into(),
        label: "Logo".into(),
        device_name: SERVER.into(),
        channel: 1,
        base_channel: 1,
        videolayer: 30,
        ..Default::default()
    };
    assert!(onair.execute_shot(&shot, PlayoutType::Play, &outside));
    onair.frame(&mut rundown, &outside, Vec::new());
    let sent = servers.take();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].starts_with("PLAY 1-30 \"LOGO\""), "{sent:?}");
    assert!(onair.execute_shot(&shot, PlayoutType::Stop, &outside));
    onair.frame(&mut rundown, &outside, Vec::new());
    assert_eq!(servers.take(), ["STOP 1-30"]);

    let template = caspar_ops::deps::ItemData {
        item_type: "TEMPLATE".into(),
        ..shot
    };
    assert!(!onair.execute_shot(&template, PlayoutType::Play, &outside));
}
