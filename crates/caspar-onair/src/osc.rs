//! What a playing movie hears from its server over OSC, as far as playout
//! depends on it.
//!
//! `RundownMovieWidget` subscribes to four addresses for its channel and
//! layer ([`filters`]) and keeps the last value of each in a `FileModel`.
//! Once a set is complete - a time, a frame rate and the name of *this*
//! file - `updateOscWidget` runs, and the set is cleared for the next one.
//! That is where a movie with AutoPlay tells the rundown that it has
//! started, and that it is about to end.

use caspar_common::clip_window;
use caspar_common::global::osc;

/// One OSC message for a movie item.
#[derive(Debug, Clone, PartialEq)]
pub enum MovieOscMessage {
    /// `.../foreground/file/time`: seconds into the file, and its length.
    Time { time: f64, total: f64 },
    /// `.../foreground/file/clip`: the in point and the length played.
    Clip { clip_in: f64, length: f64 },
    /// `/channel/N/framerate`.
    FramesPerSecond(f64),
    /// `.../foreground/file/name`.
    Name(String),
}

/// A complete set of values: one run of `updateOscWidget`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovieOscUpdate {
    pub time: f64,
    pub total_time: f64,
    pub clip: f64,
    pub total_clip: f64,
    pub frames_per_second: f64,
    /// `ClipWindow::from(...)`'s time played and time left.
    pub elapsed: f64,
    pub remaining: f64,
    pub length: f64,
}

/// The widget's `FileModel`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MovieOsc {
    time: f64,
    total_time: f64,
    clip: f64,
    total_clip: f64,
    frames_per_second: f64,
    name: String,
}

/// Whether the file a layer reports (`.../foreground/file/name`) is the
/// item's (`LibraryModel::getName`): compared without the extension and
/// without case. Every reader of a movie's OSC goes through this one rule.
pub fn names_file(osc_name: &str, item_name: &str) -> bool {
    let stem = osc_name.rfind('.').map_or(osc_name, |dot| &osc_name[..dot]);
    stem.to_lowercase() == item_name.to_lowercase()
}

impl MovieOsc {
    /// Takes one message. `item_name` is the item's file name
    /// (`LibraryModel::getName`): a name message for another file is
    /// dropped, compared without the extension and without case.
    pub fn receive(&mut self, message: MovieOscMessage, item_name: &str) -> Option<MovieOscUpdate> {
        match message {
            MovieOscMessage::Time { time, total } => {
                self.time = time;
                self.total_time = total;
            }
            MovieOscMessage::Clip { clip_in, length } => {
                self.clip = clip_in;
                self.total_clip = length;
            }
            MovieOscMessage::FramesPerSecond(fps) => self.frames_per_second = fps,
            MovieOscMessage::Name(name) => {
                if !names_file(&name, item_name) {
                    return None;
                }
                self.name = name;
            }
        }
        if !(self.time > 0.0
            && self.total_time > 0.0
            && !self.name.is_empty()
            && self.frames_per_second > 0.0)
        {
            return None;
        }
        let window = clip_window::from(self.time, self.total_time, self.clip, self.total_clip);
        let update = MovieOscUpdate {
            time: self.time,
            total_time: self.total_time,
            clip: self.clip,
            total_clip: self.total_clip,
            frames_per_second: self.frames_per_second,
            elapsed: window.elapsed,
            remaining: window.remaining,
            length: window.length,
        };
        // The clip values stay; the rest waits for the next set.
        self.name.clear();
        self.time = 0.0;
        self.total_time = 0.0;
        self.frames_per_second = 0.0;
        Some(update)
    }
}

/// `/channel/N/framerate` as frames per second. A 2.x server sends
/// `[numerator * field_count, denominator]` (`video_channel.cpp`): `[50, 1]`
/// for 720p50 and 1080i50, but `[60000, 1001]` for 59.94. The original reads
/// only the first value, so on a 59.94 channel it takes 60000 frames a
/// second and "two frames before the end" shrinks to 33 µs. Here the second
/// value divides when it is there and above zero; one value is taken as it is.
pub fn frames_per_second(rate: f64, divisor: Option<f64>) -> f64 {
    match divisor {
        Some(divisor) if divisor > 0.0 => rate / divisor,
        _ => rate,
    }
}

