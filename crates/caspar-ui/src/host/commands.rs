//! The Edit, View, Library and Rundown menu commands and Other > Disable
//! Commands: Undo/Redo, `MainWindow::refreshLibrary`, `markItemAsUsed` and
//! friends, `copyItemProperties`/`pasteItemProperties`, `compactView(bool)`,
//! the Go to Top/Bottom lambdas, `lockRundown(bool)` and `disableCommandToggled`.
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
//! | Disable Commands | `setDisableCommands(checked)` on every server | [`set_disable_commands`](caspar_core::interfaces::CasparDevice::set_disable_commands) on every server |
//! | Edit > Undo / Redo | the active tab's stack in the `QUndoGroup` | `Rundown::undo`/`redo` |
//! | Copy / Paste Item Properties | `CopyItemPropertiesEvent` / `PasteItemPropertiesEvent` to the active tab | `RundownCommand::CopyItemProperties`/`PasteItemProperties` |
//! | Allow Remote Triggering | `AllowRemoteTriggeringEvent(checked)`; the active tab's switch and its OSC subscriptions | `RundownCommand::AllowRemoteTriggering(checked)`; `remote_triggers` subscribes from the rundown |
//! | View > Split Horizontal / Vertical (Ctrl+\\, Ctrl+Shift+\\) | `RundownWidget::splitHorizontal`/`splitVertical` (`toggleSplitView`) | `RundownCommand::SplitHorizontal`/`SplitVertical` |
//! | View > Compact View | `CompactViewEvent(checked)`; the rundown's dropdown sets the check back | the shell's check, which the rundown panel follows |
//! | Settings > Hotkeys Trigger Bank n | `AssignBankEvent(n)`; the active tab's `assignBank` | [`CoreRundownVm::assign_bank`](crate::rundown_vm::CoreRundownVm::assign_bank) ([`run_action`]) |
//! | Esc in the search field | `RundownWidget::hideSearch` | `RundownPanel::hide_search` ([`run_action`]) |
//! | Playout > Stop ... Play Now, and their hotkeys | `MainWindow::executeStop` and friends: `ExecutePlayoutCommandEvent(type)`; the active tab's `executeCommand(type, KeyPress, nullptr, true)` | [`HostedPanels::execute_playout`] with the window's preview redirect |
//!
//! The OSC and GPI triggers themselves are not here (`crate::remote`, `crate::gpi`).

use caspar_core::events::RefreshLibraryEvent;
use caspar_core::DeviceManager;
use caspar_panel_rundown::menus::RundownCommand;
use caspar_panel_rundown::{RundownAction, RundownViewModel};
use caspar_rundown::{ActionSource, PlayoutType};

