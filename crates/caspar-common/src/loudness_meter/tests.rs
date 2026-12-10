//! Ported from `tools/test-loudness.cpp`, check for check, with its wording:
//! the R128 meter against EBU Tech 3341's cases, and the OSC estimate's
//! behaviour.

use super::*;

fn expect_near(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        actual.is_finite() && (actual - expected).abs() <= tolerance,
        "{what}\n        got {actual}, expected {expected} +- {tolerance}"
    );
}

const TAU_STEP: f64 = 2.0 * std::f64::consts::PI;

/// Feeds seconds of a sine at a peak level in dBFS (silence for -inf) on the
/// given channels, in planar blocks of 10 ms as NDI delivers them.
#[allow(clippy::too_many_arguments)]
fn feed_with(
    meter: &mut Meter,
    rate: i32,
    channels: usize,
    seconds: f64,
    dbfs: f64,
    hz: f64,
    silent: &[usize],
    phase: &mut f64,
) {
    let amplitude = if dbfs.is_finite() {
        10f64.powf(dbfs / 20.0)
    } else {
        0.0
    };
    let block = (rate / 100) as usize;
    let total = (seconds * rate as f64) as usize;
    let mut planar = vec![0f32; block * channels];
    let mut done = 0;
    while done < total {
        for i in 0..block {
            let v = (amplitude * phase.sin()) as f32;
            *phase += TAU_STEP * hz / rate as f64;
            for c in 0..channels {
                planar[c * block + i] = if silent.contains(&c) { 0.0 } else { v };
            }
        }
        meter.add_planar(&planar, block, block);
        done += block;
    }
}

fn feed(meter: &mut Meter, rate: i32, channels: usize, seconds: f64, dbfs: f64) {
    feed_with(meter, rate, channels, seconds, dbfs, 1000.0, &[], &mut 0.0);
}

fn configured(rate: i32, channels: i32) -> Meter {
    let mut m = Meter::new();
    m.configure(rate, channels);
    m
}

#[test]
fn tech_3341_case_1() {
    // Stereo 1 kHz sine at -23 dBFS reads -23.0 LUFS.
    let mut m = configured(48000, 2);
    feed(&mut m, 48000, 2, 20.0, -23.0);
    expect_near(m.momentary(), -23.0, 0.1, "3341 case 1: momentary -23.0");
    expect_near(m.short_term(), -23.0, 0.1, "3341 case 1: short-term -23.0");
    expect_near(m.integrated(), -23.0, 0.1, "3341 case 1: integrated -23.0");
}

#[test]
fn tech_3341_case_2() {
    let mut m = configured(48000, 2);
    feed(&mut m, 48000, 2, 20.0, -33.0);
    expect_near(
        m.integrated(),
        -33.0,
        0.1,
        "3341 case 2: -33 dBFS reads -33.0",
    );
}

#[test]
fn tech_3341_case_3() {
    // -36, -23, -36 dBFS for 10, 60, 10 s: the quiet parts are gated out.
    let mut m = configured(48000, 2);
    let mut phase = 0.0;
    feed_with(&mut m, 48000, 2, 10.0, -36.0, 1000.0, &[], &mut phase);
    feed_with(&mut m, 48000, 2, 60.0, -23.0, 1000.0, &[], &mut phase);
    feed_with(&mut m, 48000, 2, 10.0, -36.0, 1000.0, &[], &mut phase);
    expect_near(
        m.integrated(),
        -23.0,
        0.1,
        "3341 case 3: the relative gate leaves out the -36 dBFS parts",
    );
}

#[test]
fn tech_3341_case_4() {
    // -72, -36, -23, -36, -72 dBFS for 10, 10, 60, 10, 10 s.
    let mut m = configured(48000, 2);
    let mut phase = 0.0;
    for (seconds, dbfs) in [
        (10.0, -72.0),
        (10.0, -36.0),
        (60.0, -23.0),
        (10.0, -36.0),
        (10.0, -72.0),
    ] {
        feed_with(&mut m, 48000, 2, seconds, dbfs, 1000.0, &[], &mut phase);
    }
    expect_near(
        m.integrated(),
        -23.0,
        0.1,
        "3341 case 4: below -70 LUFS is never counted",
    );
}

#[test]
fn k_weighting_follows_the_rate() {
    let mut m = configured(44100, 2);
    feed(&mut m, 44100, 2, 10.0, -23.0);
    expect_near(m.integrated(), -23.0, 0.1, "44.1 kHz reads the same");
}

