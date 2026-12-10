//! Item 267: nothing an operator, a server or a slow network can do reaches
//! a panic on the on-air path. Random rundowns of every item type are played
//! with every playout action, from keys and GPI, while rows are removed,
//! moved, grouped, cut, pasted, undone and redone underneath the running
//! timers, and while OSC, auto-play reports and Inspector edits arrive for
//! rows that are gone.
//!
//! `Playout` catches a panic per output and reports it as `Event::Fault`
//! (#112, #140); here a fault fails the test as a panic does, so the catch is
//! a safety net that is never used.

use std::cell::RefCell;

use caspar_commands::item_types;
use caspar_commands::Command;
use caspar_onair::{Env, Event, MovieOscMessage, Playout, Settings};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::file::new_item;
use caspar_rundown::{
    ActionSource, Clipboard, Host, ItemId, Place, PlayoutType, Rundown, TriggerBanks,
};
use proptest::prelude::*;

const SHOW: &str = include_str!("../../caspar-e2e/tests/fixtures/show.xml");
const SMOKE: &str = include_str!("../../caspar-e2e/tests/fixtures/smoke.xml");

const PLAYOUTS: [PlayoutType; 12] = [
    PlayoutType::Stop,
    PlayoutType::Play,
    PlayoutType::PlayNow,
    PlayoutType::Load,
    PlayoutType::PauseResume,
    PlayoutType::Next,
    PlayoutType::Update,
    PlayoutType::Invoke,
    PlayoutType::Preview,
    PlayoutType::Clear,
    PlayoutType::ClearVideoLayer,
    PlayoutType::ClearChannel,
];

/// Servers that come and go; the fixtures' rows name these.
struct ChaosEnv {
    connected: RefCell<bool>,
    fps: RefCell<Vec<f64>>,
    frames: RefCell<bool>,
}

impl Env for ChaosEnv {
    fn targets(&self, device: &str) -> Targets {
        let connected = *self.connected.borrow();
        Targets {
            primary: (!device.is_empty()).then(|| DeviceTarget::new(device, connected, 0)),
            shadows: vec![DeviceTarget::new("shadow", !connected, 0)],
        }
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| self.fps.borrow().clone())
    }
    fn settings(&self) -> Settings {
        let unit = if *self.frames.borrow() {
            "Frames"
        } else {
            "Milliseconds"
        };
        Settings {
            delay_type: unit.into(),
            duration_unit: unit.into(),
            ..Settings::default()
        }
    }
    fn gpi_connected(&self) -> bool {
        *self.connected.borrow()
    }
}

struct ChaosHost {
    preview: i32,
    locked: bool,
}

impl Host for ChaosHost {
    fn preview_channel(&self, _: &str) -> i32 {
        self.preview
    }
    fn is_channel_locked(&self, _: &str, channel: i32) -> bool {
        self.locked && channel == 1
    }
    fn in_library(&self, _: &str, name: &str) -> bool {
        name.len().is_multiple_of(2)
    }
    fn is_caspar_device(&self, device: &str) -> bool {
        !device.is_empty()
    }
    fn show_last_action(&self) -> bool {
        true
    }
    fn active_indicator_per_channel(&self) -> bool {
        self.preview == 0
    }
    fn autostep_mode(&self) -> bool {
        self.preview == 2
    }
    fn time_of_day_ms(&self) -> u32 {
        12 * 3600 * 1000
    }
}

