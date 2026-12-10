//! `RundownPlayoutCommandWidget.cpp`: an item that presses one of the
//! rundown's own playout keys, or jumps to the top or bottom.

use super::{mark_used, schedule_ms, Context, ControlEffect, Effect, ItemBase};
use crate::PlayoutType;

/// A function key, F1 to F12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionKey(pub u8);

/// The `ExecutePlayoutCommandEvent(QEvent::KeyPress, key, modifiers)` the
/// item fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayoutKey {
    /// Key.
    pub key: FunctionKey,
    /// Whether Shift is held with it.
    pub shift: bool,
}

/// The fields `PlayoutCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayoutCommandItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// A `Playout::toString` name, or `"Go to Top"` / `"Go to Bottom"`.
    pub playout_command: String,
}

/// The key the rundown binds to each action.
pub fn key_for(kind: PlayoutType) -> PlayoutKey {
    let (f, shift) = match kind {
        PlayoutType::Stop => (1, false),
        PlayoutType::Play => (2, false),
        PlayoutType::PlayNow => (2, true),
        PlayoutType::Load => (3, false),
        PlayoutType::PauseResume => (4, false),
        PlayoutType::Next => (5, false),
        PlayoutType::Update => (6, false),
        PlayoutType::Invoke => (7, false),
        PlayoutType::Preview => (8, false),
        PlayoutType::Clear => (10, false),
        PlayoutType::ClearVideoLayer => (11, false),
        PlayoutType::ClearChannel => (12, false),
    };
    PlayoutKey {
        key: FunctionKey(f),
        shift,
    }
}

impl PlayoutCommandItem {
    /// `executeCommand`. Only Play and Play Now do anything, and both go
    /// through the scheduler: Play after the item's delay, Play Now after 0.
    /// There is no device gate and the stop timer is not connected.
    pub fn execute(&self, kind: PlayoutType) -> Vec<Effect> {
        if self.base.disabled {
            return Vec::new();
        }
        match kind {
            PlayoutType::Play if self.base.delay < 0 => Vec::new(),
            PlayoutType::Play => vec![schedule_ms(self.base.delay)],
            PlayoutType::PlayNow => vec![schedule_ms(0)],
            _ => Vec::new(),
        }
    }

    /// `executePlay`, run by the play timer.
    pub fn execute_play(&self, ctx: &Context) -> Vec<Effect> {
        let text = self.playout_command.as_str();
        let event = match text {
            "Go to Top" => Some(ControlEffect::RundownGoTo { bottom: false }),
            "Go to Bottom" => Some(ControlEffect::RundownGoTo { bottom: true }),
            _ => text
                .parse::<PlayoutType>()
                .ok()
                .map(key_for)
                .map(ControlEffect::ExecutePlayoutCommand),
        };
        let mut effects: Vec<Effect> = event.into_iter().map(Effect::from).collect();
        mark_used(ctx, &mut effects);
        effects
    }
}
