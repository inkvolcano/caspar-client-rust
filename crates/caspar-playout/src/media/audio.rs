//! The audio item, from `RundownAudioWidget.cpp`.

use super::transform::TransformData;
use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

#[derive(Debug, Clone, PartialEq)]
pub struct AudioCommand {
    pub channel: i32,
    pub videolayer: i32,
    pub delay: i32,
    pub duration: i32,
    pub disabled: bool,
    pub trigger_on_next: bool,
    pub audio_name: String,
    pub transition: String,
    pub transition_duration: i32,
    pub tween: String,
    pub direction: String,
    pub looping: bool,
    pub use_auto: bool,
    pub transform: TransformData,
}

impl Default for AudioCommand {
    fn default() -> Self {
        AudioCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            audio_name: String::new(),
            transition: "CUT".into(),
            transition_duration: 1,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            looping: false,
            use_auto: false,
            transform: TransformData::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Audio {
    pub command: AudioCommand,
    pub state: PlayState,
}

impl Audio {
    pub fn new(command: AudioCommand) -> Self {
        Audio {
            command,
            ..Default::default()
        }
    }

    fn play_audio(&self, channel: i32, use_auto: bool) -> String {
        let c = &self.command;
        amcp::play_audio(
            channel,
            c.videolayer,
            &c.audio_name,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            c.looping,
            use_auto,
        )
    }

    /// `executeCommand`.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        if self.command.disabled {
            return Vec::new();
        }
        let mut out = Vec::new();
        if action != PlayoutType::Play && action != PlayoutType::Update {
            out.push(Effect::Cancel(Scheduler::Main));
        }
        let c = &self.command;
        match action {
            PlayoutType::Stop => out.extend(self.execute_stop(ctx)),
            PlayoutType::Play | PlayoutType::Update
                if action == PlayoutType::Update || !c.trigger_on_next =>
            {
                out.extend(schedule_main(ctx, c.channel, c.delay, c.duration))
            }
            PlayoutType::PlayNow => out.extend(self.execute_play(ctx)),
            PlayoutType::Next if c.trigger_on_next => out.extend(self.execute_play(ctx)),
            PlayoutType::PauseResume => out.extend(self.execute_pause(ctx)),
            PlayoutType::Load => out.extend(self.execute_load(ctx)),
            PlayoutType::Preview => out.extend(self.execute_play_preview(ctx)),
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => {
                out.extend(self.execute_clear_videolayer(ctx))
            }
            PlayoutType::ClearChannel => out.extend(self.execute_clear_channel(ctx)),
            _ => {}
        }
        out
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

    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            self.play_audio(c.channel, c.use_auto)
        };
        let mut out = ctx.send(|_| {
            c.transform
                .wrap_play(c.channel, c.videolayer, vec![content.clone()])
        });
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        out
    }

    pub fn execute_pause(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        layer::pause(
            ctx,
            &mut self.state,
            c.channel,
            c.videolayer,
            ResumeWith::Resume,
        )
    }

    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let out = ctx.send_each(vec![amcp::load_audio(
            c.channel,
            c.videolayer,
            &c.audio_name,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            c.looping,
            c.use_auto,
        )]);
        self.state.loaded();
        out
    }

    pub fn execute_play_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.play_audio(preview, false)])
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

    fn bed() -> Audio {
        Audio::new(AudioCommand {
            audio_name: "BED".into(),
            looping: true,
            ..Default::default()
        })
    }

    #[test]
    fn play_load_preview() {
        let t = targets();
        let mut a = bed();
        a.command.use_auto = true;
        assert_eq!(
            lines(&a.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: LOADBG 1-10 \"BED\" CUT 1 Linear RIGHT LOOP AUTO"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 \"BED\" CUT 1 Linear RIGHT LOOP AUTO"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: PLAY 2-10 \"BED\" CUT 1 Linear RIGHT LOOP"]
        );
    }

    #[test]
    fn play_and_update_schedule_without_cancelling() {
        let t = targets();
        let mut a = bed();
        for action in [PlayoutType::Play, PlayoutType::Update] {
            let out = a.execute(action, &ctx(&t));
            assert!(matches!(out[..], [Effect::SchedulePlayAndStop { .. }]));
        }
        a.command.trigger_on_next = true;
        assert!(a.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert_eq!(a.execute(PlayoutType::Update, &ctx(&t)).len(), 1);
    }

    #[test]
    fn pause_resume_and_clears() {
        let t = targets();
        let mut a = bed();
        a.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            lines(&a.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-10"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: RESUME 1-10"
        );
        let out = a.execute(PlayoutType::ClearChannel, &ctx(&t));
        assert_eq!(
            &out[..2],
            [
                Effect::Cancel(Scheduler::Main),
                Effect::Cancel(Scheduler::Main)
            ]
        );
        assert_eq!(lines(&out)[..2], ["main: CLEAR 1", "main: MIXER 1 CLEAR"]);
        assert!(!a.state.playing);
    }
}
