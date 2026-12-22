//! The solid colour item, from `RundownSolidColorWidget.cpp` and
//! `SolidColorCommand::getPremultipliedColor`.

use super::{layer, Context, PlayState, ResumeWith};
use crate::effect::{Effect, Scheduler};
use crate::takes::Take;
use crate::PlayoutType;
use caspar_amcp::commands as amcp;

/// The fields of `SolidColorCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidColorCommand {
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
    /// Colour.
    pub color: String,
    /// Transition type (`CUT`, `MIX`, `PUSH`, ...).
    pub transition: String,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Transition direction (`LEFT` or `RIGHT`).
    pub direction: String,
    /// Whether the clip is loaded with `AUTO`, to play when the current one ends.
    pub use_auto: bool,
}

impl Default for SolidColorCommand {
    fn default() -> Self {
        SolidColorCommand {
            channel: 1,
            videolayer: 10,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            color: "#FF000000".into(),
            transition: "CUT".into(),
            transition_duration: 0,
            tween: "Linear".into(),
            direction: "RIGHT".into(),
            use_auto: false,
        }
    }
}

/// A solid colour item as it plays out: its command and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SolidColor {
    /// The item's command: the settings it plays with.
    pub command: SolidColorCommand,
    /// Play state.
    pub state: PlayState,
}

impl SolidColor {
    /// Creates a `SolidColor` from the given parts.
    pub fn new(command: SolidColorCommand) -> Self {
        SolidColor {
            command,
            ..Default::default()
        }
    }

    /// The colour as sent.
    fn color(&self) -> String {
        premultiplied_color(&self.command.color)
    }

    /// `executeCommand`. Load is scheduled like Play (the explicit Load
    /// branch after it is never reached), and Next plays whether or not
    /// trigger-on-next is set. Kept.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        if c.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Stop => self.execute_stop(ctx),
            PlayoutType::Play | PlayoutType::Load
                if action == PlayoutType::Load || !c.trigger_on_next =>
            {
                super::schedule_main(ctx, c.channel, c.delay, c.duration)
            }
            PlayoutType::PlayNow | PlayoutType::Next => self.execute_play(ctx),
            PlayoutType::PauseResume => layer::pause(
                ctx,
                &mut self.state,
                c.channel,
                c.videolayer,
                ResumeWith::Play,
            ),
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => self.execute_clear_videolayer(ctx),
            PlayoutType::ClearChannel => self.execute_clear_channel(ctx),
            PlayoutType::Preview => self.execute_load_preview(ctx),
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

    /// `executePlay`. No embedded transform on this item.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.state.loaded_on(c.channel) {
            layer::play_loaded(c.channel, c.videolayer)
        } else {
            amcp::play_color(
                c.channel,
                c.videolayer,
                &self.color(),
                &c.transition,
                c.transition_duration,
                &c.tween,
                &c.direction,
                c.use_auto,
            )
        };
        let mut out = ctx.play(&Take::plain(c.channel, c.videolayer, content));
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.state.started();
        out
    }

    /// `executePause`: resumes with PLAY.
    pub fn execute_pause(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        layer::pause(
            ctx,
            &mut self.state,
            c.channel,
            c.videolayer,
            ResumeWith::Play,
        )
    }

    /// `executeLoad`; only reachable directly, see [`execute`](Self::execute).
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let out = ctx.send_each(vec![
            self.load_color(self.command.channel, self.command.use_auto)
        ]);
        self.state.loaded(self.command.channel);
        out
    }

    fn load_color(&self, channel: i32, use_auto: bool) -> String {
        let c = &self.command;
        amcp::load_color(
            channel,
            c.videolayer,
            &self.color(),
            &c.transition,
            c.transition_duration,
            &c.tween,
            &c.direction,
            use_auto,
        )
    }

    /// `executeLoadPreview`: loads (LOADBG, never AUTO) on the preview channels.
    pub fn execute_load_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        ctx.send_preview(|preview| vec![self.load_color(preview, false)])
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

/// `QString::toInt(nullptr, 16)` on a two-character slice: surrounding
/// ASCII whitespace allowed (not other Unicode spaces), an optional sign and
/// `0x`, and 0 for anything else. Qt parses a C string here, so the text
/// ends at a NUL.
fn hex_to_int(text: &str) -> i32 {
    let text = text.split('\0').next().unwrap_or("");
    let t = text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'));
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
        .unwrap_or(digits);
    match i32::from_str_radix(digits, 16) {
        Ok(v) if !digits.starts_with(['+', '-']) => {
            if negative {
                -v
            } else {
                v
            }
        }
        _ => 0,
    }
}

