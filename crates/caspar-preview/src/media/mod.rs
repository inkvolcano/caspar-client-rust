//! Decoding: what the original left to libVLC (the Live stream) and Qt
//! Multimedia (the Preview panel's clips).
//!
//! The panels talk to the traits here. [`ffmpeg`] is the implementation the
//! client ships with: FFmpeg run as a child process. The decision and what was
//! measured are in this crate's README.

pub mod audio_out;
pub mod ffmpeg;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub mod pam;
pub mod ts;

use std::path::Path;
use std::sync::Arc;

/// A decoded picture, 8-bit RGBA, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    pub fn to_color_image(&self) -> egui::ColorImage {
        egui::ColorImage::from_rgba_unmultiplied(
            [self.width as usize, self.height as usize],
            &self.rgba,
        )
    }

    pub fn from_image(image: &image::DynamicImage) -> Self {
        let rgba = image.to_rgba8();
        Self {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
        }
    }

    pub fn to_image(&self) -> Option<image::DynamicImage> {
        image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .map(image::DynamicImage::ImageRgba8)
    }
}

/// How the Live panel asks for its stream: the settings libVLC was started
/// with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamOptions {
    /// The UDP port the server sends the mpegts stream to (`StreamPort`).
    pub port: i32,
    /// The `LogLevel` setting, as VLC's `--verbose` took it: 0, 1 or 2.
    pub log_level: String,
    /// The `NetworkCache` setting in milliseconds, as `--network-caching` took it.
    pub network_cache_ms: String,
    /// `DisableAudioInStream`: decode no audio at all.
    pub no_audio: bool,
    pub muted: bool,
}

/// An audio track of the stream, as the Audio Track menu lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrack {
    pub id: i32,
    pub name: String,
}

/// A stream being played. Dropping it stops it and frees the port.
pub trait StreamPlayer {
    /// The newest picture, if one arrived since the last call.
    fn take_frame(&mut self) -> Option<Arc<Frame>>;
    /// Pictures are arriving.
    fn is_playing(&self) -> bool;
    fn audio_tracks(&self) -> Vec<AudioTrack>;
    fn audio_track(&self) -> i32;
    fn set_audio_track(&mut self, id: i32);
    fn set_mute(&mut self, mute: bool);
    /// Why nothing is playing, when something went wrong.
    fn error(&self) -> Option<String>;
    fn stop(&mut self);
}

/// `QMediaPlayer::MediaStatus`, the values the Preview panel acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaStatus {
    NoMedia,
    LoadingMedia,
    LoadedMedia,
    BufferedMedia,
    EndOfMedia,
    InvalidMedia,
}

/// `QMediaPlayer::PlaybackState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    /// `mediaStatusChanged`.
    Status(MediaStatus),
    /// `errorOccurred`, in the backend's own words.
    Error(String),
    /// `videoFrameChanged`.
    Frame(Arc<Frame>),
    /// `positionChanged`, milliseconds.
    Position(i64),
    /// `durationChanged`, milliseconds.
    Duration(i64),
}

/// A file being previewed: `QMediaPlayer` with a video sink and an audio
/// output. Dropping it closes the file.
pub trait FilePlayer {
    fn play(&mut self);
    fn pause(&mut self);
    /// Stop and go back to the start.
    fn stop(&mut self);
    fn set_position(&mut self, position_ms: i64);
    fn position(&self) -> i64;
    fn duration(&self) -> i64;
    fn state(&self) -> PlaybackState;
    /// Known once the file has loaded.
    fn has_audio(&self) -> bool;
    /// What happened since the last call, in order.
    fn poll(&mut self) -> Vec<PlayerEvent>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum AudioDecodeEvent {
    /// One buffer: where it starts on the timeline, its layout, and its
    /// samples interleaved, full scale 1.0.
    Buffer {
        start_ms: i64,
        sample_rate: u32,
        channels: u16,
        samples: Vec<f32>,
    },
    /// The file was read to its end.
    Finished,
    /// The file could not be decoded.
    Error(String),
}

/// A file's audio being decoded in the background (`QAudioDecoder`). Dropping
/// it abandons the decode.
pub trait AudioDecode {
    fn poll(&mut self) -> Vec<AudioDecodeEvent>;
    fn stop(&mut self);
}

pub trait MediaBackend: Send + Sync {
    fn open_stream(&self, options: &StreamOptions) -> Box<dyn StreamPlayer>;
    fn open_file(&self, path: &Path) -> Box<dyn FilePlayer>;
    fn decode_audio(&self, path: &Path) -> Box<dyn AudioDecode>;
}
