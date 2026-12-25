//! What a playing movie hears from its server over OSC, as far as playout
//! depends on it.
//!
//! `RundownMovieWidget` subscribes to four addresses for its channel and
//! layer ([`filters`]) and keeps the last value of each in a `FileModel`.
//! It also listens on the layer's `foreground/loop` ([`loop_filter`]),
//! whose value completes no set but goes with every progress report.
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
    Time {
        /// Seconds into the file.
        time: f64,
        /// The file's length in seconds.
        total: f64,
    },
    /// `.../foreground/file/clip`: the in point and the length played.
    Clip {
        /// The in point, in seconds.
        clip_in: f64,
        /// The length played, in seconds.
        length: f64,
    },
    /// `/channel/N/framerate`.
    FramesPerSecond(f64),
    /// `.../foreground/file/name`.
    Name(String),
    /// `.../foreground/loop` (`loopSubscriptionReceived`): whether the
    /// server loops the clip. It completes no set; it is kept for the next.
    Loop(bool),
    /// `.../foreground/paused` (`RundownAudioWidget::pausedSubscriptionReceived`):
    /// whether the server holds the clip. Only audio rows listen to it; like
    /// the loop flag it completes no set and is kept for the next.
    Paused(bool),
}

/// A complete set of values: one run of `updateOscWidget`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovieOscUpdate {
    /// `FileModel::getTime()`: seconds into the file.
    pub time: f64,
    /// `FileModel::getTotalTime()`: the file's length in seconds.
    pub total_time: f64,
    /// `FileModel::getClip()`: the in point in seconds.
    pub clip: f64,
    /// `FileModel::getTotalClip()`: the length played in seconds.
    pub total_clip: f64,
    /// `FileModel::getFramesPerSecond()`: the channel's frame rate.
    pub frames_per_second: f64,
    /// `ClipWindow::from(...)`'s time played and time left.
    pub elapsed: f64,
    /// The time left until the clip's out point, in seconds.
    pub remaining: f64,
    /// The clip window's length in seconds.
    pub length: f64,
    /// The last `foreground/loop` value (`oscLoop`), kept across sets.
    pub looping: bool,
    /// The last `foreground/paused` value (`oscPaused`), kept across sets.
    /// Always false for a movie row, which does not listen to it.
    pub paused: bool,
}

impl MovieOscUpdate {
    /// The time `PlaybackProgressEvent` carries: `file/time` less
    /// `file/clip`'s in point (`getTime() - getClip()`), so a seeked clip
    /// counts from its in point and the Activity panel's time left is
    /// measured against the length that plays.
    pub fn progress_time(&self) -> f64 {
        self.time - self.clip
    }
}

/// A channel format's frame rate, the unit Seek counts in, from its name
/// and its Format table rate. An interlaced format named `<lines>i<rate>`
/// is named by its field rate (`1080i5000`: 50 fields, 25 frames a
/// second), so its frame rate is half that, 30000/1001 for `1080i5994`.
/// The table has 25 and 30 for 1080i5000 and 1080i6000 but 59.94, the
/// field rate, for 1080i5994. Any other format keeps the table's rate.
pub fn format_frame_rate(format: &str, table_fps: f64) -> f64 {
    let Some((lines, rate)) = format.split_once('i') else {
        return table_fps;
    };
    if lines.is_empty()
        || !lines.bytes().all(|b| b.is_ascii_digit())
        || rate.len() != 4
        || !rate.bytes().all(|b| b.is_ascii_digit())
    {
        return table_fps;
    }
    match rate {
        "5994" => 30_000.0 / 1_001.0,
        "2997" => 15_000.0 / 1_001.0,
        _ => rate
            .parse::<f64>()
            .map_or(table_fps, |fields| fields / 200.0),
    }
}

/// How long a clip has played, from `file/time` and the Seek (in frames)
/// it was started with, for a set with no `file/clip`. A negative Seek
/// counts as 0.
pub fn played_from_seek(time: f64, seek: i32, frames_per_second: f64) -> f64 {
    if frames_per_second <= 0.0 {
        return time.max(0.0);
    }
    (time - f64::from(seek.max(0)) / frames_per_second).max(0.0)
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
    looping: bool,
    paused: bool,
}

/// Whether the file a layer reports (`.../foreground/file/name`) is the
/// item's (`LibraryModel::getName`): compared without the extension and
/// without case. Every reader of a movie's OSC goes through this one rule.
pub fn names_file(osc_name: &str, item_name: &str) -> bool {
    let stem = osc_name.rfind('.').map_or(osc_name, |dot| &osc_name[..dot]);
    // Asked several times a frame per playing clip: ASCII names (nearly
    // all) are compared without making lower-case copies.
    if stem.is_ascii() && item_name.is_ascii() {
        return stem.eq_ignore_ascii_case(item_name);
    }
    stem.to_lowercase() == item_name.to_lowercase()
}

