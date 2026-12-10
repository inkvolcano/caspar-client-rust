//! The `executeCommand` the eighteen mixer widgets share.
//!
//! The widgets are copies of one another (`RundownOpacityWidget.cpp` is the
//! clearest), differing only in the points [`MixerItem`] lets an item
//! override. Every override is the original's, and is commented in the item
//! that makes it.

use super::fanout;
use super::{mark_used, Context, Effect, ItemBase};
use crate::effect::Scheduler;
use crate::target::Targets;
use crate::PlayoutType;

/// What a Stop, Clear, Clear Video Layer or Clear Channel runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// `executeStop`: cancel the timers, then send [`MixerItem::stop`].
    Stop,
    /// `executeClearVideolayer`: cancel, then `MIXER c-l CLEAR`.
    ClearVideolayer,
    /// `executeClearChannel`: cancel, then `CLEAR c` and `MIXER c CLEAR`.
    ClearChannel,
}

/// What every MIXER item (fill, opacity, levels, ...) has in common.
pub trait MixerItem {
    /// The state every command or item shares.
    fn base(&self) -> &ItemBase;

    /// `Some(getTriggerOnNext())` for the widgets that have the box (Anchor,
    /// Fill, Opacity, Perspective, Rotation). Those answer Next, and do not
    /// schedule on Play while it is ticked.
    fn trigger_on_next(&self) -> Option<bool> {
        None
    }

    /// Whether Load schedules the item like Play does. Commit, Reset and
    /// Volume answer only Play and Update.
    fn plays_on_load(&self) -> bool {
        true
    }

    /// The duration handed to `schedulePlayAndStop`. Grid and Reset pass 0.
    fn scheduled_duration(&self) -> i32 {
        self.base().duration
    }

    /// `executePlay`'s commands for the item's own server, on `channel`
    /// (the item's channel, or a server's preview channel).
    fn play(&self, channel: i32) -> Vec<String>;

    /// `executePlay`'s commands for a shadow server. The same as [`play`]
    /// except where the original passes something else.
    ///
    /// [`play`]: MixerItem::play
    fn play_shadow(&self, channel: i32) -> Vec<String> {
        self.play(channel)
    }

    /// Whether Preview does anything. Reset and Volume have no
    /// `executePlayPreview`.
    fn has_preview(&self) -> bool {
        true
    }

    /// `executePlayPreview`: each server's own preview channel.
    fn preview(&self, targets: &Targets) -> Vec<Effect> {
        fanout::each_split(
            targets,
            |d| self.preview_on(d.preview_channel, false),
            |d| self.preview_on(d.preview_channel, true),
        )
    }

    #[doc(hidden)]
    fn preview_on(&self, preview_channel: i32, shadow: bool) -> Vec<String> {
        if preview_channel <= 0 {
            Vec::new()
        } else if shadow {
            self.play_shadow(preview_channel)
        } else {
            self.play(preview_channel)
        }
    }

    /// The commands `executeStop` sends after cancelling the timers: the
    /// property set back to its neutral value. Commit and Reset send none.
    fn stop(&self) -> Vec<String>;

    /// Whether the scheduler's stop timer is connected to `executeStop`.
    /// Grid has no `executeStop` and connects only the play timer.
    fn stop_timer_connected(&self) -> bool {
        true
    }

    /// What Stop and Clear run. Grid clears its layers instead.
    fn on_stop(&self) -> Action {
        Action::Stop
    }

    /// What Clear Video Layer runs. Commit and Reset only stop.
    fn on_clear_videolayer(&self) -> Action {
        Action::ClearVideolayer
    }

    /// What Clear Channel runs. Commit and Reset only stop.
    fn on_clear_channel(&self) -> Action {
        Action::ClearChannel
    }

    /// `executeClearVideolayer`'s commands, after the cancel.
    fn clear_videolayer(&self, targets: &Targets) -> Vec<Effect> {
        let b = self.base();
        targets
            .each(|_| {
                vec![caspar_amcp::commands::clear_mixer_videolayer(
                    b.channel,
                    b.videolayer,
                )]
            })
            .into_iter()
            .map(Effect::Send)
            .collect()
    }
}

