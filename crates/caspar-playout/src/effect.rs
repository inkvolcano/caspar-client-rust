//! What an item does when it is played, stopped and so on.

use crate::takes::Take;
use crate::target::Sent;

/// Which of an item's timers an effect is about. Most items have one
/// `ItemScheduler`; templates add one for the preview channel, and the Clear
/// Output item has one per kind of clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduler {
    /// The item's own timers.
    Main,
    /// The template's preview-channel timers.
    Preview,
    /// The Clear Output item's clear-channel timer.
    ClearChannel,
    /// The Clear Output item's clear-videolayer timer.
    ClearVideolayer,
}

/// One step, in the order the original performs it.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// A command to a device.
    Send(Sent),
    /// An item is played on a device: its content with its embedded
    /// transforms, for that device's [`Takes`](crate::Takes).
    Take {
        /// Server (device) name.
        device: String,
        /// What it sends.
        take: Take,
    },
    /// `ItemScheduler::cancel()`.
    Cancel(Scheduler),
    /// `ItemScheduler::schedulePlayAndStop(delay, duration, delayType, fps)`.
    /// When it fires, the owner calls the item's `execute_play` (or, for the
    /// preview scheduler, `execute_play_preview`; for the Clear Output
    /// schedulers, the clear), and after `duration` its `execute_stop`.
    /// `fps` is an `int` in the original's signature, so the channel's
    /// 29.97 arrives as 29: kept.
    SchedulePlayAndStop {
        /// Scheduler.
        scheduler: Scheduler,
        /// Delay before the item fires.
        delay: i32,
        /// Duration of the item.
        duration: i32,
        /// Unit of the delay (frames or milliseconds).
        delay_type: String,
        /// Frames per second.
        fps: i32,
    },
    /// `ItemScheduler::scheduleUpdate(delay, delayType, fps)`; fires
    /// `execute_update`.
    ScheduleUpdate {
        /// Delay before the item fires.
        delay: i32,
        /// Unit of the delay (frames or milliseconds).
        delay_type: String,
        /// Frames per second.
        fps: i32,
    },
    /// `AutoLoopController::setContext` + `setDelaySeconds` +
    /// `restartCountdown()`.
    AutoLoopRestart {
        /// Channel on the server.
        channel: i32,
        /// Video layer on the channel.
        videolayer: i32,
        /// Label shown in the rundown.
        label: String,
        /// Rundown item type name.
        item_type: &'static str,
        /// Delay in seconds.
        delay_seconds: i32,
    },
    /// `AutoLoopController::stop()`.
    AutoLoopStop,
    /// `EventManager::fireAutoPlayRundownItemEvent` for this item: the
    /// rundown moves on to the next item.
    FireAutoPlay,
    /// `setUsed(true)`: the item is dimmed because "mark used items" is on.
    MarkUsed,
    /// The still item's progress bar starts, for `duration_ms`.
    StartProgress {
        /// How long the bar runs, in milliseconds.
        duration_ms: i32,
    },
    /// The still item's progress bar stops.
    StopProgress,
    /// `EventManager::fireDurationChangedEvent`: the Duration (iNews)
    /// panel counts down from `duration` milliseconds, or stops at 0.
    DurationChanged {
        /// Duration, in milliseconds; 0 resets the counter.
        duration: i32,
    },

    // ---- control items (item 14) --------------------------------------
    /// Anything a mixer or control item does that is not an AMCP command or
    /// a timer: GPO pulses, OSC, HTTP, programs, rundown events.
    Control(crate::control::ControlEffect),
}

/// The commands among `effects`, a take's as the item sends them, as `(device, text)` pairs.
pub fn sent(effects: &[Effect]) -> Vec<(&str, &str)> {
    effects
        .iter()
        .flat_map(|e| match e {
            Effect::Send(s) => vec![(s.device.as_str(), s.command.as_str())],
            Effect::Take { device, take } => take
                .lines()
                .map(|line| (device.as_str(), line.as_str()))
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}