#[test]
fn one_channel_of_two() {
    let mut m = configured(48000, 2);
    feed_with(&mut m, 48000, 2, 10.0, -20.0, 1000.0, &[1], &mut 0.0);
    expect_near(
        m.integrated(),
        -23.01,
        0.1,
        "the same sine on one channel of two is 3 dB quieter",
    );
}

#[test]
fn five_one_weights() {
    // The LFE does not count, the surrounds count 1.41.
    let mut lfe = configured(48000, 6);
    feed_with(
        &mut lfe,
        48000,
        6,
        10.0,
        -20.0,
        1000.0,
        &[0, 1, 2, 4, 5],
        &mut 0.0,
    );
    assert!(
        !is_reading(lfe.integrated()),
        "5.1: sound only on the LFE measures nothing"
    );

    let mut surround = configured(48000, 6);
    feed_with(
        &mut surround,
        48000,
        6,
        10.0,
        -23.0,
        1000.0,
        &[0, 1, 2, 3, 5],
        &mut 0.0,
    );
    expect_near(
        surround.integrated(),
        -26.01 + 10.0 * 1.41f64.log10(),
        0.1,
        "5.1: a surround channel weighs 1.41",
    );
}

#[test]
fn a_low_tone_counts_for_less() {
    let mut low = configured(48000, 2);
    feed_with(&mut low, 48000, 2, 10.0, -23.0, 40.0, &[], &mut 0.0);
    assert!(
        low.integrated() < -23.5,
        "a 40 Hz tone reads lower than the same level at 1 kHz"
    );
}

#[test]
fn no_reading_before_there_is_enough_audio() {
    let mut m = configured(48000, 2);
    feed(&mut m, 48000, 2, 0.3, -23.0);
    assert!(
        !is_reading(m.momentary()),
        "less than 400 ms: no momentary yet"
    );
    assert!(
        !is_reading(m.short_term()),
        "less than 3 s: no short-term yet"
    );
    feed(&mut m, 48000, 2, 0.2, -23.0);
    assert!(
        is_reading(m.momentary()),
        "after 400 ms: a momentary reading"
    );
    m.reset();
    assert!(
        !is_reading(m.integrated()) && m.seconds() == 0.0,
        "reset starts again"
    );
}

#[test]
fn silence_measures_nothing() {
    let mut m = configured(48000, 2);
    feed(&mut m, 48000, 2, 5.0, f64::NEG_INFINITY);
    assert!(
        !is_reading(m.integrated()) && !is_reading(m.short_term()),
        "silence: no reading"
    );
}

#[test]
fn interleaved_reads_the_same_as_planar() {
    let mut m = configured(48000, 2);
    let a = 10f64.powf(-23.0 / 20.0);
    let mut data = vec![0f32; 48000 * 2];
    let mut phase: f64 = 0.0;
    for _second in 0..5 {
        for i in 0..48000 {
            let v = (a * phase.sin()) as f32;
            phase += TAU_STEP * 1000.0 / 48000.0;
            data[i * 2] = v;
            data[i * 2 + 1] = v;
        }
        m.add_interleaved(&data, 48000);
    }
    expect_near(
        m.integrated(),
        -23.0,
        0.1,
        "interleaved samples read the same",
    );
}

#[test]
fn the_estimate_from_osc_peaks() {
    let mut e = PeakEstimate::new();
    let peak = 10f64.powf(-23.0 / 20.0);
    let mut t: i64 = 1_000_000;
    for _ in 0..50 * 10 {
        e.add(&[peak, peak], t);
        t += 20;
    }
    expect_near(
        e.short_term(t),
        -23.0 - 0.69,
        0.1,
        "estimate: steady peaks at -23 dBFS read about -23.7",
    );
    expect_near(
        e.integrated(),
        -23.0 - 0.69,
        0.1,
        "estimate: integrated the same",
    );

    e.add(&[peak, peak], t + 5000);
    assert!(
        is_reading(e.short_term(t + 5000)),
        "estimate: after a gap, a new reading"
    );
    assert!(
        !is_reading(e.short_term(t + 9000)),
        "estimate: no readings for 4 s, no short-term"
    );

    e.reset();
    assert!(!is_reading(e.integrated()), "estimate: reset starts again");
}

#[test]
fn shown_with_one_decimal_or_a_dash() {
    assert!(
        text(-23.04) == "-23.0" && text(none()) == "\u{2013}",
        "shown with one decimal, or a dash"
    );
}
