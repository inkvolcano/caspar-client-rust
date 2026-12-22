//! The movie item, from `RundownMovieWidget.cpp`.

use super::transform::TransformData;
use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `MovieCommand` the widget sends from.
#[derive(Debug, Clone, PartialEq)]
pub struct MovieCommand {
    /// The effective channel (`getChannel()`, the override applied).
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
    /// Video file name.
    pub video_name: String,
    /// Transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub transition: String,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Transition direction (`LEFT` or `RIGHT`).
    pub direction: String,
    /// Frame to start from.
    pub seek: i32,
    /// Number of frames to play.
    pub length: i32,
    /// Whether playback loops.
    pub looping: bool,
    /// Whether the clip freezes on its first frame when loaded.
    pub freeze_on_load: bool,
    /// Whether the item loops by itself.
    pub auto_loop: bool,
    /// Seconds between automatic loops.
    pub auto_loop_delay: i32,
    /// MIXER transform applied when the item goes to air.
    pub transform: TransformData,
}

impl Default for MovieCommand {
    fn default() -> Self {
        MovieCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            auto_play: false,
            video_name: String::new(),
            transition: "CUT".into(),
            transition_duration: 0,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            seek: 0,
            length: 0,
            looping: false,
            freeze_on_load: false,
            auto_loop: false,
            auto_loop_delay: 5,
            transform: TransformData::default(),
        }
    }
}

/// A movie (video clip) item as it plays out: its command, label and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Movie {
    /// The item's command: the settings it plays with.
    pub command: MovieCommand,
    /// The item's label, which the auto-loop countdown shows.
    pub label: String,
    /// Play state.
    pub state: PlayState,
    /// Autoplay is armed: the next item plays when this clip ends.
    pub send_auto_play: bool,
    /// The autoplay event has gone out for this run of the clip.
    pub has_sent_auto_play: bool,
    /// Autoplay was asked to fire at the end of the clip.
    pub fire_at_end_of_clip: bool,
    /// How many runs of the clip this item has started (`executePlay`,
    /// `executeNext`). A new count is a new run on the server, whose OSC
    /// reports count again from the in point; whatever the server reports
    /// of an earlier run is stale from then on.
    pub runs: u64,
    /// The Seek (in frames) of the last command that named the file on the
    /// item's layer: LOADBG/LOAD, or PLAY with the file. A bare PLAY of a
    /// loaded clip plays what the LOADBG sent, so an edit made to Seek after
    /// it does not count until the file is sent again.
    pub sent_seek: i32,
}

impl Movie {
    /// Creates a `Movie` from the given parts.
    pub fn new(command: MovieCommand) -> Self {
        Movie {
            command,
            ..Default::default()
        }
    }

    fn play_movie(&self, channel: i32, use_auto: bool) -> String {
        let c = &self.command;
        amcp::play_movie(
            channel,
            c.videolayer,
            &c.video_name,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            c.seek,
            c.length,
            c.looping,
            use_auto,
        )
    }

