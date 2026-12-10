//! Ported from the `AudioLevelTrack` checks in `tools/test-preview.cpp`, check
//! for check, with their wording.

use super::*;

type T = AudioLevelTrack;

fn near(actual: f64, wanted: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - wanted).abs() <= tolerance,
        "{what}  (wanted {wanted}, got {actual})"
    );
}

#[test]
fn dbfs_maps_the_way_a_meter_expects() {
    near(T::dbfs_for(1.0), 0.0, 0.001, "full scale is 0 dBFS");
    near(
        T::dbfs_for(0.5),
        -6.02,
        0.05,
        "half amplitude is about -6 dBFS",
    );
    near(
        T::dbfs_for(0.25),
        -12.04,
        0.05,
        "a quarter is about -12 dBFS",
    );
    near(
        T::dbfs_for(0.0),
        T::DB_MIN,
        0.001,
        "digital silence reads as the floor, not negative infinity",
    );
    near(
        T::dbfs_for(-0.5),
        T::DB_MIN,
        0.001,
        "a negative peak cannot happen, and is floored rather than trusted",
    );
    near(
        T::dbfs_for(1.5),
        0.0,
        0.001,
        "over full scale is clamped to 0 dBFS",
    );
    assert!(
        T::dbfs_for(0.00001) >= T::DB_MIN,
        "a very quiet sample still sits on or above the floor"
    );
}

#[test]
fn a_slice_keeps_its_loudest_sample() {
    let mut track = T::new();
    track.add_peak(0, 0, 0.1);
    track.add_peak(5, 0, 0.9);
    track.add_peak(10, 0, 0.2);

    let levels = track.dbfs_at(0);
    assert_eq!(levels.len(), 1, "one channel was recorded");
    near(
        levels[0],
        T::dbfs_for(0.9),
        0.001,
        "the slice reports its peak, not the last sample in it",
    );
    assert!(
        levels[0] > T::dbfs_for(0.5),
        "the peak is not diluted by the quiet samples around it"
    );
}

#[test]
fn positions_map_to_the_right_slice() {
    let mut track = T::new();
    track.add_peak(0, 0, 0.2);
    track.add_peak(T::SLICE_MS, 0, 0.8);
    track.add_peak(T::SLICE_MS * 2, 0, 0.4);

    near(
        track.dbfs_at(0)[0],
        T::dbfs_for(0.2),
        0.001,
        "slice 0 reads its own peak",
    );
    near(
        track.dbfs_at(T::SLICE_MS - 1)[0],
        T::dbfs_for(0.2),
        0.001,
        "the last millisecond of a slice still belongs to it",
    );
    near(
        track.dbfs_at(T::SLICE_MS)[0],
        T::dbfs_for(0.8),
        0.001,
        "the first millisecond of the next slice belongs to the next one",
    );
    near(
        track.dbfs_at(T::SLICE_MS * 2)[0],
        T::dbfs_for(0.4),
        0.001,
        "slice 2 reads its own peak",
    );
}

#[test]
fn unanalysed_is_not_the_same_as_silent() {
    let mut track = T::new();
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

    let empty = T::new();
    assert!(
        empty.dbfs_at(0).is_empty(),
        "a file with no audio has no levels anywhere"
    );
    assert!(empty.is_empty(), "and reports itself as empty");
}

#[test]
fn every_channel_is_kept() {
    let mut track = T::new();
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
        T::DB_MIN,
        0.001,
        "a channel that was never written reads as silence, not as missing",
    );
}

#[test]
fn nonsense_is_refused_rather_than_stored() {
    let mut track = T::new();
    track.add_peak(-1, 0, 0.9);
    track.add_peak(0, -1, 0.9);
    track.add_peak(0, 99, 0.9);
    assert!(track.is_empty(), "nothing out of range was stored");
    assert_eq!(track.channels(), 0, "and no channel was invented");
}

#[test]
fn a_gap_is_filled_rather_than_skipped() {
    let mut track = T::new();
    track.add_peak(0, 0, 0.5);
    track.add_peak(1000, 0, 0.5);
    near(
        track.dbfs_at(1000)[0],
        T::dbfs_for(0.5),
        0.001,
        "a peak after a gap is still found at its own position",
    );
    near(
        track.dbfs_at(500)[0],
        T::DB_MIN,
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
        T::apply_ballistics(-40.0, -6.0, fall),
        -6.0,
        0.001,
        "a rise is taken immediately",
    );
    near(
        T::apply_ballistics(-6.0, -6.0, fall),
        -6.0,
        0.001,
        "an unchanged level stays put",
    );
    near(
        T::apply_ballistics(-6.0, -40.0, fall),
        -7.6,
        0.001,
        "a fall is limited to one step",
    );
    near(
        T::apply_ballistics(-39.0, -40.0, fall),
        -40.0,
        0.001,
        "a fall smaller than one step lands exactly on the target",
    );

    let mut level = 0.0;
    for _ in 0..200 {
        level = T::apply_ballistics(level, T::DB_MIN, fall);
    }
    near(
        level,
        T::DB_MIN,
        0.001,
        "a sustained fall reaches the floor and stops there",
    );
}
