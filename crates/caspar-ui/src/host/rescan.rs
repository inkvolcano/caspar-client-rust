//! Rescan after a Library refresh (item 214): an option the C++ client does
//! not have, off by default so the window does what the C++ does.
//!
//! In the C++ client a Library refresh (Library > Refresh Library, Ctrl+R, or
//! `RefreshLibraryEvent` from Settings) re-reads the servers' lists and
//! nothing else. The scans that read those lists or the servers' folders run
//! at other times only:
//!
//! | Scan | C++ runs it | With the option on, also |
//! |---|---|---|
//! | Missing media (`RundownTreeWidget::checkMissingMedia`, behind `WarnMissingMedia`) | when a rundown opens, and when a watch folder's gone list changes | on every open rundown once the refreshed lists have settled |
//! | Sheets projects (`SheetsProjectRegistry::discover`) | Sheets panel Refresh Projects, Settings "Rescan", the Readiness check, the Inspector's template picker | at the refresh |
//! | Template lists (Inspector, Library) | on `TemplateChangedEvent`, which the refresh fires when the list changed | nothing more: the C++ already re-reads them |
//!
//! The setting is `RescanAfterLibraryRefresh` in the Configuration table
//! ("true" turns it on; missing or anything else is off). The C++ client
//! never reads the row, so a database shared with it is unaffected.
//!
//! "Settled" is one second after the last `MediaChangedEvent`,
//! `TemplateChangedEvent` or `DataChangedEvent`, or five seconds after the
//! refresh when no list changed (the refresh only fires those events for a
//! list that changed, and a file can still appear or go on disk). The auto
//! refresh timer refreshes inside `LibraryManager` without a
//! `RefreshLibraryEvent`, as in the C++, so it does not rescan.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use caspar_core::{Event, Subscription};

/// The Configuration row that turns the rescans on.
pub const SETTING: &str = "RescanAfterLibraryRefresh";

/// Quiet time after the last list change before the missing-media sweep.
pub const SETTLE_MS: i64 = 1_000;
/// How long after a refresh the sweep runs when no list changed.
pub const NO_CHANGE_MS: i64 = 5_000;

/// What to rescan now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rescan {
    /// `SheetsProjectRegistry::discover`.
    pub sheets_projects: bool,
    /// `checkMissingMedia` on every open rundown.
    pub missing_media: bool,
}

impl Rescan {
    /// Nothing to do.
    pub fn is_empty(&self) -> bool {
        !self.sheets_projects && !self.missing_media
    }
}

/// Watches the bus for Library refreshes and says when to rescan.
#[derive(Default)]
pub struct RescanAfterRefresh {
    bus: Option<Subscription<Event>>,
    /// When the refresh was asked for, while the sweep is still to come.
    refreshed_at: Option<i64>,
    /// The last list change since then.
    changed_at: Option<i64>,
    /// Sheets projects to rediscover on the next poll.
    sheets_due: bool,
}

impl RescanAfterRefresh {
    /// Nothing seen yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// One bus event. `enabled` is the setting as it reads now; a refresh
    /// with the setting off is ignored.
    pub fn feed(&mut self, event: &Event, enabled: bool, now_ms: i64) {
        match event {
            Event::RefreshLibrary(_) if enabled => {
                self.refreshed_at = Some(now_ms);
                self.changed_at = None;
                self.sheets_due = true;
            }
            Event::MediaChanged(_) | Event::TemplateChanged(_) | Event::DataChanged(_)
                if self.refreshed_at.is_some() =>
            {
                self.changed_at = Some(now_ms);
            }
            // Ignored: a refresh not asked for (or switched off), and events that
            // say nothing about the listings settling.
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
            | Event::DataChanged(_)
            | Event::MediaChanged(_)
            | Event::TemplateChanged(_)
            | Event::AllowRemoteTriggeringMenu(_)
            | Event::ImportPreset(_)
            | Event::ExportPreset(_)
            | Event::EmptyRundown(_)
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
            | Event::RebuildLayout => {}
        }
    }

