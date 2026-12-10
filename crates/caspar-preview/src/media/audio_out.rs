//! Where decoded sound goes: the default output device, when the client is
//! built with the `audio-out` feature, and nowhere otherwise.
//!
//! The original gets this from libVLC (the Live stream) and from a
//! `QAudioOutput` on the preview's `QMediaPlayer`.

/// Takes interleaved 16-bit stereo at 48 kHz.
pub trait AudioSink: Send {
    /// Queue as many of these samples as fit; returns how many were taken.
    fn write(&mut self, interleaved: &[i16]) -> usize;
    /// Drop what is queued (a seek, a stop).
    fn clear(&mut self);
    /// Mutes or unmutes.
    fn set_muted(&mut self, muted: bool);
}

/// The sample rate the sink takes.
pub const SAMPLE_RATE: u32 = 48000;
/// The channels the sink takes.
pub const CHANNELS: u16 = 2;

/// The default output device, or `None` when there is none or this build has
/// no audio output.
pub fn open_default() -> Option<Box<dyn AudioSink>> {
    #[cfg(feature = "audio-out")]
    {
        device::open()
    }
    #[cfg(not(feature = "audio-out"))]
    {
        None
    }
}

/// Whether this build can play sound at all.
pub fn available() -> bool {
    cfg!(feature = "audio-out")
}

#[cfg(feature = "audio-out")]
mod device {
    use super::{AudioSink, CHANNELS, SAMPLE_RATE};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};

    /// A fifth of a second: enough to ride out a late read, short enough that
    /// the sound stays with the picture.
    const CAPACITY: usize = (SAMPLE_RATE as usize / 5) * CHANNELS as usize;

    struct Shared {
        queue: Mutex<VecDeque<i16>>,
        muted: AtomicBool,
    }

    struct DeviceSink {
        shared: Arc<Shared>,
        // Dropping this ends the thread that holds the stream.
        _close: mpsc::Sender<()>,
    }

    impl AudioSink for DeviceSink {
        fn write(&mut self, interleaved: &[i16]) -> usize {
            let mut queue = self.shared.queue.lock().unwrap();
            let room = CAPACITY.saturating_sub(queue.len());
            let take = room.min(interleaved.len());
            queue.extend(&interleaved[..take]);
            take
        }

        fn clear(&mut self) {
            self.shared.queue.lock().unwrap().clear();
        }

        fn set_muted(&mut self, muted: bool) {
            self.shared.muted.store(muted, Ordering::Relaxed);
        }
    }

    pub fn open() -> Option<Box<dyn AudioSink>> {
        let shared = Arc::new(Shared {
            queue: Mutex::new(VecDeque::new()),
            muted: AtomicBool::new(false),
        });
        let (close, closed) = mpsc::channel::<()>();
        let (opened, was_opened) = mpsc::channel::<bool>();
        let for_thread = shared.clone();

        // A cpal stream is not Send on every platform, so it lives and dies
        // on a thread of its own.
        std::thread::Builder::new()
            .name("PreviewAudio".to_string())
            .spawn(move || {
                let stream = build(for_thread);
                let _ = opened.send(stream.is_some());
                if stream.is_some() {
                    // Until the sink is dropped.
                    let _ = closed.recv();
                }
            })
            .ok()?;

        if was_opened.recv().unwrap_or(false) {
            Some(Box::new(DeviceSink {
                shared,
                _close: close,
            }))
        } else {
            None
        }
    }

    fn build(shared: Arc<Shared>) -> Option<cpal::Stream> {
        let device = cpal::default_host().default_output_device()?;
        let config = cpal::StreamConfig {
            channels: CHANNELS,
            sample_rate: SAMPLE_RATE,
            buffer_size: cpal::BufferSize::Default,
        };
        // An underrun is a glitch the device recovers from, not an error:
        // cpal 0.18 reports each one, QAudioOutput reported none.
        let error = |e: cpal::Error| {
            if e.kind() != cpal::ErrorKind::Xrun {
                eprintln!("Preview audio: {e}");
            }
        };

        let for_i16 = shared.clone();
        let as_i16 = || {
            device.build_output_stream(
                config,
                move |out: &mut [i16], _: &cpal::OutputCallbackInfo| fill(&for_i16, out, |s| s),
                error,
                None,
            )
        };
        let as_f32 = || {
            device.build_output_stream(
                config,
                move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    fill(&shared, out, |s| f32::from(s) / 32768.0)
                },
                error,
                None,
            )
        };
        // On macOS cpal (0.16 on) sets the device's physical format to one
        // matching the stream's sample type. An i16 stream would switch a
        // 24-bit interface to 16-bit for every application, which Qt
        // Multimedia never does; asking for f32 first matches only a float
        // hardware format (rare, and lossless) and otherwise leaves the format
        // alone, as cpal 0.15 did.
        let stream = if cfg!(target_os = "macos") {
            as_f32().or_else(|_| as_i16())
        } else {
            as_i16().or_else(|_| as_f32())
        }
        .ok()?;
        stream.play().ok()?;
        Some(stream)
    }

    fn fill<T: Copy>(shared: &Shared, out: &mut [T], convert: impl Fn(i16) -> T) {
        let muted = shared.muted.load(Ordering::Relaxed);
        let mut queue = shared.queue.lock().unwrap();
        for sample in out.iter_mut() {
            let value = queue.pop_front().unwrap_or(0);
            *sample = convert(if muted { 0 } else { value });
        }
    }
}

#[cfg(test)]
mod tests {
    // difference: preview/sound-needs-audio-out-feature
    #[test]
    fn sound_is_there_only_with_the_audio_out_feature() {
        assert_eq!(super::available(), cfg!(feature = "audio-out"));
        #[cfg(not(feature = "audio-out"))]
        assert!(super::open_default().is_none(), "silent, not an error");
    }
}
