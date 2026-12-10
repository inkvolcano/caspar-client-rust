//! The Library and Rundown menu commands and Other > Disable Commands:
//! `MainWindow::refreshLibrary`, `markItemAsUsed` and friends, the Go to
//! Top/Bottom lambdas, `lockRundown(bool)` and `disableCommandToggled`.
//!
//! In the original each of these fires an `EventManager` event that the
//! rundown widget (or the library manager) answers. Here the shell runs them
//! straight on the hosted rundown, and on the client's bus and device manager
//! when the window runs with a database:
//!
//! | Command | Original | Here |
//! |---|---|---|
//! | Refresh Library (Ctrl+R) | `RefreshLibraryEvent()`, which `LibraryManager` and `MediaInfoClient::forget` hear | `RefreshLibraryEvent::new(0)` on the bus (the ops host empties the media info cache when it sees it); without a database the mock Library reloads and the cache is emptied here |
//! | Mark > As Used / As Unused | `RundownTreeWidget::setUsed` on the focused tab | `RundownCommand::MarkAsUsed`/`MarkAsUnused` |
//! | Mark > All as Used / Unused | `setAllUsed` | `MarkAllAsUsed`/`MarkAllAsUnused` |
//! | Go to Top / Bottom | `rundownGoTo(bottom)`; the active tab's `goToEdge` | `RundownAction::GoToEdge` on the focused tab |
//! | Lock Rundown | `LockRundownEvent(checked)`; the focused tab's `setLocked` | `RundownCommand::Lock(checked)` |
//! | Disable Commands | `setDisableCommands(checked)` on every server | [`set_disable_commands`](caspar_core::deps::CasparDevice::set_disable_commands) on every server |
//!
//! | Playout > Stop ... Play Now, and their hotkeys | `MainWindow::executeStop` and friends: `ExecutePlayoutCommandEvent(type)`; the active tab's `executeCommand(type, KeyPress, nullptr, true)` | [`HostedPanels::execute_playout`] with the window's preview redirect |
//!
//! Remote triggering is not here (`crate::remote`, `crate::gpi`).

use caspar_core::events::RefreshLibraryEvent;
use caspar_core::DeviceManager;
use caspar_panel_rundown::menus::RundownCommand;
use caspar_panel_rundown::{RundownAction, RundownViewModel};
use caspar_rundown::{ActionSource, PlayoutType};

use crate::hosted::{HostedPanels, Library};
use crate::menu::Command;
use crate::services::Services;
use crate::shell::Shell;

/// The Playout menu's commands and what each executes.
pub const PLAYOUT: [(Command, PlayoutType); 12] = [
    (Command::Stop, PlayoutType::Stop),
    (Command::Play, PlayoutType::Play),
    (Command::PlayNow, PlayoutType::PlayNow),
    (Command::Load, PlayoutType::Load),
    (Command::PauseResume, PlayoutType::PauseResume),
    (Command::Next, PlayoutType::Next),
    (Command::Update, PlayoutType::Update),
    (Command::Invoke, PlayoutType::Invoke),
    (Command::Preview, PlayoutType::Preview),
    (Command::Clear, PlayoutType::Clear),
    (Command::ClearVideoLayer, PlayoutType::ClearVideoLayer),
    (Command::ClearChannel, PlayoutType::ClearChannel),
];

/// The playout a Playout menu command executes.
pub fn playout_of(command: Command) -> Option<PlayoutType> {
    PLAYOUT
        .iter()
        .find(|(c, _)| *c == command)
        .map(|&(_, playout)| playout)
}

/// The commands this module runs besides [`PLAYOUT`].
pub const COMMANDS: [Command; 9] = [
    Command::RefreshLibrary,
    Command::MarkAsUsed,
    Command::MarkAsUnused,
    Command::MarkAllAsUsed,
    Command::MarkAllAsUnused,
    Command::GoToTop,
    Command::GoToBottom,
    Command::LockRundown,
    Command::DisableCommands,
];

