//! `RundownStopAutoLoopsWidget.cpp`: a panic item that stops every auto-loop.

use super::{mark_used, Context, ControlEffect, Effect, ItemBase};
use crate::PlayoutType;

/// Stop Auto Loops carries nothing beyond the common fields.
#[derive(Debug, Clone, PartialEq)]
pub struct StopAutoLoopsItem {
    /// State every command or item shares.
    pub base: ItemBase,
}

impl StopAutoLoopsItem {
    /// `executeCommand`. Fires at once on Play, Play Now, Update and Next:
    /// "a panic action should not wait on the item delay".
    pub fn execute(&self, kind: PlayoutType, ctx: &Context) -> Vec<Effect> {
        if self.base.disabled {
            return Vec::new();
        }
        match kind {
            PlayoutType::Play | PlayoutType::PlayNow | PlayoutType::Update | PlayoutType::Next => {
                let mut effects = vec![ControlEffect::StopAllAutoLoops.into()];
                mark_used(ctx, &mut effects);
                effects
            }
            _ => Vec::new(),
        }
    }
}
