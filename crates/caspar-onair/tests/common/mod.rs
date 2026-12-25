//! A command type, servers and a host for the tests.
#![allow(dead_code)]

use std::cell::RefCell;

use caspar_onair::{Env, PlayItem, PlayoutSource, Settings};
use caspar_playout::media::movie::{Movie, MovieCommand};
use caspar_playout::media::still::{Still, StillCommand};
use caspar_playout::media::template::{Template, TemplateCommand};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{BasicCommand, GatewayProps, Host, Item, RundownCommand};

/// A rundown command for the tests: the rundown's side is a `BasicCommand`,
/// the playout side whatever item the test put in.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TestCommand {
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
    fn auto_loop(&self) -> Option<(bool, i32)> {
        match &self.play {
            Some(PlayItem::Movie(m)) => Some((m.command.auto_loop, m.command.auto_loop_delay)),
            Some(PlayItem::Still(s)) => Some((s.command.auto_loop, s.command.auto_loop_delay)),
            Some(PlayItem::Template(t)) => Some((t.command.auto_loop, t.command.auto_loop_delay)),
            Some(PlayItem::Group(g)) => Some((g.auto_loop, g.auto_loop_delay)),
            _ => None,
        }
    }
    fn set_auto_loop(&mut self, on: bool) {
        match &mut self.play {
            Some(PlayItem::Movie(m)) => m.command.auto_loop = on,
            Some(PlayItem::Still(s)) => s.command.auto_loop = on,
            Some(PlayItem::Template(t)) => t.command.auto_loop = on,
            Some(PlayItem::Group(g)) => g.auto_loop = on,
            _ => {}
        }
    }
    fn set_auto_loop_delay(&mut self, seconds: i32) {
        match &mut self.play {
            Some(PlayItem::Movie(m)) => m.command.auto_loop_delay = seconds,
            Some(PlayItem::Still(s)) => s.command.auto_loop_delay = seconds,
            Some(PlayItem::Template(t)) => t.command.auto_loop_delay = seconds,
            Some(PlayItem::Group(g)) => g.auto_loop_delay = seconds,
            _ => {}
        }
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

    fn invoke_executed(&mut self) {
        if let Some(PlayItem::Template(template)) = &mut self.play {
            template.command.take_pending_invoke_override();
        }
    }
}

pub const SERVER: &str = "main";

