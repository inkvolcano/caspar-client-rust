//! `Common/AudioLevelTrack.h`: audio levels for a file, laid out on a timeline
//! so they can be looked up by playback position.
//!
//! Stands in for `caspar_common::audio_level_track` (wave-1 item 2).
//!
//! The preview panel decodes the file's audio separately from the player and
//! keeps the peak per channel for each slice of the timeline; the meter indexes
//! that by the player's position. So the meter cannot drift, scrubbing shows
//! the level at the point scrubbed to, and a paused frame still shows what that
//! moment sounds like.

/// One peak per channel per slice. 20 ms is 50 readings a second, which is
/// finer than the eye resolves on a meter and keeps an hour of stereo under a
/// megabyte.
pub const SLICE_MS: i64 = 20;

/// The floor the meters draw from, matching the audio meter so the preview's
/// meters and the server's meters mean the same thing.
pub const DB_MIN: f64 = -61.0;

/// Eight covers every layout CasparCG routinely carries, and fixing the width
/// keeps a slice a flat 32 bytes.
const MAX_CHANNELS: usize = 8;

/// A normalised peak in 0..1 as dBFS, floored rather than running off to
/// negative infinity at digital silence.
#[allow(clippy::manual_clamp)] // the original's comparisons, kept for what they do with NaN
pub fn dbfs_for(peak: f64) -> f64 {
    if peak <= 0.0 {
        return DB_MIN;
    }
    let db = 20.0 * peak.log10();
    if db < DB_MIN {
        DB_MIN
    } else if db > 0.0 {
        0.0
    } else {
        db
    }
}

/// Peaks are taken immediately so nothing is under-reported, and the fall is
/// rate-limited so the eye can follow it.
pub fn apply_ballistics(previous_db: f64, target_db: f64, fall_db_per_frame: f64) -> f64 {
    if target_db >= previous_db {
        return target_db;
    }
    let fallen = previous_db - fall_db_per_frame;
    if fallen < target_db {
        target_db
    } else {
        fallen
    }
}

#[derive(Debug, Clone, Default)]
pub struct AudioLevelTrack {
    slices: Vec<[f32; MAX_CHANNELS]>,
    channel_count: usize,
}

