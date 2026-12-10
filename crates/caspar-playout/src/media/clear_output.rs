//! The clear output item, from `RundownClearOutputWidget.cpp`: clears a
//! layer or a whole channel, through one of two schedulers. When the clear
//! channel scheduler fires play, the owner calls `execute_clear_channel`;
//! the layer scheduler's play calls `execute_clear_videolayer`.

use super::{layer, Context};
use crate::control::ControlEffect;
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;

/// The fields of `ClearOutputCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct ClearOutputCommand {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Delay before the item fires.
    pub delay: i32,
    /// Duration of the item.
    pub duration: i32,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
    /// Clear the channel (and its mixer) rather than one layer.
    pub clear_channel: bool,
}

impl Default for ClearOutputCommand {
    fn default() -> Self {
        ClearOutputCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            clear_channel: true,
        }
    }
}

/// A clear-output item (CLEAR of a layer or channel) as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClearOutput {
    /// The item's command: the settings it plays with.
    pub command: ClearOutputCommand,
}

impl ClearOutput {
    /// Creates a `ClearOutput` from the given parts.
    pub fn new(command: ClearOutputCommand) -> Self {
        ClearOutput { command }
    }

    fn scheduler(&self) -> Scheduler {
        if self.command.clear_channel {
            Scheduler::ClearChannel
        } else {
            Scheduler::ClearVideolayer
        }
    }

    fn cancel_both() -> Vec<Effect> {
        vec![
            Effect::Cancel(Scheduler::ClearChannel),
            Effect::Cancel(Scheduler::ClearVideolayer),
        ]
    }

    /// `executeCommand`.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop => self.execute_stop(),
            PlayoutType::Play | PlayoutType::Next
                if (action == PlayoutType::Play) != c.trigger_on_next =>
            {
                if c.delay < 0 {
                    return Vec::new();
                }
                let Some(fps) = ctx.schedule_fps(c.channel) else {
                    return Vec::new();
                };
                let mut out = Self::cancel_both();
                out.push(ctx.schedule_play_and_stop(self.scheduler(), c.delay, c.duration, fps));
                out
            }
            PlayoutType::PlayNow => {
                // Through the scheduler with no delay, and the default rate of 0.
                let mut out = Self::cancel_both();
                out.push(ctx.schedule_play_and_stop(self.scheduler(), 0, 0, 0));
                out
            }
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => self.execute_clear_videolayer(ctx),
            PlayoutType::ClearChannel => self.execute_clear_channel(ctx),
            _ => Vec::new(),
        }
    }

    /// Runs the item's stop action and returns the effects to carry out.
    pub fn execute_stop(&mut self) -> Vec<Effect> {
        Self::cancel_both()
    }

    /// Runs the item's clear videolayer action and returns the effects to carry out.
    pub fn execute_clear_videolayer(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = Self::cancel_both();
        out.extend(layer::clear_videolayer(
            ctx,
            self.command.channel,
            self.command.videolayer,
        ));
        out.push(Effect::Control(ControlEffect::ChannelCleared {
            channel: self.command.channel,
            videolayer: self.command.videolayer,
        }));
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        out
    }

    /// Runs the item's clear channel action and returns the effects to carry out.
    pub fn execute_clear_channel(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = Self::cancel_both();
        out.extend(layer::clear_channel(ctx, self.command.channel));
        out.push(Effect::Control(ControlEffect::ChannelCleared {
            channel: self.command.channel,
            videolayer: -1,
        }));
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn play_and_play_now_go_through_the_chosen_scheduler() {
        let t = targets();
        let mut o = ClearOutput::new(ClearOutputCommand {
            clear_channel: true,
            delay: 4,
            ..Default::default()
        });
        let out = o.execute(PlayoutType::Play, &ctx(&t));
        assert_eq!(
            out[2],
            Effect::SchedulePlayAndStop {
                scheduler: Scheduler::ClearChannel,
                delay: 4,
                duration: 0,
                delay_type: "Frames".into(),
                fps: 25
            }
        );
        o.command.clear_channel = false;
        let out = o.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            out[2],
            Effect::SchedulePlayAndStop {
                scheduler: Scheduler::ClearVideolayer,
                delay: 0,
                duration: 0,
                delay_type: "Frames".into(),
                fps: 0
            }
        );
    }

    #[test]
    fn stop_cancels_both_schedulers_and_sends_nothing() {
        let t = targets();
        let mut o = ClearOutput::new(ClearOutputCommand::default());
        assert_eq!(
            o.execute(PlayoutType::Stop, &ctx(&t)),
            [
                Effect::Cancel(Scheduler::ClearChannel),
                Effect::Cancel(Scheduler::ClearVideolayer)
            ]
        );
    }

    #[test]
    fn trigger_on_next_swaps_play_for_next() {
        let t = targets();
        let mut o = ClearOutput::new(ClearOutputCommand::default());
        assert!(o.execute(PlayoutType::Next, &ctx(&t)).is_empty());
        o.command.trigger_on_next = true;
        assert!(o.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert_eq!(o.execute(PlayoutType::Next, &ctx(&t)).len(), 3);
    }

    #[test]
    fn clears_send_and_mark_used() {
        let t = targets();
        let c = Context {
            mark_used_items: true,
            ..ctx(&t)
        };
        let mut o = ClearOutput::new(ClearOutputCommand::default());
        let out = o.execute(PlayoutType::ClearChannel, &c);
        assert_eq!(
            lines(&out),
            [
                "main: CLEAR 1",
                "main: MIXER 1 CLEAR",
                "backup: CLEAR 1",
                "backup: MIXER 1 CLEAR"
            ]
        );
        assert_eq!(out.last().unwrap(), &Effect::MarkUsed);
        // fireChannelClearedEvent(device, channel, -1) after the clear,
        // before setUsed.
        assert_eq!(
            out[out.len() - 2],
            Effect::Control(ControlEffect::ChannelCleared {
                channel: 1,
                videolayer: -1
            })
        );
        assert_eq!(
            lines(&o.execute(PlayoutType::Clear, &c))[0],
            "main: CLEAR 1-10"
        );
    }

    /// Both clears fire `channelCleared` for their channel (and layer), so
    /// other items' Auto-Loops there stop; a disabled item fires nothing.
    #[test]
    fn clears_fire_channel_cleared() {
        let t = targets();
        let mut o = ClearOutput::new(ClearOutputCommand {
            channel: 2,
            videolayer: 30,
            ..Default::default()
        });
        let cleared = |out: &[Effect]| -> Vec<(i32, i32)> {
            out.iter()
                .filter_map(|e| match e {
                    Effect::Control(ControlEffect::ChannelCleared {
                        channel,
                        videolayer,
                    }) => Some((*channel, *videolayer)),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(cleared(&o.execute(PlayoutType::Clear, &ctx(&t))), [(2, 30)]);
        assert_eq!(
            cleared(&o.execute(PlayoutType::ClearVideoLayer, &ctx(&t))),
            [(2, 30)]
        );
        assert_eq!(
            cleared(&o.execute(PlayoutType::ClearChannel, &ctx(&t))),
            [(2, -1)]
        );
        assert_eq!(cleared(&o.execute_clear_videolayer(&ctx(&t))), [(2, 30)]);
        assert_eq!(cleared(&o.execute_clear_channel(&ctx(&t))), [(2, -1)]);
        o.command.disabled = true;
        assert!(o.execute(PlayoutType::ClearChannel, &ctx(&t)).is_empty());
    }
}
