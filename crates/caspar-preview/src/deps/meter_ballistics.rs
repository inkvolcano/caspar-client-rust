//! `Common/MeterBallistics.h`: what a level meter does between readings.
//!
//! Stands in for `caspar_common::meter_ballistics` (wave-1 item 2).
//!
//! Peaks are taken immediately and the fall is rate-limited. A peak marker sits
//! at the highest recent reading for long enough to be read. And a clip latches:
//! it stays lit until somebody clears it, because a clip you missed is exactly
//! the clip you needed to know about.
//!
//! The falls are in dB per second rather than per frame, because OSC arrives
//! when it arrives: a meter whose decay depended on the packet rate would fall
//! at a different speed on a busy server than on an idle one.

use std::sync::atomic::{AtomicU64, Ordering};

/// The floor, matching the audio meter and `AudioLevelTrack`.
pub fn db_min() -> f64 {
    -61.0
}

// -0.1 as bits. Not exactly 0.0: a converter that reports full scale as 0 dBFS
// will land a hair under it through any float conversion, and a clip indicator
// that misses real clips is worse than one that is a tenth of a decibel eager.
static CLIP_LEVEL: AtomicU64 = AtomicU64::new(0xBFB9_9999_9999_999A);

/// What counts as clipped.
pub fn clip_db() -> f64 {
    f64::from_bits(CLIP_LEVEL.load(Ordering::Relaxed))
}

/// A venue delivering to -1 or -2 dBTP sets its own (Settings, build 314):
/// called at startup and when the setting changes.
pub fn set_clip_db(db: f64) {
    CLIP_LEVEL.store(db.clamp(-20.0, 0.0).to_bits(), Ordering::Relaxed);
}

/// How long the peak marker sits before it starts to fall.
pub fn peak_hold_ms() -> i64 {
    1500
}

pub fn peak_fall_db_per_second() -> f64 {
    12.0
}

pub fn bar_fall_db_per_second() -> f64 {
    30.0
}

/// How long a reading stands before the meter stops believing it. The server
/// reports continuously while a layer plays, so a level that stops arriving
/// means playback stopped; past this, the bar falls to silence on its own.
pub fn stale_after_ms() -> i64 {
    1000
}

