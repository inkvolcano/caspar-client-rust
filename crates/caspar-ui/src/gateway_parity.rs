//! The window's path for gateways that lead into another tab, against
//! [`caspar_onair::TabsPlayout`] (item 264).
//!
//! The window keeps one [`crate::onair_host::OnAirHost`] per tab, because
//! that player also carries the movie OSC subscriptions, the panic guard and
//! the live run sheet's feed, which `TabsPlayout` has no place for.
//! `HostedPanels::follow_gateways` runs the same loop as `TabsPlayout::run`
//! over those players. Each test here builds the same two (or three) tabs
//! twice, plays them once through `TabsPlayout` and once through the
//! window's `HostedPanels`, and checks that the same commands reach the
//! server in the same step, with the same tab in front and the same row
//! current in every tab, for every `Effect::CrossTabGateway*` case.
//!
//! The window side only calls what runs while the window is hidden
//! (`HostedPanels::execute_playout` and `HostedPanels::play`), never the
//! workspace's pump of the frame, so a chain also crosses tabs while
//! minimized, as it does in the original.

use std::sync::{Arc, Mutex};

use caspar_onair::{Env, Settings, TabsPlayout, WindowEvent};
use caspar_panel_rundown::{RundownAction, RundownViewModel};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, Host, ItemId, PlayoutType};
use caspar_rundown_tabs::{PaneId, TabId, Workspace};

use crate::config::Config;
use crate::hosted::HostedPanels;
use crate::rundown_vm::CoreRundownVm;

const MAIN: &str = "Studio A";
/// One step of both clocks.
const STEP_MS: u64 = 100;

// ---------------------------------------------------------------------------
// Rows, as the C++ client writes them
// ---------------------------------------------------------------------------

/// A still on 1-10 of Studio A; `duration` in frames (25 a second).
fn still(label: &str, duration: i32, auto_play: bool) -> String {
    format!(
        "<item><type>STILL</type><devicename>{MAIN}</devicename><label>{label}</label>\
         <name>{label}</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay>\
         <duration>{duration}</duration><allowgpi>false</allowgpi>\
         <allowremotetriggering>false</allowremotetriggering><remotetriggerid></remotetriggerid>\
         <storyid></storyid><triggerbank>0</triggerbank><transition>CUT</transition>\
         <transitionDuration>1</transitionDuration><tween>Linear</tween>\
         <direction>RIGHT</direction><useauto>false</useauto><triggeronnext>false</triggeronnext>\
         <autoplay>{auto_play}</autoplay><autoloop>false</autoloop>\
         <autoloopdelay>5</autoloopdelay></item>"
    )
}

/// A gateway row; `exit` is the exit's label, `None` makes the entrance,
/// which leads to "Exit A".
fn gateway(kind: &str, id: &str, exit: Option<&str>) -> String {
    let label = match exit {
        Some(exit) => format!("{id} {exit}"),
        None => format!("{id} entrance"),
    };
    format!(
        "<item><type>{kind}</type><label>{label}</label><channel>1</channel>\
         <videolayer>10</videolayer><delay>0</delay><duration>0</duration>\
         <allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>\
         <gatewayid>{id}</gatewayid><isexit>{is_exit}</isexit><exitlabel>{exit_label}</exitlabel>\
         <selectedexitlabel>Exit A</selectedexitlabel><conditionenabled>false</conditionenabled>\
         <conditionoperator>0</conditionoperator><conditionhour>0</conditionhour>\
         <conditionminute>0</conditionminute><conditionsecond>0</conditionsecond>\
         <conditionexitlabel></conditionexitlabel></item>",
        is_exit = exit.is_some(),
        exit_label = exit.unwrap_or_default(),
    )
}

fn group(label: &str, auto_play: bool, rows: &[String]) -> String {
    format!(
        "<item><type>GROUP</type><label>{label}</label><expanded>true</expanded>\
         <channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration>\
         <allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>\
         <notes></notes><autoplay>{auto_play}</autoplay><loop>false</loop>\
         <autoloop>false</autoloop><autoloopdelay>5</autoloopdelay><items>{}</items></item>",
        rows.concat()
    )
}

