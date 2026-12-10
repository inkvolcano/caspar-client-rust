//! A scripted [`MediaBackend`] for the tests and the example: nothing is
//! decoded, the test says what the "player" reports.

use super::{
    AudioDecode, AudioDecodeEvent, AudioTrack, FilePlayer, Frame, MediaBackend, PlaybackState,
    PlayerEvent, StreamOptions, StreamPlayer,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug)]
/// What the mock file player has been told.
pub struct MockFileState {
    /// The file.
    pub path: PathBuf,
    /// Events waiting to be polled.
    pub events: Vec<PlayerEvent>,
    /// Its state.
    pub state: PlaybackState,
    /// Its position in milliseconds.
    pub position: i64,
    /// Its length in milliseconds.
    pub duration: i64,
    /// Whether it has audio.
    pub has_audio: bool,
    /// False once the player was dropped.
    pub open: bool,
}

impl Default for MockFileState {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            events: Vec::new(),
            state: PlaybackState::Stopped,
            position: 0,
            duration: 0,
            has_audio: false,
            open: false,
        }
    }
}

#[derive(Debug, Default)]
/// What the mock audio decode has been told.
pub struct MockAudioState {
    /// The file.
    pub path: PathBuf,
    /// Events waiting to be polled.
    pub events: Vec<AudioDecodeEvent>,
    /// Whether it was stopped.
    pub stopped: bool,
    /// How many decodes were started in all.
    pub started: usize,
}

#[derive(Debug, Default)]
/// What the mock stream player has been told.
pub struct MockStreamState {
    /// The options it was opened with.
    pub options: Option<StreamOptions>,
    /// The picture to hand out next.
    pub frame: Option<Arc<Frame>>,
    /// Whether pictures are arriving.
    pub playing: bool,
    /// Its audio tracks.
    pub tracks: Vec<AudioTrack>,
    /// The audio track chosen.
    pub track: i32,
    /// Whether it is muted.
    pub muted: bool,
    /// Its error, if any.
    pub error: Option<String>,
    /// Streams opened and not yet stopped or dropped.
    pub open: usize,
    /// Streams opened in all.
    pub opened: usize,
}

#[derive(Default, Clone)]
/// A [`MediaBackend`](super::MediaBackend) that records what it is told.
pub struct MockMedia {
    /// The file opened last.
    pub file: Arc<Mutex<MockFileState>>,
    /// The audio decode opened last.
    pub audio: Arc<Mutex<MockAudioState>>,
    /// The stream opened last.
    pub stream: Arc<Mutex<MockStreamState>>,
    /// What every file opened from now on says about itself.
    pub next_file_has_audio: Arc<Mutex<bool>>,
    /// The length every file opened from now on reports.
    pub next_file_duration: Arc<Mutex<i64>>,
}

impl MockMedia {
    /// A backend with nothing open.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue an event for the open file's player.
    pub fn file_event(&self, event: PlayerEvent) {
        self.file.lock().unwrap().events.push(event);
    }

    /// Queues an event for the audio decode.
    pub fn audio_event(&self, event: AudioDecodeEvent) {
        self.audio.lock().unwrap().events.push(event);
    }
}

struct MockFilePlayer(Arc<Mutex<MockFileState>>);

impl FilePlayer for MockFilePlayer {
    fn play(&mut self) {
        self.0.lock().unwrap().state = PlaybackState::Playing;
    }
    fn pause(&mut self) {
        self.0.lock().unwrap().state = PlaybackState::Paused;
    }
    fn stop(&mut self) {
        let mut state = self.0.lock().unwrap();
        state.state = PlaybackState::Stopped;
        state.position = 0;
    }
    fn set_position(&mut self, position_ms: i64) {
        let mut state = self.0.lock().unwrap();
        state.position = position_ms;
        state.events.push(PlayerEvent::Position(position_ms));
    }
    fn position(&self) -> i64 {
        self.0.lock().unwrap().position
    }
    fn duration(&self) -> i64 {
        self.0.lock().unwrap().duration
    }
    fn state(&self) -> PlaybackState {
        self.0.lock().unwrap().state
    }
    fn has_audio(&self) -> bool {
        self.0.lock().unwrap().has_audio
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        let mut state = self.0.lock().unwrap();
        let events = std::mem::take(&mut state.events);
        for event in &events {
            match event {
                PlayerEvent::Position(position) => state.position = *position,
                PlayerEvent::Duration(duration) => state.duration = *duration,
                _ => {}
            }
        }
        events
    }
}

impl Drop for MockFilePlayer {
    fn drop(&mut self) {
        self.0.lock().unwrap().open = false;
    }
}

struct MockAudioDecode(Arc<Mutex<MockAudioState>>);

impl AudioDecode for MockAudioDecode {
    fn poll(&mut self) -> Vec<AudioDecodeEvent> {
        std::mem::take(&mut self.0.lock().unwrap().events)
    }
    fn stop(&mut self) {
        self.0.lock().unwrap().stopped = true;
    }
}

struct MockStreamPlayer {
    state: Arc<Mutex<MockStreamState>>,
    stopped: bool,
}

impl StreamPlayer for MockStreamPlayer {
    fn take_frame(&mut self) -> Option<Arc<Frame>> {
        self.state.lock().unwrap().frame.take()
    }
    fn is_playing(&self) -> bool {
        self.state.lock().unwrap().playing
    }
    fn audio_tracks(&self) -> Vec<AudioTrack> {
        self.state.lock().unwrap().tracks.clone()
    }
    fn audio_track(&self) -> i32 {
        self.state.lock().unwrap().track
    }
    fn set_audio_track(&mut self, id: i32) {
        self.state.lock().unwrap().track = id;
    }
    fn set_mute(&mut self, mute: bool) {
        self.state.lock().unwrap().muted = mute;
    }
    fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }
    fn stop(&mut self) {
        if !self.stopped {
            self.stopped = true;
            let mut state = self.state.lock().unwrap();
            state.open -= 1;
            state.playing = false;
        }
    }
}

impl Drop for MockStreamPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

impl MediaBackend for MockMedia {
    fn open_stream(&self, options: &StreamOptions) -> Box<dyn StreamPlayer> {
        {
            let mut state = self.stream.lock().unwrap();
            state.options = Some(options.clone());
            state.muted = options.muted;
            state.open += 1;
            state.opened += 1;
        }
        Box::new(MockStreamPlayer {
            state: self.stream.clone(),
            stopped: false,
        })
    }

    fn open_file(&self, path: &Path) -> Box<dyn FilePlayer> {
        {
            let mut state = self.file.lock().unwrap();
            *state = MockFileState {
                path: path.to_path_buf(),
                has_audio: *self.next_file_has_audio.lock().unwrap(),
                duration: *self.next_file_duration.lock().unwrap(),
                open: true,
                ..MockFileState::default()
            };
        }
        Box::new(MockFilePlayer(self.file.clone()))
    }

    fn decode_audio(&self, path: &Path) -> Box<dyn AudioDecode> {
        {
            let mut state = self.audio.lock().unwrap();
            state.path = path.to_path_buf();
            state.events.clear();
            state.stopped = false;
            state.started += 1;
        }
        Box::new(MockAudioDecode(self.audio.clone()))
    }
}
