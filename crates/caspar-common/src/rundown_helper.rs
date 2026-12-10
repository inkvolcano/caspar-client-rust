//! The pure helpers of `src/Widgets/Rundown/RundownWidgetHelper.h`: the delay
//! and duration texts rundown rows show, timecode parsing and the frame rate
//! of a device's channel.
//!
//! The C++ functions read the `DelayType`, `DurationUnit` and `DurationFormat`
//! settings and the device and format tables from `DatabaseManager` on every
//! call. Here the caller passes those values in, so the functions stay pure;
//! [`DisplaySettings::from_config`] reads the three settings the way the C++
//! does. The badge, style and config-cache parts of the header belong to the
//! rundown view (`caspar-panel-rundown`).
//!
//! Checked against the original by `oracle/rundown_helper/build.sh`.

/// Name of the setting that says whether delays are in milliseconds or frames.
pub const DELAY_TYPE: &str = "DelayType";
/// Name of the setting that says whether durations are in milliseconds or frames.
pub const DURATION_UNIT: &str = "DurationUnit";
/// Name of the setting that picks `Timecode` or human-readable durations.
pub const DURATION_FORMAT: &str = "DurationFormat";

/// `Output::DEFAULT_DELAY_IN_MILLISECONDS`: the unit value meaning
/// milliseconds.
pub const MILLISECONDS: &str = "Milliseconds";
/// `Output::DEFAULT_DELAY_IN_FRAMES`: the only unit value meaning frames.
/// Any other value, the empty one of a database that never chose a unit
/// included, means milliseconds, as the scheduler counts it (nick's
/// decision Q12; the original's row texts counted it as frames, known
/// issue 59).
pub const FRAMES: &str = "Frames";
/// The `DurationFormat` value that selects `hh:mm:ss`.
pub const TIMECODE: &str = "Timecode";

/// The frame rate used when a delay or duration is in frames and the
/// channel's rate is unknown.
pub const FALLBACK_FPS: f64 = 50.0;

const HOURGLASS: &str = "\u{23f3}";
const STOPWATCH: &str = "\u{23f1}";

/// The three settings the delay and duration texts depend on, as the C++
/// reads them on each call (`getConfigurationByName(...).getValue()`, so a
/// missing setting is the empty string).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplaySettings {
    /// `DelayType` (`getDelayUnit()`).
    pub delay_type: String,
    /// `DurationUnit` (`getDurationUnit()`).
    pub duration_unit: String,
    /// `DurationFormat` (`getDurationFormat()`).
    pub duration_format: String,
}

impl DisplaySettings {
    /// Reads the three settings through `value`, which returns a setting's
    /// value by name, or the empty string when there is none.
    pub fn from_config(value: impl Fn(&str) -> String) -> Self {
        Self {
            delay_type: value(DELAY_TYPE),
            duration_unit: value(DURATION_UNIT),
            duration_format: value(DURATION_FORMAT),
        }
    }

    /// `formatDelay(value, delayType, fps)`. (The C++ ignores its `delayType`
    /// argument and reads the setting, so there is no such argument here.)
    pub fn format_delay(&self, value: i32, fps: f64) -> String {
        format_delay(value, &self.delay_type, &self.duration_format, fps)
    }

    /// `formatDuration(value, fps)`.
    pub fn format_duration(&self, value: i32, fps: f64) -> String {
        format_duration(value, &self.duration_unit, &self.duration_format, fps)
    }

    /// `formatSeconds(seconds)`.
    pub fn format_seconds(&self, seconds: f64) -> String {
        format_seconds(seconds, &self.duration_format)
    }
}

/// `static_cast<int>(double)` as the client's x86-64 builds do it: truncation
/// toward zero, and `INT_MIN` (the "integer indefinite" value `cvttsd2si`
/// gives) for NaN and anything outside `int`'s range. Only nonsense input
/// (an infinite or NaN frame rate) gets there.
fn to_int(seconds: f64) -> i32 {
    if !(-2_147_483_648.0..2_147_483_648.0).contains(&seconds) {
        i32::MIN
    } else {
        seconds as i32
    }
}