#[derive(Debug, Clone)]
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
        Self {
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
    pub fn new() -> Self {
        Self::default()
    }

    /// Silence, no peak, not clipped.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A level from the server, in dBFS. Rises are instant: a meter that eased
    /// into a transient would under-report it.
    pub fn add_reading(&mut self, db: f64, now_ms: i64) {
        let db = db.clamp(db_min(), 0.0);

        self.has_reading = true;

        // The target is adopted before the fall is applied, and the order is
        // not cosmetic: falling towards the previous level first would spend
        // one packet interval at the old reading, making the decay depend on
        // how often the server reports.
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

        // Latched. Silence afterwards does not clear it.
        if db >= clip_db() {
            self.is_clipped = true;
        }
    }

    /// Moves the fall on to this moment. Called by the repaint so the meter
    /// keeps falling while nothing is arriving.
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

        // The bar falls towards the last level reported, not past it. Unless
        // the reports have stopped, in which case silence is the honest answer.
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

    pub fn level(&self) -> f64 {
        self.level_db
    }

    pub fn peak(&self) -> f64 {
        self.peak_db
    }

    /// Whether the peak marker is worth drawing. At the floor it would sit on
    /// the bottom of the meter permanently, which reads as a fault.
    pub fn has_peak(&self) -> bool {
        self.has_reading && self.peak_db > db_min()
    }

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
pub(crate) static CLIP_LEVEL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-meter.cpp`.
    use super::*;

    fn near(actual: f64, wanted: f64, tolerance: f64, what: &str) {
        assert!(
            (actual - wanted).abs() <= tolerance,
            "{what}\n wanted: {wanted}\n    got: {actual}"
        );
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        CLIP_LEVEL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn the_clip_level_can_be_set() {
        let _guard = lock();
        set_clip_db(-2.0);
        let mut meter = Meter::new();
        meter.add_reading(-2.5, 0);
        assert!(
            !meter.clipped(),
            "clip level -2: a reading at -2.5 does not clip"
        );
        meter.add_reading(-1.9, 20);
        assert!(meter.clipped(), "clip level -2: a reading at -1.9 does");
        set_clip_db(5.0);
        near(
            clip_db(),
            0.0,
            0.001,
            "a clip level above full scale is brought to 0",
        );
        set_clip_db(-0.1);
        near(clip_db(), -0.1, 0.001, "and the default goes back");
    }

    #[test]
    fn a_fresh_meter_is_silent_and_clean() {
        let meter = Meter::new();
        near(meter.level(), db_min(), 0.001, "a new meter reads silence");
        near(meter.peak(), db_min(), 0.001, "and holds no peak");
        assert!(!meter.clipped(), "and is not clipped");
        assert!(!meter.has_peak(), "and draws no peak marker at all");
    }

    #[test]
    fn a_transient_is_taken_whole() {
        let mut meter = Meter::new();
        meter.add_reading(-20.0, 0);
        meter.add_reading(-2.0, 20);
        near(
            meter.level(),
            -2.0,
            0.001,
            "a rise is taken immediately and in full",
        );
        near(
            meter.peak(),
            -2.0,
            0.001,
            "and the peak marker goes with it",
        );
        assert!(meter.has_peak(), "and there is now a marker to draw");
    }

    #[test]
    fn the_fall_is_rate_limited_not_instant() {
        let mut meter = Meter::new();
        meter.add_reading(-2.0, 0);
        meter.add_reading(-40.0, 100);

        near(
            meter.level(),
            -5.0,
            0.001,
            "the bar falls at its rate, not straight to the reading",
        );
        assert!(
            meter.level() > -40.0,
            "so a brief dip does not blank the meter"
        );

        for t in (200..=3000).step_by(100) {
            meter.add_reading(-40.0, t);
        }
        near(
            meter.level(),
            -40.0,
            0.001,
            "and settles exactly on it rather than past it",
        );
    }

    #[test]
    fn a_steady_level_is_held_but_a_stopped_stream_is_not() {
        let mut reporting = Meter::new();
        for t in (0..=4000).step_by(40) {
            reporting.add_reading(-25.0, t);
        }
        near(
            reporting.level(),
            -25.0,
            0.001,
            "a steady level is held for as long as it is reported",
        );

        let mut stopped = Meter::new();
        stopped.add_reading(-25.0, 0);
        stopped.advance_to(500);
        near(
            stopped.level(),
            -25.0,
            0.001,
            "and a late packet does not make it twitch",
        );

        for t in (1100..=6000).step_by(100) {
            stopped.advance_to(t);
        }
        near(
            stopped.level(),
            db_min(),
            0.001,
            "but once the reports stop for good the meter goes quiet",
        );
    }

    #[test]
    fn the_fall_is_in_real_time_not_per_packet() {
        let mut dense = Meter::new();
        dense.add_reading(0.0, 0);
        for t in (10..=500).step_by(10) {
            dense.add_reading(db_min(), t);
        }

        let mut sparse = Meter::new();
        sparse.add_reading(0.0, 0);
        for t in (100..=500).step_by(100) {
            sparse.add_reading(db_min(), t);
        }

        near(
            dense.level(),
            sparse.level(),
            0.001,
            "half a second of decay is the same whether it arrived in 50 packets or 5",
        );
    }

    #[test]
    fn a_meter_keeps_falling_when_nothing_arrives() {
        let mut meter = Meter::new();
        meter.add_reading(-6.0, 0);
        meter.advance_to(500);
        near(meter.level(), -6.0, 0.001, "a fresh reading still stands");

        for t in (1100..=5000).step_by(100) {
            meter.advance_to(t);
        }
        near(meter.level(), db_min(), 0.001, "and reaches the floor");
        assert!(meter.level() >= db_min(), "without going below it");
    }

    #[test]
    fn the_peak_is_held_long_enough_to_read() {
        let mut meter = Meter::new();
        meter.add_reading(-3.0, 0);
        meter.add_reading(db_min(), 20);

        meter.advance_to(1000);
        near(
            meter.peak(),
            -3.0,
            0.001,
            "the peak marker is still there a second on",
        );

        for t in (1100..=4000).step_by(100) {
            meter.advance_to(t);
        }
        assert!(meter.peak() < -3.0, "and after the hold it starts to fall");
    }

    #[test]
    fn the_peak_never_sits_below_the_bar() {
        let mut meter = Meter::new();
        meter.add_reading(-30.0, 0);
        for t in (100..=3000).step_by(100) {
            meter.add_reading(-30.0, t);
            assert!(
                meter.peak() >= meter.level() - 0.001,
                "the peak marker is never below the bar"
            );
        }
    }

    #[test]
    fn a_clip_latches_until_it_is_cleared() {
        let _guard = lock();
        let mut meter = Meter::new();
        meter.add_reading(0.0, 0);
        assert!(meter.clipped(), "full scale clips");

        for t in (100..=10000).step_by(100) {
            meter.add_reading(db_min(), t);
        }
        assert!(
            meter.clipped(),
            "and ten seconds of silence does not clear it"
        );

        meter.clear_clip();
        assert!(!meter.clipped(), "only the operator clears it");

        meter.add_reading(db_min(), 11000);
        assert!(
            !meter.clipped(),
            "and it stays clear until something clips again"
        );
    }

    #[test]
    fn what_does_and_does_not_count_as_a_clip() {
        let _guard = lock();
        let mut at_full_scale = Meter::new();
        at_full_scale.add_reading(-0.05, 0);
        assert!(
            at_full_scale.clipped(),
            "a hair under full scale still clips"
        );

        let mut loud = Meter::new();
        loud.add_reading(-1.0, 0);
        assert!(
            !loud.clipped(),
            "but a loud level that is not at the top does not"
        );

        let mut hot = Meter::new();
        hot.add_reading(-0.2, 0);
        assert!(
            !hot.clipped(),
            "and neither does one just below the threshold"
        );
    }

    #[test]
    fn readings_outside_the_scale_are_brought_in() {
        let _guard = lock();
        let mut meter = Meter::new();
        meter.add_reading(6.0, 0);
        near(
            meter.level(),
            0.0,
            0.001,
            "a reading above full scale is held at the top",
        );
        assert!(meter.clipped(), "and counts as a clip, which it is");

        let mut quiet = Meter::new();
        quiet.add_reading(-200.0, 0);
        near(
            quiet.level(),
            db_min(),
            0.001,
            "and one below the floor is held at the floor",
        );
    }

    #[test]
    fn a_clock_going_backwards_does_not_break_it() {
        let mut meter = Meter::new();
        meter.add_reading(-6.0, 10000);

        let before = meter.level();
        meter.advance_to(5000);
        assert!(
            meter.level() <= before + 0.001,
            "a backwards clock never raises the bar"
        );

        for t in (5100..=20000).step_by(100) {
            meter.advance_to(t);
        }
        near(
            meter.level(),
            db_min(),
            0.001,
            "and it still decays once time moves forward again",
        );
    }

    #[test]
    fn reset_puts_everything_back() {
        let _guard = lock();
        let mut meter = Meter::new();
        meter.add_reading(0.0, 0);
        meter.advance_to(100);
        assert!(meter.clipped(), "a clip is showing");

        meter.reset();
        near(meter.level(), db_min(), 0.001, "reset silences the bar");
        near(meter.peak(), db_min(), 0.001, "and drops the peak");
        assert!(!meter.clipped(), "and clears the clip");
        assert!(!meter.has_peak(), "and draws no marker");

        meter.add_reading(-10.0, 999999);
        near(
            meter.level(),
            -10.0,
            0.001,
            "and the first reading after it is taken whole",
        );
    }

    #[test]
    fn the_constants_are_the_ones_the_meters_already_use() {
        near(db_min(), -61.0, 0.001, "the floor matches the other meters");
        assert!(
            peak_hold_ms() >= 1000,
            "the peak is held long enough to look up at"
        );
        assert!(
            bar_fall_db_per_second() > peak_fall_db_per_second(),
            "the bar falls faster than the marker, which is showing history"
        );
    }
}
