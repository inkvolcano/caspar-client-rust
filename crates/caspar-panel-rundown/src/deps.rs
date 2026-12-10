//! Stand-ins for rules other wave-1 crates own, at the size this view needs.
//!
//! Each module names the crate and the C++ header it stands in for. They are
//! line-for-line ports of those headers so the reconciliation at merge is a
//! `use` swap, and their output is checked against the compiled original by
//! `oracle/rundown_view`.

/// Stands in for `caspar_common::rundown_timing` (wave-1 item 1),
/// `src/Common/RundownTiming.h`.
pub mod rundown_timing {
    use crate::qt::q_round64;

    pub const DAY: i32 = 24 * 60 * 60;

    /// `parseHardOut`: "21:00", "21:00:00" or "9:05" as seconds since
    /// midnight; -1 when empty or not a time of day.
    pub fn parse_hard_out(text: &str) -> i32 {
        // ^\s*(\d{1,2}):(\d{2})(?::(\d{2}))?\s*$
        let t = text.trim_matches(|c: char| c.is_whitespace());
        let parts: Vec<&str> = t.split(':').collect();
        let digits = |s: &str, min: usize, max: usize| {
            s.len() >= min && s.len() <= max && s.chars().all(|c| c.is_ascii_digit())
        };
        let (h, m, s) = match parts.as_slice() {
            [h, m] if digits(h, 1, 2) && digits(m, 2, 2) => (*h, *m, "0"),
            [h, m, s] if digits(h, 1, 2) && digits(m, 2, 2) && digits(s, 2, 2) => (*h, *m, *s),
            _ => return -1,
        };
        let (h, m, s): (i32, i32, i32) = (
            h.parse().unwrap_or(0),
            m.parse().unwrap_or(0),
            s.parse().unwrap_or(0),
        );
        if h > 23 || m > 59 || s > 59 {
            return -1;
        }
        h * 3600 + m * 60 + s
    }

    /// `formatTimeOfDay`: `HH:MM:SS`, wrapped into one day.
    pub fn format_time_of_day(seconds: i32) -> String {
        let seconds = ((seconds % DAY) + DAY) % DAY;
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            (seconds % 3600) / 60,
            seconds % 60
        )
    }

    /// `formatLength`: "4:05" under an hour, "1:04:05" from an hour.
    pub fn format_length(seconds: f64) -> String {
        let total = q_round64(seconds).max(0);
        let h = total / 3600;
        let m = (total % 3600) / 60;
        let s = total % 60;
        if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m}:{s:02}")
        }
    }

    /// `overBy`: seconds the show ends after the hard out, positive over.
    pub fn over_by(now_seconds: i32, remaining_seconds: f64, hard_out_seconds: i32) -> f64 {
        let mut hard_out = hard_out_seconds as f64;
        let now = now_seconds as f64;
        let half = (DAY / 2) as f64;
        while hard_out < now - half {
            hard_out += DAY as f64;
        }
        while hard_out > now + half {
            hard_out -= DAY as f64;
        }
        (now + remaining_seconds) - hard_out
    }

    /// `clipSeconds`: the Length setting in frames if set, else the clip less
    /// its Seek.
    pub fn clip_seconds(clip_length: f64, seek_frames: i32, length_frames: i32, fps: f64) -> f64 {
        if length_frames > 0 {
            return if fps > 0.0 {
                length_frames as f64 / fps
            } else {
                0.0
            };
        }
        let seek = if fps > 0.0 && seek_frames > 0 {
            seek_frames as f64 / fps
        } else {
            0.0
        };
        (clip_length - seek).max(0.0)
    }

    /// `durationSeconds`: a Duration setting in milliseconds or frames.
    pub fn duration_seconds(value: i32, in_milliseconds: bool, fps: f64) -> f64 {
        if value <= 0 {
            return 0.0;
        }
        if in_milliseconds {
            return value as f64 / 1000.0;
        }
        if fps > 0.0 {
            value as f64 / fps
        } else {
            0.0
        }
    }

    #[cfg(test)]
    mod tests {
        //! The view's share of tools/test-rundowntiming.cpp; the full suite
        //! comes across with item 1.
        use super::*;

        #[test]
        fn hard_out_parses_and_refuses() {
            assert_eq!(parse_hard_out("21:00"), 21 * 3600, "21:00");
            assert_eq!(parse_hard_out("9:05"), 9 * 3600 + 5 * 60, "9:05");
            assert_eq!(parse_hard_out(" 21:00:30 "), 21 * 3600 + 30, "seconds");
            assert_eq!(parse_hard_out(""), -1, "empty");
            assert_eq!(parse_hard_out("24:00"), -1, "no hour 24");
            assert_eq!(parse_hard_out("21:5"), -1, "minutes need two digits");
            assert_eq!(parse_hard_out("21"), -1, "an hour alone is not a time");
        }

        #[test]
        fn lengths_and_times() {
            assert_eq!(format_length(245.0), "4:05");
            assert_eq!(format_length(3845.0), "1:04:05");
            assert_eq!(format_length(-3.0), "0:00");
            assert_eq!(format_length(0.5), "0:01", "rounded, not cut");
            assert_eq!(format_time_of_day(DAY + 61), "00:01:01");
            assert_eq!(format_time_of_day(-1), "23:59:59");
        }

        #[test]
        fn over_by_wraps_around_midnight() {
            // 23:00 now, 30 minutes to run, off air at 00:30: an hour under.
            assert_eq!(over_by(23 * 3600, 1800.0, 1800), -3600.0);
            assert_eq!(over_by(3600, 600.0, 3600), 600.0);
        }

        #[test]
        fn clip_and_duration() {
            assert_eq!(clip_seconds(10.0, 50, 0, 25.0), 8.0);
            assert_eq!(clip_seconds(10.0, 0, 100, 25.0), 4.0);
            assert_eq!(clip_seconds(10.0, 0, 100, 0.0), 0.0);
            assert_eq!(clip_seconds(1.0, 50, 0, 25.0), 0.0);
            assert_eq!(duration_seconds(1500, true, 0.0), 1.5);
            assert_eq!(duration_seconds(50, false, 25.0), 2.0);
            assert_eq!(duration_seconds(50, false, 0.0), 0.0);
            assert_eq!(duration_seconds(0, true, 25.0), 0.0);
        }
    }
}

