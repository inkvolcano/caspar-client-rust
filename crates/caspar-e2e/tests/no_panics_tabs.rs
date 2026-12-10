//! Item 267, across rundown tabs: random rundowns with autoplay chains and
//! all three gateway kinds in three tabs, played through `TabsPlayout` the
//! way the window plays them, while tabs open and close, rows are removed
//! and undone, and late timers, OSC and button clicks arrive for rows and
//! tabs that are gone. Nothing may panic and nothing may come back as a
//! caught `Event::Fault`. The single-rundown variant is
//! `crates/caspar-onair/tests/no_panics.rs`.

use caspar_commands::Command;
use caspar_onair::{Env, Event, MovieOscMessage, Settings, TabsPlayout, WindowEvent};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, Host, ItemId, PlayoutType};
use caspar_rundown_tabs::{
    clipboard::MemoryClipboard, Document, Out, PaneId, TabId, Workspace, XmlCodec,
};
use proptest::prelude::*;

const MAIN: &str = "Studio A";

fn still(label: &str, duration: i32, auto_play: bool) -> String {
    format!(
        "<item><type>STILL</type><devicename>{MAIN}</devicename><label>{label}</label>\
         <name>{label}</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay>\
         <duration>{duration}</duration><autoplay>{auto_play}</autoplay></item>"
    )
}

fn movie(label: &str, auto_play: bool) -> String {
    format!(
        "<item><type>MOVIE</type><devicename>{MAIN}</devicename><label>{label}</label>\
         <name>{label}</name><channel>1</channel><videolayer>20</videolayer><delay>0</delay>\
         <duration>0</duration><autoplay>{auto_play}</autoplay></item>"
    )
}

fn gateway(kind: &str, id: u8, exit: Option<char>) -> String {
    let exit_label = exit.map(|e| format!("Exit {e}")).unwrap_or_default();
    format!(
        "<item><type>{kind}</type><label>{id} {exit_label}</label><channel>1</channel>\
         <videolayer>10</videolayer><delay>0</delay><duration>0</duration>\
         <gatewayid>{id}</gatewayid><isexit>{}</isexit><exitlabel>{exit_label}</exitlabel>\
         <selectedexitlabel>Exit A</selectedexitlabel><conditionenabled>{}</conditionenabled>\
         <conditionoperator>{}</conditionoperator><conditionhour>12</conditionhour>\
         <conditionminute>0</conditionminute><conditionsecond>0</conditionsecond>\
         <conditionexitlabel>Exit B</conditionexitlabel></item>",
        exit.is_some(),
        id.is_multiple_of(2),
        id % 4,
    )
}

fn group(label: &str, auto_play: bool, looped: bool, rows: &str) -> String {
    format!(
        "<item><type>GROUP</type><label>{label}</label><expanded>{}</expanded>\
         <channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration>\
         <autoplay>{auto_play}</autoplay><loop>{looped}</loop><items>{rows}</items></item>",
        !looped || auto_play
    )
}

/// One row from a byte: stills and movies with or without AutoPlay, the
/// entrances and exits of gateways 1 to 3 of every kind.
fn row(token: u8, at: usize) -> String {
    let label = format!("r{at}");
    let kinds = ["AUTOPLAYGATEWAY", "COMMANDGATEWAY", "FOCUSGATEWAY"];
    match token % 8 {
        0 | 1 => still(&label, i32::from(token % 4) * 10, token & 0x10 != 0),
        2 => movie(&label, token & 0x10 != 0),
        3..=5 => gateway(
            kinds[usize::from(token / 8) % 3],
            1 + token / 32 % 3,
            (token & 0x40 != 0).then_some(if token & 0x80 != 0 { 'A' } else { 'B' }),
        ),
        _ => String::new(),
    }
}

fn rundown(tokens: &[u8]) -> String {
    let mut rows = String::new();
    let mut at = 0;
    for chunk in tokens.chunks(4) {
        let inner: String = chunk
            .iter()
            .map(|&t| {
                at += 1;
                row(t, at)
            })
            .collect();
        if chunk[0] % 8 == 6 {
            rows += &group(
                &format!("g{at}"),
                chunk[0] & 0x10 != 0,
                chunk[0] & 0x20 != 0,
                &inner,
            );
        } else {
            rows += &inner;
        }
    }
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>{rows}</items>")
}

struct FileCodec;

