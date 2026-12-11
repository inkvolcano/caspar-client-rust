//! The still (image) item, from `RundownStillWidget.cpp`.
//!
//! Unlike a movie a still has no end of its own, so with a duration and
//! autoplay the item ends itself: the duration timer's stop fires autoplay
//! and leaves the image on air for the next item's transition to replace.

use super::transform::TransformData;
use super::{layer, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `StillCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct StillCommand {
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
    /// Whether the next item plays when this one ends.
    pub auto_play: bool,
    /// Image file name.
    pub image_name: String,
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
    /// Whether the item loops by itself.
    pub auto_loop: bool,
    /// Seconds between automatic loops.
    pub auto_loop_delay: i32,
    /// MIXER transform applied when the item goes to air.
    pub transform: TransformData,
}

impl Default for StillCommand {
    fn default() -> Self {
        StillCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            auto_play: false,
            image_name: String::new(),
            transition: "CUT".into(),
            transition_duration: 0,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            use_auto: false,
            auto_loop: false,
            auto_loop_delay: 5,
            transform: TransformData::default(),
        }
    }
}

/// A still (image) item as it plays out: its command, label and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Still {
    /// The item's command: the settings it plays with.
    pub command: StillCommand,
    /// Label shown in the rundown.
    pub label: String,
    /// Play state.
    pub state: PlayState,
    /// Autoplay fires when the duration timer stops the item.
    pub send_auto_play: bool,
}

impl Still {
    /// Creates a `Still` from the given parts.
    pub fn new(command: StillCommand) -> Self {
        Still {
            command,
            ..Default::default()
        }
    }

    fn play_still(&self, channel: i32, use_auto: bool) -> String {
        let c = &self.command;
        amcp::play_still(
            channel,
            c.videolayer,
            &c.image_name,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            use_auto,
        )
    }

    /// `executeCommand`.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        if self.command.disabled {
            return Vec::new();
        }
        let mut out = Vec::new();
        // Anything but Play cancels the timers of an earlier run first.
        if action != PlayoutType::Play {
            out.push(Effect::Cancel(Scheduler::Main));
            out.push(Effect::StopProgress);
            self.send_auto_play = false;
        }
        let c = &self.command;
        match action {
            PlayoutType::Stop => {
                out.push(Effect::AutoLoopStop);
                out.extend(self.execute_stop(ctx));
            }
            PlayoutType::Play if !c.trigger_on_next => {
                if c.delay < 0 {
                    return out;
                }
                if let Some(fps) = ctx.schedule_fps(c.channel) {
                    if c.duration > 0 && c.auto_play {
                        self.send_auto_play = true;
                    }
                    out.push(ctx.schedule_play_and_stop(Scheduler::Main, c.delay, c.duration, fps));
                }
            }
            PlayoutType::PlayNow => out.extend(self.execute_play(ctx)),
            PlayoutType::PauseResume => out.extend(self.execute_pause(ctx)),
            PlayoutType::Load => out.extend(self.execute_load(ctx)),
            PlayoutType::Next if c.trigger_on_next => out.extend(self.execute_play(ctx)),
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => {
                out.extend(self.execute_clear_videolayer(ctx))
            }
            PlayoutType::ClearChannel => out.extend(self.execute_clear_channel(ctx)),
            PlayoutType::Preview => out.extend(self.execute_play_preview(ctx)),
            _ => {}
        }
        out
    }

    /// `executeStop`. From the duration timer with autoplay armed, the layer
    /// is not stopped: autoplay fires and the next item replaces the image
    /// with its own transition.
    pub fn execute_stop(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main), Effect::StopProgress];
        if self.send_auto_play {
            out.push(Effect::FireAutoPlay);
            self.send_auto_play = false;
            self.state.stopped();
            return out;
        }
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
            self.play_still(c.channel, c.use_auto)
        };
        let mut out = ctx.send(|_| {
            c.transform
                .wrap_play(c.channel, c.videolayer, vec![content.clone()])
        });
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        if c.duration > 0 {
            let fps = ctx.channel_fps(c.channel);
            let duration_ms = if ctx.duration_unit == "Frames" && fps > 0.0 {
                (f64::from(c.duration) * (1000.0 / fps)) as i32
            } else {
                c.duration
            };
            out.push(Effect::StartProgress { duration_ms });
        }
        if c.auto_loop {
            out.push(self.auto_loop_restart());
        }
        out
    }

    /// `executePlayPreview`: never AUTO on the preview channel.
    pub fn execute_play_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.play_still(preview, false)])
    }

    /// `executePause`: a paused still resumes with PLAY, not RESUME.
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

    /// `executeLoad`. `loadStill` never sends AUTO (see caspar-amcp).
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let out = ctx.send_each(vec![amcp::load_still(
            c.channel,
            c.videolayer,
            &c.image_name,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            c.use_auto,
        )]);
        self.state.loaded(self.command.channel);
        out
    }

    /// Runs the item's clear videolayer action and returns the effects to carry out.
    pub fn execute_clear_videolayer(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = self.clear_timers();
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
        let mut out = self.clear_timers();
        out.extend(layer::clear_channel(ctx, self.command.channel));
        self.state.stopped();
        out
    }

    fn clear_timers(&mut self) -> Vec<Effect> {
        self.send_auto_play = false;
        vec![
            Effect::Cancel(Scheduler::Main),
            Effect::AutoLoopStop,
            Effect::StopProgress,
        ]
    }

    /// `autoLoopChanged`.
    pub fn set_auto_loop(&mut self, auto_loop: bool) -> Vec<Effect> {
        self.command.auto_loop = auto_loop;
        if auto_loop {
            vec![self.auto_loop_restart()]
        } else {
            vec![Effect::AutoLoopStop]
        }
    }

    /// The auto-loop controller's `firePlay`.
    pub fn auto_loop_fired(&mut self, ctx: &Context) -> Vec<Effect> {
        if self.command.disabled || !self.command.auto_loop {
            return vec![Effect::AutoLoopStop];
        }
        self.execute_play(ctx)
    }

    fn auto_loop_restart(&self) -> Effect {
        Effect::AutoLoopRestart {
            channel: self.command.channel,
            videolayer: self.command.videolayer,
            label: self.label.clone(),
            item_type: "STILL",
            delay_seconds: self.command.auto_loop_delay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn logo() -> Still {
        Still::new(StillCommand {
            image_name: "LOGO".into(),
            ..Default::default()
        })
    }

    // difference: playout/play-after-load-on-another-channel-sends-full-play
    #[test]
    fn a_load_on_the_preview_channel_does_not_make_a_program_play_bare() {
        let t = targets();
        let mut s = logo();
        // Shift+F3: Load with the preview redirect (the override is channel 2).
        s.command.channel = 2;
        s.execute(PlayoutType::Load, &ctx(&t));
        // F2 without it: the item's own channel, where nothing was loaded.
        s.command.channel = 1;
        assert_eq!(
            lines(&s.execute_play(&ctx(&t))),
            [
                "main: PLAY 1-10 \"LOGO\" CUT 0 Linear RIGHT",
                "backup: PLAY 1-10 \"LOGO\" CUT 0 Linear RIGHT"
            ]
        );
        // Loaded and played on the same channel: the bare PLAY, as before.
        s.execute(PlayoutType::Load, &ctx(&t));
        assert_eq!(
            lines(&s.execute_play(&ctx(&t))),
            ["main: PLAY 1-10", "backup: PLAY 1-10"]
        );
    }

    #[test]
    fn play_now_cancels_then_plays() {
        let t = targets();
        let mut s = logo();
        let out = s.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            &out[..2],
            [Effect::Cancel(Scheduler::Main), Effect::StopProgress]
        );
        assert_eq!(
            lines(&out),
            [
                "main: PLAY 1-10 \"LOGO\" CUT 0 Linear RIGHT",
                "backup: PLAY 1-10 \"LOGO\" CUT 0 Linear RIGHT"
            ]
        );
    }

    #[test]
    fn duration_with_autoplay_ends_by_firing_autoplay_not_stop() {
        let t = targets();
        let mut s = logo();
        s.command.duration = 50;
        s.command.auto_play = true;
        let out = s.execute(PlayoutType::Play, &ctx(&t));
        assert_eq!(out.len(), 1);
        assert!(s.send_auto_play);
        // The scheduler plays, then stops after the duration.
        let out = s.execute_play(&ctx(&t));
        assert_eq!(
            out.last().unwrap(),
            &Effect::StartProgress { duration_ms: 2000 }
        );
        let out = s.execute_stop(&ctx(&t));
        assert_eq!(
            out,
            [
                Effect::Cancel(Scheduler::Main),
                Effect::StopProgress,
                Effect::FireAutoPlay
            ]
        );
        // The next stop really stops.
        assert_eq!(lines(&s.execute_stop(&ctx(&t)))[0], "main: STOP 1-10");
    }

    #[test]
    fn autoplay_is_armed_only_past_the_gate() {
        let t = targets();
        let mut s = logo();
        s.command.duration = 50;
        s.command.auto_play = true;
        s.command.channel = 9;
        assert!(s.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert!(!s.send_auto_play);
    }

    #[test]
    fn progress_in_milliseconds_when_the_unit_is_not_frames() {
        let t = targets();
        let mut s = logo();
        s.command.duration = 1500;
        let c = Context {
            duration_unit: "Milliseconds",
            ..ctx(&t)
        };
        assert_eq!(
            s.execute_play(&c).last().unwrap(),
            &Effect::StartProgress { duration_ms: 1500 }
        );
    }

    // difference: playout/still-solid-colour-fade-black-items
    #[test]
    fn pause_resumes_with_play() {
        let t = targets();
        let mut s = logo();
        s.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            lines(&s.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-10"
        );
        assert_eq!(
            lines(&s.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
    }

    #[test]
    fn load_never_sends_auto_and_preview_never_does_either() {
        let t = targets();
        let mut s = logo();
        s.command.use_auto = true;
        assert_eq!(
            lines(&s.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 \"LOGO\" CUT 0 Linear RIGHT"
        );
        assert_eq!(
            lines(&s.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: PLAY 2-10 \"LOGO\" CUT 0 Linear RIGHT"]
        );
    }

    #[test]
    fn next_plays_only_with_trigger_on_next() {
        let t = targets();
        let mut s = logo();
        assert!(lines(&s.execute(PlayoutType::Next, &ctx(&t))).is_empty());
        s.command.trigger_on_next = true;
        assert!(s.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert_eq!(lines(&s.execute(PlayoutType::Next, &ctx(&t))).len(), 2);
    }
}
