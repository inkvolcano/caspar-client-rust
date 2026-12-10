//! `NdiReceiver`: one viewer's connection to one NDI source.
//!
//! The receiver runs a capture loop on a thread of its own. Video frames come
//! out already scaled to the size the viewer shows them at, and only one at a
//! time: until the viewer says it has drawn the last frame
//! ([`ReceiverControls::frame_shown`]), newer frames are dropped rather than
//! queued. Audio goes to the speakers unless muted, and to a loudness meter
//! when asked.
//!
//! Where the C++ receiver emits Qt signals, this one sends [`ReceiverEvent`]s,
//! and where the viewer calls its setters from the GUI thread, it calls the
//! same setters on the shared [`ReceiverControls`].

use std::ffi::CString;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use crate::audio::{self, AudioOutput, AudioOutputFactory};
use crate::loader::NdiApi;
use crate::loudness::LoudnessMeter;
use crate::manager::NdiSourceInfo;
use crate::scale::{self, TransformationMode};
use crate::sdk::{
    frame_type, AudioFrameInterleaved16s, AudioFrameInterleaved32s, AudioFrameV3, MetadataFrame,
    RecvBandwidth, RecvCreateV3, Source, VideoFrameV2, RECV_COLOR_FORMAT_BGRX_BGRA,
};

/// The name the receiver gives itself on the network.
pub const RECEIVER_NAME: &str = "CasparCG Client";

/// A video frame for the viewer: `width` x `height` pixels, four bytes each in
/// B, G, R, A order (`QImage::Format_ARGB32` on a little-endian machine), rows
/// packed with no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoFrame {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// `width * height * 4` bytes, B, G, R, A.
    pub data: Vec<u8>,
}

/// What a receiver reports (the C++ receiver's signals).
#[derive(Clone, Debug, PartialEq)]
pub enum ReceiverEvent {
    /// `videoFrameReceived`.
    VideoFrame(VideoFrame),
    /// `loudnessMeasured(momentary, shortTerm, integrated)`, ten times a second.
    Loudness {
        /// Momentary loudness (400 ms), LUFS.
        momentary: f64,
        /// Short-term loudness (3 s), LUFS.
        short_term: f64,
        /// Integrated loudness since the meter started, LUFS.
        integrated: f64,
    },
    /// `connectionStateChanged`.
    ConnectionStateChanged(bool),
    /// `finished`: the loop has ended and the NDI receiver is destroyed.
    Finished,
}

/// The settings a viewer changes while the receiver runs, shared between the
/// two threads.
#[derive(Debug)]
pub struct ReceiverControls {
    stop: AtomicBool,
    muted: AtomicBool,
    fps_limit: AtomicI32,
    // A frame is on its way to the viewer and has not been drawn yet. Each
    // frame is a full copy (about 8 MB at 1080p); without this a viewer busy
    // for a second would have a second's worth of frames waiting, per viewer.
    frame_pending: AtomicBool,
    target_width: AtomicI32,
    target_height: AtomicI32,
    scaling_mode: AtomicI32,
    loudness: AtomicBool,
    loudness_reset: AtomicBool,
}

impl Default for ReceiverControls {
    fn default() -> Self {
        Self {
            stop: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            fps_limit: AtomicI32::new(0),
            frame_pending: AtomicBool::new(false),
            target_width: AtomicI32::new(0),
            target_height: AtomicI32::new(0),
            scaling_mode: AtomicI32::new(TransformationMode::Smooth as i32),
            loudness: AtomicBool::new(false),
            loudness_reset: AtomicBool::new(false),
        }
    }
}

