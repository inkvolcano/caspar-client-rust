//! `Common/MeterBallistics.h`: what a level meter does between readings.
//!
//! The Audio Levels panel draws whatever number arrived last. The server sends
//! levels over OSC a handful of times a second, and each one replaces the one
//! before it, so the meter shows a sequence of instants rather than a level.
//! Two things follow, and both matter on air:
//!
//! - A transient is invisible. A single frame at -2 dB between two frames at
//!   -20 is drawn for one refresh and then gone.
//! - Clipping leaves no trace at all. The one thing a meter exists to tell you
//!   is the thing this one forgets fastest.
//!
//! So: peaks are taken immediately and the fall is rate-limited, which is what
//! every hardware meter has done since VU. A peak marker sits at the highest
//! recent reading for long enough to be read. And a clip latches - it stays lit
//! until somebody clears it, because a clip you missed is exactly the clip you
//! needed to know about.
//!
//! The falls are in dB per second rather than per frame, because OSC arrives
//! when it arrives: a meter whose decay depended on the packet rate would fall
//! at a different speed on a busy server than on an idle one.

use std::sync::atomic::{AtomicU64, Ordering};

/// The floor, matching AudioMeterWidget and AudioLevelTrack so the server's
/// meters and the preview's meters mean the same thing.
pub fn db_min() -> f64 {
    -61.0
}

/// -0.1 as f64 bits; the process-wide clip level, as the original's function
/// static.
static CLIP_LEVEL: AtomicU64 = AtomicU64::new(0xBFB9_9999_9999_999A);

/// What counts as clipped. Not exactly 0.0: a converter that reports full
/// scale as 0 dBFS will land a hair under it through any float conversion, and
/// a clip indicator that misses real clips is worse than one that is a tenth
/// of a decibel eager.
pub fn clip_db() -> f64 {
    f64::from_bits(CLIP_LEVEL.load(Ordering::Relaxed))
}

/// A venue delivering to -1 or -2 dBTP sets its own (Settings, build 314):
/// called at startup and when the setting changes. Bounded to -20..0.
pub fn set_clip_db(db: f64) {
    // qBound(min, v, max) is qMax(min, qMin(max, v)), with Qt's comparisons:
    // qMin(a, b) is `a < b ? a : b` and qMax(a, b) is `a < b ? b : a`, so a
    // NaN comes out as -20 (f64::min/max would ignore it and give 0).
    let q_min = |a: f64, b: f64| if a < b { a } else { b };
    let q_max = |a: f64, b: f64| if a < b { b } else { a };
    let bounded = q_max(-20.0, q_min(0.0, db));
    CLIP_LEVEL.store(bounded.to_bits(), Ordering::Relaxed);
}

/// How long the peak marker sits before it starts to fall.
pub fn peak_hold_ms() -> i64 {
    1500
}

/// After the hold, the marker falls slowly - it is showing history. The bar
/// itself falls faster, because it is showing now.
pub fn peak_fall_db_per_second() -> f64 {
    12.0
}

/// How fast the bar falls, in dB per second.
pub fn bar_fall_db_per_second() -> f64 {
    30.0
}

/// How long a reading stands before the meter stops believing it. A level that
/// stops arriving means playback stopped; past this, the bar falls to silence
/// on its own.
pub fn stale_after_ms() -> i64 {
    1000
}

/// One audio meter bar: level, held peak and clip indicator, moved by the ballistics rules.
#[derive(Debug, Clone, PartialEq)]
pub struct Meter {
    level_db: f64,
    peak_db: f64,
    target_db: f64,
    last_reading_ms: i64,
    peak_set_at_ms: i64,
    last_advance_ms: i64,
    is_clipped: bool,
    has_reading: bool,
}

impl Default for Meter {
    fn default() -> Self {
        Meter {
            level_db: -61.0,
            peak_db: -61.0,
            target_db: -61.0,
            last_reading_ms: -1,
            peak_set_at_ms: -1,
            last_advance_ms: -1,
            is_clipped: false,
            has_reading: false,
        }
    }
}

impl Meter {
    /// Creates a `Meter` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Silence, no peak, not clipped.
    pub fn reset(&mut self) {
        *self = Meter {
            level_db: db_min(),
            peak_db: db_min(),
            target_db: db_min(),
            ..Meter::default()
        };
    }

    /// A level from the server, in dBFS. Rises are instant: a meter that eased
    /// into a transient would under-report it.
    pub fn add_reading(&mut self, db: f64, now_ms: i64) {
        let mut db = db;
        if db < db_min() {
            db = db_min();
        }
        if db > 0.0 {
            db = 0.0;
        }

        self.has_reading = true;

        // The target is adopted before the fall is applied, and the order is
        // not cosmetic: falling towards the previous level first would make
        // the decay depend on how often the server reports.
        self.target_db = db;
        self.last_reading_ms = now_ms;

        self.advance_to(now_ms);

        if db > self.level_db {
            self.level_db = db;
        }

        if db >= self.peak_db {
            self.peak_db = db;
            self.peak_set_at_ms = now_ms;
        }

        // Latched: the operator's question is "did it clip", not "is it
        // clipping".
        if db >= clip_db() {
            self.is_clipped = true;
        }
    }

    /// Moves the fall on to this moment. Called by the repaint timer so the
    /// meter keeps falling while nothing is arriving.
    pub fn advance_to(&mut self, now_ms: i64) {
        if self.last_advance_ms < 0 {
            self.last_advance_ms = now_ms;
            return;
        }

        let elapsed = now_ms - self.last_advance_ms;
        self.last_advance_ms = now_ms;

        // A clock that went backwards must not drive the meter upwards or
        // stall it forever.
        if elapsed <= 0 {
            return;
        }

        let seconds = elapsed as f64 / 1000.0;

        let stale = self.last_reading_ms < 0 || now_ms - self.last_reading_ms > stale_after_ms();
        let floor_now = if stale { db_min() } else { self.target_db };

        self.level_db = fallen(self.level_db, bar_fall_db_per_second() * seconds);
        if self.level_db < floor_now {
            self.level_db = floor_now;
        }

        if self.peak_set_at_ms >= 0 && now_ms - self.peak_set_at_ms > peak_hold_ms() {
            self.peak_db = fallen(self.peak_db, peak_fall_db_per_second() * seconds);
        }

        // A peak that has fallen to meet the bar is no longer telling you
        // anything the bar is not.
        if self.peak_db < self.level_db {
            self.peak_db = self.level_db;
        }
    }

    /// Level shown, in dB.
    pub fn level(&self) -> f64 {
        self.level_db
    }

    /// Peak held, in dB.
    pub fn peak(&self) -> f64 {
        self.peak_db
    }

    /// Whether the peak marker is worth drawing. At the floor it would sit on
    /// the bottom of the meter permanently, which reads as a fault.
    pub fn has_peak(&self) -> bool {
        self.has_reading && self.peak_db > db_min()
    }

    /// Whether the clip indicator is lit.
    pub fn clipped(&self) -> bool {
        self.is_clipped
    }

    /// Cleared by the operator, never by the meter.
    pub fn clear_clip(&mut self) {
        self.is_clipped = false;
    }
}

fn fallen(db: f64, amount: f64) -> f64 {
    let result = db - amount;
    if result < db_min() {
        db_min()
    } else {
        result
    }
}

#[cfg(test)]
mod tests;
