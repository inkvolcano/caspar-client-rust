//! What an item does when it is played, stopped and so on.

use crate::target::Sent;

/// Which of an item's timers an effect is about. Most items have one
/// `ItemScheduler`; templates add one for the preview channel, and the Clear
/// Output item has one per kind of clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduler {
    Main,
    Preview,
    ClearChannel,
    ClearVideolayer,
}

/// One step, in the order the original performs it.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// A command to a device.
    Send(Sent),
    /// `ItemScheduler::cancel()`.
    Cancel(Scheduler),
    /// `ItemScheduler::schedulePlayAndStop(delay, duration, delayType, fps)`.
    /// When it fires, the owner calls the item's `execute_play` (or, for the
    /// preview scheduler, `execute_play_preview`; for the Clear Output
    /// schedulers, the clear), and after `duration` its `execute_stop`.
    /// `fps` is an `int` in the original's signature, so the channel's
    /// 29.97 arrives as 29: kept.
    SchedulePlayAndStop {
        scheduler: Scheduler,
        delay: i32,
        duration: i32,
        delay_type: String,
        fps: i32,
    },
    /// `ItemScheduler::scheduleUpdate(delay, delayType, fps)`; fires
    /// `execute_update`.
    ScheduleUpdate {
        delay: i32,
        delay_type: String,
        fps: i32,
    },
    /// `AutoLoopController::setContext` + `setDelaySeconds` +
    /// `restartCountdown()`.
    AutoLoopRestart {
        channel: i32,
        videolayer: i32,
        label: String,
        item_type: &'static str,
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
    StartProgress { duration_ms: i32 },
    /// The still item's progress bar stops.
    StopProgress,

    // ---- control items (item 14) --------------------------------------
    /// Anything a mixer or control item does that is not an AMCP command or
    /// a timer: GPO pulses, OSC, HTTP, programs, rundown events.
    Control(crate::control::ControlEffect),
}

/// The commands among `effects`, as `(device, text)` pairs.
pub fn sent(effects: &[Effect]) -> Vec<(&str, &str)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Send(s) => Some((s.device.as_str(), s.command.as_str())),
            _ => None,
        })
        .collect()
}
