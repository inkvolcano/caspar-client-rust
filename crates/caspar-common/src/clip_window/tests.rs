//! Ported from `tools/test-clipwindow.cpp`, check for check, with its wording.
//! The numbers are the OSC a CasparCG 2.5 server sent in build 321.

use super::*;

fn expect_near(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() < 0.0001,
        "{what}: got {actual}, expected {expected}"
    );
}

#[test]
fn seek_and_length() {
    // PLAY ... SEEK 100 LENGTH 250 at 25 fps: file/time [8.2, 32.12], file/clip [4.0, 10.0].
    let seek = from(8.2, 32.12, 4.0, 10.0);
    expect_near(seek.r#in, 4.0, "seek: in point");
    expect_near(
        seek.out,
        14.0,
        "seek: out point is in + length, not the length",
    );
    expect_near(seek.length, 10.0, "seek: plays LENGTH 250 = 10 s");
    expect_near(seek.elapsed, 4.2, "seek: played since the in point");
    expect_near(
        seek.remaining,
        5.8,
        "seek: time left counts to the out point, not the end of the file",
    );
}

#[test]
fn plain_play() {
    // Plain PLAY: file/time [3.68, 32.12], file/clip [0, 32.12].
    let plain = from(3.68, 32.12, 0.0, 32.12);
    expect_near(plain.length, 32.12, "plain: the whole file");
    expect_near(plain.elapsed, 3.68, "plain: elapsed is the file time");
    expect_near(plain.remaining, 28.44, "plain: time left");
}

#[test]
fn edges() {
    let no_clip = from(5.0, 30.0, 10.0, 0.0);
    expect_near(
        no_clip.length,
        20.0,
        "no clip length yet: the rest of the file",
    );
    expect_near(
        no_clip.elapsed,
        0.0,
        "a time before the in point is not negative",
    );
    expect_near(
        from(15.0, 32.0, 4.0, 10.0).remaining,
        0.0,
        "past the out point: nothing left, not negative",
    );
}
