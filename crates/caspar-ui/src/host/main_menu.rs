//! Which main menu entries are enabled, as `MainWindow` switches them.
//!
//! The original's `QAction::setEnabled` calls are its slots on the event bus
//! plus one `aboutToShow`:
//!
//! | Slot (event) | Entry |
//! |---|---|
//! | `newRundownMenu` (`NewRundownMenuEvent`) | File > New Rundown |
//! | `openRundownMenu` (`OpenRundownMenuEvent`) | File > Open Rundown... |
//! | `openRundownFromUrlMenu` (`OpenRundownFromUrlMenuEvent`) | File > Open Rundown from repository... |
//! | `exportPresetMenu` (`ExportPresetMenuEvent`) | File > Export Preset... |
//! | `saveAsPresetMenu` (`SaveAsPresetMenuEvent`) | File > Save as Preset... |
//! | `emptyRundown` (`EmptyRundownEvent`) | File > Save as Preset... off |
//! | `reloadRundownMenu` (`ReloadRundownMenuEvent`) | Rundown > Reload Rundown |
//! | `repositoryRundown` (`RepositoryRundownEvent`) | Save, Save As, Allow Remote Triggering off and Insert Repository Changes on for a repository rundown |
//! | `otherMenu` `aboutToShow` | Other > Sheet Cache Bypass greyed while the sheet cache is off ([`crate::host::sheets::HostedSheets::bypass_menu_enabled`]) |
//!
//! Who fires the events: the Library fires `ExportPresetMenuEvent` on the
//! bus (`caspar_panel_library::bridge`), the rundown tabs fire the rundown
//! ones (`caspar_rundown_tabs::Workspace`), the repository host fires the
//! reload ones ([`crate::host::repository`]). The window takes them off the
//! bus ([`crate::services::Services::window_events`]) and applies them with
//! [`changes_for`]; until the shell hosts the tabs workspace,
//! [`SelectionFollower`] stands in for the rundown's own
//! `SaveAsPresetMenuEvent`s.
//!
//! `SaveMenuEvent` and `SaveAsMenuEvent` are fired by the original too, but
//! `MainWindow` has no slot for them: they change nothing here either.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use caspar_core::events::Event;

use crate::host::repository::menu_state;
use crate::menu::Command;

