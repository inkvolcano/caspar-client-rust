//! No ffmpeg. The original previews clips through Qt Multimedia's FFmpeg
//! backend; a clip it cannot open puts "This clip could not be opened for
//! preview.\n\n<the backend's words>" in the panel (PreviewWidget.cpp,
//! errorOccurred). With no backend at all, Qt 6.4 ends the client as the
//! Preview panel is made ("QtMultimedia is not currently supported on this
//! platform or compiler.", a qFatal; checked with QT_MEDIA_BACKEND set to a
//! backend that is not there). The port runs the ffmpeg and ffprobe programs
//! instead (caspar-preview); when they are missing the clip fails to open in
//! the same words, naming the program, and the client carries on.
//!
//! How the panel words it is tested in caspar-preview (preview/tests.rs);
//! this checks what the real backend reports when the programs are gone.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::media::{MediaBackend, MediaStatus, PlayerEvent};

#[test]
fn without_ffmpeg_a_clip_fails_to_open_and_says_why() {
    let nowhere = tempfile::tempdir().unwrap();
    let backend = FfmpegBackend {
        ffmpeg: nowhere.path().join("ffmpeg"),
        ffprobe: nowhere.path().join("ffprobe"),
    };
    assert!(!backend.is_available());

    let clip = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let mut player = backend.open_file(Path::new(&clip));
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !events.iter().any(|e| matches!(e, PlayerEvent::Error(_))) {
        assert!(Instant::now() < deadline, "no error: {events:?}");
        events.extend(player.poll());
        std::thread::sleep(Duration::from_millis(10));
    }
    events.extend(player.poll());

    let errors: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            PlayerEvent::Error(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(errors.len(), 1, "{events:?}");
    let expected = format!(
        "ffprobe could not be started ({}): ",
        nowhere.path().join("ffprobe").display()
    );
    assert!(errors[0].starts_with(&expected), "{}", errors[0]);
    // As QMediaPlayer: the error, then InvalidMedia.
    let statuses: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            PlayerEvent::Status(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(
        statuses,
        [MediaStatus::LoadingMedia, MediaStatus::InvalidMedia]
    );
}
