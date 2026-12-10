//! Ported from `tools/test-meter.cpp`, check for check, with its wording.
//!
//! These tests are about the two properties the ballistics fix: a peak is
//! never under-reported, and a clip is never quietly dropped. Everything else
//! is about the ways a meter can lie while looking fine.
//!
//! The clip level is process-wide, as in the original, so every test holds
//! `LOCK` while it runs; the one that changes the level puts it back.

use super::*;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

fn guard() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn near(actual: f64, wanted: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - wanted).abs() <= tolerance,
        "{what}\n         wanted: {wanted}\n            got: {actual}"
    );
}

fn fresh() -> Meter {
    let mut meter = Meter::new();
    meter.reset();
    meter
}

#[test]
fn the_clip_level_can_be_set() {
    let _g = guard();
    // Build 314: a venue's own clip level, and the default put back after.
    set_clip_db(-2.0);
    let mut meter = fresh();
    meter.add_reading(-2.5, 0);
    let first = meter.clipped();
    meter.add_reading(-1.9, 20);
    let second = meter.clipped();
    set_clip_db(5.0);
    let capped = clip_db();
    set_clip_db(-0.1);
    assert!(!first, "clip level -2: a reading at -2.5 does not clip");
    assert!(second, "clip level -2: a reading at -1.9 does");
    near(
        capped,
        0.0,
        0.001,
        "a clip level above full scale is brought to 0",
    );
    near(clip_db(), -0.1, 0.001, "and the default goes back");
}

#[test]
fn a_fresh_meter_is_silent_and_clean() {
    let _g = guard();
    let meter = fresh();
    near(meter.level(), db_min(), 0.001, "a new meter reads silence");
    near(meter.peak(), db_min(), 0.001, "and holds no peak");
    assert!(!meter.clipped(), "and is not clipped");
    assert!(!meter.has_peak(), "and draws no peak marker at all");
}

#[test]
fn a_transient_is_taken_whole() {
    let _g = guard();
    let mut meter = fresh();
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
    let _g = guard();
    let mut meter = fresh();
    meter.add_reading(-2.0, 0);
    meter.add_reading(-40.0, 100);

    // A tenth of a second at 30 dB/s is 3 dB, not the whole 38.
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
    let _g = guard();
    let mut reporting = fresh();
    for t in (0..=4000).step_by(40) {
        reporting.add_reading(-25.0, t);
    }
    near(
        reporting.level(),
        -25.0,
        0.001,
        "a steady level is held for as long as it is reported",
    );

    let mut stopped = fresh();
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
    let _g = guard();
    let mut dense = fresh();
    dense.add_reading(0.0, 0);
    for t in (10..=500).step_by(10) {
        dense.add_reading(db_min(), t);
    }

    let mut sparse = fresh();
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
    let _g = guard();
    let mut meter = fresh();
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
    let _g = guard();
    let mut meter = fresh();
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
    let _g = guard();
    let mut meter = fresh();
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
    let _g = guard();
    let mut meter = fresh();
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
    let _g = guard();
    let mut at_full_scale = fresh();
    at_full_scale.add_reading(-0.05, 0);
    assert!(
        at_full_scale.clipped(),
        "a hair under full scale still clips"
    );

    let mut loud = fresh();
    loud.add_reading(-1.0, 0);
    assert!(
        !loud.clipped(),
        "but a loud level that is not at the top does not"
    );

    let mut hot = fresh();
    hot.add_reading(-0.2, 0);
    assert!(
        !hot.clipped(),
        "and neither does one just below the threshold"
    );
}

#[test]
fn readings_outside_the_scale_are_brought_in() {
    let _g = guard();
    let mut meter = fresh();
    meter.add_reading(6.0, 0);
    near(
        meter.level(),
        0.0,
        0.001,
        "a reading above full scale is held at the top",
    );
    assert!(meter.clipped(), "and counts as a clip, which it is");

    let mut quiet = fresh();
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
    let _g = guard();
    let mut meter = fresh();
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
    let _g = guard();
    let mut meter = fresh();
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

#[test]
fn a_nan_clip_level_bounds_as_qt_does() {
    let _g = guard();
    // qBound(-20.0, NaN, 0.0) is -20 with Qt's qMin/qMax (found by
    // caspar-preview's differential test, item 179); infinities clamp.
    set_clip_db(f64::NAN);
    let nan = clip_db();
    set_clip_db(f64::INFINITY);
    let high = clip_db();
    set_clip_db(f64::NEG_INFINITY);
    let low = clip_db();
    set_clip_db(-0.1);
    assert_eq!(nan, -20.0);
    assert_eq!(high, 0.0);
    assert_eq!(low, -20.0);
}
