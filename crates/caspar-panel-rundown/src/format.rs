//! The text a rundown row shows: `RundownWidgetHelper`'s formatting, the item
//! widgets' label texts and the group row's summary.

use caspar_common::rundown_timing::format_length;
use caspar_common::timecode::{from_time_of_day, TimeOfDay};

/// `Output::DEFAULT_DELAY_IN_MILLISECONDS`, the value of the DelayType and
/// DurationUnit settings that means milliseconds.
pub const MILLISECONDS: &str = "Milliseconds";
/// `Output::DEFAULT_DELAY_IN_FRAMES`, the only value that means frames;
/// anything else, an unset unit included, is milliseconds as the scheduler
/// counts it (nick's decision Q12, known issue 59).
pub const FRAMES: &str = "Frames";

/// `RundownWidgetHelper::badgeText`: "1", or "1-10" with a layer.
pub fn badge_text(channel: i32, videolayer: i32) -> String {
    if videolayer > 0 {
        format!("{channel}-{videolayer}")
    } else {
        channel.to_string()
    }
}

/// `formatTimecode`: `HH:MM:SS`, whole seconds, empty for nothing.
pub fn format_timecode(seconds: f64) -> String {
    if seconds <= 0.0 {
        return String::new();
    }
    let total = seconds as i32;
    format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    )
}

/// `humanReadableDuration`: "0.5s", "45s", "4m5s", "1h4m".
pub fn human_readable_duration(seconds: f64) -> String {
    if seconds <= 0.0 {
        return String::new();
    }
    if seconds < 1.0 {
        return format!("{}s", qtcompat::fmt_f(seconds, 1));
    }
    let total = seconds as i32;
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

/// `formatSeconds`: by the DurationFormat setting, "Timecode" or readable.
pub fn format_seconds(seconds: f64, duration_format: &str) -> String {
    let mut out = String::new();
    push_seconds(&mut out, seconds, duration_format);
    out
}

/// [`format_seconds`] onto the end of `out`: the rows' labels are made
/// every frame, so each is made in one string.
fn push_seconds(out: &mut String, seconds: f64, duration_format: &str) {
    use std::fmt::Write as _;
    if seconds <= 0.0 {
        return;
    }
    if duration_format == "Timecode" {
        let total = seconds as i32;
        let _ = write!(
            out,
            "{:02}:{:02}:{:02}",
            total / 3600,
            (total % 3600) / 60,
            total % 60
        );
    } else if seconds < 1.0 {
        out.push_str(&human_readable_duration(seconds));
    } else {
        let total = seconds as i32;
        let (hours, minutes, secs) = (total / 3600, (total % 3600) / 60, total % 60);
        let _ = if hours > 0 {
            write!(out, "{hours}h{minutes}m")
        } else if minutes > 0 {
            write!(out, "{minutes}m{secs}s")
        } else {
            write!(out, "{secs}s")
        };
    }
}

/// `prefix` and the seconds as [`format_seconds`] gives them, or `prefix`
/// and `none` when that is empty, in one string.
fn seconds_label(prefix: &str, seconds: f64, duration_format: &str, none: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 12);
    out.push_str(prefix);
    push_seconds(&mut out, seconds, duration_format);
    if out.len() == prefix.len() {
        out.push_str(none);
    }
    out
}

fn to_seconds(value: i32, unit: &str, fps: f64) -> f64 {
    if unit != FRAMES {
        value as f64 / 1000.0
    } else {
        let fps = if fps <= 0.0 { 50.0 } else { fps };
        value as f64 / fps
    }
}

/// `formatDelay`: "⏳ 0" for none, "⏳ 2s" and so on. The unit is the
/// DelayType setting; an unknown frame rate counts as 50.
pub fn format_delay(value: i32, delay_unit: &str, duration_format: &str, fps: f64) -> String {
    if value <= 0 {
        return "\u{23f3} 0".to_string();
    }
    seconds_label(
        "\u{23f3} ",
        to_seconds(value, delay_unit, fps),
        duration_format,
        "0",
    )
}

/// `formatDuration`: "⏱ -" for none. The unit is the DurationUnit setting.
pub fn format_duration(value: i32, duration_unit: &str, duration_format: &str, fps: f64) -> String {
    if value <= 0 {
        return "\u{23f1} -".to_string();
    }
    seconds_duration_label(to_seconds(value, duration_unit, fps), duration_format)
}

/// [`duration_label`] of [`format_seconds`], made in one string.
pub fn seconds_duration_label(seconds: f64, duration_format: &str) -> String {
    seconds_label("\u{23f1} ", seconds, duration_format, "-")
}