/// `QString::arg(int, 2, 16, '0')`: lower-case hex, at least two wide, the
/// zeros after a minus sign.
fn hex2(value: i32) -> String {
    let digits = format!("{:x}", value.unsigned_abs());
    if value < 0 {
        format!("-{digits:0>1}")
    } else {
        format!("{digits:0>2}")
    }
}

/// `SolidColorCommand::getPremultipliedColor`: the stored colour (`#AARRGGBB`
/// or `#RRGGBB`) with red, green and blue multiplied by alpha, as CasparCG's
/// colour producer expects, written `#aarrggbb`.
pub fn premultiplied_color(color: &str) -> String {
    // QString::length and mid count UTF-16 units: a character outside the
    // BMP is two, and a slice holding half of one reads as no number.
    let hex: Vec<u16> = color
        .encode_utf16()
        .filter(|u| *u != u16::from(b'#'))
        .collect();
    let mid = |from: usize| -> String {
        String::from_utf16_lossy(&hex[from.min(hex.len())..(from + 2).min(hex.len())])
    };
    let (alpha, red, green, blue) = if hex.len() >= 8 {
        (
            hex_to_int(&mid(0)),
            hex_to_int(&mid(2)),
            hex_to_int(&mid(4)),
            hex_to_int(&mid(6)),
        )
    } else {
        (
            255,
            hex_to_int(&mid(0)),
            hex_to_int(&mid(2)),
            hex_to_int(&mid(4)),
        )
    };
    format!(
        "#{}{}{}{}",
        hex2(alpha),
        hex2(red * alpha / 255),
        hex2(green * alpha / 255),
        hex2(blue * alpha / 255)
    )
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn color_text_is_read_as_qt_reads_it() {
        // Qt 6.4 through oracle/playout (tests/differential.rs found these):
        // toInt(16) ends at a NUL, and lengths count UTF-16 units.
        assert_eq!(premultiplied_color("A01\0"), "#ffa00100");
        assert_eq!(premultiplied_color("dmZ44\0"), "#ff000004");
        assert_eq!(premultiplied_color("\u{10000}Green\u{a1}"), "#00000000");
        assert_eq!(premultiplied_color("\u{2003}as"), "#ff000000");
    }

    // difference: playout/solid-colour-fade-black-items-schedule
    #[test]
    fn load_is_scheduled_and_next_always_plays() {
        let t = targets();
        let mut i = SolidColor::new(SolidColorCommand::default());
        assert!(matches!(
            i.execute(PlayoutType::Load, &ctx(&t))[..],
            [Effect::SchedulePlayAndStop { .. }]
        ));
        i.command.trigger_on_next = true;
        assert!(i.execute(PlayoutType::Play, &ctx(&t)).is_empty());
        assert!(matches!(
            i.execute(PlayoutType::Load, &ctx(&t))[..],
            [Effect::SchedulePlayAndStop { .. }]
        ));
        i.command.trigger_on_next = false;
        assert_eq!(lines(&i.execute(PlayoutType::Next, &ctx(&t))).len(), 2);
        assert_eq!(
            lines(&i.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PAUSE 1-10"
        );
        assert_eq!(
            lines(&i.execute(PlayoutType::PauseResume, &ctx(&t)))[0],
            "main: PLAY 1-10"
        );
    }

    #[test]
    fn colour_is_premultiplied() {
        assert_eq!(premultiplied_color("#FF000000"), "#ff000000");
        assert_eq!(premultiplied_color("#80FFFFFF"), "#80808080");
        assert_eq!(premultiplied_color("#00FF00"), "#ff00ff00");
        assert_eq!(premultiplied_color("bad"), "#ffba0d00");
        assert_eq!(premultiplied_color(""), "#ff000000");
    }

    #[test]
    fn play_and_preview_send_the_premultiplied_colour() {
        let t = targets();
        let mut s = SolidColor::new(SolidColorCommand {
            color: "#80FF0000".into(),
            ..Default::default()
        });
        assert_eq!(
            lines(&s.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: PLAY 1-10 \"#80800000\" CUT 0 Linear RIGHT"
        );
        assert_eq!(
            lines(&s.execute(PlayoutType::Preview, &ctx(&t))),
            ["main: LOADBG 2-10 \"#80800000\" CUT 0 Linear RIGHT "]
        );
    }
}
