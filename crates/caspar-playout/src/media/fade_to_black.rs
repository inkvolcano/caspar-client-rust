//! The fade-to-black item, from `RundownFadeToBlackWidget.cpp`: a
//! transparent black colour played with a transition.

use super::{layer, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::takes::Take;
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `FadeToBlackCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct FadeToBlackCommand {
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
    /// Colour.
    pub color: String,
    /// Transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub transition: String,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Transition direction (`LEFT` or `RIGHT`).
    pub direction: String,
    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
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

/// A fade-to-black item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FadeToBlack {
    /// The item's command: the settings it plays with.
    pub command: FadeToBlackCommand,
    /// Play state.
    pub state: PlayState,
}

impl FadeToBlack {
    /// Creates a `FadeToBlack` from the given parts.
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

    /// `executePlay`. No embedded transform on this item.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded_on(c.channel) {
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
        let mut out = ctx.play(&Take::plain(c.channel, c.videolayer, content));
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
        self.state.loaded(self.command.channel);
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

    // difference: playout/solid-colour-fade-black-items-schedule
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
    fn stop_and_clears_cancel_the_schedule_and_reset_the_state() {
        let t = targets();
        for (action, sent) in [
            (
                PlayoutType::Stop,
                vec!["main: STOP 1-20", "backup: STOP 1-20"],
            ),
            (
                PlayoutType::Clear,
                vec!["main: CLEAR 1-20", "backup: CLEAR 1-20"],
            ),
            (
                PlayoutType::ClearVideoLayer,
                vec!["main: CLEAR 1-20", "backup: CLEAR 1-20"],
            ),
            (
                PlayoutType::ClearChannel,
                vec![
                    "main: CLEAR 1",
                    "main: MIXER 1 CLEAR",
                    "backup: CLEAR 1",
                    "backup: MIXER 1 CLEAR",
                ],
            ),
        ] {
            let mut f = FadeToBlack::new(FadeToBlackCommand::default());
            f.execute(PlayoutType::PlayNow, &ctx(&t));
            assert!(f.state.playing);
            let out = f.execute(action, &ctx(&t));
            assert_eq!(out[0], Effect::Cancel(Scheduler::Main), "{action:?}");
            assert_eq!(lines(&out), sent, "{action:?}");
            assert_eq!(f.state, PlayState::default(), "{action:?}");
        }
    }

    #[test]
    fn pause_pauses_and_resumes_with_play() {
        let t = targets();
        let mut f = FadeToBlack::new(FadeToBlackCommand::default());
        f.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(lines(&f.execute_pause(&ctx(&t)))[0], "main: PAUSE 1-20");
        assert!(f.state.paused);
        assert_eq!(lines(&f.execute_pause(&ctx(&t)))[0], "main: PLAY 1-20");
        assert!(!f.state.paused);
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