impl ReceiverControls {
    /// `requestStop`: the loop ends within one capture timeout (100 ms).
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// `setMuted`: stop or resume writing audio to the output; the meter
    /// keeps measuring.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::SeqCst);
    }

    /// At most this many frames a second reach the viewer; 0 is no limit.
    pub fn set_fps_limit(&self, fps: i32) {
        self.fps_limit.store(fps, Ordering::SeqCst);
    }

    /// Called once the last frame sent has been drawn. Until it is, the
    /// receiver drops new frames instead of queueing them.
    pub fn frame_shown(&self) {
        self.frame_pending.store(false, Ordering::SeqCst);
    }

    /// The size the viewer shows frames at. Frames are scaled to it on the
    /// receiver's thread. Zero means not known yet: full size is sent.
    pub fn set_target_size(&self, width: i32, height: i32) {
        self.target_width.store(width, Ordering::SeqCst);
        self.target_height.store(height, Ordering::SeqCst);
    }

    /// How smoothly frames are scaled, as a `Qt::TransformationMode` int.
    pub fn set_scaling_mode(&self, mode: i32) {
        self.scaling_mode.store(mode, Ordering::SeqCst);
    }

    /// Measure the audio as it comes and report it ten times a second. Meant
    /// for an audio-only, muted receiver.
    pub fn set_loudness(&self, on: bool) {
        self.loudness.store(on, Ordering::SeqCst);
    }

    /// Start the loudness measurement again at the next audio frame.
    pub fn reset_loudness(&self) {
        self.loudness_reset.store(true, Ordering::SeqCst);
    }
}

/// A receiver set up but not yet running.
pub struct NdiReceiver {
    api: Option<Arc<NdiApi>>,
    source: NdiSourceInfo,
    bandwidth: RecvBandwidth,
    controls: Arc<ReceiverControls>,
    audio_factory: Option<AudioOutputFactory>,
    meter: Option<Box<dyn LoudnessMeter>>,
}

impl NdiReceiver {
    /// A receiver on the given runtime. `None` (NDI not available) makes a
    /// receiver whose run finishes at once, as the C++ one does with a null
    /// table.
    pub fn new(api: Option<Arc<NdiApi>>) -> Self {
        Self {
            api,
            source: NdiSourceInfo::default(),
            bandwidth: RecvBandwidth::Highest,
            controls: Arc::new(ReceiverControls::default()),
            audio_factory: audio::default_output_factory(),
            meter: None,
        }
    }

    /// `setSource`: the source to connect to when started.
    pub fn set_source(&mut self, source: NdiSourceInfo) {
        self.source = source;
    }

    /// Fixed when the NDI receiver is created; the viewer reconnects to change it.
    pub fn set_bandwidth(&mut self, bandwidth: RecvBandwidth) {
        self.bandwidth = bandwidth;
    }

    /// Where audio is played; `None` plays nothing.
    pub fn set_audio_output_factory(&mut self, factory: Option<AudioOutputFactory>) {
        self.audio_factory = factory;
    }

    /// The meter used when loudness is on.
    pub fn set_loudness_meter(&mut self, meter: Box<dyn LoudnessMeter>) {
        self.meter = Some(meter);
    }

    /// The settings shared with the running loop.
    pub fn controls(&self) -> Arc<ReceiverControls> {
        self.controls.clone()
    }

    /// Run on a new thread named `NdiRecv_<source>`, sending events to the
    /// returned handle.
    pub fn spawn(self) -> std::io::Result<ReceiverHandle> {
        let (tx, rx) = mpsc::channel();
        let controls = self.controls.clone();
        let thread = std::thread::Builder::new()
            .name(format!("NdiRecv_{}", self.source.name))
            .spawn(move || {
                self.run(|event| {
                    let _ = tx.send(event);
                })
            })?;
        Ok(ReceiverHandle {
            controls,
            events: rx,
            thread: Some(thread),
        })
    }

