//! `Common/LoudnessMeter.h`: loudness (build 312). EBU R128 / ITU-R BS.1770-4
//! measured from a channel's own audio, and a labelled estimate when only the
//! OSC peak levels are there.
//!
//! Stands in for `caspar_common::loudness_meter` (wave-1 item 2).
//!
//! - [`Meter`]: the real measurement, from samples: K-weighting, momentary
//!   (400 ms), short-term (3 s) and integrated loudness with the absolute
//!   (-70 LUFS) and relative (-10 LU) gates. Fed from the channel's NDI audio.
//! - [`PeakEstimate`]: what can be said from CasparCG's OSC levels, which are
//!   per-frame peaks with no weighting: each peak treated as a sine's, gated
//!   the same way. It reads high on speech, so it is always shown as an
//!   estimate.

use std::collections::VecDeque;

/// No reading yet.
pub fn none() -> f64 {
    f64::NEG_INFINITY
}

pub fn is_reading(lufs: f64) -> bool {
    lufs.is_finite()
}

pub fn to_lufs(energy: f64) -> f64 {
    if energy > 0.0 {
        -0.691 + 10.0 * energy.log10()
    } else {
        none()
    }
}

pub fn to_energy(lufs: f64) -> f64 {
    if is_reading(lufs) {
        10f64.powf((lufs + 0.691) / 10.0)
    } else {
        0.0
    }
}

/// BS.1770 channel weights: surrounds count 1.41, the LFE not at all. Only a
/// six-channel signal is read as 5.1 (L R C LFE Ls Rs); anything else weighs
/// every channel 1.
pub fn channel_weight(channel: usize, channels: usize) -> f64 {
    if channels == 6 {
        if channel == 3 {
            return 0.0;
        }
        if channel == 4 || channel == 5 {
            return 1.41;
        }
    }
    1.0
}

/// As shown: one decimal, or a dash before there is a reading.
pub fn text(lufs: f64) -> String {
    if is_reading(lufs) {
        crate::qt::fmt_f(lufs, 1)
    } else {
        "\u{2013}".to_string()
    }
}

const ABSOLUTE_ENERGY: f64 = 1.1724653045822963e-7; // to_energy(-70)

/// The gated mean of 400 ms blocks (BS.1770-4 section 2.8).
#[derive(Debug, Clone, Default)]
pub struct Gate {
    blocks: Vec<f64>,
}

impl Gate {
    pub fn add(&mut self, block_energy: f64) {
        if block_energy > ABSOLUTE_ENERGY {
            self.blocks.push(block_energy);
        }
    }

    pub fn integrated(&self) -> f64 {
        if self.blocks.is_empty() {
            return none();
        }

        let mut sum = 0.0;
        for e in &self.blocks {
            sum += e;
        }
        let relative = to_energy(to_lufs(sum / self.blocks.len() as f64) - 10.0);

        let mut gated = 0.0;
        let mut count = 0usize;
        for &e in &self.blocks {
            if e > relative {
                gated += e;
                count += 1;
            }
        }
        if count > 0 {
            to_lufs(gated / count as f64)
        } else {
            none()
        }
    }

    pub fn reset(&mut self) {
        self.blocks.clear();
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Filter {
    // pre-filter
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
    // high-pass
    u1: f64,
    u2: f64,
    z1: f64,
    z2: f64,
}

#[derive(Debug, Clone)]
pub struct Meter {
    rate: i32,
    channel_count: i32,
    state: Vec<Filter>,
    pb: [f64; 3],
    pa: [f64; 3],
    ra: [f64; 3],
    sub_block_samples: i32,
    current: f64,
    current_samples: i32,
    /// Mean energy per 100 ms, newest last, 3 s kept.
    sub_blocks: VecDeque<f64>,
    gate: Gate,
    measured_samples: i64,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            rate: 0,
            channel_count: 0,
            state: Vec::new(),
            pb: [0.0; 3],
            pa: [1.0, 0.0, 0.0],
            ra: [1.0, 0.0, 0.0],
            sub_block_samples: 0,
            current: 0.0,
            current_samples: 0,
            sub_blocks: VecDeque::new(),
            gate: Gate::default(),
            measured_samples: 0,
        }
    }
}

impl Meter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn configure(&mut self, sample_rate: i32, channels: i32) {
        if sample_rate == self.rate && channels == self.channel_count {
            return;
        }

