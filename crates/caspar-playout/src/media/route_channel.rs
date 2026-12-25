//! The route-a-channel item, from `RundownRouteChannelWidget.cpp`.

use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::takes::Take;
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `RouteChannelCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteChannelCommand {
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
    /// Channel the route takes its picture from.
    pub from_channel: i32,
    /// Frames; 0 sends no FRAMES_DELAY.
    pub output_delay: i32,
}

impl Default for RouteChannelCommand {
    fn default() -> Self {
        RouteChannelCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            from_channel: 1,
            output_delay: 0,
        }
    }
}

/// A channel route item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteChannel {
    /// The item's command: the settings it plays with.
    pub command: RouteChannelCommand,
    /// Play state.
    pub state: PlayState,
}

impl RouteChannel {
    /// Creates a `RouteChannel` from the given parts.
    pub fn new(command: RouteChannelCommand) -> Self {
        RouteChannel {
            command,
            ..Default::default()
        }
    }

    /// `executeCommand`. Play is always scheduled (no trigger-on-next), and
    /// Next, Update, Invoke and Preview do nothing.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop => self.execute_stop(ctx),
            PlayoutType::Play => schedule_main(ctx, c.channel, c.delay, c.duration),
            PlayoutType::PlayNow => self.execute_play(ctx),
            PlayoutType::PauseResume => layer::pause(
                ctx,
                &mut self.state,
                c.channel,
                c.videolayer,
                ResumeWith::Resume,
            ),
            PlayoutType::Load => self.execute_load(ctx),
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => self.execute_clear_videolayer(ctx),
            PlayoutType::ClearChannel => self.execute_clear_channel(ctx),
            _ => Vec::new(),
        }
    }

    /// Runs the item's stop action and returns the effects to carry out.
    pub fn execute_stop(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main)];
        out.extend(layer::stop(
            ctx,
            self.command.channel,
            self.command.videolayer,
        ));
        self.state.stopped();
        out
    }

    /// `executePlay`.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded_on(c.channel) {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            if c.output_delay == 0 {
                amcp::play_route_channel(c.channel, c.videolayer, c.from_channel)
            } else {
                amcp::play_route_channel_delay(
                    c.channel,
                    c.videolayer,
                    c.from_channel,
                    c.output_delay,
                )
            }
        };
        let mut out = ctx.play(&Take::plain(c.channel, c.videolayer, content));
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        out
    }

    /// `executeLoad`.
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let out = ctx.send_each(vec![if c.output_delay == 0 {
            amcp::load_route_channel(c.channel, c.videolayer, c.from_channel)
        } else {
            amcp::load_route_channel_delay(c.channel, c.videolayer, c.from_channel, c.output_delay)
        }]);
        self.state.loaded(self.command.channel);
        out
    }

    /// Runs the item's clear videolayer action and returns the effects to carry out.
    pub fn execute_clear_videolayer(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main)];
        out.extend(layer::clear_videolayer(
            ctx,
            self.command.channel,
            self.command.videolayer,
        ));
        self.state.stopped();
        out
    }

    /// Runs the item's clear channel action and returns the effects to carry out.
    pub fn execute_clear_channel(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main)];
        out.extend(layer::clear_channel(ctx, self.command.channel));
        self.state.stopped();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn route_with_and_without_delay() {
        let t = targets();
        let mut r = RouteChannel::new(RouteChannelCommand {
            channel: 2,
            from_channel: 1,
            ..Default::default()
        });
        assert_eq!(
            lines(&r.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 2-10 route://1"
        );
        r.command.output_delay = 3;
        assert_eq!(
            lines(&r.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 2-10 route://1 FRAMES_DELAY 3"
        );
        r.state = PlayState::default();
        assert_eq!(
            lines(&r.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 2-10 route://1 FRAMES_DELAY 3"
        );
    }
}