/// Slack for [`from_this_run`]: a fixed half second, and 1 % of the time
/// since the run started for a server clock that runs a little fast.
const RUN_SLACK_MS: f64 = 500.0;
const RUN_SLACK_RATE: f64 = 0.01;

/// Whether a report can be of the run the item started `since_run_ms` ago
/// (issue #194). A run cannot have played longer on the server than it has
/// been since its PLAY went out, so a report that says it has comes from an
/// earlier run of the same file on that layer: one still on its way when
/// the new PLAY was sent, or read in the same batch as it.
///
/// The file name filter ([`names_file`]) cannot tell the two runs apart.
/// `RundownMovieWidget` acts on such a report as if it were the new run's,
/// so an earlier run near its end hands the AutoPlay chain over at once.
///
/// `elapsed` is counted from the clip's in point, not from the start of
/// the file as `file/time` is.
pub fn from_this_run(elapsed: f64, since_run_ms: u64) -> bool {
    let since = since_run_ms as f64;
    elapsed * 1000.0 <= since * (1.0 + RUN_SLACK_RATE) + RUN_SLACK_MS
}

impl MovieOsc {
    /// `FileModel::getClip()` and `getTotalClip()`: the last `file/clip`'s
    /// in point and length played, in seconds (0 before any). Nothing clears
    /// them, as in the original.
    pub fn clip(&self) -> (f64, f64) {
        (self.clip, self.total_clip)
    }

    /// Takes one message. `item_name` is the item's file name
    /// (`LibraryModel::getName`): a name message for another file is
    /// dropped, compared without the extension and without case.
    pub fn receive(&mut self, message: MovieOscMessage, item_name: &str) -> Option<MovieOscUpdate> {
        let own = match &message {
            MovieOscMessage::Name(name) => names_file(name, item_name),
            _ => false,
        };
        self.receive_named(&message, own)
    }

