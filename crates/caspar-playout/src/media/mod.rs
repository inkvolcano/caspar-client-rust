//! Media items: the ones that put something on a layer.
//!
//! One module per item widget. Each holds what the widget reads from its
//! `*Command` when it acts (a plain struct, built from the real command of
//! `caspar-commands` by [`crate::from_commands`]), the play state the widget
//! kept in member variables, and the `execute*` methods of the widget with
//! every Qt and UI part taken out. What is left is what goes to the devices and to the
//! timers, returned as [`Effect`]s.
//!
//! The scheduler and the auto-loop controller live outside: when one of
//! their timers fires, the owner calls the matching `execute_*` method, as
//! the original's signal connections do.

use crate::effect::{Effect, Scheduler};
use crate::takes::Take;
use crate::target::{DeviceTarget, Targets};

pub mod audio;
pub mod clear_output;
pub mod decklink_input;
pub mod fade_to_black;
pub mod file_recorder;
pub mod html;
pub mod image_scroller;
pub mod movie;
pub mod ndi_input;
pub mod print;
pub mod route_channel;
pub mod route_videolayer;
pub mod solid_color;
pub mod still;
pub mod template;
pub mod transform;

/// Everything outside the item that its commands depend on.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// The servers the item can play on.
    pub targets: &'a Targets,
    /// The frame rate of each channel of the item's device, from its
    /// comma-separated channel formats in the database (the format's
    /// `framesPerSecond`, 0 for an unknown format). `None` when the item has
    /// no device selected. A device not in the database has one channel of
    /// rate 0 in the original (an empty string split on commas), so pass
    /// `Some(&[0.0])` for that.
    pub channel_fps: Option<&'a [f64]>,
    /// The `DelayType` setting the widgets read once ("Frames" or
    /// "Milliseconds"); handed through to the scheduler.
    pub delay_type: &'a str,
    /// The "mark used items" setting.
    pub mark_used_items: bool,
    /// The `DurationUnit` setting ("Frames" or "Milliseconds"), which the
    /// still item reads for its progress bar.
    pub duration_unit: &'a str,
    /// The `PreviewFreezeTemplate` setting: a template previews loaded
    /// (frozen before its intro) rather than played.
    pub preview_freeze_template: bool,
}

impl<'a> Context<'a> {
    /// A context with the settings at their defaults: delays and durations
    /// in frames, used items not marked, templates previewed playing.
    pub fn new(targets: &'a Targets, channel_fps: Option<&'a [f64]>) -> Self {
        Context {
            targets,
            channel_fps,
            delay_type: "Frames",
            mark_used_items: false,
            duration_unit: "Frames",
            preview_freeze_template: false,
        }
    }
}

impl Context<'_> {
    /// The gate in front of every scheduled play: the item needs a device,
    /// and its channel must be one of the device's. Returns the frame rate the
    /// scheduler is given, truncated to `int` as the original's parameter is.
    ///
    /// A channel below 1 would index before the list in the original; the
    /// port treats it like a channel past the end and schedules nothing.
    pub fn schedule_fps(&self, channel: i32) -> Option<i32> {
        let rates = self.channel_fps?;
        let index = usize::try_from(channel).ok()?.checked_sub(1)?;
        rates.get(index).map(|fps| *fps as i32)
    }

    /// `RundownWidgetHelper::getChannelFps`: the same lookup as the gate,
    /// as a double, 0 when there is none.
    pub fn channel_fps(&self, channel: i32) -> f64 {
        let Some(rates) = self.channel_fps else {
            return 0.0;
        };
        usize::try_from(channel)
            .ok()
            .and_then(|c| c.checked_sub(1))
            .and_then(|i| rates.get(i).copied())
            .unwrap_or(0.0)
    }

    /// The commands from `build`, sent to the item's device and the shadows.
    pub fn send(&self, build: impl FnMut(&DeviceTarget) -> Vec<String>) -> Vec<Effect> {
        self.targets
            .each(build)
            .into_iter()
            .map(Effect::Send)
            .collect()
    }

    /// The same command to every device.
    pub fn send_each(&self, commands: Vec<String>) -> Vec<Effect> {
        self.send(|_| commands.clone())
    }

    /// The item goes on air: `take` on every device.
    pub(crate) fn play(&self, take: &Take) -> Vec<Effect> {
        self.targets
            .primary
            .iter()
            .chain(&self.targets.shadows)
            .filter(|target| target.connected)
            .map(|target| Effect::Take {
                device: target.name.clone(),
                take: take.clone(),
            })
            .collect()
    }

    /// The commands from `build` for each device's own preview channel.
    pub fn send_preview(&self, build: impl FnMut(i32) -> Vec<String>) -> Vec<Effect> {
        self.targets
            .each_preview(build)
            .into_iter()
            .map(Effect::Send)
            .collect()
    }

    pub(crate) fn schedule_play_and_stop(
        &self,
        scheduler: Scheduler,
        delay: i32,
        duration: i32,
        fps: i32,
    ) -> Effect {
        Effect::SchedulePlayAndStop {
            scheduler,
            delay,
            duration,
            delay_type: self.delay_type.to_string(),
            fps,
        }
    }
}