    /// The capture loop (`NdiReceiver::run`), on the calling thread, until
    /// [`ReceiverControls::request_stop`].
    pub fn run(mut self, mut emit: impl FnMut(ReceiverEvent)) {
        let Some(api) = self.api.clone() else {
            emit(ReceiverEvent::Finished);
            return;
        };
        let t = api.table();
        let recv_create = t.recv_create_v3.expect("checked when loaded");
        let recv_destroy = t.recv_destroy.expect("checked when loaded");
        let capture = t.recv_capture_v3.expect("checked when loaded");
        let free_video = t.recv_free_video_v2.expect("checked when loaded");
        let free_audio = t.recv_free_audio_v3.expect("checked when loaded");
        let free_metadata = t.recv_free_metadata.expect("checked when loaded");
        let to_16s = t.util_audio_to_interleaved_16s_v3;
        let to_32s = t.util_audio_to_interleaved_32s_v3;
        let controls = self.controls.clone();
        let name = self.source.name.clone();

        log::debug!("NDI Receiver: [1] Creating receiver for '{name}'");

        // The source is found again from its name; NDI resolves the address.
        // A NUL ends the name where it would have ended the QByteArray's
        // constData().
        let name_utf8 =
            CString::new(name.split('\0').next().unwrap_or_default()).expect("no NUL left");
        let receiver_name = CString::new(RECEIVER_NAME).expect("no NUL");
        let settings = RecvCreateV3 {
            source_to_connect_to: Source {
                p_ndi_name: name_utf8.as_ptr(),
                p_url_address: std::ptr::null(),
            },
            color_format: RECV_COLOR_FORMAT_BGRX_BGRA,
            bandwidth: self.bandwidth,
            allow_video_fields: true,
            p_ndi_recv_name: receiver_name.as_ptr(),
        };

        log::debug!("NDI Receiver: [2] Calling recv_create_v3");
        // SAFETY (all calls below): SDK functions with these signatures; the
        // instance is used on this thread only and destroyed before returning,
        // and every captured frame is freed exactly once.
        let recv = unsafe { recv_create(&settings) };
        if recv.is_null() {
            log::warn!("NDI Receiver: Failed to create receiver for {name}");
            emit(ReceiverEvent::Finished);
            return;
        }

        log::debug!("NDI Receiver: [3] Receiver created, entering capture loop");
        emit(ReceiverEvent::ConnectionStateChanged(true));

        let mut video = VideoFrameV2::default();
        let mut audio = AudioFrameV3::default();
        let mut metadata = MetadataFrame::default();

        let mut frame_count = 0;
        let frame_timer = Instant::now();
        let elapsed_ms = || frame_timer.elapsed().as_millis() as i64;
        let mut last_frame_emit_ms: i64 = 0;

        let mut loudness_int: Vec<i32> = Vec::new();
        let mut loudness_float: Vec<f32> = Vec::new();
        let mut last_loudness_emit_ms: i64 = 0;

        let mut output: Option<Box<dyn AudioOutput>> = None;

        while !controls.stop.load(Ordering::SeqCst) {
            let kind = unsafe { capture(recv, &mut video, &mut audio, &mut metadata, 100) };

            match kind {
                frame_type::VIDEO => {
                    if frame_count < 3 {
                        log::debug!(
                            "NDI Receiver: [V] Video frame {}: {}x{} stride={} p_data={:p}",
                            frame_count,
                            video.xres,
                            video.yres,
                            video.line_stride_in_bytes,
                            video.p_data
                        );
                    }

                    if video.p_data.is_null()
                        || video.xres <= 0
                        || video.yres <= 0
                        || video.line_stride_in_bytes <= 0
                    {
                        log::warn!("NDI Receiver: Invalid video frame, skipping");
                        unsafe { free_video(recv, &video) };
                        continue;
                    }

                    // Frame rate limiting: skip frames if emitting too fast.
                    let limit = controls.fps_limit.load(Ordering::SeqCst);
                    if limit > 0 {
                        let now = elapsed_ms();
                        if now - last_frame_emit_ms < i64::from(1000 / limit) {
                            unsafe { free_video(recv, &video) };
                            continue;
                        }
                        last_frame_emit_ms = now;
                    }

                    // The viewer has not drawn the last frame yet: this one is
                    // dropped here, before it is copied, rather than queued
                    // behind it.
                    if controls.frame_pending.swap(true, Ordering::SeqCst) {
                        unsafe { free_video(recv, &video) };
                        continue;
                    }

                    // Scaled here to the size the viewer shows it at, so the GUI
                    // thread is spared converting and scaling full frames; with
                    // no size known yet the full frame is copied. Either way the
                    // NDI frame can be freed after.
                    let frame = unsafe { copy_frame(&video) };
                    let width = controls.target_width.load(Ordering::SeqCst);
                    let height = controls.target_height.load(Ordering::SeqCst);
                    let mode =
                        TransformationMode::from_qt(controls.scaling_mode.load(Ordering::SeqCst));
                    let frame = if width > 0 && height > 0 {
                        scale_frame(frame, width, height, mode)
                    } else {
                        frame
                    };
                    emit(ReceiverEvent::VideoFrame(frame));
                    unsafe { free_video(recv, &video) };
                    frame_count += 1;
                }

                frame_type::AUDIO => {
                    if frame_count < 3 {
                        log::debug!(
                            "NDI Receiver: [A] Audio frame: rate={} ch={} samples={}",
                            audio.sample_rate,
                            audio.no_channels,
                            audio.no_samples
                        );
                    }

                    // Loudness: the samples as the server sent them. CasparCG's
                    // NDI consumer sends 32-bit integers at reference level 0,
                    // so asking for the same gives back its own values; full
                    // scale is the server's.
                    if controls.loudness.load(Ordering::SeqCst)
                        && audio.no_channels > 0
                        && audio.no_samples > 0
                    {
                        if let (Some(to_32s), Some(meter)) = (to_32s, self.meter.as_mut()) {
                            if controls.loudness_reset.swap(false, Ordering::SeqCst) {
                                meter.reset();
                            }

                            let channels = audio.no_channels;
                            let samples = audio.no_samples;
                            loudness_int.resize(samples as usize * channels as usize, 0);
                            let mut pcm = AudioFrameInterleaved32s {
                                sample_rate: audio.sample_rate,
                                no_channels: channels,
                                no_samples: samples,
                                timecode: crate::sdk::TIMECODE_SYNTHESIZE,
                                reference_level: 0,
                                p_data: loudness_int.as_mut_ptr(),
                            };
                            if unsafe { to_32s(&audio, &mut pcm) } {
                                loudness_float.clear();
                                loudness_float
                                    .extend(loudness_int.iter().map(|&v| int_to_float(v)));
                                meter.configure(audio.sample_rate, channels);
                                meter.add_interleaved(&loudness_float, samples as usize);
                            }

                            let now = elapsed_ms();
                            if now - last_loudness_emit_ms >= 100 {
                                last_loudness_emit_ms = now;
                                emit(ReceiverEvent::Loudness {
                                    momentary: meter.momentary(),
                                    short_term: meter.short_term(),
                                    integrated: meter.integrated(),
                                });
                            }
                        }
                    }

                    if !controls.muted.load(Ordering::SeqCst) {
                        if let Some(to_16s) = to_16s {
                            let src_channels = audio.no_channels;
                            let samples = audio.no_samples;
                            if src_channels > 0 && samples > 0 {
                                // Lazily open the output on the first audio frame.
                                if output.is_none() {
                                    output = self.open_output(audio.sample_rate, src_channels);
                                }

                                if let Some(out) = output.as_mut() {
                                    // Room for every source channel: the
                                    // conversion may write all of them.
                                    let mut pcm_buf =
                                        vec![0i16; samples as usize * src_channels as usize];
                                    let mut pcm = AudioFrameInterleaved16s {
                                        sample_rate: audio.sample_rate,
                                        no_channels: src_channels,
                                        no_samples: samples,
                                        timecode: crate::sdk::TIMECODE_SYNTHESIZE,
                                        reference_level: 20,
                                        p_data: pcm_buf.as_mut_ptr(),
                                    };
                                    unsafe { to_16s(&audio, &mut pcm) };
                                    out.write(&first_two_channels(
                                        pcm_buf,
                                        src_channels as usize,
                                        samples as usize,
                                    ));
                                }
                            }
                        }
                    }

                    unsafe { free_audio(recv, &audio) };
                }

                frame_type::ERROR => {
                    log::warn!("NDI Receiver: Connection lost to {name}");
                    emit(ReceiverEvent::ConnectionStateChanged(false));
                }

                frame_type::METADATA => unsafe { free_metadata(recv, &metadata) },

                _ => {}
            }
        }

        log::debug!("NDI Receiver: [4] Capture loop ended, cleaning up");
        emit(ReceiverEvent::ConnectionStateChanged(false));
        unsafe { recv_destroy(recv) };
        log::debug!("NDI Receiver: [5] Disconnected from {name}");

        emit(ReceiverEvent::Finished);
    }

