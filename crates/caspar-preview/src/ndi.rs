//! `caspar-ndi` behind this crate's [`NdiRuntime`] trait, so the panels run on
//! the real NDI runtime and on a mock alike.

use crate::media::Frame;
use crate::services::loudness_meter;
use crate::services::{
    NdiBandwidth, NdiEvent, NdiReceiver, NdiReceiverOptions, NdiRuntime, Scaling,
};
use caspar_ndi::{NdiManager, NdiSourceInfo, ReceiverEvent, ReceiverHandle, RecvBandwidth};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

/// The process's one NDI manager (`NdiManager::getInstance()`).
pub struct NdiSystem {
    manager: &'static NdiManager,
    changes: Mutex<Option<mpsc::Receiver<()>>>,
    generation: AtomicU64,
}

impl NdiSystem {
    /// The process-wide NDI manager.
    pub fn new() -> Self {
        Self {
            manager: NdiManager::instance(),
            changes: Mutex::new(None),
            generation: AtomicU64::new(0),
        }
    }
}

impl Default for NdiSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl NdiRuntime for NdiSystem {
    fn initialize(&self) -> bool {
        let available = self.manager.initialize();
        if available {
            let mut changes = self.changes.lock().unwrap();
            if changes.is_none() {
                *changes = Some(self.manager.subscribe());
            }
        }
        available
    }

    fn is_available(&self) -> bool {
        self.manager.is_available()
    }

    fn sources(&self) -> Vec<String> {
        self.manager.sources().into_iter().map(|s| s.name).collect()
    }

    fn sources_generation(&self) -> u64 {
        if let Some(changes) = self.changes.lock().unwrap().as_ref() {
            let count = changes.try_iter().count() as u64;
            if count > 0 {
                self.generation.fetch_add(count, Ordering::Relaxed);
            }
        }
        self.generation.load(Ordering::Relaxed)
    }

    fn open(&self, options: NdiReceiverOptions) -> Option<Box<dyn NdiReceiver>> {
        let api = self.manager.api()?;
        let mut receiver = caspar_ndi::NdiReceiver::new(Some(api));
        receiver.set_source(NdiSourceInfo::new(options.source.clone()));
        receiver.set_bandwidth(match options.bandwidth {
            NdiBandwidth::Highest => RecvBandwidth::Highest,
            NdiBandwidth::Lowest => RecvBandwidth::Lowest,
            NdiBandwidth::AudioOnly => RecvBandwidth::AudioOnly,
        });
        receiver.set_audio_output_factory(caspar_ndi::audio::default_output_factory());
        receiver.set_loudness_meter(Box::new(R128(loudness_meter::Meter::new())));

        let controls = receiver.controls();
        controls.set_muted(options.muted);
        controls.set_fps_limit(options.fps_limit);
        controls.set_loudness(options.loudness);

        let handle = receiver.spawn().ok()?;
        Some(Box::new(Receiver { handle }))
    }
}

/// The EBU R128 meter the receiver measures with.
struct R128(loudness_meter::Meter);

impl caspar_ndi::LoudnessMeter for R128 {
    fn configure(&mut self, sample_rate: i32, channels: i32) {
        self.0.configure(sample_rate, channels);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn add_interleaved(&mut self, data: &[f32], samples: usize) {
        self.0.add_interleaved(data, samples);
    }
    fn momentary(&self) -> f64 {
        self.0.momentary()
    }
    fn short_term(&self) -> f64 {
        self.0.short_term()
    }
    fn integrated(&self) -> f64 {
        self.0.integrated()
    }
}

struct Receiver {
    handle: ReceiverHandle,
}

impl NdiReceiver for Receiver {
    fn poll(&mut self) -> Vec<NdiEvent> {
        self.handle
            .events()
            .try_iter()
            .map(|event| match event {
                ReceiverEvent::VideoFrame(frame) => {
                    NdiEvent::VideoFrame(Arc::new(bgra_to_frame(frame)))
                }
                ReceiverEvent::Loudness {
                    momentary,
                    short_term,
                    integrated,
                } => NdiEvent::Loudness {
                    momentary,
                    short_term,
                    integrated,
                },
                ReceiverEvent::ConnectionStateChanged(connected) => {
                    NdiEvent::ConnectionState(connected)
                }
                ReceiverEvent::Finished => NdiEvent::Finished,
            })
            .collect()
    }

    fn set_muted(&self, muted: bool) {
        self.handle.controls().set_muted(muted);
    }

    fn set_fps_limit(&self, fps: i32) {
        self.handle.controls().set_fps_limit(fps);
    }

    fn set_target_size(&self, width: i32, height: i32) {
        self.handle.controls().set_target_size(width, height);
    }

    fn set_scaling(&self, scaling: Scaling) {
        // Qt::FastTransformation is 0, Qt::SmoothTransformation 1.
        self.handle.controls().set_scaling_mode(match scaling {
            Scaling::Fast => 0,
            Scaling::Smooth => 1,
        });
    }

    fn frame_shown(&self) {
        self.handle.controls().frame_shown();
    }

    fn reset_loudness(&self) {
        self.handle.controls().reset_loudness();
    }

    fn request_stop(&self) {
        self.handle.controls().request_stop();
    }
}

/// NDI hands over B, G, R, X; the screen wants R, G, B, A, opaque.
fn bgra_to_frame(frame: caspar_ndi::VideoFrame) -> Frame {
    let mut rgba = frame.data;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Frame {
        width: frame.width as u32,
        height: frame.height as u32,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_turned_from_bgrx_to_opaque_rgba() {
        let frame = bgra_to_frame(caspar_ndi::VideoFrame {
            width: 2,
            height: 1,
            data: vec![1, 2, 3, 0, 10, 20, 30, 99],
        });
        assert_eq!((frame.width, frame.height), (2, 1));
        assert_eq!(frame.rgba, vec![3, 2, 1, 255, 30, 20, 10, 255]);
    }
}
