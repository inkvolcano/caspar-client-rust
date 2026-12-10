//! What a receiver needs of a loudness meter.
//!
//! The C++ receiver measures with `Loudness::Meter` from
//! `src/Common/LoudnessMeter.h`, which is ported to `caspar-common` by another
//! thread. Until both are merged, the receiver takes any meter through this
//! trait; `caspar-common`'s meter implements it at merge time (it is a direct
//! mapping of the C++ methods the receiver calls).

/// The calls `NdiReceiver::run` makes on its `Loudness::Meter`.
pub trait LoudnessMeter: Send {
    /// `configure(sampleRate, channels)`; called for every audio frame.
    fn configure(&mut self, sample_rate: i32, channels: i32);
    /// `reset()`: start the measurement again.
    fn reset(&mut self);
    /// `addInterleaved(data, samples)`: `samples` frames of interleaved floats
    /// in `-1.0..1.0`, as many channels as configured.
    fn add_interleaved(&mut self, data: &[f32], samples: usize);
    /// Momentary loudness (400 ms), LUFS.
    fn momentary(&self) -> f64;
    /// Short-term loudness (3 s), LUFS.
    fn short_term(&self) -> f64;
    /// Integrated (gated) loudness, LUFS.
    fn integrated(&self) -> f64;
}