use crate::hosted::{HostedPanels, Library};
use crate::menu::Command;
use crate::services::Services;
use crate::shell::Shell;
use crate::shortcuts::Action;
use eframe::egui;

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
pub const COMMANDS: [Command; 17] = [
    Command::Undo,
    Command::Redo,
    Command::CopyItemProperties,
    Command::PasteItemProperties,
    Command::CompactView,
    Command::AllowRemoteTriggering,
    Command::RefreshLibrary,
    Command::MarkAsUsed,
    Command::MarkAsUnused,
    Command::MarkAllAsUsed,
    Command::MarkAllAsUnused,
    Command::GoToTop,
    Command::GoToBottom,
    Command::LockRundown,
    Command::DisableCommands,
    Command::SplitHorizontal,
    Command::SplitVertical,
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
        // Edit > Undo / Redo: the active rundown's stack (the original's
        // QUndoGroup), after the Inspector edit in progress is recorded.
        Command::Undo => {
            crate::host::undo::undo(rundown);
        }
        Command::Redo => {
            crate::host::undo::redo(rundown);
        }
        // `CopyItemPropertiesEvent` / `PasteItemPropertiesEvent`: the active tab
        // answers them as its own dropdown's Copy/Paste Item Properties.
        Command::CopyItemProperties => {
            rundown.apply(RundownAction::Rundown(RundownCommand::CopyItemProperties))
        }
        Command::PasteItemProperties => {
            rundown.apply(RundownAction::Rundown(RundownCommand::PasteItemProperties))
        }
        // `compactView(bool)`: Shell::run has flipped the check, and the
        // rundown panel follows it when it draws (panels::rundown).
        Command::CompactView => {}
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
        // View > Split Horizontal / Split Vertical (Ctrl+\, Ctrl+Shift+\):
        // `RundownWidget::splitHorizontal` and `splitVertical`, the same
        // toggle as the rundown's own menu (the same orientation again
        // closes the split, the other one turns it).
        Command::SplitHorizontal => {
            rundown.apply(RundownAction::Rundown(RundownCommand::SplitHorizontal))
        }
        Command::SplitVertical => {
            rundown.apply(RundownAction::Rundown(RundownCommand::SplitVertical))
        }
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
        // `allowRemoteTriggering(bool)`: the active tab's switch; its OSC
        // control subscriptions follow it (app.rs `remote_triggers`).
        Command::AllowRemoteTriggering => {
            if focused_tab(rundown).is_some() {
                let on = shell.is_checked(Command::AllowRemoteTriggering);
                rundown.apply(RundownAction::Rundown(
                    RundownCommand::AllowRemoteTriggering(on),
                ));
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

/// The hotkey actions that are not menu commands and that the window does
/// not run itself (it runs Ctrl+], Ctrl+[ and Ctrl+F in
/// `CasparApp::apply_key_effects`): the hidden Trigger Bank actions
/// (`fireAssignBankEvent`) and the search field's Esc. Returns whether it
/// ran `action`.
pub fn run_action(action: Action, hosted: &mut HostedPanels, ctx: &egui::Context) -> bool {
    let rundown = &mut hosted.rundown;
    match action {
        Action::AssignBank(bank) => rundown.model.assign_bank(i32::from(bank)),
        Action::HideSearch => rundown.hide_search(ctx),
        Action::Command(_)
        | Action::NextRundownTab
        | Action::PreviousRundownTab
        | Action::ShowSearch => return false,
    }
    ctx.request_repaint();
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
pub fn sync_checks(shell: &mut Shell, hosted: &mut HostedPanels) {
    let view = hosted.rundown.model.view();
    let focused = view
        .panes
        .get(view.focused_pane)
        .and_then(|pane| pane.tabs.get(pane.current));
    let locked = focused.is_some_and(|tab| tab.locked);
    if shell.is_checked(Command::LockRundown) != locked {
        shell.set_checked(Command::LockRundown, locked);
    }
    // `allowRemoteTriggering(const AllowRemoteTriggeringEvent&)`: the check
    // shows the focused tab's switch, whichever menu changed it.
    let remote = focused.is_some_and(|tab| tab.allow_remote_triggering);
    if shell.is_checked(Command::AllowRemoteTriggering) != remote {
        shell.set_checked(Command::AllowRemoteTriggering, remote);
    }
    // `compactView(const CompactViewEvent&)`: the rundown's own Compact View
    // (its dropdown) sets View > Compact View's check without firing it
    // again. The check is the last CompactViewEvent's, not any one tab's:
    // the event flips only the active rundowns that have rows, so an empty
    // or inactive tab keeps its own look (item 387: reading the first tab
    // undid View > Compact View whenever that tab was empty).
    let compact = hosted.rundown.model.workspace().menu().compact_view_checked;
    if shell.is_checked(Command::CompactView) != compact
        && hosted.shell_compact == shell.is_checked(Command::CompactView)
    {
        shell.set_checked(Command::CompactView, compact);
        // `blockSignals`: the rundown already has this look, so the panel
        // must not hand the tick back to it as a new CompactViewEvent
        // (which flips every active rundown again).
        hosted.shell_compact = compact;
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

    use caspar_core::interfaces::{CasparDevice, DeviceEvent, SharedDevice, Store};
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
    fn view_split_entries_toggle_the_rundown_split() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::SplitHorizontal));
        let split = |hosted: &HostedPanels| hosted.rundown.model.workspace().split();
        use caspar_rundown_tabs::Orientation;
        assert_eq!(split(&hosted), Some(Orientation::Horizontal));
        // The other orientation turns it; the same one again closes it.
        assert!(menu(&mut shell, &mut hosted, Command::SplitVertical));
        assert_eq!(split(&hosted), Some(Orientation::Vertical));
        assert!(menu(&mut shell, &mut hosted, Command::SplitVertical));
        assert_eq!(split(&hosted), None);
    }

    // difference: ui/one-player-per-rundown-tab
    #[test]
    fn each_tab_plays_on_a_player_of_its_own() {
        let (mut shell, mut hosted) = setup();
        let one = hosted.rundown.model.active_tab().unwrap();
        let first = hosted.rundown.model.rundown().tree().top_level()[0];
        hosted
            .rundown
            .model
            .edit(|r| r.select(Some(first), &[first]));
        assert!(menu(&mut shell, &mut hosted, Command::Play));
        assert!(hosted.onair_of(one).is_some());

        // A second rundown in front: Play there leaves the first tab's
        // playing row alone and runs on a second player.
        hosted
            .rundown
            .model
            .handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        let two = hosted.rundown.model.active_tab().unwrap();
        assert_ne!(one, two);
        assert!(menu(&mut shell, &mut hosted, Command::Play));
        assert!(hosted.onair_of(two).is_some());
        let playing = |hosted: &HostedPanels, tab| {
            let rundown = hosted.rundown.model.rundown_of(tab).unwrap();
            rundown
                .current_playing()
                .values()
                .copied()
                .collect::<Vec<_>>()
        };
        assert_eq!(playing(&hosted, one), [first]);
        assert!(playing(&hosted, two).is_empty());

        // A closed tab's player goes with it.
        hosted.rundown.model.finish_close(two);
        hosted.play(None);
        assert!(hosted.onair_of(two).is_none());
        assert!(hosted.onair_of(one).is_some());
    }

    // difference: ui/gateway-into-another-tab-after-call
    #[test]
    fn a_command_gateway_plays_the_row_after_its_exit_in_another_tab() {
        fn gateway(exit: Option<&str>) -> String {
            format!(
                "<item><type>COMMANDGATEWAY</type><label>g</label><channel>1</channel>\
                 <videolayer>10</videolayer><delay>0</delay><duration>0</duration>\
                 <allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>\
                 <remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>\
                 <gatewayid>c1</gatewayid><isexit>{}</isexit><exitlabel>{}</exitlabel>\
                 <selectedexitlabel>Exit A</selectedexitlabel><conditionenabled>false</conditionenabled>\
                 <conditionoperator>0</conditionoperator><conditionhour>0</conditionhour>\
                 <conditionminute>0</conditionminute><conditionsecond>0</conditionsecond>\
                 <conditionexitlabel></conditionexitlabel></item>",
                exit.is_some(),
                exit.unwrap_or_default()
            )
        }
        let still = "<item><type>STILL</type><devicename>Studio A</devicename>\
             <label>Target</label><name>Target</name><channel>1</channel>\
             <videolayer>10</videolayer></item>";
        let doc = |rows: String| format!("<?xml version=\"1.0\"?><items>{rows}</items>");

        let shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        hosted.rundown.model = CoreRundownVm::in_memory();
        let vm = &mut hosted.rundown.model;
        let one = vm.active_tab().unwrap();
        vm.load_xml(one, &doc(gateway(None))).unwrap();
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        let two = vm.active_tab().unwrap();
        vm.load_xml(two, &doc(gateway(Some("Exit A")) + still))
            .unwrap();
        let entrance = vm.rundown_of(one).unwrap().tree().top_level()[0];
        let target = vm.rundown_of(two).unwrap().tree().top_level()[1];
        vm.take_effects();

        // Play on the entrance, as its tab's player runs it.
        vm.apply(RundownAction::SelectTab { pane: 0, index: 0 });
        assert_eq!(vm.active_tab(), Some(one));
        hosted.execute_playout(
            None,
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(entrance),
            false,
        );
        // In the same call the workspace took the gateway to the other tab,
        // whose own player played the row after the exit; the Play goes out
        // from its zero-length timer in the next pass.
        hosted.play(None);
        let there = hosted.rundown.model.rundown_of(two).unwrap();
        assert_eq!(there.current(), Some(target));
        assert_eq!(
            there
                .current_playing()
                .values()
                .copied()
                .collect::<Vec<_>>(),
            [target]
        );
        assert!(hosted.onair_of(two).is_some());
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

    // difference: ui/refresh-library-mark-go-top-bottom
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

    // difference: ui/edit-undo-redo-rundown-copy-paste
    #[test]
    fn undo_and_redo_walk_the_active_rundowns_stack() {
        let (mut shell, mut hosted) = setup();
        let before = hosted.rundown.model.rundown().tree().all().len();
        hosted.rundown.model.edit(|r| r.remove_selected_items());
        let after = hosted.rundown.model.rundown().tree().all().len();
        assert!(after < before);
        assert!(menu(&mut shell, &mut hosted, Command::Undo));
        assert_eq!(hosted.rundown.model.rundown().tree().all().len(), before);
        assert!(menu(&mut shell, &mut hosted, Command::Redo));
        assert_eq!(hosted.rundown.model.rundown().tree().all().len(), after);
        assert!(shell.queued.is_empty());
    }

    // difference: ui/edit-undo-redo-rundown-copy-paste
    #[test]
    fn copy_and_paste_item_properties_go_to_the_rundown() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::CopyItemProperties));
        assert!(menu(&mut shell, &mut hosted, Command::PasteItemProperties));
        assert!(shell.queued.is_empty(), "nothing left waiting");
    }

    // difference: ui/edit-undo-redo-rundown-copy-paste
    #[test]
    fn compact_view_follows_the_menu_and_the_rundowns_own_dropdown() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::CompactView));
        assert!(shell.is_checked(Command::CompactView));
        assert!(shell.queued.is_empty());
        // What panels::rundown does when it draws.
        hosted.shell_compact = true;
        hosted.rundown_vm_mut().set_compact_view(true);
        sync_checks(&mut shell, &mut hosted);
        assert!(shell.is_checked(Command::CompactView));

        // The rundown's dropdown turns it off: the main menu's check follows.
        hosted
            .rundown
            .model
            .apply(RundownAction::Rundown(RundownCommand::CompactView(false)));
        sync_checks(&mut shell, &mut hosted);
        assert!(!shell.is_checked(Command::CompactView));
        // ...without the panel handing the tick back as a new event, which
        // would flip the rundown again on the next draw (review of #436).
        assert_eq!(hosted.shell_compact, shell.is_checked(Command::CompactView));
        hosted.rundown_vm_mut().settle();
        assert!(!hosted.rundown.model.view().panes[0].tabs[0].compact_view);
    }

    /// View > Compact View stays ticked when an empty rundown comes in
    /// front: the event flips only rundowns with rows, and the tick is the
    /// event's, not the first tab's (item 387).
    #[test]
    fn compact_view_stays_ticked_over_an_empty_rundown() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::CompactView));
        // What panels::rundown does when it draws.
        hosted.shell_compact = true;
        hosted.rundown_vm_mut().set_compact_view(true);
        let vm = hosted.rundown_vm_mut();
        vm.handle_event(&caspar_core::events::NewRundownEvent::new().into());
        // First, as the startup New Rundown is in the window.
        let pane = caspar_rundown_tabs::PaneId::Primary;
        let last = vm.workspace().pane_tabs(pane).len() - 1;
        vm.workspace_mut().move_tab(pane, last, 0);
        vm.settle();
        assert!(hosted.rundown.model.rundown().tree().is_empty());
        sync_checks(&mut shell, &mut hosted);
        assert!(shell.is_checked(Command::CompactView));
    }

    #[test]
    fn allow_remote_triggering_sets_the_rundowns_switch_and_the_check_follows_it() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(
            &mut shell,
            &mut hosted,
            Command::AllowRemoteTriggering
        ));
        assert!(hosted.rundown.model.rundown().allow_remote_triggering());
        assert!(hosted.rundown.model.view().panes[0].tabs[0].allow_remote_triggering);
        assert!(shell.queued.is_empty());
        sync_checks(&mut shell, &mut hosted);
        assert!(shell.is_checked(Command::AllowRemoteTriggering));

        // The rundown's dropdown turns it off: the main menu's check follows.
        hosted.rundown.model.apply(RundownAction::Rundown(
            RundownCommand::AllowRemoteTriggering(false),
        ));
        assert!(!hosted.rundown.model.rundown().allow_remote_triggering());
        sync_checks(&mut shell, &mut hosted);
        assert!(!shell.is_checked(Command::AllowRemoteTriggering));
    }

    // difference: ui/refresh-library-mark-go-top-bottom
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

    // difference: ui/rundown-lock-rundown-shows-focused-rundown
    // difference: ui/refresh-library-mark-go-top-bottom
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
        sync_checks(&mut shell, &mut hosted);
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
        // A new database on Windows starts with the server "Localhost".
        for seeded in database.get_devices() {
            database.delete_device(seeded.id);
        }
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