        self.rate = sample_rate;
        self.channel_count = channels;
        self.state = vec![Filter::default(); channels.max(0) as usize];
        self.sub_block_samples = (sample_rate / 10).max(1);

        // The two K-weighting stages for this rate (as libebur128 derives them).
        let pi = std::f64::consts::PI;
        let rate = sample_rate as f64;
        let mut f0 = 1681.974450955533;
        let gain = 3.999843853973347;
        let mut q = 0.7071752369554196;
        let mut k = (pi * f0 / rate).tan();
        let vh = 10f64.powf(gain / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let mut a0 = 1.0 + k / q + k * k;
        self.pb[0] = (vh + vb * k / q + k * k) / a0;
        self.pb[1] = 2.0 * (k * k - vh) / a0;
        self.pb[2] = (vh - vb * k / q + k * k) / a0;
        self.pa[1] = 2.0 * (k * k - 1.0) / a0;
        self.pa[2] = (1.0 - k / q + k * k) / a0;

        f0 = 38.13547087602444;
        q = 0.5003270373238773;
        k = (pi * f0 / rate).tan();
        a0 = 1.0 + k / q + k * k;
        self.ra[1] = 2.0 * (k * k - 1.0) / a0;
        self.ra[2] = (1.0 - k / q + k * k) / a0;

        self.reset();
    }

    pub fn reset(&mut self) {
        for f in &mut self.state {
            *f = Filter::default();
        }
        self.sub_blocks.clear();
        self.current = 0.0;
        self.current_samples = 0;
        self.gate.reset();
        self.measured_samples = 0;
    }

    /// Planar samples, full scale 1.0: channel c's samples start at
    /// `data[c * stride]`.
    pub fn add_planar(&mut self, data: &[f32], stride: usize, samples: usize) {
        if self.channel_count <= 0 {
            return;
        }
        let channels = self.channel_count as usize;
        for i in 0..samples {
            let mut energy = 0.0;
            for c in 0..channels {
                let w = channel_weight(c, channels);
                let y = self.weigh(c, data[c * stride + i] as f64);
                if w > 0.0 {
                    energy += w * y * y;
                }
            }
            self.push_sample(energy);
        }
        self.measured_samples += samples as i64;
    }

    /// Interleaved samples, full scale 1.0.
    pub fn add_interleaved(&mut self, data: &[f32], samples: usize) {
        if self.channel_count <= 0 {
            return;
        }
        let channels = self.channel_count as usize;
        for i in 0..samples {
            let mut energy = 0.0;
            for c in 0..channels {
                let w = channel_weight(c, channels);
                let y = self.weigh(c, data[i * channels + c] as f64);
                if w > 0.0 {
                    energy += w * y * y;
                }
            }
            self.push_sample(energy);
        }
        self.measured_samples += samples as i64;
    }

    pub fn momentary(&self) -> f64 {
        self.over(4)
    }

    pub fn short_term(&self) -> f64 {
        self.over(30)
    }

    pub fn integrated(&self) -> f64 {
        self.gate.integrated()
    }

    pub fn seconds(&self) -> f64 {
        if self.rate > 0 {
            self.measured_samples as f64 / self.rate as f64
        } else {
            0.0
        }
    }

    fn push_sample(&mut self, energy: f64) {
        self.current += energy;
        self.current_samples += 1;
        if self.current_samples == self.sub_block_samples {
            self.close_sub_block();
        }
    }

    fn weigh(&mut self, c: usize, x: f64) -> f64 {
        let f = &mut self.state[c];
        let y = self.pb[0] * x + self.pb[1] * f.x1 + self.pb[2] * f.x2
            - self.pa[1] * f.y1
            - self.pa[2] * f.y2;
        f.x2 = f.x1;
        f.x1 = x;
        f.y2 = f.y1;
        f.y1 = y;
        let z = y - 2.0 * f.u1 + f.u2 - self.ra[1] * f.z1 - self.ra[2] * f.z2;
        f.u2 = f.u1;
        f.u1 = y;
        f.z2 = f.z1;
        f.z1 = z;
        z
    }

    fn close_sub_block(&mut self) {
        self.sub_blocks
            .push_back(self.current / self.current_samples as f64);
        while self.sub_blocks.len() > 30 {
            self.sub_blocks.pop_front();
        }
        self.current = 0.0;
        self.current_samples = 0;

        // A 400 ms gating block every 100 ms (75 % overlap).
        if self.sub_blocks.len() >= 4 {
            let block = self.mean_of_last(4);
            self.gate.add(block);
        }
    }