#[derive(Debug, Clone)]
enum Op {
    Execute {
        playout: u8,
        row: u16,
        gpi: bool,
        preview: bool,
    },
    ExecuteCurrent {
        playout: u8,
    },
    Select {
        row: u16,
        extra: u16,
    },
    Remove,
    RemoveAll,
    Undo,
    Redo,
    Insert {
        kind: u8,
        place: u8,
    },
    OpenFixture {
        which: bool,
    },
    Group,
    Ungroup,
    Move {
        how: u8,
    },
    Expand {
        row: u16,
        expanded: bool,
    },
    Cut,
    PasteClipboard,
    Duplicate,
    LinkedClone,
    ToggleDisable,
    Transforms {
        absorb: bool,
    },
    Advance {
        ms: u16,
    },
    Osc {
        row: u16,
        what: u8,
        a: f64,
        b: f64,
    },
    AutoPlayReport {
        row: u16,
    },
    AutoPlayNext {
        row: u16,
    },
    AutoLoop {
        row: u16,
        on: bool,
        delay: i8,
    },
    ExecutePlay {
        row: u16,
    },
    ClearDelayed {
        row: u16,
    },
    ChannelCleared {
        channel: i8,
        layer: i8,
    },
    StopAllAutoLoops,
    Bank {
        bank: u8,
        trigger: bool,
    },
    GatewayExit {
        row: u16,
        label: u8,
    },
    Servers {
        connected: bool,
        fps: u8,
        frames: bool,
    },
    ShellRunning {
        row: u16,
        running: bool,
    },
    DropdownIndex {
        row: u16,
        index: i16,
    },
}

fn op() -> impl Strategy<Value = Op> {
    let row = any::<u16>();
    prop_oneof![
        8 => (0..12u8, row, any::<bool>(), any::<bool>())
            .prop_map(|(playout, row, gpi, preview)| Op::Execute { playout, row, gpi, preview }),
        3 => (0..12u8).prop_map(|playout| Op::ExecuteCurrent { playout }),
        4 => (row, any::<u16>()).prop_map(|(row, extra)| Op::Select { row, extra }),
        2 => Just(Op::Remove),
        1 => Just(Op::RemoveAll),
        2 => Just(Op::Undo),
        1 => Just(Op::Redo),
        3 => (any::<u8>(), 0..3u8).prop_map(|(kind, place)| Op::Insert { kind, place }),
        1 => Just(Op::OpenFixture { which: true }),
        1 => Just(Op::OpenFixture { which: false }),
        1 => Just(Op::Group),
        1 => Just(Op::Ungroup),
        1 => (0..5u8).prop_map(|how| Op::Move { how }),
        1 => (row, any::<bool>()).prop_map(|(row, expanded)| Op::Expand { row, expanded }),
        1 => Just(Op::Cut),
        1 => Just(Op::PasteClipboard),
        1 => Just(Op::Duplicate),
        1 => Just(Op::LinkedClone),
        1 => Just(Op::ToggleDisable),
        1 => any::<bool>().prop_map(|absorb| Op::Transforms { absorb }),
        6 => (0..5000u16).prop_map(|ms| Op::Advance { ms }),
        4 => (row, 0..4u8, any::<f64>(), any::<f64>())
            .prop_map(|(row, what, a, b)| Op::Osc { row, what, a, b }),
        2 => row.prop_map(|row| Op::AutoPlayReport { row }),
        1 => row.prop_map(|row| Op::AutoPlayNext { row }),
        1 => (row, any::<bool>(), any::<i8>()).prop_map(|(row, on, delay)| Op::AutoLoop { row, on, delay }),
        1 => row.prop_map(|row| Op::ExecutePlay { row }),
        1 => row.prop_map(|row| Op::ClearDelayed { row }),
        1 => (any::<i8>(), any::<i8>()).prop_map(|(channel, layer)| Op::ChannelCleared { channel, layer }),
        1 => Just(Op::StopAllAutoLoops),
        1 => (0..12u8, any::<bool>()).prop_map(|(bank, trigger)| Op::Bank { bank, trigger }),
        1 => (row, 0..4u8).prop_map(|(row, label)| Op::GatewayExit { row, label }),
        1 => (any::<bool>(), 0..4u8, any::<bool>())
            .prop_map(|(connected, fps, frames)| Op::Servers { connected, fps, frames }),
        1 => (row, any::<bool>()).prop_map(|(row, running)| Op::ShellRunning { row, running }),
        1 => (row, any::<i16>()).prop_map(|(row, index)| Op::DropdownIndex { row, index }),
    ]
}

