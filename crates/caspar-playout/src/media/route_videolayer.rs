//! The route-a-layer item, from `RundownRouteVideolayerWidget.cpp`.

use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

#[derive(Debug, Clone, PartialEq)]
pub struct RouteVideolayerCommand {
    pub channel: i32,
    pub videolayer: i32,
    pub delay: i32,
    pub duration: i32,
    pub disabled: bool,
    pub from_channel: i32,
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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteVideolayer {
    pub command: RouteVideolayerCommand,
    pub state: PlayState,
}

impl RouteVideolayer {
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
        let content = if self.state.loaded {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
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
}
