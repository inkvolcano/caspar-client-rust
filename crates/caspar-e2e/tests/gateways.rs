//! Gateway items on air across the tabs of a window: the rundowns are real
//! (`caspar_commands::Command` rows read from rundown XML), the tabs are
//! `caspar_rundown_tabs::Workspace`, and `caspar_onair::TabsPlayout` plays
//! them.
//!
//! What each gateway does is `RundownTreeWidget::executeCommand` and
//! `executeAutoPlayQueue` with `RundownWidget::handleCrossTabGateway`,
//! `handleCrossTabGatewayRelay` and `handleCrossTabFocusGateway`:
//!
//! * an Autoplay Gateway entrance in an AutoPlay chain sends the chain on
//!   after its exit, here or in another tab, which is brought to the front;
//! * a Command Gateway entrance hands Play, Stop or any other action to the
//!   row after its exit, here or in another tab;
//! * a Focus Gateway, and an Autoplay Gateway executed by hand, move the
//!   selection to the partner, here or in another tab, and send nothing;
//! * an exit's "← Return" button moves the selection back to the entrance.
//!
//! The first tests run on a counted clock and check the exact commands and
//! when they are sent; the last one runs the cross-tab AutoPlay chain over
//! real sockets to a fake server and its shadow.

use std::sync::Arc;
use std::time::Duration;

use caspar_commands::Command;
use caspar_core::interfaces::{DeviceModel, Store};
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::ConfigurationModel;
use caspar_onair::gateway::sent;
use caspar_onair::{CoreEnv, CoreHost, Env, Event, Settings, TabsPlayout, WindowEvent};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, Effect, Host, ItemId, PlayoutType};
use caspar_rundown_tabs::{
    clipboard::MemoryClipboard, Document, Out, PaneId, TabId, Workspace, XmlCodec,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::Instant;

const MAIN: &str = "Studio A";
const BACKUP: &str = "Backup";

// ---------------------------------------------------------------------------
// Rows, as the C++ client writes them
// ---------------------------------------------------------------------------

/// A still on 1-10 of Studio A. A duration (in frames) with AutoPlay hands
/// over to the next item of the chain when it is up.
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

/// A gateway row. `exit` is the exit's label; `None` makes the entrance,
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

fn rundown(rows: &[String]) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>\
         <allowremotetriggering>false</allowremotetriggering>{}</items>",
        rows.concat()
    )
}

const AUTOPLAY: &str = "AUTOPLAYGATEWAY";
const COMMAND: &str = "COMMANDGATEWAY";
const FOCUS: &str = "FOCUSGATEWAY";

// ---------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------

/// The rundown file format of the real rows, for the workspace.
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

/// One connected server with a shadow; PAL, delays and durations in frames.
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

/// A window with two tabs, each holding one of the rundowns, and their
/// items on air on a counted clock.
struct Window {
    workspace: Workspace<Command>,
    on_air: TabsPlayout,
    tabs: [TabId; 2],
    /// Every command sent to the primary server, with the millisecond.
    sent: Vec<(u64, String)>,
    events: Vec<WindowEvent>,
}

impl Window {
    fn new(first: &[String], second: &[String]) -> Window {
        let mut workspace = Workspace::new(
            Box::new(FileCodec),
            Box::new(MemoryClipboard::default()),
            Default::default(),
        );
        workspace.create_new_rundown();
        let order = workspace.tab_order();
        let tabs = [order[0], order[1]];
        for (tab, rows) in tabs.iter().zip([first, second]) {
            let rundown = &mut workspace.tab_mut(*tab).unwrap().rundown;
            rundown.open_xml(&rundown_xml(rows)).expect("the rows read");
        }
        let mut window = Window {
            workspace,
            on_air: TabsPlayout::new(),
            tabs,
            sent: Vec::new(),
            events: Vec::new(),
        };
        // What opening reported is for the window, not for the servers.
        let opened = window
            .on_air
            .settle(&mut window.workspace, &Desk, &Studio, 0, Vec::new());
        assert!(sent(&opened).is_empty());
        // The first tab in front, as it is after opening.
        window.workspace.select_tab_index(PaneId::Primary, 0);
        window.workspace.take_out();
        window
    }

