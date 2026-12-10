//! The fade-to-black item, from `RundownFadeToBlackWidget.cpp`: a
//! transparent black colour played with a transition.

use super::{layer, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

#[derive(Debug, Clone, PartialEq)]
pub struct FadeToBlackCommand {
    pub channel: i32,
    pub videolayer: i32,
    pub delay: i32,
    pub duration: i32,
    pub disabled: bool,
    pub trigger_on_next: bool,
    pub color: String,
    pub transition: String,
    pub transition_duration: i32,
    pub tween: String,
    pub direction: String,
    pub use_auto: bool,
}

impl Default for FadeToBlackCommand {
    fn default() -> Self {
        FadeToBlackCommand {
            channel: 1,
            videolayer: 20,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            color: "#00000000".into(),
            transition: "MIX".into(),
            transition_duration: 12,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            use_auto: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FadeToBlack {
    pub command: FadeToBlackCommand,
    pub state: PlayState,
}

impl FadeToBlack {
    pub fn new(command: FadeToBlackCommand) -> Self {
        FadeToBlack {
            command,
            ..Default::default()
        }
    }

    /// The colour as sent.
    fn color(&self) -> String {
        self.command.color.clone()
    }

    /// `executeCommand`. Load is scheduled like Play (the explicit Load
    /// branch after it is never reached), and Next plays whether or not
    /// trigger-on-next is set. Kept.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop => self.execute_stop(ctx),
            PlayoutType::Play | PlayoutType::Load
                if action == PlayoutType::Load || !c.trigger_on_next =>
            {
                super::schedule_main(ctx, c.channel, c.delay, c.duration)
            }
            PlayoutType::PlayNow | PlayoutType::Next => self.execute_play(ctx),
            PlayoutType::PauseResume => layer::pause(
                ctx,
                &mut self.state,
                c.channel,
                c.videolayer,
                ResumeWith::Play,
            ),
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

    /// `executePlay`. No embedded transform on this item.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            amcp::play_color(
                c.channel,
                c.videolayer,
                &self.color(),
                &c.transition,
                c.transition_duration,
                &c.tween,
                &c.direction,
                c.use_auto,
            )
        };
        let mut out = ctx.send_each(vec![content]);
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        out
    }

    /// `executePause`: resumes with PLAY.
    pub fn execute_pause(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        layer::pause(
            ctx,
            &mut self.state,
            c.channel,
            c.videolayer,
            ResumeWith::Play,
        )
    }

    /// `executeLoad`; only reachable directly, see [`execute`](Self::execute).
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let out = ctx.send_each(vec![
            self.load_color(self.command.channel, self.command.use_auto)
        ]);
        self.state.loaded();
        out
    }

    fn load_color(&self, channel: i32, use_auto: bool) -> String {
        let c = &self.command;
        amcp::load_color(
            channel,
            c.videolayer,
            &self.color(),
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            use_auto,
        )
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
    fn load_is_scheduled_and_next_always_plays() {
        let t = targets();
        let mut i = FadeToBlack::new(FadeToBlackCommand::default());
        assert!(matches!(
            i.execute(PlayoutType::Load, &ctx(&t))[..],
            [Effect::SchedulePlayAndStop { .. }]
        ));
        i.command.trigger_on_next = true;
        assert!(i.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert!(matches!(
            i.execute(PlayoutType::Load, &ctx(&t))[..],
            [Effect::SchedulePlayAndStop { .. }]
        ));
        i.command.trigger_on_next = false;
        assert_eq!(lines(&i.execute(PlayoutType::Next, &ctx(&t))).len(), 2);
        assert_eq!(
            lines(&i.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-20"
        );
        assert_eq!(
            lines(&i.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PLAY 1-20"
        );
    }

    #[test]
    fn plays_the_colour_as_stored() {
        let t = targets();
        let mut f = FadeToBlack::new(FadeToBlackCommand::default());
        assert_eq!(
            lines(&f.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-20 \"#00000000\" MIX 12 Linear RIGHT"
        );
        assert!(f.execute(PlayoutType::Preview, &ctx(&t)).is_empty());
        assert_eq!(
            lines(&f.execute_load(&ctx(&t)))[0],
            "main: LOADBG 1-20 \"#00000000\" MIX 12 Linear RIGHT "
        );
    }
}