/// Runs `command` if it is one of [`COMMANDS`], after [`Shell::run`] has
/// flipped its check mark, and takes it off `shell.queued`. Returns whether
/// it ran.
pub fn run(
    command: Command,
    shell: &mut Shell,
    hosted: &mut HostedPanels,
    services: Option<&Services>,
) -> bool {
    if let Some(playout) = playout_of(command) {
        if shell.queued.last() == Some(&command) {
            shell.queued.pop();
        }
        // `RundownTreeWidget::executePlayoutCommand` answers only on the
        // active tab: none open, nothing happens.
        if focused_tab(&hosted.rundown.model).is_some() {
            let preview = shell.preview_mode || shell.preview_modifier_held;
            hosted.execute_playout(services, playout, ActionSource::KeyPress, None, preview);
        }
        return true;
    }
    if !COMMANDS.contains(&command) {
        return false;
    }
    if shell.queued.last() == Some(&command) {
        shell.queued.pop();
    }
    let rundown = &mut hosted.rundown.model;
    match command {
        Command::RefreshLibrary => match (services, &mut hosted.library) {
            // The media info cache hears the event on the bus.
            (Some(services), _) => services.core.events.fire(RefreshLibraryEvent::new(0)),
            (None, library) => {
                if let Library::Mock(panel) = library {
                    panel.load_library();
                }
                hosted.ops.forget_media_info();
            }
        },
        Command::MarkAsUsed => rundown.apply(RundownAction::Rundown(RundownCommand::MarkAsUsed)),
        Command::MarkAsUnused => {
            rundown.apply(RundownAction::Rundown(RundownCommand::MarkAsUnused))
        }
        Command::MarkAllAsUsed => {
            rundown.apply(RundownAction::Rundown(RundownCommand::MarkAllAsUsed))
        }
        Command::MarkAllAsUnused => {
            rundown.apply(RundownAction::Rundown(RundownCommand::MarkAllAsUnused))
        }
        Command::GoToTop | Command::GoToBottom => {
            // Only the active tab answers `rundownGoTo`.
            if let Some(tab) = focused_tab(rundown) {
                rundown.apply(RundownAction::GoToEdge {
                    tab,
                    bottom: command == Command::GoToBottom,
                });
            }
        }
        Command::LockRundown => {
            // `RundownWidget::lockRundown(bool)` returns when no tab is open.
            if focused_tab(rundown).is_some() {
                let on = shell.is_checked(Command::LockRundown);
                rundown.apply(RundownAction::Rundown(RundownCommand::Lock(on)));
            }
        }
        Command::DisableCommands => {
            if let Some(services) = services {
                disable_commands(&services.core.devices, shell.is_checked(command));
            }
        }
        _ => unreachable!("COMMANDS lists every command handled above"),
    }
    true
}

/// `MainWindow::disableCommandToggled`: every server known now. A server
/// added later starts with commands enabled, as in the original.
pub fn disable_commands(devices: &DeviceManager, disable: bool) {
    for model in devices.device_models() {
        if let Some(device) = devices.device_by_name(&model.name) {
            device.set_disable_commands(disable);
        }
    }
}

/// Rundown > Lock Rundown shows the focused tab's lock. The original only
/// updates the check when its own action fires, so it goes stale when the
/// tab's dropdown locks or another tab gets focus; see DIFFERENCES.md.
pub fn sync_checks(shell: &mut Shell, hosted: &HostedPanels) {
    let view = hosted.rundown.model.view();
    let locked = view
        .panes
        .get(view.focused_pane)
        .and_then(|pane| pane.tabs.get(pane.current))
        .is_some_and(|tab| tab.locked);
    if shell.is_checked(Command::LockRundown) != locked {
        shell.set_checked(Command::LockRundown, locked);
    }
}

