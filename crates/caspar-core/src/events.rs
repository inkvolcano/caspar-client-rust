//! Every type under `src/Core/Events`, and [`Event`]: one variant per signal
//! of the original's `EventManager`.
//!
//! An event with a C++ class keeps its name and fields, with a `new` that
//! takes what the original's constructor takes and defaults what it defaults.
//! A signal that carried bare arguments (`muteAudio(bool)`) is a variant with
//! those arguments.

use crate::interfaces::{CommandRef, LibraryModel, LibraryModelRef, PlayoutType};

/// A rundown item: the original's `QTreeWidgetItem*`. The rundown gives each
/// item an id; the bus only carries it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(pub u64);

/// A widget that sent an event: the original's `QWidget*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId(pub u64);

/// `QEvent::KeyPress`.
pub const QEVENT_KEY_PRESS: i32 = 6;
/// `QEvent::KeyRelease`.
pub const QEVENT_KEY_RELEASE: i32 = 7;
/// `Qt::NoModifier`.
pub const QT_NO_MODIFIER: u32 = 0;

/// Events that carry nothing.
macro_rules! unit_events {
    ($($(#[$meta:meta])* $name:ident),* $(,)?) => {
        $(
            #[doc = concat!("`Core/Events/", stringify!($name), "`.")]
            ///
            $(#[$meta])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
            pub struct $name;

            impl $name {
                /// Creates the event.
                pub fn new() -> Self {
                    Self
                }
            }
        )*
    };
}

/// Events that carry one value the original's constructor requires.
macro_rules! value_events {
    ($($(#[$meta:meta])* $name:ident { $field:ident: $ty:ty }),* $(,)?) => {
        $(
            #[doc = concat!("`Core/Events/", stringify!($name), "`.")]
            ///
            $(#[$meta])*
            #[derive(Debug, Clone, PartialEq, Eq)]
            pub struct $name {
                #[doc = concat!("The event's `", stringify!($field), "`.")]
                pub $field: $ty,
            }

            impl $name {
                /// Creates the event.
                pub fn new($field: impl Into<$ty>) -> Self {
                    Self { $field: $field.into() }
                }
            }
        )*
    };
}

/// Events that carry one value the original's constructor defaults.
macro_rules! defaulted_events {
    ($($(#[$meta:meta])* $name:ident { $field:ident: $ty:ty }),* $(,)?) => {
        $(
            #[doc = concat!("`Core/Events/", stringify!($name), "`.")]
            ///
            $(#[$meta])*
            #[derive(Debug, Clone, PartialEq, Eq, Default)]
            pub struct $name {
                #[doc = concat!("The event's `", stringify!($field), "`.")]
                pub $field: $ty,
            }

            impl $name {
                /// Creates the event.
                pub fn new($field: impl Into<$ty>) -> Self {
                    Self { $field: $field.into() }
                }
            }
        )*
    };
}

unit_events! {
    CloseApplicationEvent,
    ExportPresetEvent,
    ImportPresetEvent,
    OscOutputChangedEvent,
    PreviewEvent,
    SaveAsPresetEvent,
    ToggleFullscreenEvent,
    ShowAddHttpGetDataDialogEvent,
    ShowAddHttpPostDataDialogEvent,
    ShowAddTemplateDataDialogEvent,
    CloseRundownEvent,
    CopyItemPropertiesEvent,
    /// The active rundown has no items: the Inspector has nothing to show.
    EmptyRundownEvent,
    InsertRepositoryChangesEvent,
    MarkAllItemsAsUnusedEvent,
    MarkAllItemsAsUsedEvent,
    MarkItemAsUnusedEvent,
    MarkItemAsUsedEvent,
    NewRundownEvent,
}

value_events! {
    /// `Core/Events/Action`. Nothing in the original fires it.
    AddActionItemEvent { action: String },
    AddPresetItemEvent { preset: String },
    DurationChangedEvent { duration: i32 },
    ExportPresetMenuEvent { enabled: bool },
    SaveAsPresetMenuEvent { enabled: bool },
    AutoPlayChangedEvent { auto_play: bool },
    ChannelChangedEvent { channel: i32 },
    DeviceChangedEvent { device_name: String },
    LabelChangedEvent { label: String },
    TargetChangedEvent { target: String },
    VideolayerChangedEvent { videolayer: i32 },
    LibraryFilterChangedEvent { filter: String },
    ActiveRundownChangedEvent { path: String },
    /// The original spells it `AddRudnownItemEvent`.
    AddRundownItemEvent { model: LibraryModel },
    AllowRemoteTriggeringEvent { enabled: bool },
    AllowRemoteTriggeringMenuEvent { enabled: bool },
    AssignBankEvent { bank_id: i32 },
    CompactViewEvent { enabled: bool },
    DeleteRundownEvent { index: i32 },
    LockRundownEvent { locked: bool },
    NewRundownMenuEvent { enabled: bool },
    OpenRundownFromUrlMenuEvent { enabled: bool },
    OpenRundownMenuEvent { enabled: bool },
    ReloadRundownMenuEvent { enabled: bool },
    RepositoryRundownEvent { repository_rundown: bool },
    SaveAsMenuEvent { enabled: bool },
    SaveMenuEvent { enabled: bool },
    SaveRundownEvent { save_as: bool },
}

defaulted_events! {
    /// `device_id` defaults to 0: every server.
    DataChangedEvent { device_id: i32 },
    /// `device_id` defaults to 0: every server.
    MediaChangedEvent { device_id: i32 },
    /// `device_id` defaults to 0: every server.
    TemplateChangedEvent { device_id: i32 },
    PresetChangedEvent { preset_id: i32 },
    /// Refresh the library after `delay` milliseconds; 0 by default.
    RefreshLibraryEvent { delay: i32 },
    OpenRundownEvent { path: String },
    OpenRundownFromUrlEvent { path: String },
    ReloadRundownEvent { path: String },
    PasteItemPropertiesEvent { no_data: bool },
}

/// `Core/Events/ConnectionStateChangedEvent`. Nothing in the original fires
/// it; a server's connection state comes from the device itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionStateChangedEvent {
    /// Server (device) name.
    pub device_name: String,
    /// Whether the server is connected.
    pub connected: bool,
}

impl ConnectionStateChangedEvent {
    /// Creates a `ConnectionStateChangedEvent` from the given parts.
    pub fn new(device_name: &str, connected: bool) -> Self {
        Self {
            device_name: device_name.to_string(),
            connected,
        }
    }
}

/// `Core/Events/StatusbarEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusbarEvent {
    /// Text shown in the status bar.
    pub message: String,
    /// Milliseconds the message stays up.
    pub timeout: i32,
    /// Whether it is shown as an error.
    pub is_error: bool,
}

impl StatusbarEvent {
    /// A message shown for three seconds.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            timeout: 3000,
            is_error: false,
        }
    }

    /// Returns it with the timeout set.
    pub fn with_timeout(mut self, timeout: i32) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns it marked as an error, or not.
    pub fn error(mut self, is_error: bool) -> Self {
        self.is_error = is_error;
        self
    }
}

/// `Core/Events/AddTemplateDataEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddTemplateDataEvent {
    /// The template data.
    pub value: String,
    /// Whether the data is stored on the server.
    pub stored_data: bool,
}

impl AddTemplateDataEvent {
    /// Creates an `AddTemplateDataEvent` from the given parts.
    pub fn new(value: &str, stored_data: bool) -> Self {
        Self {
            value: value.to_string(),
            stored_data,
        }
    }
}

/// `Core/Events/AutoRefreshLibraryEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoRefreshLibraryEvent {
    /// Whether the Library refreshes by itself.
    pub auto_refresh: bool,
    /// Milliseconds.
    pub interval: i32,
}

impl AutoRefreshLibraryEvent {
    /// Creates an `AutoRefreshLibraryEvent` from the given parts.
    pub fn new(auto_refresh: bool, interval: i32) -> Self {
        Self {
            auto_refresh,
            interval,
        }
    }
}

/// `Core/Events/LibraryItemSelectedEvent`.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryItemSelectedEvent {
    /// The item's command: the settings it plays with.
    pub command: Option<CommandRef>,
    /// The Library entry selected, if any.
    pub model: Option<LibraryModelRef>,
}

impl LibraryItemSelectedEvent {
    /// Creates a `LibraryItemSelectedEvent` from the given parts.
    pub fn new(command: Option<CommandRef>, model: Option<LibraryModelRef>) -> Self {
        Self { command, model }
    }
}

/// `Core/Events/RundownItemSelectedEvent`.
#[derive(Debug, Clone, PartialEq)]
pub struct RundownItemSelectedEvent {
    /// The item's command: the settings it plays with.
    pub command: Option<CommandRef>,
    /// The Library entry selected, if any.
    pub model: Option<LibraryModelRef>,
    /// The widget the selection came from.
    pub source: Option<WidgetId>,
    /// That widget's parent.
    pub parent: Option<WidgetId>,
    /// Every selected item's command, when more than one is selected.
    pub all_commands: Vec<CommandRef>,
}

impl RundownItemSelectedEvent {
    /// With the original's defaults: no source, no parent, no other commands.
    pub fn new(command: Option<CommandRef>, model: Option<LibraryModelRef>) -> Self {
        Self {
            command,
            model,
            source: None,
            parent: None,
            all_commands: Vec::new(),
        }
    }

    /// Returns it with the source set.
    pub fn with_source(mut self, source: Option<WidgetId>, parent: Option<WidgetId>) -> Self {
        self.source = source;
        self.parent = parent;
        self
    }

    /// Returns it with the all commands set.
    pub fn with_all_commands(mut self, all_commands: Vec<CommandRef>) -> Self {
        self.all_commands = all_commands;
        self
    }
}

/// `Core/Events/AutoLoopCountdownEvent`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AutoLoopCountdownEvent {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Label shown in the rundown.
    pub label: String,
    /// Rundown item type name.
    pub item_type: String,
    /// Seconds left.
    pub remaining_seconds: i32,
    /// Total seconds.
    pub total_seconds: i32,
    /// Whether it is active.
    pub active: bool,
}

impl AutoLoopCountdownEvent {
    /// Creates an `AutoLoopCountdownEvent` from the given parts.
    pub fn new(
        channel: i32,
        videolayer: i32,
        label: &str,
        item_type: &str,
        remaining_seconds: i32,
        total_seconds: i32,
        active: bool,
    ) -> Self {
        Self {
            channel,
            videolayer,
            label: label.to_string(),
            item_type: item_type.to_string(),
            remaining_seconds,
            total_seconds,
            active,
        }
    }
}

/// `Core/Events/AutoPlayNextRundownItemEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoPlayNextRundownItemEvent {
    /// The widget (rundown) the request came from.
    pub source: Option<WidgetId>,
}

