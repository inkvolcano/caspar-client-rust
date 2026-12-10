//! `Widgets/PreviewAudioAnalyser`: decodes a media file's audio in the
//! background and builds a level timeline the preview meters read by playback
//! position, so scrubbing and pausing both show the right thing and nothing
//! can drift. Everything is local; no server is involved.

use crate::media::{AudioDecode, AudioDecodeEvent, MediaBackend};
use crate::services::audio_level_track::AudioLevelTrack;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// What the analyser reports.
pub enum AnalyserEvent {
    /// Fired once, when there is enough decoded to be worth drawing.
    LevelsAvailable,
    /// The file turned out to have no audio at all.
    NoAudio,
}

#[derive(Default)]
/// Measures a file's audio levels in the background, for the Preview panel's meters.
pub struct PreviewAudioAnalyser {
    decoder: Option<Box<dyn AudioDecode>>,
    track: AudioLevelTrack,
    announced: bool,
    saw_any_audio: bool,
}

impl PreviewAudioAnalyser {
    /// An analyser with nothing running.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start analysing a file. Any analysis already running is abandoned, so
    /// clicking through a library does not leave a queue of dead decodes.
    pub fn analyse(&mut self, backend: &dyn MediaBackend, file_path: &Path) {
        self.stop();
        self.track.clear();
        self.announced = false;
        self.saw_any_audio = false;
        if file_path.as_os_str().is_empty() {
            return;
        }
        self.decoder = Some(backend.decode_audio(file_path));
    }

    /// Abandons the analysis running.
    pub fn stop(&mut self) {
        if let Some(mut decoder) = self.decoder.take() {
            decoder.stop();
        }
    }

    /// Whether any levels have been measured.
    pub fn has_levels(&self) -> bool {
        !self.track.is_empty()
    }

    /// How many audio channels were found.
    pub fn channels(&self) -> usize {
        self.track.channels()
    }

    /// dBFS per channel at this position, or empty when that part of the file
    /// has not been decoded yet or the file has no audio.
    pub fn dbfs_at(&self, position_ms: i64) -> Vec<f64> {
        self.track.dbfs_at(position_ms)
    }

    /// Take in what the decoder produced since the last call.
    pub fn poll(&mut self) -> Vec<AnalyserEvent> {
        let Some(decoder) = self.decoder.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut ended = false;
        for event in decoder.poll() {
            match event {
                AudioDecodeEvent::Buffer {
                    start_ms,
                    sample_rate,
                    channels,
                    samples,
                } => {
                    self.buffer_ready(start_ms, sample_rate, channels, &samples);
                    if !self.announced && !self.track.is_empty() {
                        self.announced = true;
                        out.push(AnalyserEvent::LevelsAvailable);
                    }
                }
                // A file the decoder cannot read is not worth reporting: the
                // picture still plays, and the panel simply shows no meters.
                AudioDecodeEvent::Finished | AudioDecodeEvent::Error(_) => {
                    if !self.saw_any_audio {
                        out.push(AnalyserEvent::NoAudio);
                    }
                    ended = true;
                }
            }
        }
        if ended {
            self.decoder = None;
        }
        out
    }

    fn buffer_ready(&mut self, start_ms: i64, sample_rate: u32, channels: u16, samples: &[f32]) {
        if channels == 0 || sample_rate == 0 {
            return;
        }
        let channel_count = usize::from(channels);
        let frames = samples.len() / channel_count;
        if frames == 0 {
            return;
        }
        // A buffer with no position cannot be placed on the timeline.
        if start_ms < 0 {
            return;
        }
        self.saw_any_audio = true;

        let ms_per_frame = 1000.0 / f64::from(sample_rate);
        for frame in 0..frames {
            let time_ms = start_ms + (frame as f64 * ms_per_frame) as i64;
            for channel in 0..channel_count {
                let value = f64::from(samples[frame * channel_count + channel]).abs();
                self.track.add_peak(time_ms, channel as i32, value);
            }
        }
    }
}

impl Drop for PreviewAudioAnalyser {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::mock::MockMedia;

    fn buffer(start_ms: i64, level: f32) -> AudioDecodeEvent {
        AudioDecodeEvent::Buffer {
            start_ms,
            sample_rate: 48000,
            channels: 2,
            samples: vec![level; 2 * 960],
        }
    }

    #[test]
    fn levels_are_announced_once_and_addressed_by_position() {
        let media = MockMedia::new();
        let mut analyser = PreviewAudioAnalyser::new();
        analyser.analyse(&media, Path::new("/media/clip.mov"));
        assert!(!analyser.has_levels());
        assert!(analyser.poll().is_empty());

        media.audio_event(buffer(0, 0.5));
        media.audio_event(buffer(20, -1.0));
        assert_eq!(analyser.poll(), vec![AnalyserEvent::LevelsAvailable]);
        assert!(analyser.has_levels());
        assert_eq!(analyser.channels(), 2);
        assert!((analyser.dbfs_at(5)[0] + 6.0206).abs() < 0.001);
        assert!(analyser.dbfs_at(25)[1].abs() < 1e-9);

        media.audio_event(buffer(40, 0.25));
        media.audio_event(AudioDecodeEvent::Finished);
        assert!(analyser.poll().is_empty());
        assert!(analyser.dbfs_at(60_000).is_empty());
    }

    #[test]
    fn a_file_with_no_audio_says_so_whether_it_ends_or_fails() {
        let media = MockMedia::new();
        let mut analyser = PreviewAudioAnalyser::new();
        analyser.analyse(&media, Path::new("/media/silent.mov"));
        media.audio_event(AudioDecodeEvent::Finished);
        assert_eq!(analyser.poll(), vec![AnalyserEvent::NoAudio]);

        analyser.analyse(&media, Path::new("/media/broken.mov"));
        media.audio_event(AudioDecodeEvent::Error("no".into()));
        assert_eq!(analyser.poll(), vec![AnalyserEvent::NoAudio]);
    }

    #[test]
    fn a_new_analysis_abandons_the_one_running() {
        let media = MockMedia::new();
        let mut analyser = PreviewAudioAnalyser::new();
        analyser.analyse(&media, Path::new("/media/a.mov"));
        media.audio_event(buffer(0, 0.5));
        analyser.poll();
        analyser.analyse(&media, Path::new("/media/b.mov"));
        assert!(!analyser.has_levels());
        assert_eq!(media.audio.lock().unwrap().started, 2);

        analyser.analyse(&media, Path::new(""));
        assert_eq!(media.audio.lock().unwrap().started, 2);
        assert!(media.audio.lock().unwrap().stopped);
    }

    #[test]
    fn a_buffer_with_no_position_is_dropped() {
        let media = MockMedia::new();
        let mut analyser = PreviewAudioAnalyser::new();
        analyser.analyse(&media, Path::new("/media/a.mov"));
        media.audio_event(buffer(-1, 0.5));
        media.audio_event(AudioDecodeEvent::Finished);
        assert_eq!(analyser.poll(), vec![AnalyserEvent::NoAudio]);
    }
}
