//! Between the panel's [`LibraryEvent`]s and caspar-core's bus.
//!
//! The shell subscribes once and then calls [`pump`] every frame:
//!
//! ```ignore
//! let mut bus = events.subscribe();
//! let mut device_events = devices.subscribe();
//! // each frame
//! bridge::pump(&mut panel, &events, &mut bus, &mut device_events);
//! ```
//!
//! [`to_core`], [`deliver`] and [`deliver_device`] are the pieces, for a
//! shell that routes events itself.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use caspar_core::events::{
    AddPresetItemEvent, AddRundownItemEvent, AddTemplateDataEvent, DataChangedEvent,
    ExportPresetMenuEvent, LibraryFilterChangedEvent, LibraryItemSelectedEvent, MediaChangedEvent,
    PresetChangedEvent, TemplateChangedEvent,
};
use caspar_core::interfaces::LibraryModelRef;
use caspar_core::{DeviceManagerEvent, Event, EventManager, Subscription};

use crate::db::DbViewModel;
use crate::events::LibraryEvent;
use crate::panel::LibraryPanel;
use crate::view_model::LibraryViewModel;

/// The core event the original fires for this one (`EventManager::fire*`).
/// The `*Changed` events carry the C++ default ids: 0, every server.
pub fn to_core(event: LibraryEvent) -> Event {
    match event {
        LibraryEvent::AddRundownItem(model) => AddRundownItemEvent::new(model).into(),
        LibraryEvent::AddTemplateData { value, stored_data } => {
            AddTemplateDataEvent::new(&value, stored_data).into()
        }
        LibraryEvent::AddPresetItem(preset) => AddPresetItemEvent::new(preset).into(),
        LibraryEvent::LibraryItemSelected(model) => {
            LibraryItemSelectedEvent::new(None, Some(LibraryModelRef::new(model))).into()
        }
        LibraryEvent::ExportPresetMenu(enabled) => ExportPresetMenuEvent::new(enabled).into(),
        LibraryEvent::LibraryFilterChanged(filter) => LibraryFilterChangedEvent::new(filter).into(),
        LibraryEvent::MediaChanged => MediaChangedEvent::default().into(),
        LibraryEvent::TemplateChanged => TemplateChangedEvent::default().into(),
        LibraryEvent::DataChanged => DataChangedEvent::default().into(),
        LibraryEvent::PresetChanged => PresetChangedEvent::default().into(),
    }
}

/// The panel's view of a core event, for the ones
/// [`LibraryPanel::handle`] listens to.
pub fn from_core(event: &Event) -> Option<LibraryEvent> {
    match event {
        Event::MediaChanged(_) => Some(LibraryEvent::MediaChanged),
        Event::TemplateChanged(_) => Some(LibraryEvent::TemplateChanged),
        Event::DataChanged(_) => Some(LibraryEvent::DataChanged),
        Event::PresetChanged(_) => Some(LibraryEvent::PresetChanged),
        // Ignored: not a Library event.
        Event::CurrentItemChanged(_)
        | Event::DurationChanged(_)
        | Event::RemoveItemFromAutoPlayQueue(_)
        | Event::ClearCurrentPlayingItem(_)
        | Event::ExecutePlayoutCommand(_)
        | Event::DeleteRundown(_)
        | Event::ReloadRundown(_)
        | Event::OpenRundown(_)
        | Event::OpenRundownMenu(_)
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
        | Event::NewRundownMenu(_)
        | Event::OpenRundownFromUrlMenu(_)
        | Event::AllowRemoteTriggeringMenu(_)
        | Event::ImportPreset(_)
        | Event::ExportPreset(_)
        | Event::EmptyRundown(_)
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
        | Event::ExportPresetMenu(_)
        | Event::SaveAsPresetMenu(_)
        | Event::ToggleFullscreen(_)
        | Event::SaveMenu(_)
        | Event::SaveAsMenu(_)
        | Event::RepositoryRundown(_)
        | Event::InsertRepositoryChanges(_)
        | Event::ReloadRundownMenu(_)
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
        | Event::RebuildLayout => None,
    }
}

/// Everything `LibraryWidget` connects to on `EventManager`: the four lists'
/// `*Changed` events and `repositoryRundown`. Returns whether the event was
/// one of them.
pub fn deliver<M: LibraryViewModel>(panel: &mut LibraryPanel<M>, event: &Event) -> bool {
    if let Event::RepositoryRundown(e) = event {
        panel.on_repository_rundown(e.repository_rundown);
        true
    } else if let Some(event) = from_core(event) {
        panel.handle(&event);
        true
    } else {
        false
    }
}

/// `DeviceFilterWidget`'s `DeviceManager` connections. Returns whether the
/// event was one of them (the server filter changed).
pub fn deliver_device<M: LibraryViewModel>(
    panel: &mut LibraryPanel<M>,
    event: &DeviceManagerEvent,
) -> bool {
    match event {
        DeviceManagerEvent::DeviceAdded(device) => {
            panel.on_device_added(&device.address());
            true
        }
        DeviceManagerEvent::DeviceRemoved => {
            panel.on_device_removed();
            true
        }
        // Ignored: channel locks do not change the Library.
        DeviceManagerEvent::ChannelLockChanged { .. }
        | DeviceManagerEvent::TimedLockTick { .. } => false,
    }
}

/// One frame's worth of traffic: what the panel fired goes on the bus, then
/// everything waiting for it comes back in, until both sides are quiet (the
/// panel's `*Changed` events come straight back to it, as in the original).
///
/// Returns whether anything reached the panel that it shows (a list rebuilt,
/// the server filter changed, the lock): the window then draws again at
/// once, so a refresh is on screen in the next frame rather than at the
/// window's idle poll.
pub fn pump(
    panel: &mut LibraryPanel<DbViewModel>,
    events: &EventManager,
    bus: &mut Subscription<Event>,
    devices: &mut Subscription<DeviceManagerEvent>,
) -> bool {
    let mut changed = panel.poll_media();
    for event in devices.drain() {
        changed |= deliver_device(panel, &event);
    }
    // The panel's handlers only re-read lists, so this settles in two or
    // three rounds. The cap turns a handler that starts re-firing into a
    // visible failure instead of a frozen frame.
    const MAX_ROUNDS: usize = 16;
    for round in 0.. {
        debug_assert!(round < MAX_ROUNDS, "Library bus traffic did not settle");
        if round >= MAX_ROUNDS {
            break;
        }
        let outgoing = panel.view_model_mut().take_events();
        for event in outgoing {
            events.fire(to_core(event));
        }
        let incoming = bus.drain();
        if incoming.is_empty() {
            break;
        }
        for event in &incoming {
            changed |= deliver(panel, event);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockViewModel;

    /// Channel lock traffic (a tick a second per timed lock) does not
    /// change the Library, so it does not ask the window for a frame.
    #[test]
    fn lock_ticks_are_not_library_changes() {
        let mut panel = LibraryPanel::new(MockViewModel::new());
        let tick = DeviceManagerEvent::TimedLockTick {
            device_name: "Studio".into(),
            channel: 1,
            remaining_secs: 9,
        };
        assert!(!deliver_device(&mut panel, &tick));
        let lock = DeviceManagerEvent::ChannelLockChanged {
            device_name: "Studio".into(),
            channel: 1,
            locked: true,
        };
        assert!(!deliver_device(&mut panel, &lock));
        assert!(deliver_device(
            &mut panel,
            &DeviceManagerEvent::DeviceRemoved
        ));
    }
}