impl AutoPlayNextRundownItemEvent {
    /// Creates an `AutoPlayNextRundownItemEvent` from the given parts.
    pub fn new(source: Option<WidgetId>) -> Self {
        Self { source }
    }
}

/// `Core/Events/AutoPlayRundownItemEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoPlayRundownItemEvent {
    /// The widget (rundown) the request came from.
    pub source: Option<WidgetId>,
}

impl AutoPlayRundownItemEvent {
    /// Creates an `AutoPlayRundownItemEvent` from the given parts.
    pub fn new(source: Option<WidgetId>) -> Self {
        Self { source }
    }
}

/// `Core/Events/BankAssignmentChangedEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankAssignmentChangedEvent {
    /// Trigger bank.
    pub bank_id: i32,
    /// Whether an item is now assigned to it.
    pub assigned: bool,
}

impl BankAssignmentChangedEvent {
    /// Creates a `BankAssignmentChangedEvent` from the given parts.
    pub fn new(bank_id: i32, assigned: bool) -> Self {
        Self { bank_id, assigned }
    }
}

/// `Core/Events/ChannelActivityEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelActivityEvent {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Label shown in the rundown.
    pub label: String,
    /// Rundown item type name.
    pub item_type: String,
    /// Whether it is active.
    pub active: bool,
}

