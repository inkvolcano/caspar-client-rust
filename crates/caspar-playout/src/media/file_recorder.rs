//! The file recorder item, from `RundownFileRecorderWidget.cpp`: a FILE
//! consumer added on play and removed on stop. The consumer's index is the
//! CRC-16 of the file name, so stop finds the one play started.

use super::{schedule_main, Context};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `FileRecorderCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRecorderCommand {
    /// Channel on the server.
    pub channel: i32,
    /// Delay before the item fires.
    pub delay: i32,
    /// Duration of the item.
    pub duration: i32,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
    /// The file name.
    pub output: String,
    /// The ffmpeg arguments sent after the name.
    pub preset: String,
    /// Whether the alpha channel is kept.
    pub with_alpha: bool,
}

impl Default for FileRecorderCommand {
    fn default() -> Self {
        FileRecorderCommand {
            channel: 1,
            delay: 0,
            duration: 0,
            disabled: false,
            output: "Output.mxf".into(),
            preset: caspar_common::global::file_recorder::DEFAULT_PRESET.into(),
            with_alpha: false,
        }
    }
}

/// A file recorder item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileRecorder {
    /// The item's command: the settings it plays with.
    pub command: FileRecorderCommand,
    /// Whether the row shows its time as recording (red):
    /// `widgetOscTime->setRecording`, on from `executePlay`, off from
    /// `executeStop`, whether or not the server was connected.
    pub recording: bool,
}

impl FileRecorder {
    /// Creates a `FileRecorder` from the given parts.
    pub fn new(command: FileRecorderCommand) -> Self {
        FileRecorder {
            command,
            recording: false,
        }
    }

    /// `executeCommand`: every clear stops the recording.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop
            | PlayoutType::Clear
            | PlayoutType::ClearVideoLayer
            | PlayoutType::ClearChannel => self.execute_stop(ctx),
            PlayoutType::Play => schedule_main(ctx, c.channel, c.delay, c.duration),
            PlayoutType::PlayNow => self.execute_play(ctx),
            _ => Vec::new(),
        }
    }

    /// Runs the item's stop action and returns the effects to carry out.
    pub fn execute_stop(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = vec![Effect::Cancel(Scheduler::Main)];
        out.extend(ctx.send_each(vec![amcp::stop_file_recorder(
            self.command.channel,
            &self.command.output,
        )]));
        self.recording = false;
        out
    }

    /// Runs the item's play action and returns the effects to carry out.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let mut out = ctx.send_each(vec![amcp::start_file_recorder(
            c.channel,
            &c.output,
            &c.preset,
            c.with_alpha,
        )]);
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.recording = true;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn start_and_stop_address_the_same_consumer() {
        let t = targets();
        let mut r = FileRecorder::new(FileRecorderCommand {
            output: "rec.mov".into(),
            preset: "-codec:v prores".into(),
            with_alpha: true,
            ..Default::default()
        });
        let index = amcp::file_recorder_index("rec.mov");
        assert_eq!(
            lines(&r.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            format!("main: ADD 1-{index} FILE \"rec.mov\" -codec:v prores SEPARATE_KEY")
        );
        for action in [
            PlayoutType::Stop,
            PlayoutType::Clear,
            PlayoutType::ClearChannel,
        ] {
            assert_eq!(
                lines(&r.execute(action, &ctx(&t)))[0],
                format!("main: REMOVE 1-{index} FILE")
            );
        }
        assert!(r.execute(PlayoutType::Load, &ctx(&t)).is_empty());
    }

    #[test]
    fn play_and_stop_turn_the_recording_time_red_and_back() {
        let t = targets();
        let mut r = FileRecorder::default();
        assert!(!r.recording);
        r.execute(PlayoutType::PlayNow, &ctx(&t));
        assert!(r.recording, "executePlay: setRecording(true)");
        // Load does nothing to it; a clear stops it.
        r.execute(PlayoutType::Load, &ctx(&t));
        assert!(r.recording);
        r.execute(PlayoutType::ClearVideoLayer, &ctx(&t));
        assert!(!r.recording, "executeStop: setRecording(false)");
        // A disabled row does not run executeCommand at all.
        r.execute(PlayoutType::PlayNow, &ctx(&t));
        r.command.disabled = true;
        r.execute(PlayoutType::Stop, &ctx(&t));
        assert!(r.recording);
    }
}