/// The four OSC addresses a movie item listens to, in the order the widget
/// subscribes: time, clip, frame rate, name. `ip_address` is the server's
/// resolved address.
pub fn filters(ip_address: &str, channel: i32, videolayer: i32) -> [String; 4] {
    let fill = |filter: &str| {
        filter
            .replace("#IPADDRESS#", ip_address)
            .replace("#CHANNEL#", &channel.to_string())
            .replace("#VIDEOLAYER#", &videolayer.to_string())
    };
    [
        fill(osc::VIDEOLAYER_TIME_FILTER),
        fill(osc::VIDEOLAYER_CLIP_FILTER),
        fill(osc::VIDEOLAYER_FPS_FILTER),
        fill(osc::VIDEOLAYER_NAME_FILTER),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(osc: &mut MovieOsc, time: f64) -> Option<MovieOscUpdate> {
        assert_eq!(
            osc.receive(MovieOscMessage::FramesPerSecond(25.0), "AMB"),
            None
        );
        assert_eq!(
            osc.receive(MovieOscMessage::Time { time, total: 10.0 }, "AMB"),
            None
        );
        osc.receive(MovieOscMessage::Name("amb.mp4".into()), "AMB")
    }

    #[test]
    fn a_set_is_complete_with_time_rate_and_this_files_name() {
        let mut osc = MovieOsc::default();
        let update = feed(&mut osc, 4.0).unwrap();
        assert_eq!(
            (update.elapsed, update.remaining, update.length),
            (4.0, 6.0, 10.0)
        );
        // The set is used up: the next needs all three again.
        assert_eq!(
            osc.receive(
                MovieOscMessage::Time {
                    time: 4.04,
                    total: 10.0
                },
                "AMB"
            ),
            None
        );
    }

    #[test]
    fn another_files_name_is_dropped() {
        let mut osc = MovieOsc::default();
        osc.receive(MovieOscMessage::FramesPerSecond(25.0), "AMB");
        osc.receive(
            MovieOscMessage::Time {
                time: 1.0,
                total: 10.0,
            },
            "AMB",
        );
        assert_eq!(
            osc.receive(MovieOscMessage::Name("other.mov".into()), "AMB"),
            None
        );
        assert!(osc
            .receive(MovieOscMessage::Name("AMB.mov".into()), "AMB")
            .is_some());
    }

    #[test]
    fn the_clip_window_survives_between_sets() {
        let mut osc = MovieOsc::default();
        osc.receive(
            MovieOscMessage::Clip {
                clip_in: 2.0,
                length: 5.0,
            },
            "AMB",
        );
        let update = feed(&mut osc, 6.0).unwrap();
        assert_eq!((update.elapsed, update.remaining), (4.0, 1.0));
        let update = feed(&mut osc, 6.5).unwrap();
        assert_eq!(update.remaining, 0.5);
    }

    #[test]
    fn the_frame_rate_is_the_servers_fraction() {
        assert_eq!(frames_per_second(50.0, Some(1.0)), 50.0);
        assert!((frames_per_second(60000.0, Some(1001.0)) - 59.94).abs() < 0.001);
        assert!((frames_per_second(30000.0, Some(1001.0)) - 29.97).abs() < 0.001);
        // One value, or a divisor that cannot divide: the value as it is.
        assert_eq!(frames_per_second(25.0, None), 25.0);
        assert_eq!(frames_per_second(25.0, Some(0.0)), 25.0);
    }

    #[test]
    fn the_addresses_are_the_originals() {
        assert_eq!(
            filters("10.0.0.5", 1, 10),
            [
                "10.0.0.5/channel/1/stage/layer/10/foreground/file/time",
                "10.0.0.5/channel/1/stage/layer/10/foreground/file/clip",
                "10.0.0.5/channel/1/framerate",
                "10.0.0.5/channel/1/stage/layer/10/foreground/file/name",
            ]
        );
    }
}