impl ChannelActivityEvent {
    /// Creates a `ChannelActivityEvent` from the given parts.
    pub fn new(channel: i32, videolayer: i32, label: &str, item_type: &str, active: bool) -> Self {
        Self {
            channel,
            videolayer,
            label: label.to_string(),
            item_type: item_type.to_string(),
            active,
        }
    }
}

/// `Core/Events/ClearCurrentPlayingItemEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearCurrentPlayingItemEvent {
    /// The item that stopped playing.
    pub item: Option<ItemId>,
}

impl ClearCurrentPlayingItemEvent {
    /// Creates a `ClearCurrentPlayingItemEvent` from the given parts.
    pub fn new(item: Option<ItemId>) -> Self {
        Self { item }
    }
}

/// `Core/Events/CurrentItemChangedEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentItemChangedEvent {
    /// The item that is current now.
    pub current: Option<ItemId>,
    /// The item that was current before.
    pub previous: Option<ItemId>,
}

impl CurrentItemChangedEvent {
    /// Creates a `CurrentItemChangedEvent` from the given parts.
    pub fn new(current: Option<ItemId>, previous: Option<ItemId>) -> Self {
        Self { current, previous }
    }
}

/// A playout action asked for by a key or by name.
///
/// `event_type`, `key` and `modifiers` are Qt's numbers (`QEvent::Type`,
/// `Qt::Key`, `Qt::KeyboardModifiers`), because the key bindings a venue has
/// stored are Qt's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutePlayoutCommandEvent {
    /// `QEvent::Type` of the key event.
    pub event_type: i32,
    /// `Qt::Key`.
    pub key: i32,
    /// `Qt::KeyboardModifiers`.
    pub modifiers: u32,
    /// Playout action.
    pub playout_type: PlayoutType,
    /// Whether `playout_type` is set.
    pub has_playout_type: bool,
}

