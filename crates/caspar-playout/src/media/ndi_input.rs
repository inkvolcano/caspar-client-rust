//! The NDI input item, from `RundownNdiInputWidget.cpp` and the command rules
//! in `src/Common/NdiInputRules.h`.

use super::{layer, schedule_main, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `NdiInputCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct NdiInputCommand {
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
    /// The NDI source name, as `MACHINE (Source)`.
    pub source: String,
    /// Transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub transition: String,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Transition direction (`LEFT` or `RIGHT`).
    pub direction: String,
    /// Whether the low-bandwidth stream is used.
    pub low_bandwidth: bool,
}

impl Default for NdiInputCommand {
    fn default() -> Self {
        NdiInputCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            source: String::new(),
            transition: "CUT".into(),
            transition_duration: 0,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            low_bandwidth: false,
        }
    }
}

/// An NDI input item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NdiInput {
    /// The item's command: the settings it plays with.
    pub command: NdiInputCommand,
    /// Play state.
    pub state: PlayState,
}

impl NdiInput {
    /// Creates a `NdiInput` from the given parts.
    pub fn new(command: NdiInputCommand) -> Self {
        NdiInput {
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
        // No source and nothing loaded: nothing to play, and no state change.
        if c.source.trim().is_empty() && !self.state.loaded_on(c.channel) {
            return Vec::new();
        }
        let content = if self.state.loaded_on(c.channel) {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            amcp::send_command(&self.ndi_command("PLAY"))
        };
        let mut out = ctx.send_each(vec![content]);
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        out
    }

    /// `executeLoad`.
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.source.trim().is_empty() {
            return Vec::new();
        }
        let out = ctx.send_each(vec![amcp::send_command(&self.ndi_command("LOADBG"))]);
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

impl NdiInput {
    fn ndi_command(&self, verb: &str) -> String {
        let c = &self.command;
        command(
            verb,
            c.channel,
            c.videolayer,
            &c.source,
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            c.low_bandwidth,
        )
    }
}

/// `NdiInputRules::quoted`: AMCP strings are quoted, with a quote or
/// backslash inside escaped.
///
/// This and [`command`] duplicate the header-only rules owned by the common
/// rules port; they move there at merge.
pub fn quoted(source: &str) -> String {
    format!("\"{}\"", source.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `NdiInputRules::command`: verb is PLAY or LOADBG; the transition words
/// are left out when the transition is empty.
#[allow(clippy::too_many_arguments)]
pub fn command(
    verb: &str,
    channel: i32,
    videolayer: i32,
    source: &str,
    transition: &str,
    duration: i32,
    tween: &str,
    direction: &str,
    low_bandwidth: bool,
) -> String {
    let mut text = format!(
        "{verb} {channel}-{videolayer} [NDI] {}",
        quoted(source.trim())
    );
    if !transition.is_empty() {
        text += &format!(" {transition} {duration} {tween} {direction}");
    }
    if low_bandwidth {
        text += " LOW_BANDWIDTH";
    }
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn cam() -> NdiInput {
        NdiInput::new(NdiInputCommand {
            source: " MACHINE (Cam \"1\") ".into(),
            ..Default::default()
        })
    }

    #[test]
    fn play_and_load_send_the_rules_command() {
        let t = targets();
        let mut n = cam();
        n.command.low_bandwidth = true;
        assert_eq!(
            lines(&n.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10 [NDI] \"MACHINE (Cam \\\"1\\\")\" CUT 0 Linear RIGHT LOW_BANDWIDTH"
        );
        assert_eq!(
            lines(&n.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: LOADBG 1-10 [NDI] \"MACHINE (Cam \\\"1\\\")\" CUT 0 Linear RIGHT LOW_BANDWIDTH"
        );
        assert_eq!(
            lines(&n.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
    }

    #[test]
    fn no_source_sends_nothing_unless_loaded() {
        let t = targets();
        let mut n = NdiInput::new(NdiInputCommand {
            source: "  ".into(),
            ..Default::default()
        });
        assert!(n.execute(PlayoutType::PlayNow, &ctx(&t)).is_empty());
        assert!(!n.state.playing);
        assert!(n.execute(PlayoutType::Load, &ctx(&t)).is_empty());
        assert!(!n.state.loaded);
        n.state.loaded(n.command.channel);
        assert_eq!(
            lines(&n.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
    }

    /// The command checks of tools/test-ndiinput.cpp, same wording.
    // difference: playout/ndiinputrules-command-quoted-duplicated-media-ndi
    #[test]
    fn test_ndiinput_commands() {
        let cases = [
            (
                command(
                    "PLAY",
                    2,
                    10,
                    "STUDIO-PC (Camera 1)",
                    "MIX",
                    20,
                    "Linear",
                    "RIGHT",
                    false,
                ),
                "PLAY 2-10 [NDI] \"STUDIO-PC (Camera 1)\" MIX 20 Linear RIGHT",
                "play with a mix",
            ),
            (
                command(
                    "LOADBG",
                    1,
                    20,
                    "STUDIO-PC (Camera 1)",
                    "CUT",
                    1,
                    "Linear",
                    "RIGHT",
                    true,
                ),
                "LOADBG 1-20 [NDI] \"STUDIO-PC (Camera 1)\" CUT 1 Linear RIGHT LOW_BANDWIDTH",
                "load, low bandwidth last",
            ),
            (
                command("PLAY", 1, 10, "  PC (Cam)  ", "", 0, "", "", false),
                "PLAY 1-10 [NDI] \"PC (Cam)\"",
                "no transition: nothing after the name; spaces around the name dropped",
            ),
            (
                command("PLAY", 1, 10, "PC (say \"hi\")", "", 0, "", "", false),
                "PLAY 1-10 [NDI] \"PC (say \\\"hi\\\")\"",
                "a quote inside the name is escaped",
            ),
            (
                quoted("A\\B"),
                "\"A\\\\B\"",
                "a backslash inside the name is escaped",
            ),
        ];
        for (got, want, what) in cases {
            assert_eq!(got, want, "{what}");
        }
    }
}