    /// `setupAudioSink`: an output at the frame's rate and at most two channels.
    fn open_output(&mut self, sample_rate: i32, channels: i32) -> Option<Box<dyn AudioOutput>> {
        let factory = self.audio_factory.as_mut()?;
        log::debug!("NDI Receiver: Setting up audio sink: rate={sample_rate} ch={channels}");
        let output = factory(sample_rate, channels.min(2));
        if output.is_none() {
            // As in the C++ client, the next audio frame tries again.
            log::warn!("NDI Receiver: Audio format not supported by default output device");
        }
        output
    }
}

/// A running receiver: its controls, its events, and its thread.
pub struct ReceiverHandle {
    controls: Arc<ReceiverControls>,
    events: Receiver<ReceiverEvent>,
    thread: Option<JoinHandle<()>>,
}

impl ReceiverHandle {
    /// The running receiver's stop, mute and quality controls.
    pub fn controls(&self) -> &ReceiverControls {
        &self.controls
    }

    /// The events sent so far; [`Receiver::try_iter`] drains them without waiting.
    pub fn events(&self) -> &Receiver<ReceiverEvent> {
        &self.events
    }

    /// Ask the loop to stop and wait for it (the viewer's `stopReceiver`).
    pub fn stop(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        self.controls.request_stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for ReceiverHandle {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

/// `loudnessInt[k] / 2147483648.0`, rounded to float.
fn int_to_float(v: i32) -> f32 {
    (f64::from(v) / 2147483648.0) as f32
}

/// The samples to play: all of them for mono and stereo, otherwise the first
/// two channels of each interleaved frame.
pub(crate) fn first_two_channels(pcm: Vec<i16>, channels: usize, samples: usize) -> Vec<i16> {
    if channels <= 2 {
        return pcm;
    }
    let mut stereo = vec![0i16; samples * 2];
    for s in 0..samples {
        stereo[s * 2] = pcm[s * channels];
        stereo[s * 2 + 1] = pcm[s * channels + 1];
    }
    stereo
}

/// Copy a BGRX/BGRA frame out of NDI's buffer into tight rows.
///
/// # Safety
///
/// `video.p_data` must point to `yres` rows of `line_stride_in_bytes` bytes,
/// each holding at least `xres` four-byte pixels.
unsafe fn copy_frame(video: &VideoFrameV2) -> VideoFrame {
    let width = video.xres as usize;
    let height = video.yres as usize;
    let stride = video.line_stride_in_bytes as usize;
    let row = width * 4;
    let mut data = Vec::with_capacity(row * height);
    for y in 0..height {
        let line = std::slice::from_raw_parts(video.p_data.add(y * stride), row.min(stride));
        data.extend_from_slice(line);
        // A stride shorter than a row of pixels is a malformed frame; QImage
        // would read past it. Pad rather than read memory NDI did not give us.
        data.resize(data.len() + (row - line.len()), 0);
    }
    VideoFrame {
        width,
        height,
        data,
    }
}

/// `img.scaled(width, height, Qt::KeepAspectRatio, mode)`.
fn scale_frame(frame: VideoFrame, width: i32, height: i32, mode: TransformationMode) -> VideoFrame {
    let Some((w, h)) = scale::scaled_size(frame.width as i32, frame.height as i32, width, height)
    else {
        return frame;
    };
    let (w, h) = (w as usize, h as usize);
    if (w, h) == (frame.width, frame.height) {
        return frame;
    }
    VideoFrame {
        width: w,
        height: h,
        data: scale::scale_pixels(&frame.data, frame.width, frame.height, w, h, mode),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_and_stereo_play_as_they_come() {
        assert_eq!(first_two_channels(vec![1, 2, 3, 4], 2, 2), vec![1, 2, 3, 4]);
        assert_eq!(first_two_channels(vec![1, 2, 3], 1, 3), vec![1, 2, 3]);
    }

    #[test]
    fn more_than_two_channels_keep_the_first_two() {
        let pcm = vec![1, 2, 3, 4, 11, 12, 13, 14, 21, 22, 23, 24];
        assert_eq!(first_two_channels(pcm, 4, 3), vec![1, 2, 11, 12, 21, 22]);
    }

    #[test]
    fn integer_samples_scale_to_full_scale_floats() {
        assert_eq!(int_to_float(i32::MIN), -1.0);
        assert_eq!(int_to_float(0), 0.0);
        assert_eq!(int_to_float(1 << 30), 0.5);
    }
}