impl ExecutePlayoutCommandEvent {
    /// From a key event. The playout type is `Stop` and is not to be read:
    /// `has_playout_type` is false.
    pub fn from_key(event_type: i32, key: i32, modifiers: u32) -> Self {
        Self {
            event_type,
            key,
            modifiers,
            playout_type: PlayoutType::Stop,
            has_playout_type: false,
        }
    }

    /// From a named action, as a key press of no key.
    pub fn from_playout_type(playout_type: PlayoutType) -> Self {
        Self {
            event_type: QEVENT_KEY_PRESS,
            key: 0,
            modifiers: QT_NO_MODIFIER,
            playout_type,
            has_playout_type: true,
        }
    }
}

/// `Core/Events/ExecuteRundownItemEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecuteRundownItemEvent {
    /// Playout action.
    pub playout_type: PlayoutType,
    /// The item to run.
    pub item: Option<ItemId>,
    /// The OSC address that asked, when one did; empty otherwise.
    pub address: String,
}

impl ExecuteRundownItemEvent {
    /// Creates an `ExecuteRundownItemEvent` from the given parts.
    pub fn new(playout_type: PlayoutType, item: Option<ItemId>) -> Self {
        Self {
            playout_type,
            item,
            address: String::new(),
        }
    }

    /// Returns it with the address set.
    pub fn with_address(mut self, address: &str) -> Self {
        self.address = address.to_string();
        self
    }
}

