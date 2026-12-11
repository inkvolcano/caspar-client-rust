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
pub mod picture;
pub mod ts;

use std::path::Path;
use std::sync::Arc;

/// A decoded picture, 8-bit RGBA, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels, 4 bytes each.
    pub rgba: Vec<u8>,
}

impl Frame {
    /// The frame as an egui image.
    pub fn to_color_image(&self) -> egui::ColorImage {
        egui::ColorImage::from_rgba_unmultiplied(
            [self.width as usize, self.height as usize],
            &self.rgba,
        )
    }

    /// A frame from a decoded image.
    pub fn from_image(image: &image::DynamicImage) -> Self {
        let rgba = image.to_rgba8();
        Self {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
        }
    }

    /// The frame as an image; `None` when the sizes do not match the data.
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
    /// Start with the sound muted.
    pub muted: bool,
    /// The picture height asked of the server (the compact stream), 0 when
    /// the server's parameters decide it. Picks the colour matrix until the
    /// first picture says how tall it really is.
    pub height_hint: u32,
}

/// An audio track of the stream, as the Audio Track menu lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrack {
    /// The track's id.
    pub id: i32,
    /// Its name.
    pub name: String,
}

/// A stream being played. Dropping it stops it and frees the port.
pub trait StreamPlayer {
    /// The newest picture, if one arrived since the last call.
    fn take_frame(&mut self) -> Option<Arc<Frame>>;
    /// Pictures are arriving.
    fn is_playing(&self) -> bool;
    /// The stream's audio tracks.
    fn audio_tracks(&self) -> Vec<AudioTrack>;
    /// The audio track playing.
    fn audio_track(&self) -> i32;
    /// Chooses the audio track.
    fn set_audio_track(&mut self, id: i32);
    /// Mutes or unmutes.
    fn set_mute(&mut self, mute: bool);
    /// Why nothing is playing, when something went wrong.
    fn error(&self) -> Option<String>;
    /// Stops the stream.
    fn stop(&mut self);
}

/// `QMediaPlayer::MediaStatus`, the values the Preview panel acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaStatus {
    /// Nothing loaded.
    NoMedia,
    /// Loading.
    LoadingMedia,
    /// Loaded.
    LoadedMedia,
    /// Buffered and ready.
    BufferedMedia,
    /// Played to the end.
    EndOfMedia,
    /// Cannot be played.
    InvalidMedia,
}

/// `QMediaPlayer::PlaybackState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// Stopped.
    Stopped,
    /// Playing.
    Playing,
    /// Paused.
    Paused,
}

#[derive(Debug, Clone)]
/// What a file player reports.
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
    /// Plays.
    fn play(&mut self);
    /// Pauses.
    fn pause(&mut self);
    /// Stop and go back to the start.
    fn stop(&mut self);
    /// Seeks to `position_ms`.
    fn set_position(&mut self, position_ms: i64);
    /// The position in milliseconds.
    fn position(&self) -> i64;
    /// The length in milliseconds.
    fn duration(&self) -> i64;
    /// Playing, paused or stopped.
    fn state(&self) -> PlaybackState;
    /// Known once the file has loaded.
    fn has_audio(&self) -> bool;
    /// What happened since the last call, in order.
    fn poll(&mut self) -> Vec<PlayerEvent>;
}

#[derive(Debug, Clone, PartialEq)]
/// What an audio decode reports.
pub enum AudioDecodeEvent {
    /// One buffer: where it starts on the timeline, its layout, and its
    /// samples interleaved, full scale 1.0.
    Buffer {
        /// Where it starts, in milliseconds.
        start_ms: i64,
        /// Sample rate.
        sample_rate: u32,
        /// Channels.
        channels: u16,
        /// Samples, interleaved.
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
    /// What arrived since the last poll.
    fn poll(&mut self) -> Vec<AudioDecodeEvent>;
    /// Stops decoding.
    fn stop(&mut self);
}

/// Plays streams and files and decodes audio.
pub trait MediaBackend: Send + Sync {
    /// Starts playing the Live stream.
    fn open_stream(&self, options: &StreamOptions) -> Box<dyn StreamPlayer>;
    /// Opens a file for the Preview panel.
    fn open_file(&self, path: &Path) -> Box<dyn FilePlayer>;
    /// Starts decoding a file's audio.
    fn decode_audio(&self, path: &Path) -> Box<dyn AudioDecode>;
}