/// The movie row's "⏱ " label around an already formatted length.
pub fn duration_label(readable: String) -> String {
    if readable.is_empty() {
        "\u{23f1} -".to_string()
    } else {
        format!("\u{23f1} {readable}")
    }
}

/// `timecodeToSeconds`: "hh:mm:ss:ff" or "hh:mm:ss.ff", frames ignored.
pub fn timecode_to_seconds(timecode: &str) -> f64 {
    let mut parts = timecode.split([':', '.', ';']);
    let (Some(hours), Some(minutes), Some(seconds)) = (parts.next(), parts.next(), parts.next())
    else {
        return 0.0;
    };
    let number = |s: &str| qtcompat::to_double_or_zero(s);
    number(hours) * 3600.0 + number(minutes) * 60.0 + number(seconds)
}

/// The movie and audio rows' duration label before the server reports the
/// clip: the Library's length of the clip.
pub fn clip_duration_label(timecode: &str, duration_format: &str) -> String {
    seconds_duration_label(timecode_to_seconds(timecode), duration_format)
}

/// The video layer label, "⧉ 10".
pub fn videolayer_label(videolayer: i32) -> String {
    format!("\u{29c9} {videolayer}")
}

/// The remote trigger label, "⇥ id", shown only when remote triggering is on
/// for the item and an id is set.
pub fn remote_trigger_label(remote_trigger_id: &str, allow_remote_triggering: bool) -> String {
    if remote_trigger_id.trim().is_empty() || !allow_remote_triggering {
        String::new()
    } else {
        format!("\u{21e5} {remote_trigger_id}")
    }
}

/// The GPI output row's port label, "🔌 2" for port index 1.
pub fn gpi_output_port_label(port: i32) -> String {
    format!("\u{1f50c} {}", port + 1)
}

/// The bank badge, "B3", hidden for no bank.
pub fn bank_badge(bank_id: i32) -> Option<String> {
    (bank_id > 0).then(|| format!("B{bank_id}"))
}

/// `setupGatewayBadge`: "0➜" on an exit, "➜0" on the gateway itself.
pub fn gateway_badge_text(is_exit: bool) -> String {
    if is_exit {
        "0\u{279c}".to_string()
    } else {
        "\u{279c}0".to_string()
    }
}

/// A movie row's label: the last part of a library path.
pub fn movie_label(label: &str) -> String {
    label.rsplit('/').next().unwrap_or("").to_string()
}

/// The tooltip of a group row's length (`labelLength`).
pub const GROUP_LENGTH_TOOLTIP: &str =
    "How long this group runs: the items in it, or its own Duration when one is typed.";

/// `RundownGroupWidget::setComputedLength`: what the group row says about its
/// length. Empty when there is nothing to say.
pub fn group_length_text(computed_seconds: f64, duration_ms: i32) -> String {
    let planned = duration_ms as f64 / 1000.0;
    if computed_seconds > 0.0 && planned > 0.0 {
        format!(
            "\u{23f1} {} of {}",
            format_length(computed_seconds),
            format_length(planned)
        )
    } else if computed_seconds > 0.0 {
        format!("\u{23f1} {}", format_length(computed_seconds))
    } else if planned > 0.0 {
        format!("\u{23f1} {} planned", format_length(planned))
    } else {
        String::new()
    }
}

/// `RundownGroupWidget::durationChanged`. The label it writes is laid out at
/// zero size in the group's form and never seen; ported for the record.
///
/// `QTime::fromString("00:00:00.00")` parses and the drop-frame form gives
/// "Duration: 00:00:01.50" for 1500 ms. `"00:00:00:00"` does not parse, so
/// without drop-frame notation the original's time is invalid and the label
/// reads "Duration: :00" whatever the duration (checked by the oracle).
pub fn group_duration_text(duration_ms: i32, use_drop_frame_notation: bool) -> String {
    if !use_drop_frame_notation {
        return "Duration: :00".to_string();
    }
    let ms = duration_ms.rem_euclid(86_400_000) as u32;
    let time = TimeOfDay {
        hour: ms / 3_600_000,
        minute: (ms / 60_000) % 60,
        second: (ms / 1000) % 60,
        msec: ms % 1000,
    };
    format!("Duration: {}", from_time_of_day(time, true))
}

/// The item types a group row counts, in the order its type list shows them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupTypeCounts {
    /// Images.
    pub images: usize,
    /// Videos.
    pub videos: usize,
    /// Templates.
    pub templates: usize,
    /// Audio.
    pub audio: usize,
    /// Anything else.
    pub other: usize,
}

impl GroupTypeCounts {
    /// Counts one item of `item_type`.
    pub fn add(&mut self, item_type: &str) {
        match item_type {
            "STILL" => self.images += 1,
            "MOVIE" => self.videos += 1,
            "TEMPLATE" => self.templates += 1,
            "AUDIO" => self.audio += 1,
            _ => self.other += 1,
        }
    }