/// The flags the layer-based widgets keep: whether the item is loaded in the
/// background, playing, or paused.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayState {
    /// Whether it is loaded in the background.
    pub loaded: bool,
    /// The channel it was loaded on (the preview channel for a Load with
    /// the preview redirect).
    pub loaded_channel: i32,
    /// Whether it is paused.
    pub paused: bool,
    /// Whether it is playing.
    pub playing: bool,
}

impl PlayState {
    pub(crate) fn stopped(&mut self) {
        *self = PlayState::default();
    }
    pub(crate) fn started(&mut self) {
        *self = PlayState {
            playing: true,
            ..PlayState::default()
        };
    }
    pub(crate) fn loaded(&mut self, channel: i32) {
        *self = PlayState {
            loaded: true,
            loaded_channel: channel,
            ..PlayState::default()
        };
    }

    /// Whether a Play on `channel` can take what was loaded: only on the
    /// channel the Load went to. The original keeps a bare `loaded` flag, so
    /// a Load on the preview channel followed by a Play on program sent a
    /// bare `PLAY` to an empty program layer (C++ known issue 74).
    pub(crate) fn loaded_on(&self, channel: i32) -> bool {
        self.loaded && self.loaded_channel == channel
    }
}

/// How an item resumes from pause: most send RESUME, the still, solid colour
/// and fade-to-black items send PLAY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResumeWith {
    Resume,
    Play,
}

/// The transport steps most items share, each as the widgets write it.
pub(crate) mod layer {
    use super::*;
    use caspar_amcp::commands as amcp;

    pub fn stop(ctx: &Context, channel: i32, videolayer: i32) -> Vec<Effect> {
        ctx.send_each(vec![amcp::stop(channel, videolayer)])
    }

    /// `executePause`: nothing unless playing; toggles the paused flag.
    pub fn pause(
        ctx: &Context,
        state: &mut PlayState,
        channel: i32,
        videolayer: i32,
        resume: ResumeWith,
    ) -> Vec<Effect> {
        if !state.playing {
            return Vec::new();
        }
        let command = if state.paused {
            match resume {
                ResumeWith::Resume => amcp::resume(channel, videolayer),
                ResumeWith::Play => amcp::play(channel, videolayer),
            }
        } else {
            amcp::pause(channel, videolayer)
        };
        let out = ctx.send_each(vec![command]);
        state.paused = !state.paused;
        out
    }

    pub fn clear_videolayer(ctx: &Context, channel: i32, videolayer: i32) -> Vec<Effect> {
        ctx.send_each(vec![amcp::clear_videolayer(channel, videolayer)])
    }

    pub fn clear_channel(ctx: &Context, channel: i32) -> Vec<Effect> {
        ctx.send_each(vec![
            amcp::clear_channel(channel),
            amcp::clear_mixer_channel(channel),
        ])
    }

    /// The `PLAY c-l` an item sends instead of its content when it was
    /// loaded first.
    pub fn play_loaded(channel: i32, videolayer: i32) -> String {
        amcp::play(channel, videolayer)
    }
}

/// Where the usual scheduled play lands: the gate, then `schedulePlayAndStop`
/// on the main scheduler with the item's delay and duration.
pub(crate) fn schedule_main(ctx: &Context, channel: i32, delay: i32, duration: i32) -> Vec<Effect> {
    if delay < 0 {
        return Vec::new();
    }
    match ctx.schedule_fps(channel) {
        Some(fps) => vec![ctx.schedule_play_and_stop(Scheduler::Main, delay, duration, fps)],
        None => Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::effect;

    pub fn targets() -> Targets {
        Targets {
            primary: Some(DeviceTarget::new("main", true, 2)),
            shadows: vec![
                DeviceTarget::new("off", false, 3),
                DeviceTarget::new("backup", true, 0),
            ],
        }
    }

    pub const FPS: [f64; 2] = [25.0, 29.97];

    pub fn ctx(targets: &Targets) -> Context<'_> {
        Context::new(targets, Some(&FPS))
    }

    /// The commands sent, each as "device: text".
    pub fn lines(effects: &[Effect]) -> Vec<String> {
        effect::sent(effects)
            .into_iter()
            .map(|(d, c)| format!("{d}: {c}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    // difference: playout/scheduler-s-frame-rate-parameter-int
    // difference: playout/scheduler-s-frame-rate-int-29
    // difference: playout/channel-below-1-treated-like-channel
    // difference: playout/channel-below-1
    #[test]
    fn schedule_gate_needs_a_device_and_a_channel_it_has() {
        let t = targets();
        let c = ctx(&t);
        assert_eq!(c.schedule_fps(1), Some(25));
        // 29.97 goes to the scheduler as an int.
        assert_eq!(c.schedule_fps(2), Some(29));
        assert_eq!(c.schedule_fps(3), None);
        assert_eq!(c.schedule_fps(0), None);
        let none = Context {
            channel_fps: None,
            ..c
        };
        assert_eq!(none.schedule_fps(1), None);
    }

    #[test]
    fn negative_delay_schedules_nothing() {
        let t = targets();
        assert!(schedule_main(&ctx(&t), 1, -1, 0).is_empty());
        assert_eq!(schedule_main(&ctx(&t), 1, 0, 0).len(), 1);
    }
}
