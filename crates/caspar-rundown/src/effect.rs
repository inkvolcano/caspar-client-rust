//! What the rundown asks the rest of the client to do.
//!
//! The C++ rundown called devices, fired `EventManager` events and emitted Qt
//! signals from inside its logic. Here every one of those is a value pushed
//! onto a list the caller takes with [`crate::Rundown::take_effects`], in the
//! order the original made the calls.

use crate::playout::PlayoutType;
use crate::tree::ItemId;
pub use caspar_common::scroll_to::ScrollHint;

/// Something the rundown asks its owner to do, or tells it about: the
/// signals, events and widget calls of the original, as data.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `AbstractPlayoutCommand::executeCommand(type)` on the item's widget:
    /// the item itself is to act. What that means for a movie or an opacity
    /// item is decided by the layer that knows the command types.
    Execute {
        /// The item.
        item: ItemId,
        /// Playout action to run.
        playout: PlayoutType,
    },

    /// `executePlay()` on the item's widget, called directly: what a mixer
    /// row's `preview(const PreviewEvent&)` slot does. Unlike
    /// [`Effect::Execute`] it skips `executeCommand` entirely: no delay or
    /// duration timers, no channel lock, no preview redirect, no activity or
    /// log line. It is the call the item's play timer makes when it fires.
    ExecutePlay {
        /// The item.
        item: ItemId,
    },

    /// `RundownMovieWidget::requestEndOfClipAutoPlay`: the movie is to report
    /// again when it is within two frames of its end.
    RequestEndOfClip {
        /// The item.
        item: ItemId,
    },

    /// `CasparDevice::clearVideolayer` on the preview channel, when an item
    /// that had been previewed is taken to program.
    ClearVideolayer {
        /// Server (device) name.
        device: String,
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
    },

    /// `StatusbarEvent`.
    Statusbar {
        /// Text shown in the status bar.
        message: String,
        /// Milliseconds the message stays up.
        timeout_ms: i32,
        /// Whether it is shown as an error.
        error: bool,
    },

    /// `ChannelActivityEvent` for the status panel.
    ChannelActivity {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Label shown in the rundown.
        label: String,
        /// Rundown item type name.
        item_type: String,
        /// Whether it is active.
        active: bool,
    },

    /// `EventManager::playoutAction` for the log panel.
    PlayoutAction {
        /// The action, as the log panel shows it.
        action: String,
        /// Label shown in the rundown.
        label: String,
        /// Server (device) name.
        device: String,
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
    },

    /// `EventManager::fireChannelClearedEvent`; `videolayer` is -1 for the
    /// whole channel.
    ChannelCleared {
        /// Server (device) name.
        device: String,
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
    },

    /// `SheetDataResolver::noteTemplatePlayed`, for the Sheets strain meter.
    TemplatePlayed {
        /// The item.
        item: ItemId,
    },

    /// `fireRundownItemFiredEvent`.
    ItemFired {
        /// The item.
        item: ItemId,
        /// Channel it fired on.
        channel: i32,
    },

    /// `fireRundownItemStoppedEvent`.
    ItemStopped {
        /// The item that stopped.
        item: ItemId,
        /// Channel on the server.
        channel: i32,
        /// Whether the whole channel was cleared.
        whole_channel: bool,
    },

    /// `LiveRunSheet::noteExecuted`.
    Executed {
        /// The item that ran.
        item: ItemId,
        /// The action it ran.
        playout: PlayoutType,
        /// Channel on the server.
        channel: i32,
    },

    /// `CurrentItemChangedEvent`: the selection was moved by the rundown, not
    /// by the operator.
    CurrentItemChanged {
        /// The item that is current now.
        current: Option<ItemId>,
        /// The item that was current before.
        previous: Option<ItemId>,
    },

    /// `QTreeWidget::scrollToItem`: the tree scrolls the row into view as
    /// the hint says, even when it was current already.
    ScrollTo {
        /// The item.
        item: ItemId,
        /// How (`EnsureVisible`, or the top or bottom for the first and
        /// last rows).
        hint: ScrollHint,
    },

    /// `requestCrossTabGateway`: autoplay reached a gateway whose exit is not
    /// in this rundown.
    CrossTabGateway {
        /// Gateway id.
        gateway_id: String,
        /// Label of the exit.
        exit_label: String,
    },

    /// `requestCrossTabGatewayRelay`.
    CrossTabGatewayRelay {
        /// Gateway id.
        gateway_id: String,
        /// The action to relay.
        playout: PlayoutType,
        /// Label of the exit.
        exit_label: String,
    },

    /// `requestCrossTabFocusGateway`.
    CrossTabFocusGateway {
        /// Gateway id.
        gateway_id: String,
        /// Whether the gateway it starts from is an exit.
        from_is_exit: bool,
        /// Label of the exit.
        exit_label: String,
    },

    /// `fireGatewayExitsChangedEvent`.
    GatewayExitsChanged {
        /// Gateway whose exits changed.
        gateway_id: String,
    },

    /// `AllowRemoteTriggeringEvent`, read from pasted rundown data.
    AllowRemoteTriggering {
        /// Whether remote triggering is allowed.
        enabled: bool,
    },

    /// `RepositoryRundownEvent`.
    RepositoryRundown {
        /// Whether the rundown comes from the repository.
        repository: bool,
    },

    /// `fireRundownStructureChangedEvent`: rows were destroyed, so ids held
    /// elsewhere may no longer name anything.
    StructureChanged,

    /// Undo or Redo rebuilt every row (`restoreFromSnapshot`). Each pair is
    /// an old row and the new row now at the same place in the tree. Comes
    /// just before the restore's `StructureChanged`. In the C++ the new
    /// widgets read their commands, and `setAutoLoop` there restarts the
    /// countdown of a looping row, so on-air carries running loops across.
    Rebuilt {
        /// `(old, new)` for every rebuilt row that was a row before (keys
        /// carried through the undo step): the row the restore replaced,
        /// or, for a row the undo brings back, the row that was removed.
        /// A row with no known key pairs with nothing.
        rows: Vec<(ItemId, ItemId)>,
    },

    /// The tree's `itemsChanged` signal.
    ItemsChanged,

    /// `BankAssignmentChangedEvent`.
    BankAssignmentChanged {
        /// Trigger bank.
        bank: i32,
        /// Whether an item is now assigned to it.
        assigned: bool,
    },

    /// A row's `autoLoopChanged` signal, from the context menu's Enable
    /// Auto-Loop: its widget starts the loop's countdown (on) or stops it.
    AutoLoopChanged {
        /// The row.
        item: ItemId,
        /// The switch as it is now.
        auto_loop: bool,
    },

    /// A row's `autoLoopDelayChanged` signal: a running loop takes the new
    /// delay from its next restart.
    AutoLoopDelayChanged {
        /// The row.
        item: ItemId,
        /// The new delay.
        seconds: i32,
    },

    /// A row's `disabledChanged` signal (Ctrl+D, the Inspector's Disabled
    /// box): its widget's `setRundownDisabled` stops its Auto-Loop when
    /// disabled, and a group's cascades to its rows.
    DisabledChanged {
        /// The row.
        item: ItemId,
        /// The row's own flag as it is now.
        disabled: bool,
    },

    /// `DurationChangedEvent`, in milliseconds: a group played over OSC.
    DurationChanged {
        /// Duration, in milliseconds.
        duration: i32,
    },
}

impl Effect {
    pub(crate) fn status(message: impl Into<String>) -> Effect {
        // StatusbarEvent's defaults: three seconds, not an error.
        Effect::Statusbar {
            message: message.into(),
            timeout_ms: 3000,
            error: false,
        }
    }
}