/// Stands in for `caspar_common::drop_rules` (wave-1 item 1),
/// `src/Common/DropRules.h`: where a drop lands and where its line is drawn.
pub mod drop_rules {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Place {
        Before,
        After,
        Into,
        IntoEmpty,
        End,
    }

    pub fn accepts(target_locked: bool, has_library_item: bool, has_rundown_item: bool) -> bool {
        (has_library_item || has_rundown_item) && !target_locked
    }

    pub fn place_for(
        over_row: bool,
        cursor_y: i32,
        row_top: i32,
        row_height: i32,
        open_group_with_children: bool,
        empty_group: bool,
    ) -> Place {
        if !over_row {
            return Place::End;
        }
        if cursor_y < row_top + row_height / 2 {
            return Place::Before;
        }
        if empty_group {
            return Place::IntoEmpty;
        }
        if open_group_with_children {
            return Place::Into;
        }
        Place::After
    }

    pub fn indicator_y(place: Place, row_top: i32, row_bottom: i32) -> i32 {
        if place == Place::Before {
            row_top
        } else {
            row_bottom
        }
    }

    pub fn paste_offset(place: Place) -> i32 {
        match place {
            Place::Before | Place::Into | Place::IntoEmpty => 0,
            _ => 1,
        }
    }
}

/// Stands in for `ChannelColor` and `ColorCache` in `src/Common/Global.h`
/// (wave-1 item 3): how a channel number becomes a colour.
pub mod channel_color {
    use crate::qt::{from_hsl_f, Rgba};

    pub const DEFAULT_ANGLE: f64 = 137.508;
    pub const DEFAULT_OFFSET: f64 = 120.0;
    pub const DEFAULT_SATURATION: f64 = 0.65;
    pub const DEFAULT_LIGHTNESS: f64 = 0.30;

    /// The four Settings values the original caches in statics.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct ChannelColorSettings {
        pub angle: f64,
        pub offset: f64,
        pub saturation: f64,
        pub lightness: f64,
    }

    impl Default for ChannelColorSettings {
        fn default() -> Self {
            Self {
                angle: DEFAULT_ANGLE,
                offset: DEFAULT_OFFSET,
                saturation: DEFAULT_SATURATION,
                lightness: DEFAULT_LIGHTNESS,
            }
        }
    }

    impl ChannelColorSettings {
        /// `ChannelColor::hue`: degrees in [0, 360).
        pub fn hue(&self, channel: i32) -> f64 {
            let h = channel as f64 * self.angle + self.offset;
            h - ((h / 360.0) as i32) as f64 * 360.0
        }

        pub fn active_saturation(&self) -> f64 {
            (self.saturation + 0.20).min(1.0)
        }

        pub fn active_lightness(&self) -> f64 {
            (self.lightness + 0.20).min(0.50)
        }

        /// `RundownWidgetHelper::channelColor`: the badge colour.
        pub fn channel_color(&self, channel: i32) -> Rgba {
            from_hsl_f(self.hue(channel) / 360.0, self.saturation, self.lightness)
        }

        /// The brighter colour of the active strip and its flash.
        pub fn active_channel_color(&self, channel: i32) -> Rgba {
            from_hsl_f(
                self.hue(channel) / 360.0,
                self.active_saturation(),
                self.active_lightness(),
            )
        }
    }
}

