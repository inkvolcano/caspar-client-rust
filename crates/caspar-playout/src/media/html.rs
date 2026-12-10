//! The HTML page item, from `RundownHtmlWidget.cpp`.
//!
//! All three clears stop the layer: `executeCommand` sends Clear, Clear
//! Video Layer and Clear Channel to `executeStop`, so the item's own clear
//! methods are only reachable from elsewhere. Kept.

use super::transform::TransformData;
use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `HtmlCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlCommand {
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
    /// URL.
    pub url: String,
    /// Transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub transition: String,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Transition direction (`LEFT` or `RIGHT`).
    pub direction: String,
    /// Whether the clip freezes on its first frame when loaded.
    pub freeze_on_load: bool,
    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub use_auto: bool,
    /// MIXER transform applied when the item goes to air.
    pub transform: TransformData,
}

impl Default for HtmlCommand {
    fn default() -> Self {
        HtmlCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            url: String::new(),
            transition: "CUT".into(),
            transition_duration: 0,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            freeze_on_load: false,
            use_auto: false,
            transform: TransformData::default(),
        }
    }
}

/// An HTML producer item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Html {
    /// The item's command: the settings it plays with.
    pub command: HtmlCommand,
    /// Play state.
    pub state: PlayState,
}

impl Html {
    /// Creates a `Html` from the given parts.
    pub fn new(command: HtmlCommand) -> Self {
        Html {
            command,
            ..Default::default()
        }
    }

    fn load_html(&self, channel: i32, freeze_on_load: bool, use_auto: bool) -> String {
        let c = &self.command;
        amcp::load_html(
            channel,
            c.videolayer,
            &c.url,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            freeze_on_load,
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
            PlayoutType::Stop
            | PlayoutType::Clear
            | PlayoutType::ClearVideoLayer
            | PlayoutType::ClearChannel => out.extend(self.execute_stop(ctx)),
            PlayoutType::Play | PlayoutType::Update
                if action == PlayoutType::Update || !c.trigger_on_next =>
            {
                out.extend(schedule_main(ctx, c.channel, c.delay, c.duration))
            }
            PlayoutType::PlayNow => out.extend(self.execute_play(ctx)),
            PlayoutType::Next if c.trigger_on_next => out.extend(self.execute_play(ctx)),
            PlayoutType::PauseResume => out.extend(self.execute_pause(ctx)),
            PlayoutType::Load => out.extend(self.execute_load(ctx)),
            PlayoutType::Preview => out.extend(self.execute_load_preview(ctx)),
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
            amcp::play_html(
                c.channel,
                c.videolayer,
                &c.url,
                &c.transition,
                c.transition_duration,
                &c.tween,
                &c.direction,
                c.use_auto,
            )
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
        let out = ctx.send_each(vec![self.load_html(
            c.channel,
            c.freeze_on_load,
            c.use_auto,
        )]);
        self.state.loaded(self.command.channel);
        out
    }

    /// `executeLoadPreview`: always LOAD (frozen on its first frame) on the
    /// preview channel, never AUTO.
    pub fn execute_load_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.load_html(preview, true, false)])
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

    fn page() -> Html {
        Html::new(HtmlCommand {
            url: "http://x/".into(),
            ..Default::default()
        })
    }

    #[test]
    fn play_load_and_preview() {
        let t = targets();
        let mut h = page();
        assert_eq!(
            lines(&h.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10 [HTML] \"http://x/\" CUT 0 Linear RIGHT"
        );
        assert_eq!(
            lines(&h.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 [HTML] \"http://x/\" CUT 0 Linear RIGHT "
        );
        assert_eq!(
            lines(&h.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: LOAD 2-10 [HTML] \"http://x/\" CUT 0 Linear RIGHT "]
        );
    }

    // difference: playout/html-item-stops-layer-clear-clear
    #[test]
    fn every_clear_is_a_stop() {
        let t = targets();
        let mut h = page();
        for action in [
            PlayoutType::Clear,
            PlayoutType::ClearVideoLayer,
            PlayoutType::ClearChannel,
        ] {
            assert_eq!(lines(&h.execute(action, &ctx(&t)))[0], "main: STOP 1-10");
        }
    }
}