/// `Core/Events/PlaybackProgressEvent`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaybackProgressEvent {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Label shown in the rundown.
    pub label: String,
    /// Rundown item type name.
    pub item_type: String,
    /// Elapsed time from the server\'s OSC `file/time`, in seconds.
    pub time: f64,
    /// Total time from the server\'s OSC `file/time`, in seconds.
    pub total_time: f64,
    /// Clip position from the server\'s OSC `file/clip`, in seconds.
    pub clip: f64,
    /// Clip length from the server\'s OSC `file/clip`, in seconds.
    pub total_clip: f64,
    /// Frames per second.
    pub fps: f64,
    /// Whether it is paused.
    pub paused: bool,
    /// Whether playback loops.
    pub looping: bool,
}

impl PlaybackProgressEvent {
    /// Creates a `PlaybackProgressEvent` with the original's defaults.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        channel: i32,
        videolayer: i32,
        label: &str,
        item_type: &str,
        time: f64,
        total_time: f64,
        clip: f64,
        total_clip: f64,
        fps: f64,
        paused: bool,
        looping: bool,
    ) -> Self {
        Self {
            channel,
            videolayer,
            label: label.to_string(),
            item_type: item_type.to_string(),
            time,
            total_time,
            clip,
            total_clip,
            fps,
            paused,
            looping,
        }
    }
}

/// `Core/Events/RemoveItemFromAutoPlayQueueEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoveItemFromAutoPlayQueueEvent {
    /// The item to take out of the queue.
    pub item: Option<ItemId>,
}

impl RemoveItemFromAutoPlayQueueEvent {
    /// Creates a `RemoveItemFromAutoPlayQueueEvent` from the given parts.
    pub fn new(item: Option<ItemId>) -> Self {
        Self { item }
    }
}