    fn mean_of_last(&self, n: usize) -> f64 {
        let mut sum = 0.0;
        for i in self.sub_blocks.len() - n..self.sub_blocks.len() {
            sum += self.sub_blocks[i];
        }
        sum / n as f64
    }

    fn over(&self, n: usize) -> f64 {
        if self.sub_blocks.len() < n {
            return none();
        }
        to_lufs(self.mean_of_last(n))
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Bucket {
    sum: f64,
    count: i32,
}

impl Bucket {
    fn mean(&self) -> f64 {
        if self.count > 0 {
            self.sum / self.count as f64
        } else {
            0.0
        }
    }
}

/// From OSC peak levels (linear, full scale 1.0, one per audio channel), at
/// whatever rate they come. Time in milliseconds.
#[derive(Debug, Clone, Default)]
pub struct PeakEstimate {
    buckets: VecDeque<Bucket>,
    last_slot: i64,
    gate: Gate,
}

impl PeakEstimate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, peaks: &[f64], now_ms: i64) {
        let mut energy = 0.0;
        for (c, p) in peaks.iter().enumerate() {
            energy += channel_weight(c, peaks.len()) * p * p / 2.0; // a sine's mean square
        }

        let slot = now_ms / 100;
        if self.buckets.is_empty() || slot != self.last_slot {
            if !self.buckets.is_empty() {
                // Slots with no reading (a stalled stream) count as nothing heard.
                let mut s = self.last_slot + 1;
                while s < slot && s < self.last_slot + 31 {
                    self.push(Bucket::default());
                    s += 1;
                }
            }
            self.push(Bucket::default());
            self.last_slot = slot;
        }
        let last = self.buckets.back_mut().expect("a bucket was just pushed");
        last.sum += energy;
        last.count += 1;
    }

    pub fn short_term(&self, now_ms: i64) -> f64 {
        if self.buckets.is_empty() || now_ms / 100 - self.last_slot > 30 {
            return none();
        }
        self.mean_of(30)
    }

    pub fn integrated(&self) -> f64 {
        self.gate.integrated()
    }

    pub fn reset(&mut self) {
        self.buckets.clear();
        self.gate.reset();
        self.last_slot = 0;
    }

    fn push(&mut self, bucket: Bucket) {
        // The bucket being closed - the last one so far - makes a 400 ms block
        // with the three before it.
        if self.buckets.len() >= 4 {
            let mut sum = 0.0;
            for i in self.buckets.len() - 4..self.buckets.len() {
                sum += self.buckets[i].mean();
            }
            self.gate.add(sum / 4.0);
        }
        self.buckets.push_back(bucket);
        while self.buckets.len() > 31 {
            self.buckets.pop_front();
        }
    }