    /// `executeCommand`.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop => {
                // A manual stop ends the auto-loop; a stop from the duration
                // timer (execute_stop directly) does not, so the loop re-fires.
                let mut out = vec![Effect::AutoLoopStop];
                out.extend(self.execute_stop(ctx));
                out
            }
            PlayoutType::Play | PlayoutType::Update
                if action == PlayoutType::Update || !c.trigger_on_next =>
            {
                if c.delay < 0 {
                    Vec::new()
                } else if c.auto_play {
                    self.execute_play(ctx)
                } else {
                    schedule_main(ctx, c.channel, c.delay, c.duration)
                }
            }
            PlayoutType::PlayNow => self.execute_play(ctx),
            PlayoutType::PauseResume => layer::pause(
                ctx,
                &mut self.state,
                c.channel,
                c.videolayer,
                ResumeWith::Resume,
            ),
            PlayoutType::Load => self.execute_load(ctx),
            PlayoutType::Next => {
                if c.auto_play {
                    self.execute_next(ctx)
                } else if c.trigger_on_next {
                    self.execute_play(ctx)
                } else {
                    Vec::new()
                }
            }
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => self.execute_clear_videolayer(ctx),
            PlayoutType::ClearChannel => self.execute_clear_channel(ctx),
            PlayoutType::Preview => self.execute_load_preview(ctx),
            _ => Vec::new(),
        }
    }

    /// `executeStop`; also what the scheduler calls when the duration ends.
    pub fn execute_stop(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main)];
        out.extend(layer::stop(
            ctx,
            self.command.channel,
            self.command.videolayer,
        ));
        self.state.stopped();
        self.send_auto_play = false;
        self.fire_at_end_of_clip = false;
        self.has_sent_auto_play = false;
        out
    }

    /// `executePlay`; also what the scheduler and the auto-loop call.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded_on(c.channel) {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            // The original has an if/else here whose branches both pass
            // autoPlay as AUTO.
            self.sent_seek = c.seek;
            self.play_movie(c.channel, c.auto_play)
        };
        let mut out = ctx.play(&c.transform.take(c.channel, c.videolayer, content));
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        self.runs += 1;
        self.has_sent_auto_play = false;
        self.fire_at_end_of_clip = false;
        if c.auto_play {
            self.send_auto_play = true;
        }
        if c.auto_loop {
            out.push(self.auto_loop_restart());
        }
        out
    }

    /// `executePause`.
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

    /// `executeLoad`: LOADBG (or LOAD when freezing on load), never AUTO.
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let out = ctx.send_each(vec![amcp::load_movie(
            c.channel,
            c.videolayer,
            &c.video_name,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            c.seek,
            c.length,
            c.looping,
            c.freeze_on_load,
            false,
        )]);
        self.sent_seek = c.seek;
        self.state.loaded(self.command.channel);
        self.send_auto_play = false;
        out
    }

    /// `executeLoadPreview`: plays on each device's preview channel.
    pub fn execute_load_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.play_movie(preview, false)])
    }

    /// `executeNext`: with autoplay on, the clip that was queued behind the
    /// one in front (LOADBG AUTO) is cut to now.
    pub fn execute_next(&mut self, ctx: &Context) -> Vec<Effect> {
        if !self.command.auto_play {
            return Vec::new();
        }
        let c = &self.command;
        let content = self.play_movie(c.channel, false);
        let out = ctx.play(&c.transform.take(c.channel, c.videolayer, content));
        self.sent_seek = self.command.seek;
        self.state.started();
        self.runs += 1;
        self.has_sent_auto_play = false;
        self.fire_at_end_of_clip = false;
        self.send_auto_play = true;
        out
    }

    /// `requestEndOfClipAutoPlay`.
    pub fn request_end_of_clip_auto_play(&mut self) {
        self.fire_at_end_of_clip = true;
    }

    /// Runs the item's clear videolayer action and returns the effects to carry out.
    pub fn execute_clear_videolayer(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main), Effect::AutoLoopStop];
        out.extend(layer::clear_videolayer(
            ctx,
            self.command.channel,
            self.command.videolayer,
        ));
        self.state.stopped();
        self.send_auto_play = false;
        self.has_sent_auto_play = false;
        out
    }

    /// Runs the item's clear channel action and returns the effects to carry out.
    pub fn execute_clear_channel(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main), Effect::AutoLoopStop];
        out.extend(layer::clear_channel(ctx, self.command.channel));
        self.state.stopped();
        self.send_auto_play = false;
        self.has_sent_auto_play = false;
        out
    }

    /// `loopChanged`: a playing clip has its loop flag changed on the fly
    /// with CALL, so turning the loop off lets it run out gracefully.
    pub fn set_looping(&mut self, looping: bool, ctx: &Context) -> Vec<Effect> {
        self.command.looping = looping;
        if !self.state.playing {
            return Vec::new();
        }
        ctx.send_each(vec![amcp::set_loop(
            self.command.channel,
            self.command.videolayer,
            looping,
        )])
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

    /// The auto-loop controller's `firePlay`: never re-fires once the loop
    /// was turned off or the item disabled.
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
            item_type: "MOVIE",
            delay_seconds: self.command.auto_loop_delay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn amb() -> Movie {
        Movie::new(MovieCommand {
            video_name: "AMB".into(),
            transition: "MIX".into(),
            transition_duration: 20,
            ..Default::default()
        })
    }

    #[test]
    fn every_play_or_next_is_a_new_run() {
        let t = targets();
        let mut m = amb();
        m.command.auto_play = true;
        assert_eq!(m.runs, 0);
        m.execute_play(&ctx(&t));
        assert_eq!(m.runs, 1);
        m.execute_next(&ctx(&t));
        assert_eq!(m.runs, 2);
        m.execute_play(&ctx(&t));
        assert_eq!(m.runs, 3);
    }

    #[test]
    fn pause_resumes_with_resume() {
        let t = targets();
        let mut m = amb();
        m.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(lines(&m.execute_pause(&ctx(&t)))[0], "main: PAUSE 1-10");
        assert!(m.state.paused);
        assert_eq!(lines(&m.execute_pause(&ctx(&t)))[0], "main: RESUME 1-10");
        assert!(!m.state.paused);
    }

    #[test]
    fn auto_loop_switch_restarts_or_stops_the_loop_and_end_of_clip_is_armed() {
        let mut m = amb();
        let on = m.set_auto_loop(true);
        assert!(m.command.auto_loop);
        assert_eq!(on.len(), 1);
        assert_ne!(on[0], Effect::AutoLoopStop);
        assert_eq!(m.set_auto_loop(false), [Effect::AutoLoopStop]);
        assert!(!m.command.auto_loop);

        assert!(!m.fire_at_end_of_clip);
        m.request_end_of_clip_auto_play();
        assert!(m.fire_at_end_of_clip);
    }

    #[test]
    fn play_now_goes_to_the_device_and_connected_shadows() {
        let t = targets();
        let mut m = amb();
        assert_eq!(
            lines(&m.execute(PlayoutType::PlayNow, &ctx(&t))),
            [
                "main: PLAY 1-10 \"AMB\" MIX 20 Linear RIGHT   ",
                "backup: PLAY 1-10 \"AMB\" MIX 20 Linear RIGHT   ",
            ]
        );
        assert!(m.state.playing);
    }

    #[test]
    fn play_schedules_unless_autoplay() {
        let t = targets();
        let mut m = amb();
        m.command.delay = 10;
        m.command.duration = 50;
        assert_eq!(
            m.execute(PlayoutType::Play, &ctx(&t)),
            [Effect::SchedulePlayAndStop {
                scheduler: Scheduler::Main,
                delay: 10,
                duration: 50,
                delay_type: "Frames".into(),
                fps: 25
            }]
        );
        m.command.auto_play = true;
        assert_eq!(
            lines(&m.execute(PlayoutType::Play, &ctx(&t)))[0],
            "main: LOADBG 1-10 \"AMB\" MIX 20 Linear RIGHT    AUTO"
        );
        assert!(m.send_auto_play);
    }

    #[test]
    fn play_with_trigger_on_next_waits_for_next() {
        let t = targets();
        let mut m = amb();
        m.command.trigger_on_next = true;
        assert!(m.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert_eq!(lines(&m.execute(PlayoutType::Next, &ctx(&t))).len(), 2);
        // Update ignores trigger-on-next.
        assert_eq!(m.execute(PlayoutType::Update, &ctx(&t)).len(), 1);
    }

    #[test]
    fn the_sent_seek_is_the_one_that_went_with_the_file() {
        let t = targets();
        let mut m = amb();
        m.command.seek = 100;
        m.execute(PlayoutType::Load, &ctx(&t));
        assert_eq!(m.sent_seek, 100);
        // Edited after the LOADBG: the bare PLAY sends no Seek.
        m.command.seek = 7;
        m.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(m.sent_seek, 100);
        // A PLAY that names the file sends the Seek it has now.
        m.execute(PlayoutType::Stop, &ctx(&t));
        m.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(m.sent_seek, 7);
    }

    #[test]
    fn load_then_play_sends_bare_play() {
        let t = targets();
        let mut m = amb();
        m.command.freeze_on_load = true;
        m.command.looping = true;
        assert_eq!(
            lines(&m.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOAD 1-10 \"AMB\" MIX 20 Linear RIGHT   LOOP "
        );
        assert_eq!(
            lines(&m.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
    }

    #[test]
    fn pause_toggles_only_while_playing() {
        let t = targets();
        let mut m = amb();
        assert!(m.execute(PlayoutType::PauseResume, &ctx(&t)).is_empty());
        m.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            lines(&m.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-10"
        );
        assert_eq!(
            lines(&m.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: RESUME 1-10"
        );
    }

    #[test]
    fn next_with_autoplay_plays_without_auto() {
        let t = targets();
        let mut m = amb();
        m.command.auto_play = true;
        assert_eq!(
            lines(&m.execute(PlayoutType::Next, &ctx(&t)))[0],
            "main: PLAY 1-10 \"AMB\" MIX 20 Linear RIGHT   "
        );
    }

    #[test]
    fn preview_uses_preview_channels() {
        let t = targets();
        let mut m = amb();
        assert_eq!(
            lines(&m.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: PLAY 2-10 \"AMB\" MIX 20 Linear RIGHT   "]
        );
    }

    #[test]
    fn clears_and_stop() {
        let t = targets();
        let mut m = amb();
        let out = m.execute(PlayoutType::ClearChannel, &ctx(&t));
        assert_eq!(
            &out[..2],
            [Effect::Cancel(Scheduler::Main), Effect::AutoLoopStop]
        );
        assert_eq!(lines(&out)[..2], ["main: CLEAR 1", "main: MIXER 1 CLEAR"]);
        assert_eq!(
            lines(&m.execute(PlayoutType::Clear, &ctx(&t)))[0],
            "main: CLEAR 1-10"
        );
        let out = m.execute(PlayoutType::Stop, &ctx(&t));
        assert_eq!(
            &out[..2],
            [Effect::AutoLoopStop, Effect::Cancel(Scheduler::Main)]
        );
        assert_eq!(lines(&out)[0], "main: STOP 1-10");
    }

    #[test]
    fn disabled_does_nothing() {
        let t = targets();
        let mut m = amb();
        m.command.disabled = true;
        for a in PlayoutType::ALL {
            assert!(m.execute(a, &ctx(&t)).is_empty());
        }
    }

    #[test]
    fn transform_wraps_the_play_and_auto_loop_rearms() {
        let t = targets();
        let mut m = amb();
        m.label = "Opener".into();
        m.command.transform.opacity = Some(0.5);
        m.command.auto_loop = true;
        let out = m.execute(PlayoutType::PlayNow, &ctx(&t));
        let main: Vec<_> = lines(&out)
            .into_iter()
            .filter(|l| l.starts_with("main"))
            .collect();
        assert_eq!(main.len(), 16);
        assert_eq!(main[14], "main: MIXER 1 COMMIT");
        assert!(main[15].starts_with("main: PLAY 1-10 \"AMB\""));
        assert_eq!(
            out.last().unwrap(),
            &Effect::AutoLoopRestart {
                channel: 1,
                videolayer: 10,
                label: "Opener".into(),
                item_type: "MOVIE",
                delay_seconds: 5
            }
        );
        m.command.auto_loop = false;
        assert_eq!(m.auto_loop_fired(&ctx(&t)), [Effect::AutoLoopStop]);
    }

    #[test]
    fn loop_change_is_sent_only_while_playing() {
        let t = targets();
        let mut m = amb();
        assert!(m.set_looping(true, &ctx(&t)).is_empty());
        m.execute(PlayoutType::PlayNow, &ctx(&t));
        assert_eq!(
            lines(&m.set_looping(false, &ctx(&t)))[0],
            "main: CALL 1-10 LOOP 0"
        );
    }
}