    fn row(&self, tab: usize, label: &str) -> ItemId {
        let tree = self.workspace.tab(self.tabs[tab]).unwrap().rundown.tree();
        tree.all()
            .into_iter()
            .find(|&id| tree.item(id).label == label)
            .unwrap_or_else(|| panic!("no row {label}"))
    }

    fn current(&self, tab: usize) -> Option<String> {
        let rundown = &self.workspace.tab(self.tabs[tab]).unwrap().rundown;
        rundown
            .current()
            .map(|id| rundown.tree().item(id).label.clone())
    }

    fn front_tab(&self) -> Option<TabId> {
        self.workspace.current_tab(PaneId::Primary)
    }

    fn record(&mut self, at: u64, events: Vec<WindowEvent>) {
        for event in &events {
            if let Some((device, command)) = event.sent() {
                if device == MAIN && !is_reset(command) {
                    self.sent.push((at, command.trim().to_string()));
                }
            }
        }
        self.events.extend(events);
    }

    fn press(&mut self, at: u64, tab: usize, label: &str, playout: PlayoutType) {
        self.run_until(at);
        let item = self.row(tab, label);
        let events = self.on_air.execute(
            &mut self.workspace,
            self.tabs[tab],
            &Desk,
            &Studio,
            at,
            playout,
            ActionSource::KeyPress,
            Some(item),
            false,
        );
        self.record(at, events);
        // A Play goes out from a zero-length timer, in the same pass.
        self.run_until(at);
    }

    fn run_until(&mut self, until: u64) {
        while let Some(due) = self.on_air.next_deadline().filter(|&due| due <= until) {
            let events = self.on_air.poll(&mut self.workspace, &Desk, &Studio, due);
            self.record(due, events);
        }
    }

    fn take_sent(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.sent)
    }
}

fn rundown_xml(rows: &[String]) -> String {
    rundown(rows)
}

fn play(name: &str) -> String {
    format!("PLAY 1-10 \"{name}\" CUT 1 Linear RIGHT")
}

// ---------------------------------------------------------------------------
// Autoplay Gateway
// ---------------------------------------------------------------------------

#[test]
fn an_autoplay_chain_goes_on_after_the_exit_in_its_own_rundown() {
    // Opener plays, then the gateway sends the chain past "Skipped" to the
    // row after its exit.
    let first = [group(
        "Show",
        true,
        &[
            still("Opener", 25, true),
            gateway(AUTOPLAY, "g1", None),
            still("Skipped", 25, true),
            gateway(AUTOPLAY, "g1", Some("Exit A")),
            still("Closer", 25, true),
        ],
    )];
    let mut window = Window::new(&first, &[still("Elsewhere", 0, false)]);

    window.press(0, 0, "Show", PlayoutType::Play);
    window.run_until(5_000);
    assert_eq!(
        window.take_sent(),
        [(0, play("Opener")), (1_000, play("Closer")),]
    );
}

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
    let mut window = Window::new(&first, &second);

    window.press(0, 0, "Show", PlayoutType::Play);
    window.run_until(500);
    assert_eq!(window.take_sent(), [(0, play("Opener"))]);
    assert_eq!(window.front_tab(), Some(window.tabs[0]));

    // When the Opener's 25 frames are up the chain reaches the gateway; its
    // exit is in the second tab, which comes to the front and plays on, and
    // that tab's own timers take the chain further.
    window.run_until(10_000);
    assert_eq!(
        window.take_sent(),
        [(1_000, play("Second half")), (3_000, play("Credits"))]
    );
    assert_eq!(window.front_tab(), Some(window.tabs[1]));
    assert!(!window.events.iter().any(|event| matches!(
        event,
        WindowEvent::Tab {
            event: Event::Rundown(
                Effect::CrossTabGateway { .. }
                    | Effect::CrossTabGatewayRelay { .. }
                    | Effect::CrossTabFocusGateway { .. }
            ),
            ..
        }
    )));
}