const AUTOPLAY: &str = "AUTOPLAYGATEWAY";
const COMMAND: &str = "COMMANDGATEWAY";
const FOCUS: &str = "FOCUSGATEWAY";

// ---------------------------------------------------------------------------
// The servers and the client, the same for both
// ---------------------------------------------------------------------------

/// Studio A, PAL, frames for delays and durations; what is written to it.
#[derive(Clone, Default)]
struct Studio(Arc<Mutex<Vec<String>>>);

impl Env for Studio {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == MAIN).then(|| DeviceTarget::new(MAIN, true, 0)),
            shadows: Vec::new(),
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

impl crate::onair_host::Servers for Studio {
    fn send(&self, device: &str, command: &str) {
        if device == MAIN {
            self.0.lock().unwrap().push(command.trim().to_string());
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

/// The tabs, each with its rows read as a file would be.
fn tabs(rundowns: &[&[String]]) -> (CoreRundownVm, Vec<TabId>) {
    let mut vm = CoreRundownVm::in_memory();
    let mut ids = vec![vm.active_tab().unwrap()];
    for _ in 1..rundowns.len() {
        vm.handle_event(&caspar_core::events::Event::from(
            caspar_core::events::NewRundownEvent,
        ));
        ids.push(vm.active_tab().unwrap());
    }
    for (tab, rows) in ids.iter().zip(rundowns) {
        let xml = format!("<?xml version=\"1.0\"?><items>{}</items>", rows.concat());
        vm.load_xml(*tab, &xml).expect("the rows read");
    }
    vm.apply(RundownAction::SelectTab { pane: 0, index: 0 });
    vm.settle();
    vm.take_effects();
    (vm, ids)
}

/// The `MIXER c-l CLEAR` that every item sends ahead of its content, which
/// these tests leave out of what they compare.
fn is_reset(line: &str) -> bool {
    let address = line.trim_end().strip_suffix(" CLEAR");
    let address = address.and_then(|line| line.strip_prefix("MIXER "));
    address.is_some_and(|address| address.contains('-'))
}

fn row_in(workspace: &Workspace<caspar_commands::Command>, tab: TabId, label: &str) -> ItemId {
    let tree = workspace.tab(tab).unwrap().rundown.tree();
    tree.all()
        .into_iter()
        .find(|&id| tree.item(id).label == label)
        .unwrap_or_else(|| panic!("no row {label}"))
}

/// What a run looks like from outside: the commands with the step they
/// went out in, then the tab in front and every tab's current row.
#[derive(Debug, PartialEq)]
struct Seen {
    sent: Vec<(u64, String)>,
    front: Option<usize>,
    current: Vec<Option<String>>,
}

fn seen(
    workspace: &Workspace<caspar_commands::Command>,
    tabs: &[TabId],
    sent: Vec<(u64, String)>,
) -> Seen {
    let front = workspace
        .current_tab(PaneId::Primary)
        .and_then(|tab| tabs.iter().position(|&t| t == tab));
    let current = tabs
        .iter()
        .map(|&tab| {
            let rundown = &workspace.tab(tab).unwrap().rundown;
            rundown
                .current()
                .map(|id| rundown.tree().item(id).label.clone())
        })
        .collect();
    Seen {
        sent,
        front,
        current,
    }
}

/// What the test does to the window.
#[derive(Clone, Debug)]
enum Step {
    /// A key on a row of a tab (that tab is brought to the front first, as
    /// the key reaches the rundown in front).
    Press(usize, &'static str, PlayoutType),
    /// A GPI pulse bound to an action: every tab runs it on its current row.
    Gpi(PlayoutType),
    /// The "← Return" button of a gateway exit in a tab.
    Return(usize, &'static str),
    /// Time passes, in steps of [`STEP_MS`].
    Wait(u64),
}

// ---------------------------------------------------------------------------
// The two drivers
// ---------------------------------------------------------------------------

/// `TabsPlayout` over the workspace, on a counted clock.
fn through_tabs_playout(rundowns: &[&[String]], steps: &[Step]) -> Seen {
    let (mut vm, ids) = tabs(rundowns);
    let studio = Studio::default();
    let workspace = vm.workspace_mut();
    let mut on_air = TabsPlayout::new();
    let mut now = 0;
    let mut sent = Vec::new();
    // `TabsPlayout` writes nothing itself: the commands come out as events.
    let mut take = |at: u64, _: &Studio, events: Vec<WindowEvent>| {
        for (device, command) in caspar_onair::gateway::sent(&events) {
            if device == MAIN && !is_reset(command) {
                sent.push((at / STEP_MS, command.trim().to_string()));
            }
        }
    };
    let opened = on_air.settle(workspace, &Desk, &studio, now, Vec::new());
    take(now, &studio, opened);
    for step in steps {
        match step {
            Step::Press(tab, label, playout) => {
                workspace.select_tab_index(PaneId::Primary, *tab);
                let outs = workspace.take_out();
                let events = on_air.settle(workspace, &Desk, &studio, now, outs);
                take(now, &studio, events);
                let item = row_in(workspace, ids[*tab], label);
                let events = on_air.execute(
                    workspace,
                    ids[*tab],
                    &Desk,
                    &studio,
                    now,
                    *playout,
                    ActionSource::KeyPress,
                    Some(item),
                    false,
                );
                take(now, &studio, events);
                // A Play goes out from a zero-length timer, in the same pass.
                let events = on_air.poll(workspace, &Desk, &studio, now);
                take(now, &studio, events);
            }
            Step::Gpi(playout) => {
                for &tab in &ids {
                    let events = on_air.execute(
                        workspace,
                        tab,
                        &Desk,
                        &studio,
                        now,
                        *playout,
                        ActionSource::GpiPulse,
                        None,
                        false,
                    );
                    take(now, &studio, events);
                    while on_air.next_deadline().is_some_and(|due| due <= now) {
                        let events = on_air.poll(workspace, &Desk, &studio, now);
                        take(now, &studio, events);
                    }
                }
            }
            Step::Return(tab, gateway_id) => {
                let events = on_air
                    .focus_jump_to_entrance(workspace, ids[*tab], gateway_id, &Desk, &studio, now);
                take(now, &studio, events);
            }
            Step::Wait(steps) => {
                for _ in 0..*steps {
                    now += STEP_MS;
                    // Every timer due by now, also those (a Play's zero-length
                    // one) that what ran started, as in the window's pass.
                    while on_air.next_deadline().is_some_and(|due| due <= now) {
                        let events = on_air.poll(workspace, &Desk, &studio, now);
                        take(now, &studio, events);
                    }
                }
            }
        }
    }
    seen(workspace, &ids, sent)
}

/// The window: `HostedPanels` with one `OnAirHost` per tab.
fn through_the_window(rundowns: &[&[String]], steps: &[Step]) -> Seen {
    let (vm, ids) = tabs(rundowns);
    let config = Config::schema_defaults();
    let mut hosted = HostedPanels::new(&config, None, false);
    hosted.rundown.model = vm;
    let studio = Studio::default();
    let make = studio.clone();
    hosted.outside_override = Some(Arc::new(move || crate::onair_host::Outside {
        servers: Box::new(make.clone()),
        host: Box::new(Desk),
        gpo: None,
        preview_redirect: false,
        runtime: None,
    }));
    let mut step_no = 0;
    let mut sent = Vec::new();
    let take = |step_no: u64, sent: &mut Vec<(u64, String)>| {
        for command in studio.0.lock().unwrap().drain(..) {
            if !is_reset(&command) {
                sent.push((step_no, command));
            }
        }
    };
    // Every tab's player is made now, so their clocks start together.
    hosted.play(None);
    for &tab in &ids {
        hosted.onair.entry(tab).or_default();
    }
    take(step_no, &mut sent);
    for step in steps {
        match step {
            Step::Press(tab, label, playout) => {
                hosted.rundown.model.apply(RundownAction::SelectTab {
                    pane: 0,
                    index: *tab,
                });
                let item = row_in(hosted.rundown.model.workspace(), ids[*tab], label);
                hosted.execute_playout(None, *playout, ActionSource::KeyPress, Some(item), false);
                passes(&mut hosted);
                take(step_no, &mut sent);
            }
            Step::Gpi(playout) => {
                // As `App::playout` delivers it, also while hidden.
                let db = match playout {
                    PlayoutType::Play => caspar_db::PlayoutType::Play,
                    PlayoutType::Stop => caspar_db::PlayoutType::Stop,
                    PlayoutType::Next => caspar_db::PlayoutType::Next,
                    other => panic!("no GPI binding in these tests for {other:?}"),
                };
                let pulse = caspar_core::GpiUpdate::Pulse {
                    port: 1,
                    playout: db,
                };
                hosted.gpi_pulses(None, &[pulse], &Desk, false);
                passes(&mut hosted);
                take(step_no, &mut sent);
            }
            Step::Return(tab, gateway_id) => {
                // A click in the panel, then the frame's pump.
                hosted.rundown.model.apply(RundownAction::ReturnToEntrance {
                    tab: caspar_panel_rundown::model::TabId(ids[*tab].0),
                    gateway_id: gateway_id.to_string(),
                });
                hosted.rundown.model.pump(&Desk);
                passes(&mut hosted);
                take(step_no, &mut sent);
            }
            Step::Wait(steps) => {
                for _ in 0..*steps {
                    step_no += 1;
                    for onair in hosted.onair.values_mut() {
                        onair.advance(STEP_MS);
                    }
                    passes(&mut hosted);
                    take(step_no, &mut sent);
                }
            }
        }
    }
    seen(hosted.rundown.model.workspace(), &ids, sent)
}

/// The window's passes at one moment: a timer that a timer started (a
/// hand-over's zero-length Play) is served in the next pass, which the
/// window asks for at once (`HostedPanels::next_due`).
fn passes(hosted: &mut HostedPanels) {
    hosted.play(None);
    for _ in 0..16 {
        if hosted.next_due() != Some(std::time::Duration::ZERO) {
            return;
        }
        hosted.play(None);
    }
}

/// Both, compared; returns what was seen for the case's own checks.
fn same(rundowns: &[&[String]], steps: &[Step]) -> Seen {
    let reference = through_tabs_playout(rundowns, steps);
    let window = through_the_window(rundowns, steps);
    assert_eq!(window, reference, "the window differs from TabsPlayout");
    window
}

fn play(name: &str) -> String {
    format!("PLAY 1-10 \"{name}\" CUT 1 Linear RIGHT")
}

// ---------------------------------------------------------------------------
// Effect::CrossTabGateway: an AutoPlay chain into another tab
// ---------------------------------------------------------------------------

// difference: ui/gateway-into-another-tab-after-call
#[test]
fn an_autoplay_chain_goes_on_in_the_tab_that_has_the_exit() {
    let first = [group(
        "Show",
        true,
        &[still("Opener", 25, true), gateway(AUTOPLAY, "g1", None)],
    )];
    let second = [group(
        "Part two",
        false,
        &[
            gateway(AUTOPLAY, "g1", Some("Exit A")),
            still("Second half", 50, true),
            still("Credits", 25, true),
        ],
    )];
    let seen = same(
        &[&first, &second],
        &[Step::Press(0, "Show", PlayoutType::Play), Step::Wait(60)],
    );
    // The chain went on in the second tab, played by that tab's player,
    // and that tab's timers took it further.
    assert_eq!(
        seen.sent,
        [
            (0, play("Opener")),
            (10, play("Second half")),
            (30, play("Credits"))
        ]
    );
    assert_eq!(seen.front, Some(1));
}

#[test]
fn an_autoplay_chain_crosses_into_a_third_tab_and_back() {
    let first = [
        group(
            "Show",
            true,
            &[still("Opener", 25, true), gateway(AUTOPLAY, "g1", None)],
        ),
        group(
            "Finale",
            false,
            &[
                gateway(AUTOPLAY, "g2", Some("Exit A")),
                still("Closer", 25, true),
            ],
        ),
    ];
    let second = [still("Elsewhere", 0, false)];
    let third = [group(
        "Middle",
        false,
        &[
            gateway(AUTOPLAY, "g1", Some("Exit A")),
            still("Middle", 25, true),
            gateway(AUTOPLAY, "g2", None),
        ],
    )];
    let seen = same(
        &[&first, &second, &third],
        &[Step::Press(0, "Show", PlayoutType::Play), Step::Wait(60)],
    );
    assert!(seen.sent.contains(&(0, play("Opener"))), "{seen:?}");
    assert!(
        seen.sent.iter().any(|(_, c)| *c == play("Middle")),
        "{seen:?}"
    );
}

#[test]
fn two_autoplay_gateways_leading_into_each_other_end() {
    let first = [group(
        "A",
        true,
        &[
            still("Start", 25, true),
            gateway(AUTOPLAY, "x", None),
            gateway(AUTOPLAY, "y", Some("Exit A")),
            gateway(AUTOPLAY, "x", None),
        ],
    )];
    let second = [group(
        "B",
        true,
        &[
            gateway(AUTOPLAY, "x", Some("Exit A")),
            gateway(AUTOPLAY, "y", None),
        ],
    )];
    same(
        &[&first, &second],
        &[Step::Press(0, "A", PlayoutType::Play), Step::Wait(30)],
    );
}

// ---------------------------------------------------------------------------
// Effect::CrossTabGatewayRelay: a Command Gateway into another tab
// ---------------------------------------------------------------------------

#[test]
fn a_command_gateway_relays_every_action_to_another_tab() {
    let first = [gateway(COMMAND, "c1", None)];
    let second = [
        still("Other", 0, false),
        gateway(COMMAND, "c1", Some("Exit A")),
        still("Remote target", 0, false),
    ];
    for playout in caspar_common::playout::ENUM_CONSTANTS {
        let seen = same(
            &[&first, &second],
            &[
                Step::Press(0, "c1 entrance", PlayoutType::Play),
                Step::Press(0, "c1 entrance", playout),
                Step::Wait(5),
            ],
        );
        assert_eq!(seen.sent.first(), Some(&(0, play("Remote target"))));
        assert_eq!(seen.front, Some(1), "{playout:?}");
    }
}

#[test]
fn a_relay_that_lands_on_another_command_gateway_goes_on() {
    let first = [
        gateway(COMMAND, "c1", None),
        gateway(COMMAND, "c2", Some("Exit A")),
        still("Back home", 0, false),
    ];
    let second = [
        gateway(COMMAND, "c1", Some("Exit A")),
        gateway(COMMAND, "c2", None),
    ];
    let seen = same(
        &[&first, &second],
        &[Step::Press(0, "c1 entrance", PlayoutType::Play)],
    );
    assert_eq!(seen.sent, [(0, play("Back home"))]);
    assert_eq!(seen.front, Some(0));
}

#[test]
fn two_command_gateways_relaying_into_each_other_end() {
    let first = [
        gateway(COMMAND, "c2", Some("Exit A")),
        gateway(COMMAND, "c1", None),
    ];
    let second = [
        gateway(COMMAND, "c1", Some("Exit A")),
        gateway(COMMAND, "c2", None),
    ];
    let seen = same(
        &[&first, &second],
        &[Step::Press(0, "c1 entrance", PlayoutType::Play)],
    );
    assert!(seen.sent.is_empty());
}

#[test]
fn a_gateway_with_no_exit_anywhere_does_nothing() {
    for kind in [AUTOPLAY, COMMAND, FOCUS] {
        let seen = same(
            &[&[gateway(kind, "z", None)], &[still("x", 0, false)]],
            &[Step::Press(0, "z entrance", PlayoutType::Play)],
        );
        assert!(seen.sent.is_empty(), "{kind}");
        assert_eq!(seen.front, Some(0), "{kind}");
    }
}

// ---------------------------------------------------------------------------
// Effect::CrossTabFocusGateway: selection moves, and the Return button
// ---------------------------------------------------------------------------

#[test]
fn focus_jumps_across_tabs_for_every_kind_and_back() {
    for kind in [AUTOPLAY, COMMAND, FOCUS] {
        let first = [still("Before", 0, false), gateway(kind, "f1", None)];
        let second = [still("Top", 0, false), gateway(kind, "f1", Some("Exit A"))];
        // An Autoplay or Focus Gateway entrance played by hand moves the
        // selection; every exit's own key takes it back.
        let mut steps = vec![Step::Press(1, "f1 Exit A", PlayoutType::Play)];
        if kind != COMMAND {
            steps.insert(0, Step::Press(0, "f1 entrance", PlayoutType::Next));
        }
        let seen = same(&[&first, &second], &steps);
        assert!(seen.sent.is_empty(), "{kind}");
        assert_eq!(seen.front, Some(0), "{kind}");
        assert_eq!(seen.current[0].as_deref(), Some("f1 entrance"), "{kind}");
    }
}

#[test]
fn the_return_button_goes_back_to_the_entrance_in_another_tab() {
    for kind in [AUTOPLAY, COMMAND, FOCUS] {
        let first = [gateway(kind, "r1", None), still("Here", 0, false)];
        let second = [
            still("There", 0, false),
            gateway(kind, "r1", Some("Exit A")),
        ];
        let seen = same(
            &[&first, &second],
            &[
                Step::Press(0, "Here", PlayoutType::Stop),
                Step::Press(1, "There", PlayoutType::Stop),
                Step::Return(1, "r1"),
            ],
        );
        assert_eq!(seen.front, Some(0), "{kind}");
        assert_eq!(seen.current[0].as_deref(), Some("r1 entrance"), "{kind}");
    }
}

// ---------------------------------------------------------------------------
// A GPI pulse on a gateway: the pulse reaches the rundowns, not their
// players, so the gateway waits in the workspace until the window follows it
// ---------------------------------------------------------------------------

/// The row with "Allow GPI" on.
fn gpi(row: String) -> String {
    row.replace("<allowgpi>false</allowgpi>", "<allowgpi>true</allowgpi>")
}

#[test]
fn a_gpi_pulse_on_a_gateway_crosses_tabs_while_the_window_is_hidden() {
    for kind in [AUTOPLAY, COMMAND, FOCUS] {
        for playout in [PlayoutType::Play, PlayoutType::Stop, PlayoutType::Next] {
            let first = [gpi(gateway(kind, "p1", None))];
            let second = [
                still("Top", 0, false),
                gateway(kind, "p1", Some("Exit A")),
                still("Remote target", 0, false),
            ];
            let seen = same(&[&first, &second], &[Step::Gpi(playout), Step::Wait(3)]);
            // A Command Gateway hands the pulse's action to the row after
            // its exit; the other two move the selection to their exit.
            assert_eq!(seen.front, Some(1), "{kind} {playout:?}");
            let landed = if kind == COMMAND {
                "Remote target"
            } else {
                "p1 Exit A"
            };
            assert_eq!(
                seen.current[1].as_deref(),
                Some(landed),
                "{kind} {playout:?}"
            );
            if kind == COMMAND && playout == PlayoutType::Play {
                assert_eq!(seen.sent, [(0, play("Remote target"))]);
            }
        }
    }
}

/// `RundownTreeWidget.cpp:147` connects every tree to the box in tab order,
/// and a Command Gateway's relay is a direct connection: by the time the
/// exit's tab hears the pulse, its current row is already the row after the
/// exit, so a GPI row it stood on before does not play.
#[test]
fn a_gpi_relay_moves_the_other_tab_before_that_tab_hears_the_pulse() {
    let first = [gpi(gateway(COMMAND, "c1", None))];
    let second = [
        gpi(still("Bug", 0, false)),
        gateway(COMMAND, "c1", Some("Exit A")),
        still("Remote target", 0, false),
    ];
    let seen = same(
        &[&first, &second],
        &[Step::Gpi(PlayoutType::Play), Step::Wait(3)],
    );
    assert_eq!(seen.sent, [(0, play("Remote target"))]);
    assert_eq!(seen.current[1].as_deref(), Some("Remote target"));
}

/// Two tabs on GPI rows: each pulse reaches them in tab order.
#[test]
fn a_gpi_pulse_plays_every_tab_s_row_in_tab_order() {
    let first = [gpi(still("One", 0, false))];
    let second = [gpi(still("Two", 0, false))];
    let seen = same(
        &[&first, &second],
        &[Step::Gpi(PlayoutType::Play), Step::Wait(1)],
    );
    assert_eq!(seen.sent, [(0, play("One")), (0, play("Two"))]);
}