impl XmlCodec<Command> for FileCodec {
    fn read(&self, xml: &str) -> Result<Document<Command>, String> {
        let read = caspar_rundown::file::read(xml);
        Ok(Document {
            items: read.items,
            allow_remote_triggering: read.allow_remote_triggering,
            error: read.error,
        })
    }
    fn write_items(&self, _: &[caspar_rundown::ItemData<Command>]) -> String {
        String::new()
    }
    fn write_rundown(&self, _: &[caspar_rundown::ItemData<Command>], _: bool, _: &str) -> Vec<u8> {
        Vec::new()
    }
}

struct Studio;

impl Env for Studio {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == MAIN).then(|| DeviceTarget::new(MAIN, true, 0)),
            shadows: vec![DeviceTarget::new("Backup", false, 0)],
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

#[derive(Debug, Clone)]
enum Op {
    Execute {
        tab: u8,
        row: u16,
        playout: u8,
    },
    Advance {
        ms: u16,
    },
    Osc {
        tab: u8,
        row: u16,
        time: f64,
        total: f64,
    },
    Remove {
        tab: u8,
        row: u16,
    },
    Undo {
        tab: u8,
    },
    Close {
        tab: u8,
    },
    Open {
        rows: Vec<u8>,
    },
    FocusReturn {
        tab: u8,
        gateway: u8,
    },
    SelectExit {
        tab: u8,
        row: u16,
        exit: bool,
    },
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        8 => (any::<u8>(), any::<u16>(), 0..12u8).prop_map(|(tab, row, playout)| Op::Execute { tab, row, playout }),
        6 => (0..3000u16).prop_map(|ms| Op::Advance { ms }),
        3 => (any::<u8>(), any::<u16>(), -5.0..100.0f64, -5.0..100.0f64)
            .prop_map(|(tab, row, time, total)| Op::Osc { tab, row, time, total }),
        2 => (any::<u8>(), any::<u16>()).prop_map(|(tab, row)| Op::Remove { tab, row }),
        1 => any::<u8>().prop_map(|tab| Op::Undo { tab }),
        1 => any::<u8>().prop_map(|tab| Op::Close { tab }),
        1 => prop::collection::vec(any::<u8>(), 0..16).prop_map(|rows| Op::Open { rows }),
        1 => (any::<u8>(), 1..4u8).prop_map(|(tab, gateway)| Op::FocusReturn { tab, gateway }),
        1 => (any::<u8>(), any::<u16>(), any::<bool>()).prop_map(|(tab, row, exit)| Op::SelectExit { tab, row, exit }),
    ]
}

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

struct Window {
    workspace: Workspace<Command>,
    on_air: TabsPlayout,
    now: u64,
    /// Every tab and row ever seen, open or not.
    tabs: Vec<TabId>,
    rows: Vec<(TabId, ItemId)>,
}

impl Window {
    fn new(first: &[u8], second: &[u8], third: &[u8]) -> Window {
        let workspace = Workspace::new(
            Box::new(FileCodec),
            Box::new(MemoryClipboard::default()),
            Default::default(),
        );
        let mut window = Window {
            workspace,
            on_air: TabsPlayout::new(),
            now: 0,
            tabs: Vec::new(),
            rows: Vec::new(),
        };
        let first_tab = window.workspace.tab_order()[0];
        window.load(first_tab, first);
        window.open(second);
        window.open(third);
        window
    }

    fn load(&mut self, tab: TabId, tokens: &[u8]) {
        if let Some(entry) = self.workspace.tab_mut(tab) {
            let _ = entry.rundown.open_xml(&rundown(tokens));
        }
        self.settle("open");
    }

    fn open(&mut self, tokens: &[u8]) {
        let before = self.workspace.tab_order();
        self.workspace.create_new_rundown();
        if let Some(tab) = self
            .workspace
            .tab_order()
            .into_iter()
            .find(|t| !before.contains(t))
        {
            self.load(tab, tokens);
        }
    }

    fn note(&mut self) {
        for tab in self.workspace.tab_order() {
            if !self.tabs.contains(&tab) {
                self.tabs.push(tab);
            }
            if let Some(entry) = self.workspace.tab(tab) {
                for id in entry.rundown.tree().all() {
                    if !self.rows.contains(&(tab, id)) {
                        self.rows.push((tab, id));
                    }
                }
            }
        }
    }

    fn tab(&self, pick: u8) -> Option<TabId> {
        (!self.tabs.is_empty()).then(|| self.tabs[usize::from(pick) % self.tabs.len()])
    }