impl AudioLevelTrack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.slices.clear();
        self.channel_count = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.slices.is_empty()
    }

    pub fn channels(&self) -> usize {
        self.channel_count
    }

    /// How much of the file has been analysed.
    pub fn analysed_to_ms(&self) -> i64 {
        self.slices.len() as i64 * SLICE_MS
    }

    /// Records a peak. Called once per sample during decoding, so it keeps the
    /// largest magnitude seen in the slice rather than averaging: a meter that
    /// missed a transient would be lying about headroom.
    pub fn add_peak(&mut self, time_ms: i64, channel: i32, peak: f64) {
        if time_ms < 0 || channel < 0 || channel as usize >= MAX_CHANNELS {
            return;
        }
        let channel = channel as usize;
        if channel >= self.channel_count {
            self.channel_count = channel + 1;
        }

        let index = (time_ms / SLICE_MS) as usize;

        // Decoded buffers arrive in order, but a gap costs nothing to fill and
        // saves every reader from having to wonder whether one is there.
        if self.slices.len() <= index {
            self.slices.resize(index + 1, [0.0; MAX_CHANNELS]);
        }

        let slice = &mut self.slices[index];
        if peak > slice[channel] as f64 {
            slice[channel] = peak as f32;
        }
    }

    /// The peaks at this position, one per channel, in dBFS. Empty when the
    /// position has not been analysed - which the caller shows as no meter
    /// rather than as silence, because those are different things.
    pub fn dbfs_at(&self, time_ms: i64) -> Vec<f64> {
        if self.slices.is_empty() || time_ms < 0 {
            return Vec::new();
        }
        let index = (time_ms / SLICE_MS) as usize;
        let Some(slice) = self.slices.get(index) else {
            return Vec::new();
        };
        slice[..self.channel_count]
            .iter()
            .map(|peak| dbfs_for(*peak as f64))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-preview.cpp`.
    use super::*;

    fn near(actual: f64, wanted: f64, tolerance: f64, what: &str) {
        assert!(
            (actual - wanted).abs() <= tolerance,
            "{what} (wanted {wanted} +/- {tolerance}, got {actual})"
        );
    }

    #[test]
    fn dbfs_maps_the_way_a_meter_expects() {
        near(dbfs_for(1.0), 0.0, 0.001, "full scale is 0 dBFS");
        near(
            dbfs_for(0.5),
            -6.02,
            0.05,
            "half amplitude is about -6 dBFS",
        );
        near(dbfs_for(0.25), -12.04, 0.05, "a quarter is about -12 dBFS");
        near(
            dbfs_for(0.0),
            DB_MIN,
            0.001,
            "digital silence reads as the floor, not negative infinity",
        );
        near(
            dbfs_for(-0.5),
            DB_MIN,
            0.001,
            "a negative peak cannot happen, and is floored rather than trusted",
        );
        near(
            dbfs_for(1.5),
            0.0,
            0.001,
            "over full scale is clamped to 0 dBFS",
        );
        assert!(
            dbfs_for(0.00001) >= DB_MIN,
            "a very quiet sample still sits on or above the floor"
        );
    }

    #[test]
    fn a_slice_keeps_its_loudest_sample() {
        let mut track = AudioLevelTrack::new();
        track.add_peak(0, 0, 0.1);
        track.add_peak(5, 0, 0.9);
        track.add_peak(10, 0, 0.2);

        let levels = track.dbfs_at(0);
        assert_eq!(levels.len(), 1, "one channel was recorded");
        // The peak is stored as a float, as the original stores it.
        near(
            levels[0],
            dbfs_for(0.9f32 as f64),
            0.001,
            "the slice reports its peak, not the last sample in it",
        );
        assert!(
            levels[0] > dbfs_for(0.5),
            "the peak is not diluted by the quiet samples around it"
        );
    }

    #[test]
    fn positions_map_to_the_right_slice() {
        let mut track = AudioLevelTrack::new();
        track.add_peak(0, 0, 0.2);
        track.add_peak(SLICE_MS, 0, 0.8);
        track.add_peak(SLICE_MS * 2, 0, 0.4);

        near(
            track.dbfs_at(0)[0],
            dbfs_for(0.2),
            0.001,
            "slice 0 reads its own peak",
        );
        near(
            track.dbfs_at(SLICE_MS - 1)[0],
            dbfs_for(0.2),
            0.001,
            "the last millisecond of a slice still belongs to it",
        );
        near(
            track.dbfs_at(SLICE_MS)[0],
            dbfs_for(0.8),
            0.001,
            "the first millisecond of the next slice belongs to the next one",
        );
        near(
            track.dbfs_at(SLICE_MS * 2)[0],
            dbfs_for(0.4),
            0.001,
            "slice 2 reads its own peak",
        );
    }

    #[test]
    fn unanalysed_is_not_the_same_as_silent() {
        let mut track = AudioLevelTrack::new();
        track.add_peak(0, 0, 0.5);

        assert!(
            !track.dbfs_at(0).is_empty(),
            "an analysed position has levels"
        );
        assert!(
            track.dbfs_at(60000).is_empty(),
            "a position past the decoded end has no levels"
        );
        assert!(
            track.dbfs_at(-1).is_empty(),
            "a negative position has no levels"
        );

        let empty = AudioLevelTrack::new();
        assert!(
            empty.dbfs_at(0).is_empty(),
            "a file with no audio has no levels anywhere"
        );
        assert!(empty.is_empty(), "and reports itself as empty");
    }

    #[test]
    fn every_channel_is_kept() {
        let mut track = AudioLevelTrack::new();
        track.add_peak(0, 0, 0.9);
        track.add_peak(0, 1, 0.1);
        assert_eq!(track.channels(), 2, "two channels were seen");

        let levels = track.dbfs_at(0);
        assert_eq!(levels.len(), 2, "both channels are reported");
        assert!(
            levels[0] > levels[1],
            "the channels are not confused with each other"
        );

        track.add_peak(0, 5, 0.0);
        assert_eq!(track.channels(), 6, "a later channel widens the reading");
        assert_eq!(
            track.dbfs_at(0).len(),
            6,
            "and every channel up to it is reported"
        );
        near(
            track.dbfs_at(0)[4],
            DB_MIN,
            0.001,
            "a channel that was never written reads as silence, not as missing",
        );
    }

    #[test]
    fn nonsense_is_refused_rather_than_stored() {
        let mut track = AudioLevelTrack::new();
        track.add_peak(-1, 0, 0.9);
        track.add_peak(0, -1, 0.9);
        track.add_peak(0, 99, 0.9);
        assert!(track.is_empty(), "nothing out of range was stored");
        assert_eq!(track.channels(), 0, "and no channel was invented");
    }

    #[test]
    fn a_gap_is_filled_rather_than_skipped() {
        let mut track = AudioLevelTrack::new();
        track.add_peak(0, 0, 0.5);
        track.add_peak(1000, 0, 0.5);

        near(
            track.dbfs_at(1000)[0],
            dbfs_for(0.5),
            0.001,
            "a peak after a gap is still found at its own position",
        );
        near(
            track.dbfs_at(500)[0],
            DB_MIN,
            0.001,
            "the gap itself reads as silence",
        );
        assert!(
            track.analysed_to_ms() >= 1000,
            "the track covers the whole span"
        );
    }

    #[test]
    fn meters_rise_at_once_and_fall_slowly() {
        let fall = 1.6;
        near(
            apply_ballistics(-40.0, -6.0, fall),
            -6.0,
            0.001,
            "a rise is taken immediately",
        );
        near(
            apply_ballistics(-6.0, -6.0, fall),
            -6.0,
            0.001,
            "an unchanged level stays put",
        );
        near(
            apply_ballistics(-6.0, -40.0, fall),
            -7.6,
            0.001,
            "a fall is limited to one step",
        );
        near(
            apply_ballistics(-39.0, -40.0, fall),
            -40.0,
            0.001,
            "a fall smaller than one step lands exactly on the target",
        );

        let mut level = 0.0;
        for _ in 0..200 {
            level = apply_ballistics(level, DB_MIN, fall);
        }
        near(
            level,
            DB_MIN,
            0.001,
            "a sustained fall reaches the floor and stops there",
        );
    }
}
