//! The route-a-layer item, from `RundownRouteVideolayerWidget.cpp`.

use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `RouteVideolayerCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteVideolayerCommand {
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
    /// Video layer the route takes its picture from.
    pub from_videolayer: i32,
    /// Frames; 0 sends no FRAMES_DELAY.
    pub output_delay: i32,
}

impl Default for RouteVideolayerCommand {
    fn default() -> Self {
        RouteVideolayerCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            from_channel: 1,
            from_videolayer: 1,
            output_delay: 0,
        }
    }
}

/// A video layer route item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteVideolayer {
    /// The item's command: the settings it plays with.
    pub command: RouteVideolayerCommand,
    /// Play state.
    pub state: PlayState,
}

impl RouteVideolayer {
    /// Creates a `RouteVideolayer` from the given parts.
    pub fn new(command: RouteVideolayerCommand) -> Self {
        RouteVideolayer {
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
        if self.state.loaded {
            // Kept from the original: after a Load the shadow servers are
            // sent `PLAY <layer>-<layer>`, the video layer where the channel
            // belongs (`deviceShadow->play(getVideolayer(), getVideolayer())`,
            // RundownRouteVideolayerWidget.cpp:340).
            let mut out = crate::control::fanout::each_split(
                ctx.targets,
                |_| vec![layer::play_loaded(c.channel, c.videolayer)],
                |_| vec![layer::play_loaded(c.videolayer, c.videolayer)],
            );
            if ctx.mark_used_items {
                out.push(Effect::MarkUsed);
            }
            self.state.started();
            return out;
        }
        let content = {
            if c.output_delay == 0 {
                amcp::play_route_videolayer(
                    c.channel,
                    c.videolayer,
                    c.from_channel,
                    c.from_videolayer,
                )
            } else {
                amcp::play_route_videolayer_delay(
                    c.channel,
                    c.videolayer,
                    c.from_channel,
                    c.from_videolayer,
                    c.output_delay,
                )
            }
        };
        let mut out = ctx.send_each(vec![content]);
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
            amcp::load_route_videolayer(c.channel, c.videolayer, c.from_channel, c.from_videolayer)
        } else {
            amcp::load_route_videolayer_delay(
                c.channel,
                c.videolayer,
                c.from_channel,
                c.from_videolayer,
                c.output_delay,
            )
        }]);
        self.state.loaded();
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
        let mut r = RouteVideolayer::new(RouteVideolayerCommand {
            channel: 2,
            from_channel: 1,
            from_videolayer: 20,
            ..Default::default()
        });
        assert_eq!(
            lines(&r.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 2-10 route://1-20"
        );
        r.command.output_delay = 2;
        assert_eq!(
            lines(&r.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 2-10 route://1-20 FRAMES_DELAY 2"
        );
    }

    // difference: playout/route-videolayer-shadow-play-after-load
    #[test]
    fn play_after_load_sends_the_shadows_layer_dash_layer() {
        let t = targets();
        let mut r = RouteVideolayer::new(RouteVideolayerCommand {
            channel: 2,
            videolayer: 49,
            from_channel: 1,
            from_videolayer: 1,
            ..Default::default()
        });
        r.execute(PlayoutType::Load, &ctx(&t));
        assert_eq!(
            // The scheduler's timer firing after Play.
            lines(&r.execute_play(&ctx(&t))),
            ["main: PLAY 2-49", "backup: PLAY 49-49"]
        );
    }
}