    /// How many lines [`lines`](Self::lines) has, without making them.
    pub fn line_count(&self) -> usize {
        [
            self.images,
            self.videos,
            self.templates,
            self.audio,
            self.other,
        ]
        .iter()
        .filter(|count| **count > 0)
        .count()
    }

    /// The type list, one line per type present: "2 Images", "1 Video".
    pub fn lines(&self) -> Vec<String> {
        let rows = [
            (self.images, "Image", "Images"),
            (self.videos, "Video", "Videos"),
            (self.templates, "Template", "Templates"),
            (self.audio, "Audio", "Audio"),
            (self.other, "Other", "Others"),
        ];
        rows.iter()
            .filter(|(count, _, _)| *count > 0)
            .map(|(count, one, many)| format!("{count} {}", if *count == 1 { one } else { many }))
            .collect()
    }
}

/// `updateGroupInfo`'s row height: room for every type line, never less than
/// an item row.
pub fn group_row_height(type_lines: usize, compact_view: bool) -> f32 {
    let needed = (crate::palette::DEFAULT_ITEM_HEIGHT as i32).max(19 + type_lines as i32 * 16 + 6);
    if compact_view {
        (crate::palette::COMPACT_ITEM_HEIGHT as i32).max(needed) as f32
    } else {
        needed as f32
    }
}

/// What a group's channel badge shows, from its direct children's channels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupBadge {
    /// No children: "-" in channel 0's colour.
    Empty,
    /// One channel among them.
    Channel(i32),
    /// More than one: "mix" on #444444.
    Mixed,
}

impl GroupBadge {
    /// The badge for children on `channels`.
    pub fn from_channels(channels: impl IntoIterator<Item = i32>) -> Self {
        let mut seen: Option<i32> = None;
        for channel in channels {
            match seen {
                None => seen = Some(channel),
                Some(c) if c != channel => return GroupBadge::Mixed,
                _ => {}
            }
        }
        match seen {
            None => GroupBadge::Empty,
            Some(c) => GroupBadge::Channel(c),
        }
    }

    /// The badge text: "-", the channel, or "mix".
    pub fn text(&self) -> String {
        match self {
            GroupBadge::Empty => "-".to_string(),
            GroupBadge::Channel(c) => c.to_string(),
            GroupBadge::Mixed => "mix".to_string(),
        }
    }

    /// Pixel size of the badge text.
    pub fn font_size(&self) -> f32 {
        match self {
            GroupBadge::Mixed => 10.0,
            _ => 16.0,
        }
    }
}

/// The timing bar's labels.
pub fn total_label(total_seconds: f64) -> String {
    format!("Total {}", format_length(total_seconds))
}

/// `"From selected <length>"`.
pub fn from_selected_label(remaining_seconds: f64) -> String {
    format!("From selected {}", format_length(remaining_seconds))
}

/// `"Ends <time of day>"`, `remaining_seconds` after `now_seconds`.
pub fn ends_label(now_seconds: i32, remaining_seconds: f64) -> String {
    format!(
        "Ends {}",
        caspar_common::rundown_timing::format_time_of_day(
            now_seconds + qtcompat::color::q_round(remaining_seconds)
        )
    )
}

/// Over or under the hard out, and the colour it is written in.
#[derive(Debug, Clone, PartialEq)]
pub struct OverUnder {
    /// "On time", or how far over or under.
    pub text: String,
    /// The colour it is written in.
    pub color: qtcompat::color::Rgba,
}

/// The over/under label for `over` seconds past the hard out.
pub fn over_under(over: f64) -> OverUnder {
    use qtcompat::color::Rgba;
    if over.abs() < 1.0 {
        OverUnder {
            text: "On time".to_string(),
            color: Rgba::new(200, 200, 200, 255),
        }
    } else if over > 0.0 {
        OverUnder {
            text: format!("{} over", format_length(over)),
            color: Rgba::new(239, 83, 80, 255),
        }
    } else {
        OverUnder {
            text: format!("{} under", format_length(-over)),
            color: Rgba::new(102, 187, 106, 255),
        }
    }
}

/// The tab title for a rundown's path: the file's base name, or the last part
/// of a URL, with the lock mark in front of a locked one.
pub fn tab_title(path: &str, locked: bool) -> String {
    let mut title = if path.is_empty() || path == crate::palette::DEFAULT_NAME {
        crate::palette::DEFAULT_NAME.to_string()
    } else if path.starts_with("http") {
        path.rsplit('/').next().unwrap_or("").to_string()
    } else {
        base_name(path)
    };
    if locked {
        title.insert_str(0, "\u{1f512} ");
    }
    title
}