/// `arg(n, 2, 10, QChar('0'))`: at least two characters, zero-padded. A
/// negative number here is at least two characters already.
fn two_digits(n: i32) -> String {
    format!("{n:02}")
}

/// `formatTimecode(seconds)`: `hh:mm:ss` of the whole seconds, or empty when
/// `seconds` is not above zero.
pub fn format_timecode(seconds: f64) -> String {
    if seconds <= 0.0 {
        return String::new();
    }
    let total = to_int(seconds);
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{}:{}:{}", two_digits(h), two_digits(m), two_digits(s))
}

/// `humanReadableDuration(seconds)`: `0.4s`, `42s`, `3m7s`, `1h5m`, or empty
/// when `seconds` is not above zero.
pub fn human_readable_duration(seconds: f64) -> String {
    if seconds <= 0.0 {
        return String::new();
    }
    if seconds < 1.0 {
        return format!("{}s", qtcompat::fmt_f(seconds, 1));
    }
    let total = to_int(seconds);
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}h{minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m{secs}s")
    } else {
        format!("{secs}s")
    }
}

/// `formatSeconds(seconds)` with the `DurationFormat` setting passed in.
pub fn format_seconds(seconds: f64, duration_format: &str) -> String {
    if seconds <= 0.0 {
        return String::new();
    }
    if duration_format == TIMECODE {
        format_timecode(seconds)
    } else {
        human_readable_duration(seconds)
    }
}

/// A count in `unit` (milliseconds, else frames at `fps`, else at 50 fps) as
/// seconds, the way `formatDelay` and `formatDuration` both do it.
fn to_seconds(value: i32, unit: &str, fps: f64) -> f64 {
    if unit != FRAMES {
        f64::from(value) / 1000.0
    } else {
        let fps = if fps <= 0.0 { FALLBACK_FPS } else { fps };
        f64::from(value) / fps
    }
}

/// `formatDelay(value, _, fps)` with the `DelayType` and `DurationFormat`
/// settings passed in: `⏳ 0` for no delay, else `⏳ ` and the delay.
pub fn format_delay(value: i32, delay_type: &str, duration_format: &str, fps: f64) -> String {
    if value <= 0 {
        return format!("{HOURGLASS} 0");
    }
    let readable = format_seconds(to_seconds(value, delay_type, fps), duration_format);
    if readable.is_empty() {
        format!("{HOURGLASS} 0")
    } else {
        format!("{HOURGLASS} {readable}")
    }
}

/// `formatDuration(value, fps)` with the `DurationUnit` and `DurationFormat`
/// settings passed in: `⏱ -` for no duration, else `⏱ ` and the duration.
pub fn format_duration(value: i32, duration_unit: &str, duration_format: &str, fps: f64) -> String {
    if value <= 0 {
        return format!("{STOPWATCH} -");
    }
    let readable = format_seconds(to_seconds(value, duration_unit, fps), duration_format);
    if readable.is_empty() {
        format!("{STOPWATCH} -")
    } else {
        format!("{STOPWATCH} {readable}")
    }
}

/// `QString::toDouble()` without `ok`: 0 when the text is not a number.
fn to_double_or_zero(text: &str) -> f64 {
    qtcompat::to_double_or_zero(text)
}

/// `timecodeToSeconds(timecode)`: hours, minutes and seconds of
/// `hh:mm:ss:ff`, `hh:mm:ss.ff` or `hh:mm:ss;ff` (frames ignored), 0 when
/// there are fewer than three fields. A field that is not a number counts
/// as 0.
pub fn timecode_to_seconds(timecode: &str) -> f64 {
    let parts: Vec<&str> = timecode.split([':', '.', ';']).collect();
    if parts.len() < 3 {
        return 0.0;
    }
    to_double_or_zero(parts[0]) * 3600.0
        + to_double_or_zero(parts[1]) * 60.0
        + to_double_or_zero(parts[2])
}