fn run<T: MixerItem + ?Sized>(item: &T, action: Action, ctx: &Context) -> Vec<Effect> {
    let b = item.base();
    let mut effects = vec![Effect::Cancel(Scheduler::Main)];
    match action {
        Action::Stop => effects.extend(ctx.send(|_| item.stop())),
        Action::ClearVideolayer => effects.extend(item.clear_videolayer(ctx.targets)),
        Action::ClearChannel => effects.extend(ctx.send_each(vec![
            caspar_amcp::commands::clear_channel(b.channel),
            caspar_amcp::commands::clear_mixer_channel(b.channel),
        ])),
    }
    effects
}

/// `executePlay`.
pub fn execute_play<T: MixerItem + ?Sized>(item: &T, ctx: &Context) -> Vec<Effect> {
    let channel = item.base().channel;
    let mut effects = fanout::each_split(
        ctx.targets,
        |_| item.play(channel),
        |_| item.play_shadow(channel),
    );
    mark_used(ctx, &mut effects);
    effects
}

/// What the scheduler's stop timer runs: `executeStop`, where the widget
/// connects it.
pub fn execute_stop<T: MixerItem + ?Sized>(item: &T, ctx: &Context) -> Vec<Effect> {
    if item.stop_timer_connected() {
        run(item, Action::Stop, ctx)
    } else {
        Vec::new()
    }
}

/// The widget's `executeCommand`.
pub fn execute<T: MixerItem + ?Sized>(item: &T, kind: PlayoutType, ctx: &Context) -> Vec<Effect> {
    let b = item.base();
    if b.disabled {
        return Vec::new();
    }
    let ton = item.trigger_on_next();
    match kind {
        PlayoutType::Stop | PlayoutType::Clear => run(item, item.on_stop(), ctx),
        PlayoutType::Play | PlayoutType::Update | PlayoutType::Load
            if (kind != PlayoutType::Play || ton != Some(true))
                && (kind != PlayoutType::Load || item.plays_on_load()) =>
        {
            if b.delay < 0 {
                return Vec::new();
            }
            match ctx.schedule_fps(b.channel) {
                Some(fps) => vec![ctx.schedule_play_and_stop(
                    Scheduler::Main,
                    b.delay,
                    item.scheduled_duration(),
                    fps,
                )],
                None => Vec::new(),
            }
        }
        PlayoutType::PlayNow => execute_play(item, ctx),
        PlayoutType::Next if ton == Some(true) => execute_play(item, ctx),
        PlayoutType::ClearVideoLayer => run(item, item.on_clear_videolayer(), ctx),
        PlayoutType::ClearChannel => run(item, item.on_clear_channel(), ctx),
        PlayoutType::Preview if item.has_preview() => item.preview(ctx.targets),
        _ => Vec::new(),
    }
}

/// Gives a [`MixerItem`] its public `execute`, `execute_play` and
/// `execute_stop`.
macro_rules! mixer_item {
    ($ty:ty) => {
        impl $ty {
            /// The widget's `executeCommand`.
            pub fn execute(
                &self,
                kind: $crate::PlayoutType,
                ctx: &$crate::control::Context,
            ) -> Vec<$crate::Effect> {
                $crate::control::mixer::execute(self, kind, ctx)
            }

            /// `executePlay`, which the scheduler's play timer runs.
            pub fn execute_play(&self, ctx: &$crate::control::Context) -> Vec<$crate::Effect> {
                $crate::control::mixer::execute_play(self, ctx)
            }

            /// What the scheduler's stop timer runs.
            pub fn execute_stop(&self, ctx: &$crate::control::Context) -> Vec<$crate::Effect> {
                $crate::control::mixer::execute_stop(self, ctx)
            }
        }
    };
}
pub(crate) use mixer_item;