struct Stage {
    rundown: Rundown<Command>,
    playout: Playout,
    env: ChaosEnv,
    host: ChaosHost,
    now: u64,
    clipboard: Option<Clipboard<Command>>,
    /// Every id the rundown ever had, live or not: the stale ones are what a
    /// late timer, OSC value or report still carries.
    seen: Vec<ItemId>,
}

impl Stage {
    fn new(start: u8) -> Self {
        let mut rundown = Rundown::new(TriggerBanks::new());
        let _ = rundown.open_xml(if start.is_multiple_of(2) { SHOW } else { SMOKE });
        let mut stage = Stage {
            rundown,
            playout: Playout::new(),
            env: ChaosEnv {
                connected: RefCell::new(true),
                fps: RefCell::new(vec![25.0, 50.0]),
                frames: RefCell::new(false),
            },
            host: ChaosHost {
                preview: i32::from(start % 3),
                locked: start.is_multiple_of(7),
            },
            now: 0,
            clipboard: None,
            seen: Vec::new(),
        };
        stage.note_rows();
        stage
    }

    fn note_rows(&mut self) {
        for id in self.rundown.tree().all() {
            if !self.seen.contains(&id) {
                self.seen.push(id);
            }
        }
    }

    /// Mostly a row that is there; one pick in five may be one that is gone.
    fn row(&self, pick: u16) -> Option<ItemId> {
        let live = self.rundown.tree().all();
        let from = if pick.is_multiple_of(5) || live.is_empty() {
            &self.seen
        } else {
            &live
        };
        (!from.is_empty()).then(|| from[usize::from(pick / 5) % from.len()])
    }

    fn check(&self, op: &Op, events: Vec<Event>) {
        for event in events {
            if let Event::Fault { item, message } = event {
                panic!("{op:?} faulted on {item:?}: {message}");
            }
        }
    }

    fn settle(&mut self, op: &Op) {
        let events = self.playout.settle(
            &mut self.rundown,
            &self.host,
            &self.env,
            self.now,
            Vec::new(),
        );
        self.check(op, events);
    }

