//! The DeckLink input item, from `RundownDeckLinkInputWidget.cpp`.

use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::takes::Take;
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `DeckLinkInputCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct DeckLinkInputCommand {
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
    /// The DeckLink card number.
    pub device: i32,
    /// Format.
    pub format: String,
}

impl Default for DeckLinkInputCommand {
    fn default() -> Self {
        DeckLinkInputCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            device: 2,
            format: "PAL".into(),
        }
    }
}

/// A DeckLink input item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeckLinkInput {
    /// The item's command: the settings it plays with.
    pub command: DeckLinkInputCommand,
    /// Play state.
    pub state: PlayState,
}

impl DeckLinkInput {
    /// Creates a `DeckLinkInput` from the given parts.
    pub fn new(command: DeckLinkInputCommand) -> Self {
        DeckLinkInput {
            command,
            ..Default::default()
        }
    }

    /// `executeCommand`. Play is always scheduled (no trigger-on-next), and
    /// Next, Update, Invoke and Preview do nothing.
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

    /// `executePlay`.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded_on(c.channel) {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            amcp::play_device_input(c.channel, c.videolayer, c.device, &c.format)
        };
        let mut out = ctx.play(&Take::plain(c.channel, c.videolayer, content));
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        out
    }

    /// `executeLoad`.
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let out = ctx.send_each(vec![amcp::load_device_input(
            c.channel,
            c.videolayer,
            c.device,
            &c.format,
        )]);
        self.state.loaded(self.command.channel);
        out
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

    #[test]
    fn play_load_and_bare_play_after_load() {
        let t = targets();
        let mut d = DeckLinkInput::new(DeckLinkInputCommand::default());
        assert_eq!(
            lines(&d.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10 DECKLINK DEVICE 2 FORMAT PAL"
        );
        assert_eq!(
            lines(&d.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 DECKLINK DEVICE 2 FORMAT PAL"
        );
        assert_eq!(
            lines(&d.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
        assert_eq!(
            lines(&d.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-10"
        );
        assert!(d.execute(PlayoutType::Next, &ctx(&t)).is_empty());
    }
}
