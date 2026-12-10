//! The audio item, from `RundownAudioWidget.cpp`.

use super::transform::TransformData;
use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `AudioCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioCommand {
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
    /// Audio file name.
    pub audio_name: String,
    /// Transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub transition: String,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Transition direction (`LEFT` or `RIGHT`).
    pub direction: String,
    /// Whether playback loops.
    pub looping: bool,
    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub use_auto: bool,
    /// MIXER transform applied when the item goes to air.
    pub transform: TransformData,
}

impl Default for AudioCommand {
    fn default() -> Self {
        AudioCommand {
            channel: 1,
            videolayer: 30,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            audio_name: String::new(),
            transition: "CUT".into(),
            transition_duration: 0,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            looping: false,
            use_auto: false,
            transform: TransformData::default(),
        }
    }
}

/// An audio clip item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Audio {
    /// The item's command: the settings it plays with.
    pub command: AudioCommand,
    /// Play state.
    pub state: PlayState,
}

impl Audio {
    /// Creates an `Audio` from the given parts.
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

    /// Runs the item's play action and returns the effects to carry out.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded_on(c.channel) {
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

    /// Runs the item's pause action and returns the effects to carry out.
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

    /// Runs the item's load action and returns the effects to carry out.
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
        self.state.loaded(self.command.channel);
        out
    }

    /// Runs the item's play preview action and returns the effects to carry out.
    pub fn execute_play_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.play_audio(preview, false)])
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
            "main: LOADBG 1-30 \"BED\" CUT 0 Linear RIGHT LOOP AUTO"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-30 \"BED\" CUT 0 Linear RIGHT LOOP AUTO"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-30"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: PLAY 2-30 \"BED\" CUT 0 Linear RIGHT LOOP"]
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

    // difference: playout/still-solid-colour-fade-black-items
    #[test]
    fn pause_resume_and_clears() {
        let t = targets();
        let mut a = bed();
        a.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            lines(&a.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-30"
        );
        assert_eq!(
            lines(&a.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: RESUME 1-30"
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
