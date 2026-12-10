//! `Common/LoudnessMeter.h` (namespace `Loudness`, build 312): EBU R128 /
//! ITU-R BS.1770-4 measured from a channel's own audio, and a labelled
//! estimate when only the OSC peak levels are there.
//!
//! - [`Meter`]: the real measurement, from samples: K-weighting (the two
//!   BS.1770 filters, worked out for the sample rate), momentary (400 ms),
//!   short-term (3 s) and integrated loudness with the absolute (-70 LUFS) and
//!   relative (-10 LU) gates. Fed from the channel's NDI audio.
//! - [`PeakEstimate`]: what can be said from CasparCG's OSC levels, which are
//!   per-frame peaks with no weighting: each peak treated as a sine's, gated
//!   the same way. It reads high on speech and anything else with a high crest
//!   factor, so it is always shown as an estimate.

use std::collections::VecDeque;

/// No reading yet.
pub fn none() -> f64 {
    f64::NEG_INFINITY
}

/// Whether `lufs` is a reading rather than silence.
pub fn is_reading(lufs: f64) -> bool {
    lufs.is_finite()
}

/// Mean-square energy to LUFS.
pub fn to_lufs(energy: f64) -> f64 {
    if energy > 0.0 {
        -0.691 + 10.0 * energy.log10()
    } else {
        none()
    }
}

/// LUFS to mean-square energy.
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

/// The gated mean of 400 ms blocks (BS.1770-4 section 2.8).
#[derive(Debug, Clone, Default)]
pub struct Gate {
    blocks: Vec<f64>,
}

impl Gate {
    /// `to_energy(-70)`.
    const ABSOLUTE_ENERGY: f64 = 1.1724653045822963e-7;

    /// Adds the mean-square energy of one 400 ms block.
    pub fn add(&mut self, block_energy: f64) {
        if block_energy > Self::ABSOLUTE_ENERGY {
            self.blocks.push(block_energy);
        }
    }

    /// Gated integrated loudness, in LUFS.
    pub fn integrated(&self) -> f64 {
        if self.blocks.is_empty() {
            return none();
        }
        let sum: f64 = self.blocks.iter().sum();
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

    /// Starts over from the initial state.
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

/// EBU R128 loudness from audio samples: K-weighted momentary, short-term and gated integrated loudness.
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
        Meter {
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
    /// Creates a `Meter` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the sample rate and channel count; a change starts the measurement over.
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

    /// Starts over from the initial state.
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
        self.add_with(samples, |c, i| data[c * stride + i]);
    }

    /// Interleaved samples, full scale 1.0.
    pub fn add_interleaved(&mut self, data: &[f32], samples: usize) {
        let channels = self.channel_count.max(0) as usize;
        self.add_with(samples, |c, i| data[i * channels + c]);
    }

    fn add_with(&mut self, samples: usize, sample: impl Fn(usize, usize) -> f32) {
        if self.channel_count <= 0 {
            return;
        }
        let channels = self.channel_count as usize;
        for i in 0..samples {
            let mut energy = 0.0;
            for c in 0..channels {
                let w = channel_weight(c, channels);
                let y = self.weigh(c, sample(c, i) as f64);
                if w > 0.0 {
                    energy += w * y * y;
                }
            }
            self.current += energy;
            self.current_samples += 1;
            if self.current_samples == self.sub_block_samples {
                self.close_sub_block();
            }
        }
        self.measured_samples += samples as i64;
    }

    /// Momentary loudness (the last 400 ms), in LUFS.
    pub fn momentary(&self) -> f64 {
        self.over(4)
    }

    /// Short-term loudness (the last 3 s), in LUFS.
    pub fn short_term(&self) -> f64 {
        self.over(30)
    }

    /// Gated integrated loudness, in LUFS.
    pub fn integrated(&self) -> f64 {
        self.gate.integrated()
    }

    /// Seconds of audio measured.
    pub fn seconds(&self) -> f64 {
        if self.rate > 0 {
            self.measured_samples as f64 / self.rate as f64
        } else {
            0.0
        }
    }

    fn weigh(&mut self, c: usize, x: f64) -> f64 {
        let (pb, pa, ra) = (self.pb, self.pa, self.ra);
        let f = &mut self.state[c];
        let y = pb[0] * x + pb[1] * f.x1 + pb[2] * f.x2 - pa[1] * f.y1 - pa[2] * f.y2;
        f.x2 = f.x1;
        f.x1 = x;
        f.y2 = f.y1;
        f.y1 = y;
        let z = y - 2.0 * f.u1 + f.u2 - ra[1] * f.z1 - ra[2] * f.z2;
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
        let sum: f64 = self.sub_blocks.iter().skip(self.sub_blocks.len() - n).sum();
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
    /// Creates a `PeakEstimate` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one reading: a peak per channel, at `now_ms`.
    pub fn add(&mut self, peaks: &[f64], now_ms: i64) {
        let mut energy = 0.0;
        for (c, &p) in peaks.iter().enumerate() {
            // A sine's mean square.
            energy += channel_weight(c, peaks.len()) * p * p / 2.0;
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

    /// Short-term loudness: the last 3 seconds.
    pub fn short_term(&self, now_ms: i64) -> f64 {
        if self.buckets.is_empty() || now_ms / 100 - self.last_slot > 30 {
            return none();
        }
        self.mean_of(30)
    }

    /// Gated integrated loudness, in LUFS.
    pub fn integrated(&self) -> f64 {
        self.gate.integrated()
    }

    /// Starts over from the initial state.
    pub fn reset(&mut self) {
        self.buckets.clear();
        self.gate.reset();
        self.last_slot = 0;
    }

    fn push(&mut self, bucket: Bucket) {
        // The bucket being closed - the last one so far - makes a 400 ms block
        // with the three before it.
        if self.buckets.len() >= 4 {
            let sum: f64 = self
                .buckets
                .iter()
                .skip(self.buckets.len() - 4)
                .map(Bucket::mean)
                .sum();
            self.gate.add(sum / 4.0);
        }
        self.buckets.push_back(bucket);
        while self.buckets.len() > 31 {
            self.buckets.pop_front();
        }
    }

    /// Over the last n 100 ms slots, the one still filling among them.
    fn mean_of(&self, n: usize) -> f64 {
        let first = self.buckets.len().saturating_sub(n);
        let counted = self.buckets.len() - first;
        let sum: f64 = self.buckets.iter().skip(first).map(Bucket::mean).sum();
        if counted > 0 {
            to_lufs(sum / counted as f64)
        } else {
            none()
        }
    }
}

/// As shown: one decimal, or an en dash before there is a reading.
pub fn text(lufs: f64) -> String {
    if is_reading(lufs) {
        crate::qt_extra::fmt_f(lufs, 1)
    } else {
        "\u{2013}".to_string()
    }
}

#[cfg(test)]
mod tests;
