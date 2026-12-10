//! `RundownGpiOutputWidget.cpp`: pulse a GPO port on the GPI box.

use super::{mark_used, trigger_execute, Context, ControlEffect, Effect, ItemBase};
use crate::effect::Scheduler;
use crate::PlayoutType;

/// The fields `GpiOutputCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct GpiOutputItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// GPO port.
    pub gpo_port: i32,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
}

impl GpiOutputItem {
    /// `executeCommand`. `gpi_connected` is
    /// `GpiManager::getGpiDevice()->isConnected()`, which gates the delayed
    /// play only; Play Now pulses regardless.
    pub fn execute(&self, kind: PlayoutType, ctx: &Context, gpi_connected: bool) -> Vec<Effect> {
        trigger_execute(
            &self.base,
            self.trigger_on_next,
            kind,
            || gpi_connected,
            || self.execute_play(ctx),
            || self.execute_stop(),
        )
    }

    /// `executePlay`.
    pub fn execute_play(&self, ctx: &Context) -> Vec<Effect> {
        let mut effects = vec![ControlEffect::GpoTrigger {
            port: self.gpo_port,
        }
        .into()];
        mark_used(ctx, &mut effects);
        effects
    }

    /// `executeStop`: only cancels the timers.
    pub fn execute_stop(&self) -> Vec<Effect> {
        vec![Effect::Cancel(Scheduler::Main)]
    }
}
