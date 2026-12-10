//! The print (snapshot) item, from `RundownPrintWidget.cpp`: one IMAGE
//! consumer that writes the channel to a file.

use super::Context;
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `PrintCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintCommand {
    /// Channel on the server.
    pub channel: i32,
    /// Delay before the item fires.
    pub delay: i32,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
    /// Output.
    pub output: String,
}

impl Default for PrintCommand {
    fn default() -> Self {
        PrintCommand {
            channel: 1,
            delay: 0,
            disabled: false,
            output: "Snapshot".into(),
        }
    }
}

/// A print (channel snapshot) item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Print {
    /// The item's command: the settings it plays with.
    pub command: PrintCommand,
}

impl Print {
    /// Creates a `Print` from the given parts.
    pub fn new(command: PrintCommand) -> Self {
        Print { command }
    }

    /// `executeCommand`: Play and Update schedule the snapshot after the
    /// delay with no duration; stop and the clears only cancel it.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop
            | PlayoutType::Clear
            | PlayoutType::ClearVideoLayer
            | PlayoutType::ClearChannel => self.execute_stop(),
            PlayoutType::Play | PlayoutType::Update => {
                super::schedule_main(ctx, c.channel, c.delay, 0)
            }
            PlayoutType::PlayNow => self.execute_play(ctx),
            _ => Vec::new(),
        }
    }

    /// Runs the item's stop action and returns the effects to carry out.
    pub fn execute_stop(&mut self) -> Vec<Effect> {
        vec![Effect::Cancel(Scheduler::Main)]
    }

    /// Runs the item's play action and returns the effects to carry out.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = ctx.send_each(vec![amcp::print(
            self.command.channel,
            &self.command.output,
        )]);
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn snapshot_now_or_scheduled_without_duration() {
        let t = targets();
        let mut p = Print::new(PrintCommand {
            delay: 5,
            ..Default::default()
        });
        assert_eq!(
            lines(&p.execute(PlayoutType::PlayNow, &ctx(&t))),
            [
                "main: ADD 1 IMAGE \"Snapshot\"",
                "backup: ADD 1 IMAGE \"Snapshot\""
            ]
        );
        assert_eq!(
            p.execute(PlayoutType::Update, &ctx(&t)),
            [Effect::SchedulePlayAndStop {
                scheduler: Scheduler::Main,
                delay: 5,
                duration: 0,
                delay_type: "Frames".into(),
                fps: 25
            }]
        );
        assert_eq!(
            p.execute(PlayoutType::ClearChannel, &ctx(&t)),
            [Effect::Cancel(Scheduler::Main)]
        );
    }
}