    /// What is due at `now_ms`; each rescan is given once per refresh.
    pub fn poll(&mut self, now_ms: i64) -> Rescan {
        let mut due = Rescan {
            sheets_projects: std::mem::take(&mut self.sheets_due),
            missing_media: false,
        };
        if let Some(refreshed) = self.refreshed_at {
            let settled = match self.changed_at {
                Some(changed) => now_ms - changed >= SETTLE_MS,
                None => now_ms - refreshed >= NO_CHANGE_MS,
            };
            if settled {
                self.refreshed_at = None;
                self.changed_at = None;
                due.missing_media = true;
            }
        }
        due
    }

    /// One frame with the running client: reads the bus (subscribing the
    /// first time) and the setting, and returns what is due.
    pub fn pump(&mut self, services: &crate::services::Services, now_ms: i64) -> Rescan {
        let core = &services.core;
        let bus = self.bus.get_or_insert_with(|| {
            core.events.subscribe_where(|e| {
                matches!(
                    e,
                    Event::RefreshLibrary(_)
                        | Event::MediaChanged(_)
                        | Event::TemplateChanged(_)
                        | Event::DataChanged(_)
                )
            })
        });
        let events = bus.drain();
        if !events.is_empty() {
            let enabled = is_on(&core.database.get_configuration_by_name(SETTING).value);
            for event in &events {
                self.feed(event, enabled, now_ms);
            }
        }
        self.poll(now_ms)
    }
}

/// The setting's value read as the C++ reads its other switches
/// (`getValue() == "true"`).
pub fn is_on(value: &str) -> bool {
    value == "true"
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_core::events::{MediaChangedEvent, RefreshLibraryEvent, TemplateChangedEvent};

    fn refresh() -> Event {
        RefreshLibraryEvent::new(0).into()
    }

    // difference: ui/rescan-after-library-refresh-option
    #[test]
    fn off_by_default_nothing_is_rescanned() {
        assert!(!is_on(""), "no row: off, as the C++ (which has no rescan)");
        assert!(!is_on("false"));
        assert!(is_on("true"));
        let mut r = RescanAfterRefresh::new();
        r.feed(&refresh(), false, 0);
        r.feed(&MediaChangedEvent { device_id: 1 }.into(), false, 10);
        for t in [0, 2_000, 10_000] {
            assert!(r.poll(t).is_empty());
        }
    }

    // difference: ui/rescan-after-library-refresh-option
    #[test]
    fn sheets_at_the_refresh_missing_media_once_the_lists_settle() {
        let mut r = RescanAfterRefresh::new();
        r.feed(&refresh(), true, 0);
        assert_eq!(
            r.poll(0),
            Rescan {
                sheets_projects: true,
                missing_media: false
            }
        );
        r.feed(&MediaChangedEvent { device_id: 1 }.into(), true, 300);
        r.feed(&TemplateChangedEvent { device_id: 1 }.into(), true, 900);
        assert!(r.poll(1_800).is_empty(), "still settling");
        assert_eq!(
            r.poll(1_900),
            Rescan {
                sheets_projects: false,
                missing_media: true
            }
        );
        assert!(r.poll(10_000).is_empty(), "once per refresh");
    }

    #[test]
    fn with_no_list_changed_the_sweep_still_runs() {
        let mut r = RescanAfterRefresh::new();
        r.feed(&refresh(), true, 0);
        r.poll(0);
        assert!(r.poll(NO_CHANGE_MS - 1).is_empty());
        assert!(r.poll(NO_CHANGE_MS).missing_media);
    }

    #[test]
    fn the_sweep_asks_for_every_open_rundown_once() {
        let mut vm = crate::rundown_vm::CoreRundownVm::in_memory();
        let tabs = vm.tab_ids();
        assert!(!tabs.is_empty());
        vm.check_missing_media_everywhere();
        vm.check_missing_media_everywhere();
        assert_eq!(vm.take_missing_media_checks(), tabs);
        assert!(vm.take_missing_media_checks().is_empty());
    }

    #[test]
    fn list_changes_without_a_refresh_are_not_a_rescan() {
        let mut r = RescanAfterRefresh::new();
        // A server connecting refreshes its lists without RefreshLibraryEvent.
        r.feed(&MediaChangedEvent { device_id: 1 }.into(), true, 0);
        assert!(r.poll(60_000).is_empty());
    }
}
