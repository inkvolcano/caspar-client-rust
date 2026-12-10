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

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlCommand {
    pub channel: i32,
    pub videolayer: i32,
    pub delay: i32,
    pub duration: i32,
    pub disabled: bool,
    pub trigger_on_next: bool,
    pub url: String,
    pub transition: String,
    pub transition_duration: i32,
    pub tween: String,
    pub direction: String,
    pub freeze_on_load: bool,
    pub use_auto: bool,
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
            transition_duration: 1,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            freeze_on_load: false,
            use_auto: false,
            transform: TransformData::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Html {
    pub command: HtmlCommand,
    pub state: PlayState,
}

impl Html {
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
        let out = ctx.send_each(vec![self.load_html(
            c.channel,
            c.freeze_on_load,
            c.use_auto,
        )]);
        self.state.loaded();
        out
    }

    /// `executeLoadPreview`: always LOAD (frozen on its first frame) on the
    /// preview channel, never AUTO.
    pub fn execute_load_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.load_html(preview, true, false)])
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
            "main: PLAY 1-10 [HTML] \"http://x/\" CUT 1 Linear RIGHT"
        );
        assert_eq!(
            lines(&h.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 [HTML] \"http://x/\" CUT 1 Linear RIGHT "
        );
        assert_eq!(
            lines(&h.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: LOAD 2-10 [HTML] \"http://x/\" CUT 1 Linear RIGHT "]
        );
    }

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