fn row(type_name: &str, label: &str, basic: BasicCommand, play: PlayItem) -> Item<TestCommand> {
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

/// A movie row; `tune` adjusts the playout fields.
pub fn movie(name: &str, tune: impl FnOnce(&mut MovieCommand)) -> Item<TestCommand> {
    let mut command = MovieCommand {
        video_name: name.to_string(),
        ..MovieCommand::default()
    };
    tune(&mut command);
    let basic = BasicCommand {
        channel: command.channel,
        videolayer: command.videolayer,
        duration: command.duration,
        auto_play: command.auto_play,
        ..BasicCommand::default()
    };
    let mut movie = Movie::new(command);
    movie.label = name.to_string();
    row("MOVIE", name, basic, movie.into())
}

pub fn still(name: &str, tune: impl FnOnce(&mut StillCommand)) -> Item<TestCommand> {
    let mut command = StillCommand {
        image_name: name.to_string(),
        ..StillCommand::default()
    };
    tune(&mut command);
    let basic = BasicCommand {
        channel: command.channel,
        videolayer: command.videolayer,
        duration: command.duration,
        auto_play: command.auto_play,
        ..BasicCommand::default()
    };
    let mut still = Still::new(command);
    still.label = name.to_string();
    row("STILL", name, basic, still.into())
}

pub fn template(name: &str, tune: impl FnOnce(&mut TemplateCommand)) -> Item<TestCommand> {
    let mut command = TemplateCommand {
        template_name: name.to_string(),
        ..TemplateCommand::default()
    };
    tune(&mut command);
    let basic = BasicCommand {
        channel: command.channel,
        videolayer: command.videolayer,
        duration: command.duration,
        auto_play: command.auto_play,
        ..BasicCommand::default()
    };
    let mut template = Template::new(command);
    template.label = name.to_string();
    row("TEMPLATE", name, basic, template.into())
}

/// A group row; `tune` adjusts the rundown's side (AutoPlay, Loop) and the
/// group's own Auto-Loop.
pub fn group(
    label: &str,
    tune: impl FnOnce(&mut BasicCommand, &mut caspar_onair::GroupItem),
) -> Item<TestCommand> {
    let mut basic = BasicCommand::default();
    let mut item = caspar_onair::GroupItem {
        label: label.to_string(),
        ..caspar_onair::GroupItem::default()
    };
    tune(&mut basic, &mut item);
    Item::new(
        "GROUP",
        label,
        "",
        "",
        TestCommand {
            basic,
            play: Some(item.into()),
        },
    )
}

/// Servers that are whatever the test says.
pub struct FakeEnv {
    pub targets: RefCell<Targets>,
    pub fps: Vec<f64>,
    pub settings: RefCell<Settings>,
}

impl FakeEnv {
    /// One connected server, "main", with a PAL channel and an NTSC one,
    /// delays and durations in milliseconds.
    pub fn new() -> Self {
        FakeEnv {
            targets: RefCell::new(Targets {
                primary: Some(DeviceTarget::new(SERVER, true, 0)),
                shadows: Vec::new(),
            }),
            fps: vec![25.0, 29.97],
            settings: RefCell::new(Settings {
                delay_type: "Milliseconds".into(),
                duration_unit: "Milliseconds".into(),
                ..Settings::default()
            }),
        }
    }

    pub fn with_shadow(self, name: &str, connected: bool) -> Self {
        self.targets
            .borrow_mut()
            .shadows
            .push(DeviceTarget::new(name, connected, 0));
        self
    }

    pub fn frames(self) -> Self {
        {
            let mut settings = self.settings.borrow_mut();
            settings.delay_type = "Frames".into();
            settings.duration_unit = "Frames".into();
        }
        self
    }
}

impl Env for FakeEnv {
    fn targets(&self, device: &str) -> Targets {
        let mut targets = self.targets.borrow().clone();
        if targets.primary.as_ref().is_some_and(|t| t.name != device) {
            targets.primary = None;
        }
        targets
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| self.fps.clone())
    }
    fn settings(&self) -> Settings {
        self.settings.borrow().clone()
    }
}

/// A host with nothing locked, everything in the library and noon on the
/// clock.
pub struct FakeHost;

impl Host for FakeHost {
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

/// [`FakeHost`] with a preview channel on every server.
pub struct PreviewHost(pub i32);

impl Host for PreviewHost {
    fn preview_channel(&self, _: &str) -> i32 {
        self.0
    }
    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        FakeHost.is_channel_locked(device, channel)
    }
    fn in_library(&self, device: &str, name: &str) -> bool {
        FakeHost.in_library(device, name)
    }
    fn is_caspar_device(&self, device: &str) -> bool {
        FakeHost.is_caspar_device(device)
    }
    fn show_last_action(&self) -> bool {
        FakeHost.show_last_action()
    }
    fn active_indicator_per_channel(&self) -> bool {
        FakeHost.active_indicator_per_channel()
    }
    fn autostep_mode(&self) -> bool {
        FakeHost.autostep_mode()
    }
    fn time_of_day_ms(&self) -> u32 {
        FakeHost.time_of_day_ms()
    }
}

/// A Clear Output row; `tune` adjusts its command.
pub fn clear_output(
    label: &str,
    tune: impl FnOnce(&mut caspar_playout::media::clear_output::ClearOutputCommand),
) -> Item<TestCommand> {
    let mut command = caspar_playout::media::clear_output::ClearOutputCommand::default();
    tune(&mut command);
    let basic = BasicCommand {
        channel: command.channel,
        videolayer: command.videolayer,
        ..BasicCommand::default()
    };
    row(
        "CLEAROUTPUT",
        label,
        basic,
        caspar_playout::media::clear_output::ClearOutput::new(command).into(),
    )
}

/// The `MIXER c-l CLEAR` that every item sends ahead of its content. The
/// tests that are about when items play, and not about what each one sends
/// (that is takes.rs), leave it out of what they compare.
pub fn is_reset(line: &str) -> bool {
    let address = line.trim_end().strip_suffix(" CLEAR");
    let address = address.and_then(|line| line.split_once("MIXER "));
    address.is_some_and(|(_, address)| address.contains('-'))
}
