//! What the rundown asks the rest of the client to do.
//!
//! The C++ rundown called devices, fired `EventManager` events and emitted Qt
//! signals from inside its logic. Here every one of those is a value pushed
//! onto a list the caller takes with [`crate::Rundown::take_effects`], in the
//! order the original made the calls.

use crate::playout::PlayoutType;
use crate::tree::ItemId;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `AbstractPlayoutCommand::executeCommand(type)` on the item's widget:
    /// the item itself is to act. What that means for a movie or an opacity
    /// item is decided by the layer that knows the command types.
    Execute { item: ItemId, playout: PlayoutType },

    /// `executePlay()` on the item's widget, called directly: what a mixer
    /// row's `preview(const PreviewEvent&)` slot does. Unlike
    /// [`Effect::Execute`] it skips `executeCommand` entirely: no delay or
    /// duration timers, no channel lock, no preview redirect, no activity or
    /// log line. It is the call the item's play timer makes when it fires.
    ExecutePlay { item: ItemId },

    /// `RundownMovieWidget::requestEndOfClipAutoPlay`: the movie is to report
    /// again when it is within two frames of its end.
    RequestEndOfClip { item: ItemId },

    /// `CasparDevice::clearVideolayer` on the preview channel, when an item
    /// that had been previewed is taken to program.
    ClearVideolayer {
        device: String,
        channel: i32,
        videolayer: i32,
    },

    /// `StatusbarEvent`.
    Statusbar {
        message: String,
        timeout_ms: i32,
        error: bool,
    },

    /// `ChannelActivityEvent` for the status panel.
    ChannelActivity {
        channel: i32,
        videolayer: i32,
        label: String,
        item_type: String,
        active: bool,
    },

    /// `EventManager::playoutAction` for the log panel.
    PlayoutAction {
        action: String,
        label: String,
        device: String,
        channel: i32,
        videolayer: i32,
    },

    /// `EventManager::fireChannelClearedEvent`; `videolayer` is -1 for the
    /// whole channel.
    ChannelCleared {
        device: String,
        channel: i32,
        videolayer: i32,
    },

    /// `SheetDataResolver::noteTemplatePlayed`, for the Sheets strain meter.
    TemplatePlayed { item: ItemId },

    /// `fireRundownItemFiredEvent`.
    ItemFired { item: ItemId, channel: i32 },

    /// `fireRundownItemStoppedEvent`.
    ItemStopped {
        item: ItemId,
        channel: i32,
        whole_channel: bool,
    },

    /// `LiveRunSheet::noteExecuted`.
    Executed {
        item: ItemId,
        playout: PlayoutType,
        channel: i32,
    },

    /// `CurrentItemChangedEvent`: the selection was moved by the rundown, not
    /// by the operator.
    CurrentItemChanged {
        current: Option<ItemId>,
        previous: Option<ItemId>,
    },

    /// `QTreeWidget::scrollToItem`.
    ScrollTo { item: ItemId },

    /// `requestCrossTabGateway`: autoplay reached a gateway whose exit is not
    /// in this rundown.
    CrossTabGateway {
        gateway_id: String,
        exit_label: String,
    },

    /// `requestCrossTabGatewayRelay`.
    CrossTabGatewayRelay {
        gateway_id: String,
        playout: PlayoutType,
        exit_label: String,
    },

    /// `requestCrossTabFocusGateway`.
    CrossTabFocusGateway {
        gateway_id: String,
        from_is_exit: bool,
        exit_label: String,
    },

    /// `fireGatewayExitsChangedEvent`.
    GatewayExitsChanged { gateway_id: String },

    /// `AllowRemoteTriggeringEvent`, read from pasted rundown data.
    AllowRemoteTriggering { enabled: bool },

    /// `RepositoryRundownEvent`.
    RepositoryRundown { repository: bool },

    /// `fireRundownStructureChangedEvent`: rows were destroyed, so ids held
    /// elsewhere may no longer name anything.
    StructureChanged,

    /// The tree's `itemsChanged` signal.
    ItemsChanged,

    /// `BankAssignmentChangedEvent`.
    BankAssignmentChanged { bank: i32, assigned: bool },

    /// A row's `autoLoopChanged` signal, from the context menu's Enable
    /// Auto-Loop: its widget starts the loop's countdown (on) or stops it.
    AutoLoopChanged { item: ItemId, auto_loop: bool },

    /// A row's `autoLoopDelayChanged` signal: a running loop takes the new
    /// delay from its next restart.
    AutoLoopDelayChanged { item: ItemId, seconds: i32 },

    /// `DurationChangedEvent`, in milliseconds: a group played over OSC.
    DurationChanged { duration: i32 },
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
