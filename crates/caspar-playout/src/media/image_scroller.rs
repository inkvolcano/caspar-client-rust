//! The image scroller item, from `RundownImageScrollerWidget.cpp`.

use super::transform::TransformData;
use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

#[derive(Debug, Clone, PartialEq)]
pub struct ImageScrollerCommand {
    pub channel: i32,
    pub videolayer: i32,
    pub delay: i32,
    pub duration: i32,
    pub disabled: bool,
    pub image_scroller_name: String,
    pub blur: i32,
    pub speed: i32,
    pub premultiply: bool,
    pub progressive: bool,
    pub transform: TransformData,
}

impl Default for ImageScrollerCommand {
    fn default() -> Self {
        ImageScrollerCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            image_scroller_name: String::new(),
            blur: 0,
            speed: 8,
            premultiply: false,
            progressive: false,
            transform: TransformData::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImageScroller {
    pub command: ImageScrollerCommand,
    pub state: PlayState,
}

impl ImageScroller {
    pub fn new(command: ImageScrollerCommand) -> Self {
        ImageScroller {
            command,
            ..Default::default()
        }
    }

    /// `executeCommand`. No trigger-on-next, Next, Update or Preview here.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop => self.execute_stop(ctx),
            PlayoutType::Play => schedule_main(ctx, c.channel, c.delay, c.duration),
            PlayoutType::PlayNow => self.execute_play(ctx),
            PlayoutType::PauseResume => layer::pause(
                ctx,
                &mut self.state,
                c.channel,
                c.videolayer,
                ResumeWith::Resume,
            ),
            PlayoutType::Load => self.execute_load(ctx),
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

    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            amcp::play_image_scroll(
                c.channel,
                c.videolayer,
                &c.image_scroller_name,
                c.blur,
                c.speed,
                c.premultiply,
                c.progressive,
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

    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let out = ctx.send_each(vec![amcp::load_image_scroll(
            c.channel,
            c.videolayer,
            &c.image_scroller_name,
            c.blur,
            c.speed,
            c.premultiply,
            c.progressive,
        )]);
        self.state.loaded();
        out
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
    fn play_load_and_ignored_actions() {
        let t = targets();
        let mut s = ImageScroller::new(ImageScrollerCommand {
            image_scroller_name: "CRAWL".into(),
            premultiply: true,
            ..Default::default()
        });
        assert_eq!(
            lines(&s.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10 \"CRAWL\" BLUR 0 SPEED 8 PREMULTIPLY "
        );
        assert_eq!(
            lines(&s.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 \"CRAWL\" BLUR 0 SPEED 8 PREMULTIPLY "
        );
        for action in [
            PlayoutType::Next,
            PlayoutType::Update,
            PlayoutType::Preview,
            PlayoutType::Invoke,
        ] {
            assert!(s.execute(action, &ctx(&t)).is_empty());
        }
        assert!(matches!(
            s.execute(PlayoutType::Play, &ctx(&t))[..],
            [Effect::SchedulePlayAndStop { .. }]
        ));
    }
}
