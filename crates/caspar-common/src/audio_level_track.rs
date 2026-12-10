//! `Common/AudioLevelTrack.h`: audio levels for a file, laid out on a timeline
//! so they can be looked up by playback position.
//!
//! The preview panel cannot tap the audio its player is playing, so it decodes
//! the file's audio separately and keeps the peak per channel for each slice
//! of the timeline. The meter then indexes that by the player's position: it
//! cannot drift out of sync, scrubbing shows the level at the point you scrub
//! to, and a paused frame still shows what that moment sounds like.

/// Eight covers every layout CasparCG routinely carries, and fixing the width
/// keeps a slice a flat 32 bytes.
const MAX_CHANNELS: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Slice {
    peak: [f32; MAX_CHANNELS],
}

/// Peak levels per audio channel recorded over time, one reading per slice, for drawing a level track under a clip.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioLevelTrack {
    slices: Vec<Slice>,
    channel_count: usize,
}

impl AudioLevelTrack {
    /// One peak per channel per slice. 20 ms is 50 readings a second, which is
    /// finer than the eye resolves on a meter and keeps an hour of stereo under
    /// a megabyte.
    pub const SLICE_MS: i64 = 20;

    /// The floor the meters draw from, matching AudioMeterWidget.
    pub const DB_MIN: f64 = -61.0;

    /// Creates an `AudioLevelTrack` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// A normalised peak in 0..1 as dBFS, floored rather than running off to
    /// negative infinity at digital silence.
    pub fn dbfs_for(peak: f64) -> f64 {
        if peak <= 0.0 {
            return Self::DB_MIN;
        }
        let db = 20.0 * peak.log10();
        db.clamp(Self::DB_MIN, 0.0)
    }

    /// Removes everything.
    pub fn clear(&mut self) {
        self.slices.clear();
        self.channel_count = 0;
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.slices.is_empty()
    }

    /// Number of audio channels recorded.
    pub fn channels(&self) -> usize {
        self.channel_count
    }

    /// How much of the file has been analysed.
    pub fn analysed_to_ms(&self) -> i64 {
        self.slices.len() as i64 * Self::SLICE_MS
    }

    /// Records a peak. Keeps the largest magnitude seen in the slice rather
    /// than averaging: a meter that missed a transient would be lying about
    /// headroom.
    pub fn add_peak(&mut self, time_ms: i64, channel: i32, peak: f64) {
        if time_ms < 0 || channel < 0 || channel as usize >= MAX_CHANNELS {
            return;
        }
        let channel = channel as usize;
        if channel >= self.channel_count {
            self.channel_count = channel + 1;
        }

        let index = (time_ms / Self::SLICE_MS) as usize;
        // A gap costs nothing to fill and saves every reader from having to
        // wonder whether one is there.
        if self.slices.len() <= index {
            self.slices.resize(index + 1, Slice::default());
        }

        let slice = &mut self.slices[index];
        if peak > slice.peak[channel] as f64 {
            slice.peak[channel] = peak as f32;
        }
    }

    /// The peaks at this position, one per channel, in dBFS. Empty when the
    /// position has not been analysed - which the caller shows as no meter
    /// rather than as silence, because those are different things.
    pub fn dbfs_at(&self, time_ms: i64) -> Vec<f64> {
        if self.slices.is_empty() || time_ms < 0 {
            return Vec::new();
        }
        let index = (time_ms / Self::SLICE_MS) as usize;
        let Some(slice) = self.slices.get(index) else {
            return Vec::new();
        };
        slice.peak[..self.channel_count]
            .iter()
            .map(|&p| Self::dbfs_for(p as f64))
            .collect()
    }

    /// Peaks are taken immediately so nothing is under-reported, and the fall
    /// is rate-limited so the eye can follow it.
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
}

#[cfg(test)]
mod tests;
