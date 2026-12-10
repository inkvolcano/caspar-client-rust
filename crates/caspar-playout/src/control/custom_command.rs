//! `RundownCustomCommandWidget.cpp`: free AMCP text the operator typed, one
//! per action.

use super::{mark_used, Context, Effect, ItemBase};
use crate::effect::Scheduler;
use crate::PlayoutType;

/// The fields `CustomCommand` gives the widget. An empty command sends
/// nothing for that action.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CustomCommandItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Stop command.
    pub stop_command: String,
    /// Play command.
    pub play_command: String,
    /// Load command.
    pub load_command: String,
    /// Pause command.
    pub pause_command: String,
    /// Next command.
    pub next_command: String,
    /// Update command.
    pub update_command: String,
    /// Invoke command.
    pub invoke_command: String,
    /// Preview command.
    pub preview_command: String,
    /// Clear command.
    pub clear_command: String,
    /// Clear videolayer command.
    pub clear_videolayer_command: String,
    /// Clear channel command.
    pub clear_channel_command: String,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
}

/// `device->sendCommand(text)` on every target, when there is any text.
fn send(ctx: &Context, text: &str) -> Vec<Effect> {
    if text.is_empty() {
        Vec::new()
    } else {
        ctx.send_each(vec![caspar_amcp::commands::send_command(text)])
    }
}

/// `itemScheduler.cancel()` and then the command.
fn cancel_and_send(ctx: &Context, text: &str) -> Vec<Effect> {
    let mut effects = vec![Effect::Cancel(Scheduler::Main)];
    effects.extend(send(ctx, text));
    effects
}

impl CustomCommandItem {
    /// `executeCommand`.
    pub fn execute(&self, kind: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let b = &self.base;
        if b.disabled {
            return Vec::new();
        }
        match kind {
            PlayoutType::Stop => self.execute_stop(ctx),
            PlayoutType::Play if !self.trigger_on_next => {
                if b.delay < 0 {
                    return Vec::new();
                }
                match ctx.schedule_fps(b.channel) {
                    Some(fps) => {
                        vec![ctx.schedule_play_and_stop(Scheduler::Main, b.delay, b.duration, fps)]
                    }
                    None => Vec::new(),
                }
            }
            PlayoutType::PlayNow => self.execute_play(ctx),
            PlayoutType::Load => send(ctx, &self.load_command),
            PlayoutType::PauseResume => send(ctx, &self.pause_command),
            PlayoutType::Next if self.trigger_on_next => self.execute_play(ctx),
            PlayoutType::Next => send(ctx, &self.next_command),
            PlayoutType::Update => {
                if b.delay < 0 {
                    return Vec::new();
                }
                match ctx.schedule_fps(b.channel) {
                    Some(fps) => vec![Effect::ScheduleUpdate {
                        delay: b.delay,
                        delay_type: ctx.delay_type.to_string(),
                        fps,
                    }],
                    None => Vec::new(),
                }
            }
            PlayoutType::Invoke => send(ctx, &self.invoke_command),
            PlayoutType::Preview => send(ctx, &self.preview_command),
            PlayoutType::Clear => cancel_and_send(ctx, &self.clear_command),
            PlayoutType::ClearVideoLayer => cancel_and_send(ctx, &self.clear_videolayer_command),
            PlayoutType::ClearChannel => cancel_and_send(ctx, &self.clear_channel_command),
            // Play with "trigger on next" ticked does nothing.
            PlayoutType::Play => Vec::new(),
        }
    }

    /// `executeStop`, also run by the stop timer.
    pub fn execute_stop(&self, ctx: &Context) -> Vec<Effect> {
        cancel_and_send(ctx, &self.stop_command)
    }

    /// `executePlay`, also run by the play timer.
    pub fn execute_play(&self, ctx: &Context) -> Vec<Effect> {
        let mut effects = send(ctx, &self.play_command);
        mark_used(ctx, &mut effects);
        effects
    }

    /// `executeUpdate`, run by the update timer.
    pub fn execute_update(&self, ctx: &Context) -> Vec<Effect> {
        send(ctx, &self.update_command)
    }
}