/// The entries an event switches, with their new state, as `MainWindow`'s
/// slot for it does. Empty for an event the window has no such slot for.
pub fn changes_for(event: &Event) -> Vec<(Command, bool)> {
    match event {
        Event::NewRundownMenu(e) => vec![(Command::NewRundown, e.enabled)],
        Event::OpenRundownMenu(e) => vec![(Command::OpenRundown, e.enabled)],
        Event::OpenRundownFromUrlMenu(e) => {
            vec![(Command::OpenRundownFromRepository, e.enabled)]
        }
        Event::ExportPresetMenu(e) => vec![(Command::ExportPreset, e.enabled)],
        Event::SaveAsPresetMenu(e) => vec![(Command::SaveAsPreset, e.enabled)],
        Event::EmptyRundown(_) => vec![(Command::SaveAsPreset, false)],
        Event::ReloadRundownMenu(e) => vec![(Command::ReloadRundown, e.enabled)],
        Event::RepositoryRundown(e) => menu_state(e.repository_rundown).to_vec(),
        // Ignored: no menu entry follows these.
        Event::CurrentItemChanged(_)
        | Event::DurationChanged(_)
        | Event::RemoveItemFromAutoPlayQueue(_)
        | Event::ClearCurrentPlayingItem(_)
        | Event::ExecutePlayoutCommand(_)
        | Event::DeleteRundown(_)
        | Event::ReloadRundown(_)
        | Event::OpenRundown(_)
        | Event::OpenRundownFromUrl(_)
        | Event::AddTemplateData(_)
        | Event::SaveRundown(_)
        | Event::OscOutputChanged(_)
        | Event::CloseRundown(_)
        | Event::ActiveRundownChanged(_)
        | Event::RundownItemSelected(_)
        | Event::LibraryItemSelected(_)
        | Event::Statusbar(_)
        | Event::NewRundown(_)
        | Event::DataChanged(_)
        | Event::MediaChanged(_)
        | Event::TemplateChanged(_)
        | Event::AllowRemoteTriggeringMenu(_)
        | Event::ImportPreset(_)
        | Event::ExportPreset(_)
        | Event::PresetChanged(_)
        | Event::RefreshLibrary(_)
        | Event::AutoRefreshLibrary(_)
        | Event::Preview(_)
        | Event::ChannelChanged(_)
        | Event::VideolayerChanged(_)
        | Event::LabelChanged(_)
        | Event::TargetChanged(_)
        | Event::DeviceChanged(_)
        | Event::SaveAsPreset(_)
        | Event::AddPresetItem(_)
        | Event::AddRundownItem(_)
        | Event::CompactView(_)
        | Event::ExecuteRundownItem(_)
        | Event::AllowRemoteTriggering(_)
        | Event::LockRundown(_)
        | Event::AutoPlayRundownItem(_)
        | Event::AutoPlayChanged(_)
        | Event::AutoPlayNextRundownItem(_)
        | Event::ShowAddTemplateDataDialog(_)
        | Event::MarkItemAsUsed(_)
        | Event::MarkItemAsUnused(_)
        | Event::MarkAllItemsAsUsed(_)
        | Event::MarkAllItemsAsUnused(_)
        | Event::CloseApplication(_)
        | Event::CopyItemProperties(_)
        | Event::PasteItemProperties(_)
        | Event::LibraryFilterChanged(_)
        | Event::ToggleFullscreen(_)
        | Event::SaveMenu(_)
        | Event::SaveAsMenu(_)
        | Event::InsertRepositoryChanges(_)
        | Event::ShowAddHttpGetDataDialog(_)
        | Event::ShowAddHttpPostDataDialog(_)
        | Event::BankAssignmentChanged(_)
        | Event::AssignBank(_)
        | Event::PlaybackProgress(_)
        | Event::ChannelActivity(_)
        | Event::AutoLoopCountdown(_)
        | Event::ClearDelayedCommands
        | Event::RundownGoTo { .. }
        | Event::MuteAudio { .. }
        | Event::DisconnectStream
        | Event::PlayoutAction { .. }
        | Event::ChannelCleared { .. }
        | Event::StopAllAutoLoops
        | Event::RundownStructureChanged
        | Event::RundownItemFired { .. }
        | Event::RundownItemStopped { .. }
        | Event::PreviewModeChanged { .. }
        | Event::PreviewModifierHeld { .. }
        | Event::AutostepModeChanged { .. }
        | Event::BigBoldModeChanged { .. }
        | Event::GatewayExitsChanged { .. }
        | Event::UndoLimitChanged { .. }
        | Event::UnitSettingsChanged
        | Event::RebuildLayout => Vec::new(),
    }
}

/// Whether `event` is one [`changes_for`] reads, for the window's
/// subscription filter.
pub fn is_menu_event(event: &Event) -> bool {
    matches!(
        event,
        Event::NewRundownMenu(_)
            | Event::OpenRundownMenu(_)
            | Event::OpenRundownFromUrlMenu(_)
            | Event::ExportPresetMenu(_)
            | Event::SaveAsPresetMenu(_)
            | Event::EmptyRundown(_)
            | Event::ReloadRundownMenu(_)
            | Event::RepositoryRundown(_)
    )
}

/// What `RundownTreeWidget` fires for Save as Preset, worked out from the
/// one rundown the shell hosts today.
///
/// The original fires `SaveAsPresetMenuEvent(true)` when the current item or
/// the selection changes to something (`currentItemChanged`,
/// `itemSelectionChanged`, `setActive`), and `(false)` with an
/// `EmptyRundownEvent` when the last item goes or nothing is selected. Read
/// as a state that is: on while there is a current item and a selection.
/// This gives the same state at every point the original fires, and fires
/// only when it changes. The events go to the window's menu only, not on
/// the bus, so nothing else hears them twice. It goes when the shell hosts
/// `caspar_rundown_tabs::Workspace`, which fires the events itself.
#[derive(Debug, Default)]
pub struct SelectionFollower {
    shown: Option<bool>,
    /// The selection the last events were for.
    selection: u64,
}

