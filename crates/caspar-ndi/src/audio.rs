//! Playing a receiver's audio (the C++ receiver's `QAudioSink`).
//!
//! The receiver opens its output lazily on the first audio frame, at that
//! frame's sample rate and at most two channels of 16-bit samples, through an
//! [`AudioOutputFactory`]. With the `playback` feature, [`default_output_factory`]
//! opens the system's default output device with `cpal`; without it there is
//! no default and receivers play nothing.

/// Where a receiver writes interleaved 16-bit samples. Like a `QIODevice` in
/// push mode, a write that does not fit is cut short rather than blocking.
pub trait AudioOutput: Send {
    /// Writes as many of the interleaved samples as fit; the rest are dropped.
    fn write(&mut self, interleaved: &[i16]);
}

/// Opens an output for `(sample_rate, channels)`, or `None` when the device
/// cannot play that format ("Audio format not supported by default output
/// device"). `channels` is already at most 2.
pub type AudioOutputFactory = Box<dyn FnMut(i32, i32) -> Option<Box<dyn AudioOutput>> + Send>;

/// The factory receivers use unless given another: the default output device
/// with the `playback` feature, otherwise none.
pub fn default_output_factory() -> Option<AudioOutputFactory> {
    #[cfg(feature = "playback")]
    {
        Some(Box::new(playback::open_default))
    }
    #[cfg(not(feature = "playback"))]
    {
        None
    }
}

#[cfg(feature = "playback")]
mod playback {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::AudioOutput;

    /// How much audio may wait for the device, in seconds. Qt sizes a push-mode
    /// sink's buffer per platform; half a second is in the same range and keeps
    /// a stalled device from growing memory.
    const BUFFER_MILLISECONDS: usize = 500;

    struct CpalOutput {
        queue: Arc<Mutex<VecDeque<i16>>>,
        capacity: usize,
        // The stream stops when dropped; it is not Send on every platform, so
        // it lives on a thread of its own and is ended through this channel.
        _stop: std::sync::mpsc::Sender<()>,
    }

    impl AudioOutput for CpalOutput {
        fn write(&mut self, interleaved: &[i16]) {
            let mut queue = self.queue.lock().unwrap();
            let room = self.capacity.saturating_sub(queue.len());
            queue.extend(interleaved.iter().take(room));
        }
    }

    /// `QMediaDevices::defaultAudioOutput()`, checked for the format, then
    /// `QAudioSink::start()`.
    pub(super) fn open_default(sample_rate: i32, channels: i32) -> Option<Box<dyn AudioOutput>> {
        let channels = u16::try_from(channels).ok()?;
        let rate: cpal::SampleRate = u32::try_from(sample_rate).ok()?;
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let capacity = rate as usize * channels as usize * BUFFER_MILLISECONDS / 1000;

        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let stream_queue = queue.clone();
        std::thread::Builder::new()
            .name("NdiAudio".to_string())
            .spawn(move || {
                let stream = match build_stream(rate, channels, stream_queue) {
                    Some(stream) => stream,
                    None => {
                        let _ = ready_tx.send(false);
                        return;
                    }
                };
                let _ = ready_tx.send(stream.play().is_ok());
                // Keep the stream until the output is dropped.
                let _ = stop_rx.recv();
                drop(stream);
            })
            .ok()?;

        if !ready_rx.recv().unwrap_or(false) {
            return None;
        }
        // The original logs the QIODevice's address; the queue the stream
        // reads from is this port's counterpart.
        log::debug!(
            "NDI Receiver: Audio sink started, device={:p}",
            Arc::as_ptr(&queue)
        );
        Some(Box::new(CpalOutput {
            queue,
            capacity,
            _stop: stop_tx,
        }))
    }

    fn build_stream(
        rate: cpal::SampleRate,
        channels: u16,
        queue: Arc<Mutex<VecDeque<i16>>>,
    ) -> Option<cpal::Stream> {
        let device = cpal::default_host().default_output_device()?;
        // isFormatSupported: a configuration with this many channels and this
        // rate. Devices that only take floats (common on CoreAudio and WASAPI)
        // are fed converted samples.
        let configs: Vec<_> = device.supported_output_configs().ok()?.collect();
        let fits = |format: cpal::SampleFormat| {
            configs.iter().find(|c| {
                c.channels() == channels
                    && c.sample_format() == format
                    && c.min_sample_rate() <= rate
                    && rate <= c.max_sample_rate()
            })
        };
        // cpal 0.18 reports every underrun; QAudioSink logged none, so they
        // stay out of the Client Log.
        let error = |e: cpal::Error| {
            if e.kind() != cpal::ErrorKind::Xrun {
                log::warn!("NDI Receiver: Audio output error: {e}");
            }
        };
        if let Some(range) = fits(cpal::SampleFormat::I16) {
            let config = (*range).with_sample_rate(rate).config();
            device
                .build_output_stream(
                    config,
                    move |out: &mut [i16], _| {
                        let mut q = queue.lock().unwrap();
                        for s in out.iter_mut() {
                            *s = q.pop_front().unwrap_or(0);
                        }
                    },
                    error,
                    None,
                )
                .ok()
        } else if let Some(range) = fits(cpal::SampleFormat::F32) {
            let config = (*range).with_sample_rate(rate).config();
            device
                .build_output_stream(
                    config,
                    move |out: &mut [f32], _| {
                        let mut q = queue.lock().unwrap();
                        for s in out.iter_mut() {
                            *s = f32::from(q.pop_front().unwrap_or(0)) / 32768.0;
                        }
                    },
                    error,
                    None,
                )
                .ok()
        } else {
            None
        }
    }
}