    fn row(&self, tab: u8, pick: u16) -> Option<(TabId, ItemId)> {
        let tab = self.tab(tab)?;
        let rows: Vec<_> = self.rows.iter().filter(|(t, _)| *t == tab).collect();
        (!rows.is_empty()).then(|| *rows[usize::from(pick) % rows.len()])
    }

    fn check(&self, what: &str, events: Vec<WindowEvent>) {
        for event in events {
            if let WindowEvent::Tab {
                tab,
                event: Event::Fault { item, message },
            } = event
            {
                panic!("{what}: tab {tab:?} row {item:?} faulted: {message}");
            }
        }
    }

    fn settle(&mut self, what: &str) {
        let outs: Vec<Out> = self.workspace.take_out();
        let events = self
            .on_air
            .settle(&mut self.workspace, &Desk, &Studio, self.now, outs);
        self.check(what, events);
        self.note();
    }

    fn apply(&mut self, op: &Op) {
        let what = format!("{op:?}");
        match op {
            Op::Execute { tab, row, playout } => {
                if let Some((tab, item)) = self.row(*tab, *row) {
                    let events = self.on_air.execute(
                        &mut self.workspace,
                        tab,
                        &Desk,
                        &Studio,
                        self.now,
                        PLAYOUTS[usize::from(*playout)],
                        ActionSource::KeyPress,
                        Some(item),
                        false,
                    );
                    self.check(&what, events);
                }
            }
            Op::Advance { ms } => {
                let until = self.now + u64::from(*ms);
                while let Some(due) = self.on_air.next_deadline().filter(|&due| due <= until) {
                    self.now = self.now.max(due);
                    let events = self
                        .on_air
                        .poll(&mut self.workspace, &Desk, &Studio, self.now);
                    self.check(&what, events);
                }
                self.now = until;
            }
            Op::Osc {
                tab,
                row,
                time,
                total,
            } => {
                if let Some((tab, item)) = self.row(*tab, *row) {
                    let events = self.on_air.movie_osc(
                        &mut self.workspace,
                        tab,
                        &Desk,
                        &Studio,
                        self.now,
                        item,
                        MovieOscMessage::Time {
                            time: *time,
                            total: *total,
                        },
                    );
                    self.check(&what, events);
                }
            }
            Op::Remove { tab, row } => {
                if let Some((tab, item)) = self.row(*tab, *row) {
                    if let Some(entry) = self.workspace.tab_mut(tab) {
                        entry.rundown.select(Some(item), &[item]);
                        entry.rundown.remove_selected_items();
                    }
                }
            }
            Op::Undo { tab } => {
                if let Some(entry) = self.tab(*tab).and_then(|tab| self.workspace.tab_mut(tab)) {
                    entry.rundown.undo();
                }
            }
            Op::Close { tab } => {
                if let Some(tab) = self.tab(*tab) {
                    self.workspace.finish_close(tab);
                }
            }
            Op::Open { rows } => self.open(rows),
            Op::FocusReturn { tab, gateway } => {
                if let Some(tab) = self.tab(*tab) {
                    let events = self.on_air.focus_jump_to_entrance(
                        &mut self.workspace,
                        tab,
                        &gateway.to_string(),
                        &Desk,
                        &Studio,
                        self.now,
                    );
                    self.check(&what, events);
                }
            }
            Op::SelectExit { tab, row, exit } => {
                if let Some((tab, item)) = self.row(*tab, *row) {
                    if let Some(entry) = self.workspace.tab_mut(tab) {
                        entry
                            .rundown
                            .select_gateway_exit(item, if *exit { "Exit A" } else { "Exit B" });
                    }
                }
            }
        }
        self.settle(&what);
        // The window keeps a tab in front, as the tab bar does.
        if self.workspace.current_tab(PaneId::Primary).is_none()
            && !self.workspace.tab_order().is_empty()
        {
            self.workspace.select_tab_index(PaneId::Primary, 0);
            self.settle(&what);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn nothing_on_air_panics_across_tabs(
        first in prop::collection::vec(any::<u8>(), 0..24),
        second in prop::collection::vec(any::<u8>(), 0..24),
        third in prop::collection::vec(any::<u8>(), 0..24),
        ops in prop::collection::vec(op(), 1..100),
    ) {
        let mut window = Window::new(&first, &second, &third);
        for op in &ops {
            window.apply(op);
        }
        window.apply(&Op::Advance { ms: u16::MAX });
    }
}
