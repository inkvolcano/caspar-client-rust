//! `Common/Timecode.{h,cpp}`: lengths written the way the Library shows them.

/// A wall-clock time of day, standing in for the `QTime` the original takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeOfDay {
    /// Hour, 0 to 23.
    pub hour: u32,
    /// Minute, 0 to 59.
    pub minute: u32,
    /// Second, 0 to 59.
    pub second: u32,
    /// Millisecond, 0 to 999.
    pub msec: u32,
}

/// `Timecode::fromTime(const QTime&, bool)`: `hh:mm:ss` then hundredths.
///
/// The last separator is a dot in drop-frame notation and a colon otherwise.
pub fn from_time_of_day(time: TimeOfDay, use_drop_frame_notation: bool) -> String {
    let separator = if use_drop_frame_notation { "." } else { ":" };
    format!(
        "{:02}:{:02}:{:02}{}{:02}",
        time.hour,
        time.minute,
        time.second,
        separator,
        time.msec / 10
    )
}

/// `Timecode::fromTime(double, double, bool)`: seconds and a rate as
/// `HH:MM:SS:FF`.
///
/// Every step truncates, as the original's `(int)` casts do, so a length that
/// is a hair under a frame shows the frame before.
pub fn from_seconds(time: f64, fps: f64, use_drop_frame_notation: bool) -> String {
    let hour = (time / 3600.0) as i32;
    let minutes = ((time - hour as f64 * 3600.0) / 60.0) as i32;
    let seconds = (time - hour as f64 * 3600.0 - minutes as f64 * 60.0) as i32;
    let frames =
        ((time - hour as f64 * 3600.0 - minutes as f64 * 60.0 - seconds as f64) * fps) as i32;

    format!(
        "{:02}:{:02}:{:02}{}{:02}",
        hour,
        minutes,
        seconds,
        if use_drop_frame_notation { "." } else { ":" },
        frames
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_and_rate_become_a_timecode() {
        assert_eq!(from_seconds(10.0, 25.0, false), "00:00:10:00");
        assert_eq!(from_seconds(90.48, 25.0, false), "00:01:30:12");
        assert_eq!(from_seconds(3600.0, 25.0, false), "01:00:00:00");
        assert_eq!(from_seconds(90.48, 25.0, true), "00:01:30.12");
    }

    #[test]
    fn frames_truncate_rather_than_round() {
        // 643 frames at 60 fps is 10.716666 s: 10 seconds and 42.99 frames.
        assert_eq!(from_seconds(10.717, 60.0, false), "00:00:10:43");
        assert_eq!(from_seconds(10.7166, 60.0, false), "00:00:10:42");
    }

    #[test]
    fn a_time_of_day_shows_hundredths() {
        let t = TimeOfDay {
            hour: 9,
            minute: 5,
            second: 3,
            msec: 70,
        };
        assert_eq!(from_time_of_day(t, false), "09:05:03:07");
        assert_eq!(from_time_of_day(t, true), "09:05:03.07");
        let t = TimeOfDay {
            hour: 23,
            minute: 59,
            second: 59,
            msec: 999,
        };
        assert_eq!(from_time_of_day(t, false), "23:59:59:99");
    }
}