/// Builds [`Event`], a `From` for every variant that wraps an event type, and
/// [`Event::name`].
macro_rules! event_enum {
    (
        wrapped { $($(#[$wmeta:meta])* $wvariant:ident($wty:ty) => $wname:literal,)* }
        bare { $($(#[$bmeta:meta])* $bvariant:ident $({ $($bfield:ident: $bty:ty),* $(,)? })? => $bname:literal,)* }
    ) => {
        /// One variant per signal of the original's `EventManager`.
        #[derive(Debug, Clone, PartialEq)]
        pub enum Event {
            $(
                #[doc = concat!("The `", $wname, "` signal, carrying a [`", stringify!($wty), "`].")]
                ///
                $(#[$wmeta])*
                $wvariant($wty),
            )*
            $(
                #[doc = concat!("The `", $bname, "` signal.")]
                ///
                $(#[$bmeta])*
                $bvariant $({ $(
                    #[doc = concat!("The signal's `", stringify!($bfield), "` argument.")]
                    $bfield: $bty
                ),* })?,
            )*
        }

        $(
            impl From<$wty> for Event {
                fn from(event: $wty) -> Self {
                    Event::$wvariant(event)
                }
            }
        )*

        impl Event {
            /// The name of the original's signal, for logs and filters.
            pub fn name(&self) -> &'static str {
                match self {
                    $(Event::$wvariant(_) => $wname,)*
                    $(Event::$bvariant { .. } => $bname,)*
                }
            }

            /// The name of every signal the original declares.
            pub const NAMES: &'static [&'static str] = &[$($wname,)* $($bname,)*];
        }
    };
}

event_enum! {
    wrapped {
        CurrentItemChanged(CurrentItemChangedEvent) => "currentItemChanged",
        DurationChanged(DurationChangedEvent) => "durationChanged",
        RemoveItemFromAutoPlayQueue(RemoveItemFromAutoPlayQueueEvent) => "removeItemFromAutoPlayQueue",
        ClearCurrentPlayingItem(ClearCurrentPlayingItemEvent) => "clearCurrentPlayingItem",
        ExecutePlayoutCommand(ExecutePlayoutCommandEvent) => "executePlayoutCommand",
        DeleteRundown(DeleteRundownEvent) => "deleteRundown",
        ReloadRundown(ReloadRundownEvent) => "reloadRundown",
        OpenRundown(OpenRundownEvent) => "openRundown",
        OpenRundownMenu(OpenRundownMenuEvent) => "openRundownMenu",
        OpenRundownFromUrl(OpenRundownFromUrlEvent) => "openRundownFromUrl",
        AddTemplateData(AddTemplateDataEvent) => "addTemplateData",
        SaveRundown(SaveRundownEvent) => "saveRundown",
        OscOutputChanged(OscOutputChangedEvent) => "oscOutputChanged",
        CloseRundown(CloseRundownEvent) => "closeRundown",
        ActiveRundownChanged(ActiveRundownChangedEvent) => "activeRundownChanged",
        RundownItemSelected(RundownItemSelectedEvent) => "rundownItemSelected",
        LibraryItemSelected(LibraryItemSelectedEvent) => "libraryItemSelected",
        Statusbar(StatusbarEvent) => "statusbar",
        NewRundown(NewRundownEvent) => "newRundown",
        NewRundownMenu(NewRundownMenuEvent) => "newRundownMenu",
        OpenRundownFromUrlMenu(OpenRundownFromUrlMenuEvent) => "openRundownFromUrlMenu",
        DataChanged(DataChangedEvent) => "dataChanged",
        MediaChanged(MediaChangedEvent) => "mediaChanged",
        TemplateChanged(TemplateChangedEvent) => "templateChanged",
        AllowRemoteTriggeringMenu(AllowRemoteTriggeringMenuEvent) => "allowRemoteTriggeringMenu",
        ImportPreset(ImportPresetEvent) => "importPreset",
        ExportPreset(ExportPresetEvent) => "exportPreset",
        EmptyRundown(EmptyRundownEvent) => "emptyRundown",
        PresetChanged(PresetChangedEvent) => "presetChanged",
        RefreshLibrary(RefreshLibraryEvent) => "refreshLibrary",
        AutoRefreshLibrary(AutoRefreshLibraryEvent) => "autoRefreshLibrary",
        Preview(PreviewEvent) => "preview",
        ChannelChanged(ChannelChangedEvent) => "channelChanged",
        VideolayerChanged(VideolayerChangedEvent) => "videolayerChanged",
        LabelChanged(LabelChangedEvent) => "labelChanged",
        TargetChanged(TargetChangedEvent) => "targetChanged",
        DeviceChanged(DeviceChangedEvent) => "deviceChanged",
        SaveAsPreset(SaveAsPresetEvent) => "saveAsPreset",
        AddPresetItem(AddPresetItemEvent) => "addPresetItem",
        /// The original's `addRudnownItem`.
        AddRundownItem(AddRundownItemEvent) => "addRudnownItem",
        CompactView(CompactViewEvent) => "compactView",
        ExecuteRundownItem(ExecuteRundownItemEvent) => "executeRundownItem",
        AllowRemoteTriggering(AllowRemoteTriggeringEvent) => "allowRemoteTriggering",
        LockRundown(LockRundownEvent) => "lockRundown",
        AutoPlayRundownItem(AutoPlayRundownItemEvent) => "autoPlayRundownItem",
        AutoPlayChanged(AutoPlayChangedEvent) => "autoPlayChanged",
        AutoPlayNextRundownItem(AutoPlayNextRundownItemEvent) => "autoPlayNextRundownItem",
        ShowAddTemplateDataDialog(ShowAddTemplateDataDialogEvent) => "showAddTemplateDataDialog",
        MarkItemAsUsed(MarkItemAsUsedEvent) => "markItemAsUsed",
        MarkItemAsUnused(MarkItemAsUnusedEvent) => "markItemAsUnused",
        MarkAllItemsAsUsed(MarkAllItemsAsUsedEvent) => "markAllItemsAsUsed",
        MarkAllItemsAsUnused(MarkAllItemsAsUnusedEvent) => "markAllItemsAsUnused",
        CloseApplication(CloseApplicationEvent) => "closeApplication",
        CopyItemProperties(CopyItemPropertiesEvent) => "copyItemProperties",
        PasteItemProperties(PasteItemPropertiesEvent) => "pasteItemProperties",
        LibraryFilterChanged(LibraryFilterChangedEvent) => "libraryFilterChanged",
        ExportPresetMenu(ExportPresetMenuEvent) => "exportPresetMenu",
        SaveAsPresetMenu(SaveAsPresetMenuEvent) => "saveAsPresetMenu",
        ToggleFullscreen(ToggleFullscreenEvent) => "toggleFullscreen",
        SaveMenu(SaveMenuEvent) => "saveMenu",
        SaveAsMenu(SaveAsMenuEvent) => "saveAsMenu",
        RepositoryRundown(RepositoryRundownEvent) => "repositoryRundown",
        InsertRepositoryChanges(InsertRepositoryChangesEvent) => "insertRepositoryChanges",
        ReloadRundownMenu(ReloadRundownMenuEvent) => "reloadRundownMenu",
        ShowAddHttpGetDataDialog(ShowAddHttpGetDataDialogEvent) => "showAddHttpGetDataDialog",
        ShowAddHttpPostDataDialog(ShowAddHttpPostDataDialogEvent) => "showAddHttpPostDataDialog",
        BankAssignmentChanged(BankAssignmentChangedEvent) => "bankAssignmentChanged",
        AssignBank(AssignBankEvent) => "assignBank",
        PlaybackProgress(PlaybackProgressEvent) => "playbackProgress",
        ChannelActivity(ChannelActivityEvent) => "channelActivity",
        AutoLoopCountdown(AutoLoopCountdownEvent) => "autoLoopCountdown",
    }
    bare {
        ClearDelayedCommands => "clearDelayedCommands",
        /// Go to the top (false) or bottom (true) of the active rundown.
        RundownGoTo { bottom: bool } => "rundownGoTo",
        MuteAudio { mute: bool } => "muteAudio",
        DisconnectStream => "disconnectStream",
        /// Something was played out, for the activity log. Fired by the
        /// Shotbox and Sheets panels.
        PlayoutAction {
            action: String,
            label: String,
            device: String,
            channel: i32,
            videolayer: i32,
        } => "playoutAction",
        /// A Clear Output item wiped a channel (`videolayer` is -1) or one
        /// videolayer.
        ChannelCleared {
            device_name: String,
            channel: i32,
            videolayer: i32,
        } => "channelCleared",
        /// The Stop All Auto-Loops panic item: every running auto-loop
        /// countdown must stop.
        StopAllAutoLoops => "stopAllAutoLoops",
        /// Rundown items were destroyed and/or rebuilt (delete, clear, undo
        /// restore). Anything holding item ids must drop them and re-read the
        /// tree.
        RundownStructureChanged => "rundownStructureChanged",
        /// An item was fired: the rundown's "last fired" marker for that
        /// channel.
        RundownItemFired { item: Option<ItemId>, channel: i32 } => "rundownItemFired",
        /// An item was stopped or cleared, so it is no longer what is up on
        /// that channel. `whole_channel`: the channel itself was cleared, so
        /// nothing is.
        RundownItemStopped {
            item: Option<ItemId>,
            channel: i32,
            whole_channel: bool,
        } => "rundownItemStopped",
        PreviewModeChanged { active: bool } => "previewModeChanged",
        PreviewModifierHeld { held: bool } => "previewModifierHeld",
        AutostepModeChanged { active: bool } => "autostepModeChanged",
        BigBoldModeChanged { active: bool } => "bigBoldModeChanged",
        GatewayExitsChanged { gateway_id: String } => "gatewayExitsChanged",
        UndoLimitChanged { limit: i32 } => "undoLimitChanged",
        UnitSettingsChanged => "unitSettingsChanged",
        RebuildLayout => "rebuildLayout",
    }
}