/// `QFileInfo::baseName()`: the file name up to its first dot.
fn base_name(path: &str) -> String {
    let file = path.rsplit(['/', '\\']).next().unwrap_or("");
    file.split('.').next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges() {
        assert_eq!(badge_text(1, 0), "1");
        assert_eq!(badge_text(2, 10), "2-10");
        assert_eq!(gateway_badge_text(true), "0➜");
        assert_eq!(gateway_badge_text(false), "➜0");
        assert_eq!(bank_badge(3).as_deref(), Some("B3"));
        assert_eq!(bank_badge(0), None);
    }

    #[test]
    fn readable_durations() {
        assert_eq!(human_readable_duration(0.0), "");
        assert_eq!(human_readable_duration(0.5), "0.5s");
        assert_eq!(human_readable_duration(45.9), "45s");
        assert_eq!(human_readable_duration(245.0), "4m5s");
        assert_eq!(human_readable_duration(3845.0), "1h4m");
        assert_eq!(format_timecode(3845.7), "01:04:05");
    }

    #[test]
    fn delays_and_durations() {
        assert_eq!(format_delay(0, MILLISECONDS, "", 25.0), "⏳ 0");
        assert_eq!(format_delay(2000, MILLISECONDS, "", 25.0), "⏳ 2s");
        assert_eq!(
            format_delay(100, "Frames", "", 0.0),
            "⏳ 2s",
            "50 fps assumed"
        );
        assert_eq!(format_delay(100, "Frames", "Timecode", 25.0), "⏳ 00:00:04");
        assert_eq!(format_duration(-1, MILLISECONDS, "", 25.0), "⏱ -");
        assert_eq!(format_duration(90_000, MILLISECONDS, "", 25.0), "⏱ 1m30s");
    }

    #[test]
    fn timecodes() {
        assert_eq!(timecode_to_seconds("00:01:30:12"), 90.0);
        assert_eq!(timecode_to_seconds("01:00:00.00"), 3600.0);
        assert_eq!(timecode_to_seconds("12"), 0.0);
        assert_eq!(clip_duration_label("00:00:10:00", ""), "⏱ 10s");
        assert_eq!(clip_duration_label("", ""), "⏱ -");
    }

    #[test]
    fn labels() {
        assert_eq!(videolayer_label(10), "⧉ 10");
        assert_eq!(remote_trigger_label("cue1", true), "⇥ cue1");
        assert_eq!(remote_trigger_label("cue1", false), "");
        assert_eq!(remote_trigger_label("  ", true), "");
        assert_eq!(movie_label("folder/clip"), "clip");
        assert_eq!(gpi_output_port_label(0), "🔌 1");
    }

    #[test]
    fn group_rows() {
        assert_eq!(group_length_text(0.0, 0), "");
        assert_eq!(group_length_text(65.0, 0), "⏱ 1:05");
        assert_eq!(group_length_text(65.0, 120_000), "⏱ 1:05 of 2:00");
        assert_eq!(group_length_text(0.0, 120_000), "⏱ 2:00 planned");

        let mut counts = GroupTypeCounts::default();
        for t in ["STILL", "STILL", "MOVIE", "AUDIO", "AUDIO", "SEPARATOR"] {
            counts.add(t);
        }
        assert_eq!(
            counts.lines(),
            ["2 Images", "1 Video", "2 Audio", "1 Other"]
        );
        assert_eq!(group_row_height(0, false), 36.0);
        assert_eq!(group_row_height(4, false), 89.0);
        assert_eq!(
            group_row_height(0, true),
            36.0,
            "a group never shrinks below an item"
        );

        assert_eq!(GroupBadge::from_channels([]), GroupBadge::Empty);
        assert_eq!(GroupBadge::from_channels([2, 2]), GroupBadge::Channel(2));
        assert_eq!(GroupBadge::from_channels([1, 2]).text(), "mix");
    }

    #[test]
    fn timing_bar_labels() {
        assert_eq!(total_label(245.0), "Total 4:05");
        assert_eq!(from_selected_label(0.0), "From selected 0:00");
        assert_eq!(ends_label(23 * 3600 + 59 * 60, 120.4), "Ends 00:01:00");
        assert_eq!(over_under(0.4).text, "On time");
        assert_eq!(over_under(65.0).text, "1:05 over");
        assert_eq!(over_under(-65.0).text, "1:05 under");
    }

    #[test]
    fn tab_titles() {
        assert_eq!(tab_title("", false), "New Rundown");
        assert_eq!(tab_title("/shows/evening.news.xml", false), "evening");
        assert_eq!(tab_title("C:\\shows\\late.xml", true), "🔒 late");
        assert_eq!(tab_title("https://host/rundowns/a.xml", false), "a.xml");
    }
}