// difference: onair/row-flash
#[test]
fn an_autoplay_gateway_played_by_hand_only_moves_the_selection() {
    let first = [gateway(AUTOPLAY, "g1", None), still("Here", 0, false)];
    let second = [
        still("There", 0, false),
        gateway(AUTOPLAY, "g1", Some("Exit A")),
    ];
    let mut window = Window::new(&first, &second);

    for playout in [PlayoutType::Play, PlayoutType::Next, PlayoutType::Stop] {
        window.workspace.select_tab_index(PaneId::Primary, 0);
        window.press(0, 0, "g1 entrance", playout);
        assert!(window.take_sent().is_empty(), "{playout:?}");
        assert_eq!(window.front_tab(), Some(window.tabs[1]), "{playout:?}");
        assert_eq!(
            window.current(1).as_deref(),
            Some("g1 Exit A"),
            "{playout:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Command Gateway
// ---------------------------------------------------------------------------

#[test]
fn a_command_gateway_hands_its_action_to_the_row_after_its_exit() {
    let rows = [
        gateway(COMMAND, "c1", None),
        still("Not this", 0, false),
        gateway(COMMAND, "c1", Some("Exit A")),
        still("Target", 0, false),
    ];
    let mut window = Window::new(&rows, &[]);

    window.press(0, 0, "c1 entrance", PlayoutType::Play);
    window.press(100, 0, "c1 entrance", PlayoutType::Stop);
    assert_eq!(
        window.take_sent(),
        [(0, play("Target")), (100, "STOP 1-10".to_string())]
    );
    assert_eq!(window.current(0).as_deref(), Some("Target"));

    // Its exit plays nothing and takes the selection back.
    window.press(200, 0, "c1 Exit A", PlayoutType::Play);
    assert!(window.take_sent().is_empty());
    assert_eq!(window.current(0).as_deref(), Some("c1 entrance"));
}

// difference: onair/order-other-tab-s-commands
#[test]
fn a_command_gateway_relays_to_another_tab() {
    let first = [gateway(COMMAND, "c1", None)];
    let second = [
        still("Other", 0, false),
        gateway(COMMAND, "c1", Some("Exit A")),
        still("Remote target", 0, false),
    ];
    let mut window = Window::new(&first, &second);

    window.press(0, 0, "c1 entrance", PlayoutType::Play);
    assert_eq!(window.take_sent(), [(0, play("Remote target"))]);
    assert_eq!(window.front_tab(), Some(window.tabs[1]));
    assert_eq!(window.current(1).as_deref(), Some("Remote target"));

    window.press(50, 0, "c1 entrance", PlayoutType::Stop);
    assert_eq!(window.take_sent(), [(50, "STOP 1-10".to_string())]);

    // The exit's own key goes back to the entrance in the first tab.
    window.press(100, 1, "c1 Exit A", PlayoutType::Play);
    assert!(window.take_sent().is_empty());
    assert_eq!(window.front_tab(), Some(window.tabs[0]));
    assert_eq!(window.current(0).as_deref(), Some("c1 entrance"));
}

#[test]
fn a_command_gateway_with_no_exit_anywhere_does_nothing() {
    let mut window = Window::new(&[gateway(COMMAND, "c9", None)], &[still("x", 0, false)]);
    window.press(0, 0, "c9 entrance", PlayoutType::Play);
    assert!(window.take_sent().is_empty());
    assert_eq!(window.front_tab(), Some(window.tabs[0]));
}

// difference: onair/endless-chains-cut
// difference: rundown-tabs/cross-tab-gateway-loops-cut
#[test]
fn gateways_leading_into_each_others_tab_are_cut() {
    let first = [group(
        "Show",
        true,
        &[
            still("Opener", 25, true),
            gateway(AUTOPLAY, "g2", Some("Exit A")),
            gateway(AUTOPLAY, "g1", None),
        ],
    )];
    let second = [group(
        "Loop",
        false,
        &[
            gateway(AUTOPLAY, "g1", Some("Exit A")),
            gateway(AUTOPLAY, "g2", None),
        ],
    )];
    let mut window = Window::new(&first, &second);
    window.press(0, 0, "Show", PlayoutType::Play);
    // The chain bounces between the tabs with nothing to play; the window
    // stops it instead of recursing until the stack runs out.
    window.run_until(10_000);
    assert_eq!(window.take_sent(), [(0, play("Opener"))]);

    let first = [
        gateway(COMMAND, "c2", Some("Exit A")),
        gateway(COMMAND, "c1", None),
    ];
    let second = [
        gateway(COMMAND, "c1", Some("Exit A")),
        gateway(COMMAND, "c2", None),
    ];
    let mut window = Window::new(&first, &second);
    window.press(0, 0, "c1 entrance", PlayoutType::Play);
    window.run_until(1_000);
    assert!(window.take_sent().is_empty());
}

// ---------------------------------------------------------------------------
// Focus Gateway and the Return button
// ---------------------------------------------------------------------------

#[test]
fn a_focus_gateway_moves_the_selection_to_another_tab_and_back() {
    let first = [still("Before", 0, false), gateway(FOCUS, "f1", None)];
    let second = [still("Top", 0, false), gateway(FOCUS, "f1", Some("Exit A"))];
    let mut window = Window::new(&first, &second);

    window.press(0, 0, "f1 entrance", PlayoutType::Play);
    assert!(window.take_sent().is_empty());
    assert_eq!(window.front_tab(), Some(window.tabs[1]));
    assert_eq!(window.current(1).as_deref(), Some("f1 Exit A"));

    // The exit's "← Return" button.
    window
        .workspace
        .tab_mut(window.tabs[0])
        .unwrap()
        .rundown
        .set_current(None);
    let events = window.on_air.focus_jump_to_entrance(
        &mut window.workspace,
        window.tabs[1],
        "f1",
        &Desk,
        &Studio,
        10,
    );
    assert!(sent(&events).is_empty());
    assert_eq!(window.front_tab(), Some(window.tabs[0]));
    assert_eq!(window.current(0).as_deref(), Some("f1 entrance"));
}

#[test]
fn the_return_button_works_inside_one_rundown_for_every_kind() {
    for kind in [AUTOPLAY, COMMAND, FOCUS] {
        let rows = [
            gateway(kind, "r1", None),
            still("Between", 0, false),
            gateway(kind, "r1", Some("Exit A")),
        ];
        let mut window = Window::new(&rows, &[]);
        let exit = window.row(0, "r1 Exit A");
        let rundown = &mut window.workspace.tab_mut(window.tabs[0]).unwrap().rundown;
        rundown.set_current(Some(exit));
        let events = window.on_air.focus_jump_to_entrance(
            &mut window.workspace,
            window.tabs[0],
            "r1",
            &Desk,
            &Studio,
            0,
        );
        assert!(sent(&events).is_empty(), "{kind}");
        assert_eq!(window.current(0).as_deref(), Some("r1 entrance"), "{kind}");
        assert!(events.iter().any(|event| matches!(
            event,
            WindowEvent::Tab {
                event: Event::Rundown(Effect::ScrollTo { .. }),
                ..
            }
        )));
    }
}

// difference: onair/row-flash
#[test]
fn a_gateway_inside_a_group_that_is_played_sends_nothing_for_itself() {
    let rows = [group(
        "Block",
        false,
        &[
            still("One", 0, false),
            gateway(FOCUS, "f2", None),
            gateway(COMMAND, "c2", None),
            gateway(AUTOPLAY, "a2", None),
        ],
    )];
    let mut window = Window::new(&rows, &[]);
    window.press(0, 0, "Block", PlayoutType::Play);
    window.run_until(1_000);
    assert_eq!(window.take_sent(), [(0, play("One"))]);
}

#[test]
fn a_closed_tab_forgets_its_items() {
    let mut window = Window::new(&[still("a", 0, false)], &[still("b", 50, false)]);
    window.press(0, 1, "b", PlayoutType::Play);
    assert!(window.on_air.playout(window.tabs[1]).is_some());
    window.workspace.finish_close(window.tabs[1]);
    let outs = window.workspace.take_out();
    let events = window
        .on_air
        .settle(&mut window.workspace, &Desk, &Studio, 10, outs);
    assert!(events.contains(&WindowEvent::Workspace(Out::Closed {
        tab: window.tabs[1]
    })));
    assert!(window.on_air.playout(window.tabs[1]).is_none());
}

// ---------------------------------------------------------------------------
// Over real sockets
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

/// A CasparCG server as far as this test needs one (see
/// `rundown_to_servers.rs`).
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

// difference: onair/order-other-tab-s-commands
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_chain_crosses_tabs_on_the_server_and_its_shadow() {
    let main_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backup_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let main_port = main_listener.local_addr().unwrap().port();
    let backup_port = backup_listener.local_addr().unwrap().port();
    let mut main = serve(main_listener);
    let mut backup = serve(backup_listener);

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

    // The show: the opener's chain in the first tab leads through a
    // gateway into the second.
    let first = [group(
        "Show",
        true,
        &[still("Opener", 10, true), gateway(AUTOPLAY, "g1", None)],
    )];
    let second = [group(
        "Part two",
        false,
        &[
            gateway(AUTOPLAY, "g1", Some("Exit A")),
            // Only a still with a duration and AutoPlay is part of a chain.
            still("Second half", 10, true),
        ],
    )];
    let mut window = Window::new(&first, &second);
    let zero = Instant::now();
    let now = || zero.elapsed().as_millis() as u64;
    let write = |events: Vec<WindowEvent>| {
        for event in events {
            if let WindowEvent::Tab {
                event: Event::Send { device, command },
                ..
            } = event
            {
                env.send(&device, &command);
            }
        }
    };

    // F2 on the group, then the window's timer pump, as the shell runs it
    // every frame.
    let show = window.row(0, "Show");
    write(window.on_air.execute(
        &mut window.workspace,
        window.tabs[0],
        &host,
        &env,
        now(),
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(show),
        false,
    ));
    let pump = async {
        while window.front_tab() != Some(window.tabs[1]) || window.on_air.next_deadline().is_some()
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
            write(
                window
                    .on_air
                    .poll(&mut window.workspace, &host, &env, now()),
            );
        }
    };
    within("the chain to reach the second tab", pump).await;

    for (name, server) in [(MAIN, &mut main), (BACKUP, &mut backup)] {
        let opener = next_playout(server, "the opener").await;
        assert_eq!(opener.line, play("Opener"), "{name}");
        let second = next_playout(server, "the second half").await;
        assert_eq!(second.line, play("Second half"), "{name}");
        // Ten frames after the opener, not before.
        let waited = second.at.duration_since(opener.at);
        assert!(
            waited >= Duration::from_millis(380) && waited < Duration::from_millis(1_400),
            "{name}: the second tab played {waited:?} after the opener"
        );
    }
}

// ---------------------------------------------------------------------------
// Auto-Loop and opening a rundown
// ---------------------------------------------------------------------------

/// Rows read with Auto-Loop on, through the rundown file, wait for Play: the
/// original starts looping them while the file opens (known C++ issue #55).
// difference: onair/auto-loop-starts-when-item-played
#[test]
fn rows_read_with_auto_loop_on_wait_for_play() {
    let looping = |row: String| {
        row.replace("<autoloop>false</autoloop>", "<autoloop>true</autoloop>")
            .replace(
                "<autoloopdelay>5</autoloopdelay>",
                "<autoloopdelay>1</autoloopdelay>",
            )
    };
    let first = [
        looping(still("Looping still", 0, false)),
        looping(group("Looping group", false, &[still("Inside", 0, false)])),
    ];
    let mut window = Window::new(&first, &[still("x", 0, false)]);
    window.run_until(5000);
    assert_eq!(window.take_sent(), []);

    // Played, the still loops every second.
    window.press(6000, 0, "Looping still", PlayoutType::Play);
    window.run_until(8500);
    let sent = window.take_sent();
    assert_eq!(sent.first(), Some(&(6000, play("Looping still"))));
    assert!(sent.len() >= 3, "the loop played again: {sent:?}");
}