    /// [`MovieOsc::receive`] for a caller that has compared the names
    /// already: `own` is whether a name message is for the item's file (not
    /// read for the other messages).
    pub(crate) fn receive_named(
        &mut self,
        message: &MovieOscMessage,
        own: bool,
    ) -> Option<MovieOscUpdate> {
        match *message {
            MovieOscMessage::Time { time, total } => {
                self.time = time;
                self.total_time = total;
            }
            MovieOscMessage::Clip { clip_in, length } => {
                self.clip = clip_in;
                self.total_clip = length;
            }
            MovieOscMessage::FramesPerSecond(fps) => self.frames_per_second = fps,
            MovieOscMessage::Name(ref name) => {
                if !own {
                    return None;
                }
                self.name.clone_from(name);
            }
            MovieOscMessage::Loop(looping) => {
                self.looping = looping;
                return None;
            }
            MovieOscMessage::Paused(paused) => {
                self.paused = paused;
                return None;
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
            looping: self.looping,
            paused: self.paused,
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

/// `VIDEOLAYER_LOOP_FILTER` for a channel and layer: where the widget
/// hears whether the server loops the clip (`oscLoop`). It is kept apart
/// from [`filters`], whose four values make up a set.
pub fn loop_filter(ip_address: &str, channel: i32, videolayer: i32) -> String {
    osc::VIDEOLAYER_LOOP_FILTER
        .replace("#IPADDRESS#", ip_address)
        .replace("#CHANNEL#", &channel.to_string())
        .replace("#VIDEOLAYER#", &videolayer.to_string())
}

/// `VIDEOLAYER_PAUSED_FILTER` for a channel and layer: where an audio row
/// hears whether the server holds its clip (`oscPaused`). Movie rows do
/// not listen to it.
pub fn paused_filter(ip_address: &str, channel: i32, videolayer: i32) -> String {
    osc::VIDEOLAYER_PAUSED_FILTER
        .replace("#IPADDRESS#", ip_address)
        .replace("#CHANNEL#", &channel.to_string())
        .replace("#VIDEOLAYER#", &videolayer.to_string())
}

/// What a File Recorder row hears from its server
/// (`RundownFileRecorderWidget::configureOscSubscriptions`).
#[derive(Debug, Clone, PartialEq)]
pub enum RecorderOscMessage {
    /// `.../output/port/N/file/frame`: frames recorded, read with
    /// `QVariant::toInt`.
    Frame(i32),
    /// `.../output/port/N/file/fps`.
    FramesPerSecond(f64),
    /// `.../output/port/N/file/path`: the file the consumer writes.
    Path(String),
}

/// A complete set of a recorder's values: one firing of
/// `RundownFileRecorderWidget::updateOscWidget`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecorderOscUpdate {
    /// What `file/frame` said: frames recorded so far.
    pub frames: i32,
    /// `file/fps`.
    pub frames_per_second: f64,
}

impl RecorderOscUpdate {
    /// The time recorded, in seconds: `frames / fps`. The original handed
    /// the frame count to `OscTimeWidget::setTime` as if it were seconds, so
    /// 32 frames at 25 fps showed 00:00:32:00 (decided fix, both clients).
    pub fn seconds(&self) -> f64 {
        if self.frames_per_second > 0.0 {
            f64::from(self.frames) / self.frames_per_second
        } else {
            0.0
        }
    }
}

/// The recorder widget's `OscFileModel`: the last frame count, rate and
/// path, cleared after each complete set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecorderOsc {
    frames: i32,
    frames_per_second: f64,
    name: String,
}

impl RecorderOsc {
    /// Takes one message. `output` is the item's file name
    /// (`command.getOutput()`): a path message for another file is dropped,
    /// compared without case (the whole name, extension and all).
    pub fn receive(
        &mut self,
        message: RecorderOscMessage,
        output: &str,
    ) -> Option<RecorderOscUpdate> {
        match message {
            RecorderOscMessage::Frame(frames) => self.frames = frames,
            RecorderOscMessage::FramesPerSecond(fps) => self.frames_per_second = fps,
            RecorderOscMessage::Path(path) => {
                if output.to_lowercase() != path.to_lowercase() {
                    return None;
                }
                self.name = path;
            }
        }
        if !(self.frames > 0 && self.frames_per_second > 0.0 && !self.name.is_empty()) {
            return None;
        }
        let update = RecorderOscUpdate {
            frames: self.frames,
            frames_per_second: self.frames_per_second,
        };
        self.name.clear();
        self.frames = 0;
        self.frames_per_second = 0.0;
        Some(update)
    }
}

/// The three OSC addresses a File Recorder row listens to, in the order the
/// widget subscribes: frame, frame rate, path. The consumer's port is the
/// CRC-16 of the file name, as `ADD` gave it (`qChecksum(output.toUtf8())`).
pub fn recorder_filters(ip_address: &str, channel: i32, output: &str) -> [String; 3] {
    let port = caspar_amcp::commands::file_recorder_index(output).to_string();
    let fill = |filter: &str| {
        filter
            .replace("#IPADDRESS#", ip_address)
            .replace("#CHANNEL#", &channel.to_string())
            .replace("#PORT#", &port)
    };
    [
        fill(osc::FILERECORDER_FRAME_FILTER),
        fill(osc::FILERECORDER_FPS_FILTER),
        fill(osc::FILERECORDER_PATH_FILTER),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_paused_flag_completes_no_set_and_is_kept_across_sets() {
        let mut osc = MovieOsc::default();
        assert_eq!(osc.receive(MovieOscMessage::Paused(true), "AMB"), None);
        assert!(feed(&mut osc, 2.0).expect("a set").paused);
        assert!(
            feed(&mut osc, 2.0).expect("a set").paused,
            "oscPaused stays"
        );
        osc.receive(MovieOscMessage::Paused(false), "AMB");
        assert!(!feed(&mut osc, 3.0).expect("a set").paused);
    }

    #[test]
    fn a_recorder_set_needs_frames_rate_and_its_own_file() {
        let mut osc = RecorderOsc::default();
        let out = "Show.mxf";
        assert_eq!(
            osc.receive(RecorderOscMessage::FramesPerSecond(25.0), out),
            None
        );
        assert_eq!(osc.receive(RecorderOscMessage::Frame(100), out), None);
        // Another file is dropped; the name compares without case, whole.
        assert_eq!(
            osc.receive(RecorderOscMessage::Path("Show.mov".into()), out),
            None
        );
        let update = osc
            .receive(RecorderOscMessage::Path("SHOW.MXF".into()), out)
            .expect("a set");
        assert_eq!((update.frames, update.frames_per_second), (100, 25.0));
        assert_eq!(update.seconds(), 4.0, "100 frames at 25 fps");
        // Used up: all three again.
        assert_eq!(
            osc.receive(RecorderOscMessage::Path("Show.mxf".into()), out),
            None
        );
        assert_eq!(osc.receive(RecorderOscMessage::Frame(101), out), None);
        assert!(osc
            .receive(RecorderOscMessage::FramesPerSecond(25.0), out)
            .is_some());
        // Frame 0 never shows (`getTime() > 0`).
        osc.receive(RecorderOscMessage::Frame(0), out);
        osc.receive(RecorderOscMessage::FramesPerSecond(25.0), out);
        assert_eq!(
            osc.receive(RecorderOscMessage::Path("Show.mxf".into()), out),
            None
        );
    }

    #[test]
    fn recorder_filters_name_the_consumer_by_the_files_checksum() {
        let [frame, fps, path] = recorder_filters("10.0.0.1", 2, "Show.mxf");
        let port = caspar_amcp::commands::file_recorder_index("Show.mxf");
        assert_eq!(
            frame,
            format!("10.0.0.1/channel/2/output/port/{port}/file/frame")
        );
        assert_eq!(
            fps,
            format!("10.0.0.1/channel/2/output/port/{port}/file/fps")
        );
        assert_eq!(
            path,
            format!("10.0.0.1/channel/2/output/port/{port}/file/path")
        );
        assert_eq!(
            paused_filter("10.0.0.1", 1, 30),
            "10.0.0.1/channel/1/stage/layer/30/foreground/paused"
        );
    }

    #[test]
    fn the_loop_flag_completes_no_set_and_is_kept_across_sets() {
        let mut osc = MovieOsc::default();
        assert_eq!(osc.receive(MovieOscMessage::Loop(true), "AMB"), None);
        let first = feed(&mut osc, 2.0).expect("a set");
        assert!(first.looping);
        let second = feed(&mut osc, 3.0).expect("a set");
        assert!(second.looping, "oscLoop is a member, not cleared per set");
        osc.receive(MovieOscMessage::Loop(false), "AMB");
        assert!(!feed(&mut osc, 4.0).expect("a set").looping);
    }

    #[test]
    fn progress_time_counts_from_the_in_point() {
        let mut osc = MovieOsc::default();
        osc.receive(
            MovieOscMessage::Clip {
                clip_in: 4.0,
                length: 6.0,
            },
            "AMB",
        );
        let update = feed(&mut osc, 6.5).expect("a set");
        assert_eq!(update.progress_time(), 2.5);
    }

    #[test]
    fn interlaced_formats_count_frames_not_fields() {
        assert_eq!(format_frame_rate("1080i5000", 25.0), 25.0);
        assert_eq!(format_frame_rate("1080i6000", 30.0), 30.0);
        // The table says 59.94: the field rate.
        assert_eq!(format_frame_rate("1080i5994", 59.94), 30_000.0 / 1_001.0);
        for (format, fps) in [
            ("PAL", 25.0),
            ("NTSC", 29.97),
            ("720p5994", 59.94),
            ("1080p5000", 50.0),
            ("dci1080p2500", 25.0),
            ("4kDCIp5994", 59.94),
        ] {
            assert_eq!(format_frame_rate(format, fps), fps, "{format}");
        }
    }

    #[test]
    fn played_from_seek_takes_a_negative_seek_as_zero() {
        assert_eq!(played_from_seek(30.5, 1_500, 50.0), 0.5);
        assert_eq!(played_from_seek(0.5, -100, 50.0), 0.5);
        assert_eq!(played_from_seek(10.0, 1_500, 50.0), 0.0);
    }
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
    fn a_set_needs_a_time_and_a_rate_above_zero() {
        assert_eq!(feed(&mut MovieOsc::default(), 0.0), None);
        let mut osc = MovieOsc::default();
        osc.receive(MovieOscMessage::FramesPerSecond(25.0), "AMB");
        osc.receive(
            MovieOscMessage::Time {
                time: 4.0,
                total: 0.0,
            },
            "AMB",
        );
        assert_eq!(
            osc.receive(MovieOscMessage::Name("amb.mp4".into()), "AMB"),
            None
        );
        let mut osc = MovieOsc::default();
        osc.receive(MovieOscMessage::FramesPerSecond(0.0), "AMB");
        osc.receive(
            MovieOscMessage::Time {
                time: 4.0,
                total: 10.0,
            },
            "AMB",
        );
        assert_eq!(
            osc.receive(MovieOscMessage::Name("amb.mp4".into()), "AMB"),
            None
        );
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

    // difference: onair/frozen-clips-follow-item-s-own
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
    fn a_report_cannot_have_played_longer_than_the_run() {
        // Just after the PLAY: the first frames, not the end of a run before.
        assert!(from_this_run(0.04, 20));
        assert!(!from_this_run(3.92, 20));
        // Half a second of slack, and 1 % of a long run.
        assert!(from_this_run(0.5, 0));
        assert!(!from_this_run(0.52, 0));
        assert!(from_this_run(3_630.0, 3_600_000));
        assert!(!from_this_run(3_637.0, 3_600_000));
    }

    #[test]
    fn the_file_name_is_compared_without_extension_or_case() {
        assert!(names_file("AMB.mp4", "amb"));
        assert!(names_file("amb", "AMB"));
        assert!(names_file("clips/AMB.v2.mov", "clips/amb.v2"));
        assert!(!names_file("CARD.png", "AMB"));
    }

    // difference: onair/frame-rate-server-s-fraction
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