    fn apply(&mut self, op: &Op) {
        let (host, env, now) = (&self.host, &self.env, self.now);
        match *op {
            Op::Execute {
                playout,
                row,
                gpi,
                preview,
            } => {
                let source = if gpi {
                    ActionSource::GpiPulse
                } else {
                    ActionSource::KeyPress
                };
                let item = self.row(row);
                let events = self.playout.execute(
                    &mut self.rundown,
                    host,
                    env,
                    now,
                    PLAYOUTS[usize::from(playout)],
                    source,
                    item,
                    preview,
                );
                self.check(op, events);
            }
            Op::ExecuteCurrent { playout } => {
                let events = self.playout.execute(
                    &mut self.rundown,
                    host,
                    env,
                    now,
                    PLAYOUTS[usize::from(playout)],
                    ActionSource::KeyPress,
                    None,
                    false,
                );
                self.check(op, events);
            }
            Op::Select { row, extra } => {
                let current = self.row(row);
                let mut selected: Vec<ItemId> = current.into_iter().collect();
                if extra % 3 == 0 {
                    selected.extend(self.row(extra));
                }
                self.rundown.select(current, &selected);
            }
            Op::Remove => self.rundown.remove_selected_items(),
            Op::RemoveAll => self.rundown.remove_all_items(),
            Op::Undo => {
                self.rundown.undo();
            }
            Op::Redo => {
                self.rundown.redo();
            }
            Op::Insert { kind, place } => {
                let kind = item_types::ALL[usize::from(kind) % item_types::ALL.len()];
                if let Some(item) = new_item(kind) {
                    let place = match (place, self.rundown.current()) {
                        (2, Some(current)) if self.rundown.tree().is_group(current) => {
                            Place::IntoGroup(current)
                        }
                        (1, _) => Place::BeforeCurrent,
                        _ => Place::AfterCurrent,
                    };
                    self.rundown.insert_item(item, place);
                }
            }
            Op::OpenFixture { which } => {
                let _ = self.rundown.open_xml(if which { SHOW } else { SMOKE });
            }
            Op::Group => {
                if let Some(group) = new_item("GROUP") {
                    self.rundown.group_items(group.command);
                }
            }
            Op::Ungroup => self.rundown.ungroup_items(),
            Op::Move { how } => match how {
                0 => self.rundown.move_item_up(),
                1 => self.rundown.move_item_down(),
                2 => self.rundown.move_item_out_of_group(),
                3 => self.rundown.move_item_into_group(),
                _ => {
                    if let Some(target) = self.seen.last().copied() {
                        self.rundown.move_current_item_into(target);
                    }
                }
            },
            Op::Expand { row, expanded } => {
                if let Some(id) = self.row(row) {
                    self.rundown.set_expanded(id, expanded);
                }
            }
            Op::Cut => self.clipboard = Some(self.rundown.cut_selected_items()),
            Op::PasteClipboard => {
                if let Some(clipboard) = self.clipboard.as_mut() {
                    self.rundown.paste_clipboard(clipboard);
                }
            }
            Op::Duplicate => self.rundown.duplicate_selected_items(),
            Op::LinkedClone => {
                self.rundown.create_linked_clone();
            }
            Op::ToggleDisable => self.rundown.toggle_disable_selected_items(),
            Op::Transforms { absorb } => {
                if absorb {
                    self.rundown.absorb_transforms();
                } else {
                    self.rundown.extract_transforms();
                }
            }
            Op::Advance { ms } => {
                let until = self.now + u64::from(ms);
                while let Some(due) = self.playout.next_deadline().filter(|&due| due <= until) {
                    self.now = self.now.max(due);
                    let events = self.playout.poll(&mut self.rundown, host, env, self.now);
                    self.check(op, events);
                }
                self.now = until;
            }
            Op::Osc { row, what, a, b } => {
                if let Some(id) = self.row(row) {
                    let message = match what {
                        0 => MovieOscMessage::Time { time: a, total: b },
                        1 => MovieOscMessage::Clip {
                            clip_in: a,
                            length: b,
                        },
                        2 => MovieOscMessage::FramesPerSecond(a),
                        _ => MovieOscMessage::Name(format!("{a}")),
                    };
                    let events =
                        self.playout
                            .movie_osc(&mut self.rundown, host, env, now, id, message);
                    self.check(op, events);
                }
            }
            Op::AutoPlayReport { row } => {
                if let Some(id) = self.row(row) {
                    self.rundown.auto_play_item(host, id);
                }
            }
            Op::AutoPlayNext { row } => {
                let id = self.row(row);
                self.rundown.auto_play_next_item(id);
            }
            Op::AutoLoop { row, on, delay } => {
                if let Some(id) = self.row(row) {
                    self.rundown.set_item_auto_loop_delay(id, i32::from(delay));
                    let events = self
                        .playout
                        .settle(&mut self.rundown, host, env, now, Vec::new());
                    self.check(op, events);
                    let events =
                        self.playout
                            .auto_loop_changed(&mut self.rundown, host, env, now, id, on);
                    self.check(op, events);
                }
            }
            Op::ExecutePlay { row } => {
                if let Some(id) = self.row(row) {
                    let events = self
                        .playout
                        .execute_play(&mut self.rundown, host, env, now, id);
                    self.check(op, events);
                }
            }
            Op::ClearDelayed { row } => {
                if let Some(id) = self.row(row) {
                    let events = self.playout.clear_delayed_commands(env, now, id);
                    self.check(op, events);
                }
            }
            Op::ChannelCleared { channel, layer } => {
                let device = self
                    .rundown
                    .tree()
                    .all()
                    .first()
                    .map(|&id| self.rundown.tree().item(id).device_name.clone())
                    .unwrap_or_default();
                let events =
                    self.playout
                        .channel_cleared(&device, i32::from(channel), i32::from(layer));
                self.check(op, events);
            }
            Op::StopAllAutoLoops => {
                let events = self.playout.stop_all_auto_loops();
                self.check(op, events);
            }
            Op::Bank { bank, trigger } => {
                if trigger {
                    self.rundown.bank_triggered(host, i32::from(bank));
                } else if let Some(holder) = self.rundown.assign_bank(i32::from(bank)) {
                    self.rundown.clear_bank_number(holder.1);
                }
            }
            Op::GatewayExit { row, label } => {
                if let Some(id) = self.row(row) {
                    self.rundown
                        .select_gateway_exit(id, &format!("Exit {}", char::from(b'A' + label)));
                }
            }
            Op::Servers {
                connected,
                fps,
                frames,
            } => {
                *self.env.connected.borrow_mut() = connected;
                *self.env.frames.borrow_mut() = frames;
                *self.env.fps.borrow_mut() = match fps {
                    0 => Vec::new(),
                    1 => vec![0.0],
                    2 => vec![f64::NAN, 29.97],
                    _ => vec![25.0, 50.0],
                };
            }
            Op::ShellRunning { row, running } => {
                if let Some(id) = self.row(row) {
                    self.playout.set_shell_running(id, running);
                }
            }
            Op::DropdownIndex { row, index } => {
                // The Inspector's group boxes: a dropdown, auto-play and loop.
                if let Some(node) = self
                    .row(row)
                    .and_then(|id| self.rundown.tree_mut().get_mut(id))
                {
                    if let Command::Group(group) = &mut node.item.command {
                        group.set_treat_as_dropdown(index % 2 == 0);
                        group.set_dropdown_index(i32::from(index / 2));
                        group.set_auto_play(index % 3 == 0);
                        group.set_loop(index % 5 == 0);
                    }
                }
            }
        }
        self.settle(op);
        self.note_rows();
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        ..ProptestConfig::default()
    })]

    #[test]
    fn nothing_on_air_panics(start in any::<u8>(), ops in prop::collection::vec(op(), 1..120)) {
        let mut stage = Stage::new(start);
        for op in &ops {
            stage.apply(op);
        }
        // Whatever is still timed runs out.
        stage.apply(&Op::Advance { ms: u16::MAX });
        stage.apply(&Op::Advance { ms: u16::MAX });
    }
}