impl SelectionFollower {
    /// The events to apply for the rundown as it is now: none when nothing
    /// changed since the last call.
    ///
    /// `selection` stands for the current item and the selected rows: the
    /// original fires again on every selection change, so a `(false)` that
    /// another rundown fired in between (a tab made inactive) does not
    /// outlast a click on a row of the rundown in front.
    pub fn follow(
        &mut self,
        has_current: bool,
        selected: usize,
        items: usize,
        selection: u64,
    ) -> Vec<Event> {
        use caspar_core::events::{EmptyRundownEvent, SaveAsPresetMenuEvent};
        let on = has_current && selected > 0;
        let moved = std::mem::replace(&mut self.selection, selection) != selection;
        if self.shown == Some(on) && !(on && moved) {
            return Vec::new();
        }
        let first = self.shown.is_none();
        self.shown = Some(on);
        if on {
            vec![SaveAsPresetMenuEvent::new(true).into()]
        } else if items == 0 && !first {
            vec![
                EmptyRundownEvent::new().into(),
                SaveAsPresetMenuEvent::new(false).into(),
            ]
        } else {
            vec![SaveAsPresetMenuEvent::new(false).into()]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_core::events::{
        EmptyRundownEvent, ExportPresetMenuEvent, NewRundownMenuEvent, OpenRundownFromUrlMenuEvent,
        OpenRundownMenuEvent, ReloadRundownMenuEvent, RepositoryRundownEvent,
        SaveAsPresetMenuEvent, SaveMenuEvent,
    };

    #[test]
    fn each_slot_switches_its_own_entry() {
        let cases: Vec<(Event, Command)> = vec![
            (NewRundownMenuEvent::new(false).into(), Command::NewRundown),
            (
                OpenRundownMenuEvent::new(false).into(),
                Command::OpenRundown,
            ),
            (
                OpenRundownFromUrlMenuEvent::new(false).into(),
                Command::OpenRundownFromRepository,
            ),
            (
                ExportPresetMenuEvent::new(false).into(),
                Command::ExportPreset,
            ),
            (
                SaveAsPresetMenuEvent::new(false).into(),
                Command::SaveAsPreset,
            ),
            (
                ReloadRundownMenuEvent::new(false).into(),
                Command::ReloadRundown,
            ),
        ];
        for (event, command) in cases {
            assert!(is_menu_event(&event));
            assert_eq!(changes_for(&event), vec![(command, false)]);
        }
        assert_eq!(
            changes_for(&SaveAsPresetMenuEvent::new(true).into()),
            vec![(Command::SaveAsPreset, true)]
        );
    }

    #[test]
    fn an_empty_rundown_turns_save_as_preset_off() {
        assert_eq!(
            changes_for(&EmptyRundownEvent::new().into()),
            vec![(Command::SaveAsPreset, false)]
        );
    }

    #[test]
    fn a_repository_rundown_switches_what_repository_rundown_does() {
        let changes = changes_for(&RepositoryRundownEvent::new(true).into());
        assert!(changes.contains(&(Command::Save, false)));
        assert!(changes.contains(&(Command::SaveAs, false)));
        assert!(changes.contains(&(Command::AllowRemoteTriggering, false)));
        assert!(changes.contains(&(Command::InsertRepositoryChanges, true)));
    }

    #[test]
    fn save_menu_events_have_no_slot_in_the_main_window() {
        let event: Event = SaveMenuEvent::new(false).into();
        assert!(!is_menu_event(&event));
        assert!(changes_for(&event).is_empty());
    }

    // difference: ui/save-preset-also-follows-rundown-front
    #[test]
    fn save_as_preset_follows_the_selection_and_fires_only_on_change() {
        let mut follower = SelectionFollower::default();
        // A new, empty rundown: off, without an EmptyRundownEvent (nothing
        // was removed).
        assert_eq!(
            follower.follow(false, 0, 0, 0),
            vec![SaveAsPresetMenuEvent::new(false).into()]
        );
        assert!(follower.follow(false, 0, 0, 0).is_empty());
        // An item added and selected.
        assert_eq!(
            follower.follow(true, 1, 1, 0),
            vec![SaveAsPresetMenuEvent::new(true).into()]
        );
        assert!(follower.follow(true, 2, 3, 0).is_empty());
        // Selection cleared, items left: off.
        assert_eq!(
            follower.follow(true, 0, 3, 0),
            vec![SaveAsPresetMenuEvent::new(false).into()]
        );
        follower.follow(true, 1, 3, 0);
        // Another row picked: on again, as each itemSelectionChanged fires.
        assert_eq!(
            follower.follow(true, 1, 3, 7).len(),
            1,
            "a new selection fires Save as Preset (true) again"
        );
        // The last item removed.
        assert_eq!(
            follower.follow(false, 0, 0, 0),
            vec![
                EmptyRundownEvent::new().into(),
                SaveAsPresetMenuEvent::new(false).into()
            ]
        );
    }
}