/// `getChannelFps(deviceName, channel)`: the frame rate of `channel` (from 1)
/// of the named device, or 0 when the name is empty, the channel is below 1
/// or past the device's channel formats, or the rate is not a number.
///
/// `channel_formats` returns the device's `ChannelFormats` column (a comma
/// list of format names; empty for an unknown device) and
/// `frames_per_second` a format's `FramesPerSecond` column (empty for an
/// unknown format), as the database lookups the C++ makes.
pub fn channel_fps(
    device_name: &str,
    channel: i32,
    channel_formats: impl FnOnce(&str) -> String,
    frames_per_second: impl FnOnce(&str) -> String,
) -> f64 {
    if device_name.is_empty() || channel <= 0 {
        return 0.0;
    }
    let formats = channel_formats(device_name);
    let formats: Vec<&str> = formats.split(',').collect();
    let index = channel as usize;
    if index > formats.len() {
        return 0.0;
    }
    to_double_or_zero(&frames_per_second(formats[index - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecode_and_readable_forms() {
        assert_eq!(format_timecode(0.0), "");
        assert_eq!(format_timecode(3725.9), "01:02:05");
        assert_eq!(format_timecode(360_000.0), "100:00:00");
        assert_eq!(human_readable_duration(-1.0), "");
        assert_eq!(human_readable_duration(0.25), "0.3s");
        assert_eq!(human_readable_duration(0.96), "1.0s");
        assert_eq!(human_readable_duration(42.7), "42s");
        assert_eq!(human_readable_duration(187.0), "3m7s");
        assert_eq!(human_readable_duration(3900.0), "1h5m");
    }

    #[test]
    fn delay_and_duration_texts() {
        let s = DisplaySettings {
            delay_type: MILLISECONDS.into(),
            duration_unit: "Frames".into(),
            duration_format: "HumanReadable".into(),
        };
        assert_eq!(s.format_delay(0, 25.0), "⏳ 0");
        assert_eq!(s.format_delay(1500, 25.0), "⏳ 1s");
        assert_eq!(s.format_duration(0, 25.0), "⏱ -");
        assert_eq!(s.format_duration(250, 25.0), "⏱ 10s");
        assert_eq!(s.format_duration(250, 0.0), "⏱ 5s");
    }

    // difference: db/missing-duration-unit-means-milliseconds
    #[test]
    fn an_unset_or_unknown_unit_is_milliseconds() {
        for unit in ["", "Milliseconds", "milliseconds"] {
            let s = DisplaySettings {
                delay_type: unit.into(),
                duration_unit: unit.into(),
                duration_format: "HumanReadable".into(),
            };
            assert_eq!(s.format_duration(700, 50.0), "⏱ 0.7s", "{unit:?}");
            assert_eq!(s.format_delay(1500, 50.0), "⏳ 1s", "{unit:?}");
        }
        assert_eq!(format_duration(700, FRAMES, "HumanReadable", 50.0), "⏱ 14s");
    }

    #[test]
    fn timecode_parsing() {
        assert_eq!(timecode_to_seconds("01:02:03:04"), 3723.0);
        assert_eq!(timecode_to_seconds("00:00:10.5"), 10.0);
        assert_eq!(timecode_to_seconds("12:34"), 0.0);
        assert_eq!(timecode_to_seconds("x:1:2"), 62.0);
    }

    #[test]
    fn channel_rates() {
        let formats = |_: &str| "PAL,1080i5994".to_string();
        let fps = |name: &str| match name {
            "PAL" => "25".to_string(),
            "1080i5994" => "29.97".to_string(),
            _ => String::new(),
        };
        assert_eq!(channel_fps("a", 1, formats, fps), 25.0);
        assert_eq!(channel_fps("a", 2, formats, fps), 29.97);
        assert_eq!(channel_fps("a", 3, formats, fps), 0.0);
        assert_eq!(channel_fps("", 1, formats, fps), 0.0);
        assert_eq!(channel_fps("a", 0, formats, fps), 0.0);
    }
}