    /// Over the last n 100 ms slots, the one still filling among them.
    fn mean_of(&self, n: usize) -> f64 {
        let end = self.buckets.len();
        let first = end.saturating_sub(n);
        let mut sum = 0.0;
        let mut counted = 0;
        for i in first..end {
            sum += self.buckets[i].mean();
            counted += 1;
        }
        if counted > 0 {
            to_lufs(sum / counted as f64)
        } else {
            none()
        }
    }
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-loudness.cpp`.
    use super::*;

    fn expect_near(actual: f64, wanted: f64, tolerance: f64, what: &str) {
        assert!(
            actual.is_finite() && (actual - wanted).abs() <= tolerance,
            "{what}: got {actual}, expected {wanted}"
        );
    }

    /// Feeds seconds of a sine at a peak level in dBFS (silence for -inf) on
    /// the given channels, in planar blocks of 10 ms as NDI delivers them.
    #[allow(clippy::too_many_arguments)]
    fn feed(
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
                *phase += 2.0 * std::f64::consts::PI * hz / rate as f64;
                for c in 0..channels {
                    planar[c * block + i] = if silent.contains(&c) { 0.0 } else { v };
                }
            }
            meter.add_planar(&planar, block, block);
            done += block;
        }
    }

    fn fed(rate: i32, channels: usize, parts: &[(f64, f64)], hz: f64, silent: &[usize]) -> Meter {
        let mut m = Meter::new();
        m.configure(rate, channels as i32);
        let mut phase = 0.0;
        for &(seconds, dbfs) in parts {
            feed(
                &mut m, rate, channels, seconds, dbfs, hz, silent, &mut phase,
            );
        }
        m
    }

    #[test]
    fn tech_3341_case_1() {
        let m = fed(48000, 2, &[(20.0, -23.0)], 1000.0, &[]);
        expect_near(m.momentary(), -23.0, 0.1, "3341 case 1: momentary -23.0");
        expect_near(m.short_term(), -23.0, 0.1, "3341 case 1: short-term -23.0");
        expect_near(m.integrated(), -23.0, 0.1, "3341 case 1: integrated -23.0");
    }

    #[test]
    fn tech_3341_case_2() {
        let m = fed(48000, 2, &[(20.0, -33.0)], 1000.0, &[]);
        expect_near(
            m.integrated(),
            -33.0,
            0.1,
            "3341 case 2: -33 dBFS reads -33.0",
        );
    }

    #[test]
    fn tech_3341_case_3() {
        let m = fed(
            48000,
            2,
            &[(10.0, -36.0), (60.0, -23.0), (10.0, -36.0)],
            1000.0,
            &[],
        );
        expect_near(
            m.integrated(),
            -23.0,
            0.1,
            "3341 case 3: the relative gate leaves out the -36 dBFS parts",
        );
    }

    #[test]
    fn tech_3341_case_4() {
        let m = fed(
            48000,
            2,
            &[
                (10.0, -72.0),
                (10.0, -36.0),
                (60.0, -23.0),
                (10.0, -36.0),
                (10.0, -72.0),
            ],
            1000.0,
            &[],
        );
        expect_near(
            m.integrated(),
            -23.0,
            0.1,
            "3341 case 4: below -70 LUFS is never counted",
        );
    }

    #[test]
    fn the_k_weighting_is_right_for_the_rate_it_is_given() {
        let m = fed(44100, 2, &[(10.0, -23.0)], 1000.0, &[]);
        expect_near(m.integrated(), -23.0, 0.1, "44.1 kHz reads the same");
    }

    #[test]
    fn one_channel_of_two_is_3_db_lower() {
        let m = fed(48000, 2, &[(10.0, -20.0)], 1000.0, &[1]);
        expect_near(
            m.integrated(),
            -23.01,
            0.1,
            "the same sine on one channel of two is 3 dB quieter",
        );
    }

    #[test]
    fn surround_weights() {
        let lfe = fed(48000, 6, &[(10.0, -20.0)], 1000.0, &[0, 1, 2, 4, 5]);
        assert!(
            !is_reading(lfe.integrated()),
            "5.1: sound only on the LFE measures nothing"
        );

        let surround = fed(48000, 6, &[(10.0, -23.0)], 1000.0, &[0, 1, 2, 3, 5]);
        expect_near(
            surround.integrated(),
            -26.01 + 10.0 * 1.41f64.log10(),
            0.1,
            "5.1: a surround channel weighs 1.41",
        );
    }

    #[test]
    fn a_low_tone_counts_for_less() {
        let low = fed(48000, 2, &[(10.0, -23.0)], 40.0, &[]);
        assert!(
            low.integrated() < -23.5,
            "a 40 Hz tone reads lower than the same level at 1 kHz"
        );
    }

    #[test]
    fn before_there_is_enough_audio_there_is_no_reading() {
        let mut m = Meter::new();
        m.configure(48000, 2);
        let mut phase = 0.0;
        feed(&mut m, 48000, 2, 0.3, -23.0, 1000.0, &[], &mut phase);
        assert!(
            !is_reading(m.momentary()),
            "less than 400 ms: no momentary yet"
        );
        assert!(
            !is_reading(m.short_term()),
            "less than 3 s: no short-term yet"
        );
        let mut phase = 0.0;
        feed(&mut m, 48000, 2, 0.2, -23.0, 1000.0, &[], &mut phase);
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
        let m = fed(48000, 2, &[(5.0, f64::NEG_INFINITY)], 1000.0, &[]);
        assert!(
            !is_reading(m.integrated()) && !is_reading(m.short_term()),
            "silence: no reading"
        );
    }

    #[test]
    fn interleaved_input_reads_the_same_as_planar() {
        let mut m = Meter::new();
        m.configure(48000, 2);
        let a = 10f64.powf(-23.0 / 20.0);
        let mut data = vec![0f32; 48000 * 2];
        let mut phase = 0.0f64;
        for _second in 0..5 {
            for i in 0..48000 {
                let v = (a * phase.sin()) as f32;
                phase += 2.0 * std::f64::consts::PI * 1000.0 / 48000.0;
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
        let mut t = 1000000i64;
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
}
