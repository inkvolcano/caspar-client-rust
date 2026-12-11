//! Mixer and control items: what `Rundown{Anchor,BlendMode,...,FocusGateway}Widget`
//! do when an action is fired at them, without the widget.
//!
//! Each item is a plain struct holding the fields its command model carries,
//! with `execute(PlayoutType, &Context)` for the widget's `executeCommand`,
//! and `execute_play` / `execute_stop` / `execute_update` for what the widget
//! runs when its `ItemScheduler` timers go off. Nothing here does I/O: every
//! AMCP command, timer, OSC message, HTTP request, GPO pulse, program launch
//! and event the original performs comes back as an [`Effect`], in the order
//! the original performs it. AMCP goes out as [`Effect::Send`]; the rest of
//! what only control items do is [`Effect::Control`] with a [`ControlEffect`].
//!
//! What the port leaves to the caller, because it is UI:
//! the row's activity animation (`animation->start(1)` after every action
//! that does not return early) and the disconnected/GPI badges.
//!
//! The device loop every widget repeats - the item's own server, then every
//! server whose `Shadow` is not `"No"`, each only if connected - is
//! [`crate::Targets::each`]; [`fanout`] adds the variant where shadows are
//! sent something different.

pub mod base;
pub mod fanout;
pub mod scheduler;

pub mod mixer;

pub mod anchor;
pub mod blend_mode;
pub mod brightness;
pub mod chroma;
pub mod clip;
pub mod commit;
pub mod contrast;
pub mod crop;
pub mod fill;
pub mod grid;
pub mod keyer;
pub mod levels;
pub mod opacity;
pub mod perspective;
pub mod reset;
pub mod rotation;
pub mod saturation;
pub mod volume;

pub mod custom_command;
pub mod gateway;
pub mod gpi_output;
pub mod http;
pub mod osc_output;
pub mod playout_command;
pub mod separator;
pub mod shell_command;
pub mod stop_auto_loops;

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use crate::effect::Scheduler;
use crate::PlayoutType;

pub use crate::effect::Effect;
pub use crate::media::Context;
pub use base::ItemBase;

/// What a control item asks of the rest of the client, other than AMCP and
/// its timers.
#[derive(Debug, Clone, PartialEq)]
pub enum ControlEffect {
    /// `GpiManager::getGpiDevice()->trigger(port)`.
    GpoTrigger {
        /// GPO port to trigger.
        port: i32,
    },
    /// `OscSender::send(address, port, path, value, useBundle)`.
    Osc(osc_output::OscSend),
    /// `HttpRequest::sendGet(url, data)`.
    HttpGet {
        /// URL.
        url: String,
        /// The query items, in order.
        data: Vec<(String, String)>,
    },
    /// `HttpRequest::sendPost(url, data)`.
    HttpPost {
        /// URL.
        url: String,
        /// The query items, in order; sent as the form body.
        data: Vec<(String, String)>,
    },
    /// Start a program; see [`shell_command`].
    ShellRun(shell_command::ShellRun),
    /// `QProcess::kill` on the item's running program.
    ShellKill,
    /// `EventManager::fireStatusbarEvent`.
    Statusbar(String),
    /// `HttpResponseLog::logResponse(kind, request, code, text)`.
    LogResponse {
        /// Kind.
        kind: String,
        /// Request.
        request: String,
        /// Code.
        code: i32,
        /// Text.
        text: String,
    },
    /// `EventManager::fireExecutePlayoutCommandEvent`: the key press the
    /// rundown then handles as if the operator had pressed it.
    ExecutePlayoutCommand(playout_command::PlayoutKey),
    /// `EventManager::fireRundownGoTo(bottom)`.
    RundownGoTo {
        /// Whether to go to the bottom (otherwise the top).
        bottom: bool,
    },
    /// `EventManager::fireStopAllAutoLoopsEvent`.
    StopAllAutoLoops,
    /// `EventManager::fireChannelClearedEvent(deviceName, channel,
    /// videolayer)`, as a Clear Output item fires it after its clear: every
    /// Auto-Loop on that channel (or layer) of the item's server stops, and
    /// the Activity panel drops the channel's rows. The server is the
    /// item's own, which the caller knows.
    ChannelCleared {
        /// The cleared channel.
        channel: i32,
        /// The cleared layer; -1 for the whole channel.
        videolayer: i32,
    },
}

impl From<ControlEffect> for Effect {
    fn from(effect: ControlEffect) -> Self {
        Effect::Control(effect)
    }
}

/// `setUsed(true)` when "mark used items" is on.
pub(crate) fn mark_used(ctx: &Context, effects: &mut Vec<Effect>) {
    if ctx.mark_used_items {
        effects.push(Effect::MarkUsed);
    }
}

/// The `executeCommand` of the items that fire something other than AMCP
/// (GPI output, OSC output, HTTP GET/POST, shell command): Stop and the three
/// clears run `executeStop`; Play (unless "trigger on next") and Update
/// schedule `executePlay` after the delay when `ready`; Play Now, and Next
/// with "trigger on next", run `executePlay` at once.
pub(crate) fn trigger_execute(
    base: &ItemBase,
    trigger_on_next: bool,
    kind: PlayoutType,
    ready: impl FnOnce() -> bool,
    play: impl FnOnce() -> Vec<Effect>,
    stop: impl FnOnce() -> Vec<Effect>,
) -> Vec<Effect> {
    if base.disabled {
        return Vec::new();
    }
    match kind {
        PlayoutType::Stop
        | PlayoutType::Clear
        | PlayoutType::ClearVideoLayer
        | PlayoutType::ClearChannel => stop(),
        PlayoutType::Play | PlayoutType::Update
            if kind == PlayoutType::Update || !trigger_on_next =>
        {
            if base.delay < 0 || !ready() {
                Vec::new()
            } else {
                vec![schedule_ms(base.delay)]
            }
        }
        PlayoutType::PlayNow => play(),
        PlayoutType::Next if trigger_on_next => play(),
        _ => Vec::new(),
    }
}

/// The schedule the non-device items ask for: their delay, no duration, no
/// frame rate, in milliseconds as far as the widget says. `ItemScheduler`
/// ignores that and reads the `DelayType` setting, so in frames mode these
/// items fire at once (no frame rate to convert with). Kept.
pub(crate) fn schedule_ms(delay: i32) -> Effect {
    Effect::SchedulePlayAndStop {
        scheduler: Scheduler::Main,
        delay,
        duration: 0,
        delay_type: scheduler::DELAY_IN_MILLISECONDS.into(),
        fps: 0,
    }
}