fn focused_tab(rundown: &impl RundownViewModel) -> Option<caspar_panel_rundown::model::TabId> {
    let view = rundown.view();
    let pane = view.panes.get(view.focused_pane)?;
    pane.tabs.get(pane.current).map(|tab| tab.id)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use caspar_core::deps::{CasparDevice, DeviceEvent, SharedDevice, Store};
    use caspar_core::{Bus, Event, Subscription};
    use caspar_db::DeviceModel;

    use super::*;
    use crate::config::Config;
    use crate::rundown_vm::CoreRundownVm;

    fn setup() -> (Shell, HostedPanels) {
        let shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        hosted.rundown.model = CoreRundownVm::demo();
        (shell, hosted)
    }

    /// The menu bar's path: `Shell::run`, then this module.
    fn menu(shell: &mut Shell, hosted: &mut HostedPanels, command: Command) -> bool {
        shell.run(command);
        run(command, shell, hosted, None)
    }

    #[test]
    fn the_playout_menu_executes_on_the_current_row() {
        let (mut shell, mut hosted) = setup();
        let first = hosted.rundown.model.rundown().tree().top_level()[0];
        hosted
            .rundown
            .model
            .edit(|r| r.select(Some(first), &[first]));
        hosted.rundown.model.take_effects();
        assert!(menu(&mut shell, &mut hosted, Command::Play));
        // RundownTreeWidget::executeCommand ran on the row: it is the
        // channel's playing row now.
        let playing = hosted.rundown.model.rundown().current_playing().clone();
        assert_eq!(
            playing.values().copied().collect::<Vec<_>>(),
            [first],
            "{playing:?}"
        );
        // Every Playout entry is taken here, none waits.
        for (command, _) in PLAYOUT {
            assert!(menu(&mut shell, &mut hosted, command));
            assert!(!shell.queued.contains(&command));
        }
    }

    fn used(hosted: &HostedPanels) -> Vec<bool> {
        let tree = hosted.rundown.model.rundown().tree();
        tree.all()
            .into_iter()
            .map(|id| tree.node(id).used)
            .collect()
    }

    #[test]
    fn mark_all_marks_every_row_and_the_rows_in_groups() {
        let (mut shell, mut hosted) = setup();
        assert!(used(&hosted).iter().all(|u| !u));
        assert!(menu(&mut shell, &mut hosted, Command::MarkAllAsUsed));
        assert!(used(&hosted).iter().all(|&u| u));
        assert!(menu(&mut shell, &mut hosted, Command::MarkAllAsUnused));
        assert!(used(&hosted).iter().all(|u| !u));
        assert!(shell.queued.is_empty());
    }

    #[test]
    fn mark_marks_the_current_row_only() {
        let (mut shell, mut hosted) = setup();
        let current = hosted.rundown.model.rundown().current().unwrap();
        menu(&mut shell, &mut hosted, Command::MarkAsUsed);
        let tree = hosted.rundown.model.rundown().tree();
        for id in tree.all() {
            assert_eq!(tree.node(id).used, id == current);
        }
        menu(&mut shell, &mut hosted, Command::MarkAsUnused);
        assert!(used(&hosted).iter().all(|u| !u));
    }

    #[test]
    fn go_to_top_and_bottom_select_the_edge_rows() {
        let (mut shell, mut hosted) = setup();
        menu(&mut shell, &mut hosted, Command::GoToBottom);
        let top_level = hosted.rundown.model.rundown().tree().top_level().to_vec();
        assert_eq!(
            hosted.rundown.model.rundown().current(),
            top_level.last().copied()
        );
        menu(&mut shell, &mut hosted, Command::GoToTop);
        assert_eq!(
            hosted.rundown.model.rundown().current(),
            top_level.first().copied()
        );
    }

    #[test]
    fn lock_rundown_locks_the_focused_tab_and_the_check_follows_the_tab() {
        let (mut shell, mut hosted) = setup();
        menu(&mut shell, &mut hosted, Command::LockRundown);
        assert!(shell.is_checked(Command::LockRundown));
        assert!(hosted.rundown.model.rundown().is_locked());
        assert!(hosted.rundown.model.view().panes[0].tabs[0].locked);
        menu(&mut shell, &mut hosted, Command::LockRundown);
        assert!(!hosted.rundown.model.rundown().is_locked());

        // The tab's own dropdown locks it: the main menu's check follows.
        hosted
            .rundown
            .model
            .apply(RundownAction::Rundown(RundownCommand::Lock(true)));
        assert!(!shell.is_checked(Command::LockRundown));
        sync_checks(&mut shell, &hosted);
        assert!(shell.is_checked(Command::LockRundown));
        // One click unlocks, as the check says.
        menu(&mut shell, &mut hosted, Command::LockRundown);
        assert!(!hosted.rundown.model.rundown().is_locked());
    }

    #[test]
    fn other_commands_stay_queued() {
        let (mut shell, mut hosted) = setup();
        shell.run(Command::ViewHelp);
        assert!(!run(Command::ViewHelp, &mut shell, &mut hosted, None));
        assert_eq!(shell.queued, [Command::ViewHelp]);
    }

    #[test]
    fn refresh_library_asks_the_library_manager_for_a_refresh_now() {
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, Some(&services), false);
        let mut bus = services.core.events.subscribe();
        shell.run(Command::RefreshLibrary);
        assert!(run(
            Command::RefreshLibrary,
            &mut shell,
            &mut hosted,
            Some(&services)
        ));
        let fired = bus.drain();
        assert!(
            fired
                .iter()
                .any(|e| matches!(e, Event::RefreshLibrary(r) if r.delay == 0)),
            "{fired:?}"
        );
        assert!(shell.queued.is_empty());
    }

    struct Fake {
        log: Arc<Mutex<Vec<(String, bool)>>>,
        address: String,
        signals: Bus<DeviceEvent>,
    }

    impl CasparDevice for Fake {
        fn address(&self) -> String {
            self.address.clone()
        }
        fn port(&self) -> i32 {
            5250
        }
        fn is_connected(&self) -> bool {
            false
        }
        fn connect_device(&self) {}
        fn disconnect_device(&self) {}
        fn refresh_server_version(&self) {}
        fn refresh_channels(&self) {}
        fn refresh_media(&self) {}
        fn refresh_template(&self) {}
        fn refresh_data(&self) {}
        fn refresh_thumbnail(&self) {}
        fn write(&self, _: &str) {}
        fn retrieve_thumbnail(&self, _: &str) {}
        fn set_disable_commands(&self, disable: bool) {
            self.log
                .lock()
                .unwrap()
                .push((self.address.clone(), disable));
        }
        fn subscribe(&self) -> Subscription<DeviceEvent> {
            self.signals.subscribe()
        }
    }

    fn device(name: &str, address: &str) -> DeviceModel {
        DeviceModel::new(0, name, address, 5250, "", "", "", "", "No", 0, "", 0, 0)
    }

    #[test]
    fn disable_commands_reaches_every_server() {
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        let database = services.core.database.clone();
        database.insert_device(&device("A", "10.0.0.1")).unwrap();
        database.insert_device(&device("B", "10.0.0.2")).unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let factory_log = log.clone();
        let devices = DeviceManager::new(
            database as Arc<dyn Store>,
            move |address: &str, _port: i32| -> SharedDevice {
                Arc::new(Fake {
                    log: factory_log.clone(),
                    address: address.to_string(),
                    signals: Bus::new(),
                })
            },
        );
        devices.initialize();
        disable_commands(&devices, true);
        disable_commands(&devices, false);
        let mut got = log.lock().unwrap().clone();
        got.sort();
        assert_eq!(
            got,
            [
                ("10.0.0.1".to_string(), false),
                ("10.0.0.1".to_string(), true),
                ("10.0.0.2".to_string(), false),
                ("10.0.0.2".to_string(), true),
            ]
        );
    }

    #[test]
    fn disable_commands_without_a_database_only_flips_the_check() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::DisableCommands));
        assert!(shell.is_checked(Command::DisableCommands));
        assert!(shell.queued.is_empty());
    }
}