/// `cargo test -p caspar-onair --test no_panics survey -- --ignored --nocapture`:
/// many more runs, each stopped at its first panic, and every distinct place
/// that panicked listed once with the step that reached it. For audits.
#[test]
#[ignore]
fn survey() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    let found: Arc<Mutex<Option<String>>> = Arc::default();
    let hook_found = Arc::clone(&found);
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let frames: Vec<&str> = backtrace
            .lines()
            .filter(|line| {
                line.contains("caspar_")
                    && !line.contains("caspar_log")
                    && !line.contains("no_panics")
            })
            .take(4)
            .collect();
        *hook_found.lock().unwrap() = Some(format!(
            "{} {}\n{}",
            info.location().map(|l| l.to_string()).unwrap_or_default(),
            info.payload_as_str().unwrap_or(""),
            frames.join("\n")
        ));
    }));
    let runs: usize = std::env::var("SURVEY_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let mut runner = TestRunner::default();
    let mut sites: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for _ in 0..runs {
        let start = any::<u8>().new_tree(&mut runner).unwrap().current();
        let ops = prop::collection::vec(op(), 1..200)
            .new_tree(&mut runner)
            .unwrap()
            .current();
        let mut stage = Stage::new(start);
        for op in ops.iter().chain([Op::Advance { ms: u16::MAX }].iter()) {
            *found.lock().unwrap() = None;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| stage.apply(op)));
            let site = found.lock().unwrap().take();
            if result.is_err() || site.is_some() {
                let site = site.unwrap_or_else(|| "fault".into());
                let entry = sites.entry(site).or_insert((0, format!("{op:?}")));
                entry.0 += 1;
                break;
            }
        }
    }
    for (site, (count, op)) in &sites {
        println!("=== {count}x  {site}\n    first at: {op}\n");
    }
}