/// Stands in for the `Color` and `Rundown` constants in `src/Common/Global.h`
/// (wave-1 item 3).
pub mod palette {
    pub const DEFAULT_GROUP_COLOR: &str = "rgba(50, 100, 200, 128)";
    pub const DEFAULT_TRANSPARENT_COLOR: &str = "Transparent";

    /// The Colorize Item menu, top to bottom, with the colour each sets. `None`
    /// is a separator. "Reset" sets the empty string, as `colorLookup` does.
    pub const COLORIZE_MENU: &[Option<(&str, &str)>] = &[
        Some(("Bright Red", "rgba(220, 50, 50, 128)")),
        Some(("Dark Red", "rgba(150, 25, 25, 160)")),
        Some(("Soft Red", "rgba(200, 85, 85, 100)")),
        Some(("Rose", "rgba(200, 60, 100, 128)")),
        None,
        Some(("Orange", "rgba(220, 120, 30, 128)")),
        Some(("Burnt Orange", "rgba(180, 80, 20, 140)")),
        Some(("Peach", "rgba(220, 160, 100, 100)")),
        None,
        Some(("Gold", "rgba(200, 170, 40, 128)")),
        Some(("Yellow", "rgba(210, 195, 50, 112)")),
        Some(("Amber", "rgba(200, 150, 30, 128)")),
        None,
        Some(("Green", "rgba(50, 160, 50, 128)")),
        Some(("Dark Green", "rgba(30, 110, 30, 150)")),
        Some(("Lime", "rgba(120, 185, 40, 120)")),
        Some(("Olive", "rgba(110, 130, 40, 128)")),
        Some(("Teal", "rgba(40, 150, 140, 128)")),
        Some(("Mint", "rgba(80, 190, 140, 100)")),
        None,
        Some(("Blue", "rgba(50, 100, 200, 128)")),
        Some(("Dark Blue", "rgba(30, 60, 150, 150)")),
        Some(("Light Blue", "rgba(100, 165, 220, 100)")),
        Some(("Sky Blue", "rgba(70, 150, 210, 112)")),
        Some(("Navy", "rgba(25, 40, 110, 160)")),
        Some(("Cyan", "rgba(40, 180, 200, 112)")),
        None,
        Some(("Purple", "rgba(130, 60, 180, 128)")),
        Some(("Dark Purple", "rgba(80, 30, 130, 150)")),
        Some(("Lavender", "rgba(150, 120, 200, 100)")),
        Some(("Magenta", "rgba(180, 50, 150, 128)")),
        None,
        Some(("Brown", "rgba(120, 70, 30, 140)")),
        Some(("Warm Gray", "rgba(140, 115, 100, 120)")),
        Some(("Cool Gray", "rgba(90, 105, 125, 120)")),
        Some(("Charcoal", "rgba(60, 60, 75, 160)")),
        None,
        Some(("Reset", "")),
    ];

    /// `RundownTreeWidget::colorLookup(color, true)`: the menu name of a colour,
    /// or empty for one not on the menu. Exact string comparison, as the
    /// original's: a colour saved with different spacing ticks nothing.
    pub fn color_name(color: &str) -> &'static str {
        COLORIZE_MENU
            .iter()
            .flatten()
            .find(|(name, value)| *name != "Reset" && *value == color)
            .map(|(name, _)| *name)
            .unwrap_or("")
    }

    /// `colorLookup(name, false)`: the colour a menu name sets, empty for Reset
    /// or a name not on the menu.
    pub fn color_for_name(name: &str) -> &'static str {
        COLORIZE_MENU
            .iter()
            .flatten()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| *value)
            .unwrap_or("")
    }

    pub const DEFAULT_ITEM_HEIGHT: f32 = 36.0;
    pub const COMPACT_ITEM_HEIGHT: f32 = 21.0;
    pub const DEFAULT_ICON_SIZE: f32 = 32.0;
    pub const COMPACT_ICON_SIZE: f32 = 16.0;
    pub const DEFAULT_NAME: &str = "New Rundown";
}

/// Stands in for `caspar_common::media_check` (wave-1 item 2),
/// `src/Common/MediaCheck.h`. The rules are that crate's; the scanner here
/// only walks the rundown and asks them.
pub mod media_check {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct Evidence {
        pub in_library: bool,
        pub library_usable: bool,
        pub path_usable: bool,
        pub on_disk: bool,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Verdict {
        NotApplicable,
        Present,
        Missing,
        Unknown,
    }

    /// The `MediaCheck::` functions the scanner calls.
    pub trait MediaCheckRules {
        fn type_uses_media(&self, item_type: &str) -> bool;
        fn type_uses_template_path(&self, item_type: &str) -> bool;
        fn extensions_for(&self, item_type: &str) -> Vec<String>;
        fn disk_decides(&self, evidence: &Evidence) -> bool;
        fn verdict_for(&self, item_type: &str, name: &str, evidence: &Evidence) -> Verdict;
        fn explain(&self, item_type: &str, name: &str, evidence: &Evidence) -> String;
    }
}
