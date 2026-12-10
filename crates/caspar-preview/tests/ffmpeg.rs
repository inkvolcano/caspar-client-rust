//! The FFmpeg backend against real media: a transport stream sent over UDP
//! the way the server sends it, and files with and without sound.
//!
//! These need `ffmpeg` and `ffprobe` (with libx264) on the machine. Where they
//! are missing the tests say so and pass, so a build machine without them
//! still builds.

use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::media::{
    AudioDecodeEvent, MediaBackend, MediaStatus, PlaybackState, PlayerEvent, StreamOptions,
};
use std::net::UdpSocket;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn backend() -> Option<FfmpegBackend> {
    let backend = FfmpegBackend::locate();
    let has_x264 = Command::new(&backend.ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("libx264"))
        .unwrap_or(false);
    if backend.is_available() && has_x264 {
        Some(backend)
    } else {
        eprintln!("skipped: no ffmpeg with libx264 on this machine");
        None
    }
}

fn ffmpeg(backend: &FfmpegBackend, arguments: &[&str]) {
    let status = Command::new(&backend.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(arguments)
        .stdin(Stdio::null())
        .status()
        .expect("ffmpeg runs");
    assert!(status.success(), "ffmpeg {arguments:?}");
}

/// The stream as the server's default parameters make it (build 319): x264
/// ultrafast, zero latency, headers repeated every 25 frames, plain 4:2:0.
const SERVER_VIDEO: &[&str] = &[
    "-c:v",
    "libx264",
    "-crf",
    "25",
    "-tune",
    "zerolatency",
    "-preset",
    "ultrafast",
    "-x264-params",
    "repeat-headers=1",
    "-g",
    "25",
    "-pix_fmt",
    "yuv420p",
];

fn free_udp_port() -> i32 {
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port() as i32
}

fn options(port: i32) -> StreamOptions {
    StreamOptions {
        port,
        log_level: "0".to_string(),
        network_cache_ms: "300".to_string(),
        no_audio: true,
        muted: false,
        height_hint: 0,
    }
}

fn send_stream(
    backend: &FfmpegBackend,
    port: i32,
    size: &str,
    with_audio: bool,
    seconds: u32,
) -> std::process::Child {
    let mut c = Command::new(&backend.ffmpeg);
    c.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-re",
        "-f",
        "lavfi",
        "-i",
    ]);
    c.arg(format!("testsrc2=size={size}:rate=25"));
    if with_audio {
        c.args(["-f", "lavfi", "-i", "sine=frequency=1000:sample_rate=48000"]);
    }
    c.args(["-t", &seconds.to_string()]).args(SERVER_VIDEO);
    if with_audio {
        c.args(["-c:a", "mp2"]);
    }
    c.args(["-f", "mpegts"])
        .arg(format!("udp://127.0.0.1:{port}?pkt_size=1316"));
    c.stdin(Stdio::null()).spawn().expect("the sender starts")
}

// difference: preview/ffmpeg-child-process
#[test]
fn the_live_stream_plays_at_the_panels_size_and_lists_its_audio() {
    let Some(backend) = backend() else { return };
    let port = free_udp_port();

    let mut player = backend.open_stream(&options(port));
    let mut sender = send_stream(&backend, port, "288x162", true, 6);

    let started = Instant::now();
    let mut first = None;
    let mut frames = 0;
    while started.elapsed() < Duration::from_secs(6) {
        if let Some(frame) = player.take_frame() {
            first.get_or_insert((
                started.elapsed(),
                frame.width,
                frame.height,
                frame.rgba.len(),
            ));
            frames += 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = sender.wait();

    assert_eq!(player.error(), None);
    let (after, width, height, bytes) = first.expect("a picture arrived");
    assert_eq!(
        (width, height, bytes),
        (288, 162, 288 * 162 * 4),
        "the panel's stream, as RGBA"
    );
    assert!(
        frames > 60,
        "about 25 pictures a second arrive and are shown ({frames} in 6 s)"
    );
    assert!(
        after < Duration::from_secs(3),
        "the first picture is not long in coming ({after:?})"
    );
    eprintln!("first picture after {after:?}, {frames} pictures in 6 s");

    let tracks = player.audio_tracks();
    assert_eq!(tracks.len(), 1, "the stream's one audio track is listed");
    assert!(tracks[0].name.contains("MPEG audio"), "{:?}", tracks[0]);
    player.stop();
}

#[test]
fn a_stream_already_running_is_picked_up_within_about_a_second() {
    let Some(backend) = backend() else { return };
    let port = free_udp_port();

    // The server is already sending when the panel connects: the late joiner
    // of tools/test-livestream.py, which took Qt Multimedia 7 to 8 seconds
    // and libVLC about one.
    let mut sender = send_stream(&backend, port, "1280x720", false, 8);
    std::thread::sleep(Duration::from_secs(3));

    let mut player = backend.open_stream(&options(port));
    let started = Instant::now();
    let mut first = None;
    while started.elapsed() < Duration::from_secs(4) && first.is_none() {
        first = player
            .take_frame()
            .map(|f| (started.elapsed(), f.width, f.height));
        std::thread::sleep(Duration::from_millis(5));
    }
    player.stop();
    let _ = sender.kill();
    let _ = sender.wait();

    let (after, width, height) = first.expect("a picture arrived from a stream joined late");
    assert_eq!((width, height), (1280, 720), "the Live window's stream");
    assert!(
        after < Duration::from_millis(2500),
        "joined late, first picture after {after:?}"
    );
    assert!(
        player.audio_tracks().is_empty(),
        "a stream with no audio lists no track"
    );
    eprintln!("joined late: first picture after {after:?}");
}

// difference: preview/stream-port-already-use-says-so
#[test]
fn a_port_in_use_is_said_plainly() {
    let Some(backend) = backend() else { return };
    let taken = UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = taken.local_addr().unwrap().port() as i32;

    let player = backend.open_stream(&options(port));
    let started = Instant::now();
    while player.error().is_none() && started.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let error = player.error().expect("the panel is told");
    assert!(
        error.contains(&port.to_string()) && error.contains("could not be opened"),
        "{error}"
    );
}

fn clip(backend: &FfmpegBackend, path: &Path, with_audio: bool) {
    let path = path.to_str().unwrap();
    let mut arguments = vec!["-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25"];
    if with_audio {
        // A 1 kHz sine at half amplitude: about -6 dBFS.
        arguments.extend([
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.5*sin(2*PI*1000*t):s=48000:c=stereo",
        ]);
    }
    arguments.extend(["-t", "2"]);
    arguments.extend(SERVER_VIDEO);
    if with_audio {
        arguments.extend(["-c:a", "pcm_s16le"]);
    }
    arguments.push(path);
    ffmpeg(backend, &arguments);
}

fn drain(
    player: &mut dyn caspar_preview::media::FilePlayer,
    seen: &mut Vec<PlayerEvent>,
    until: impl Fn(&[PlayerEvent]) -> bool,
    limit: Duration,
) {
    let started = Instant::now();
    while started.elapsed() < limit {
        seen.extend(player.poll());
        if until(seen) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn has_status(events: &[PlayerEvent], status: MediaStatus) -> bool {
    events
        .iter()
        .any(|e| matches!(e, PlayerEvent::Status(s) if *s == status))
}

fn frames(events: &[PlayerEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, PlayerEvent::Frame(_)))
        .count()
}

#[test]
fn a_clip_loads_paused_on_its_first_picture_then_plays_to_its_end() {
    let Some(backend) = backend() else { return };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("clip.mov");
    clip(&backend, &file, true);

    let mut player = backend.open_file(&file);
    // As the panel does when auto-play is off: pause() straight after loading.
    player.pause();
    let mut seen = Vec::new();
    drain(
        player.as_mut(),
        &mut seen,
        |e| has_status(e, MediaStatus::LoadedMedia) && frames(e) >= 1,
        Duration::from_secs(5),
    );

    assert!(
        has_status(&seen, MediaStatus::LoadedMedia),
        "the file loads"
    );
    assert!(player.has_audio(), "and says it has sound");
    assert!(
        (1900..=2100).contains(&player.duration()),
        "two seconds long ({} ms)",
        player.duration()
    );
    assert!(seen
        .iter()
        .any(|e| matches!(e, PlayerEvent::Duration(d) if (1900..=2100).contains(d))));
    assert_eq!(frames(&seen), 1, "paused: the first picture and no more");
    assert_eq!(player.state(), PlaybackState::Paused);

    std::thread::sleep(Duration::from_millis(300));
    seen.extend(player.poll());
    assert_eq!(
        frames(&seen),
        1,
        "and it stays on that picture while paused"
    );
    assert_eq!(player.position(), 0);

    player.play();
    let started = Instant::now();
    drain(
        player.as_mut(),
        &mut seen,
        |e| has_status(e, MediaStatus::EndOfMedia),
        Duration::from_secs(6),
    );
    let took = started.elapsed();

    assert!(
        has_status(&seen, MediaStatus::EndOfMedia),
        "it reaches its end"
    );
    assert!(
        took > Duration::from_millis(1500) && took < Duration::from_millis(4000),
        "in real time, not as fast as it decodes ({took:?})"
    );
    assert!(
        frames(&seen) > 40,
        "showing its pictures on the way ({})",
        frames(&seen)
    );
    assert_eq!(player.state(), PlaybackState::Stopped);
    assert!(
        seen.iter()
            .any(|e| matches!(e, PlayerEvent::Position(p) if *p > 1000)),
        "and reporting where it is"
    );
}

#[test]
fn seeking_shows_the_picture_at_that_point() {
    let Some(backend) = backend() else { return };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("clip.mov");
    clip(&backend, &file, false);

    let mut player = backend.open_file(&file);
    player.pause();
    let mut seen = Vec::new();
    drain(
        player.as_mut(),
        &mut seen,
        |e| frames(e) >= 1,
        Duration::from_secs(5),
    );
    assert!(
        !player.has_audio(),
        "a clip with no audio track says so, before anything decodes its audio"
    );

    player.set_position(1500);
    drain(
        player.as_mut(),
        &mut seen,
        |e| frames(e) >= 2,
        Duration::from_secs(5),
    );
    assert_eq!(
        frames(&seen),
        2,
        "the picture at the new position is shown, still paused"
    );
    assert_eq!(player.position(), 1500);

    player.stop();
    assert_eq!(
        (player.state(), player.position()),
        (PlaybackState::Stopped, 0),
        "stop goes back to the start"
    );
}

#[test]
fn a_file_that_is_not_media_is_an_error_in_words_not_a_crash() {
    let Some(backend) = backend() else { return };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("broken.mov");
    std::fs::write(&file, b"this is not a movie").unwrap();

    let mut player = backend.open_file(&file);
    player.play();
    let mut seen = Vec::new();
    drain(
        player.as_mut(),
        &mut seen,
        |e| has_status(e, MediaStatus::InvalidMedia),
        Duration::from_secs(5),
    );

    assert!(has_status(&seen, MediaStatus::InvalidMedia));
    let said = seen.iter().find_map(|e| match e {
        PlayerEvent::Error(text) => Some(text.clone()),
        _ => None,
    });
    assert!(
        said.is_some_and(|text| !text.is_empty()),
        "the backend's own words are passed on"
    );
    assert_eq!(frames(&seen), 0);
}

fn decode(backend: &FfmpegBackend, file: &Path) -> Vec<AudioDecodeEvent> {
    let mut decoding = backend.decode_audio(file);
    let mut events = Vec::new();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        events.extend(decoding.poll());
        if events
            .iter()
            .any(|e| matches!(e, AudioDecodeEvent::Finished | AudioDecodeEvent::Error(_)))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    events
}

#[test]
fn a_files_audio_is_decoded_with_its_place_on_the_timeline() {
    let Some(backend) = backend() else { return };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("clip.mov");
    clip(&backend, &file, true);

    let events = decode(&backend, &file);
    assert_eq!(events.last(), Some(&AudioDecodeEvent::Finished));

    let mut total = 0usize;
    let mut peak = 0f32;
    let mut last_start = -1;
    for event in &events {
        if let AudioDecodeEvent::Buffer {
            start_ms,
            sample_rate,
            channels,
            samples,
        } = event
        {
            assert_eq!(
                (*sample_rate, *channels),
                (48000, 2),
                "the file's own layout, not a converted one"
            );
            assert!(*start_ms > last_start, "buffers come in order");
            last_start = *start_ms;
            total += samples.len() / 2;
            peak = samples.iter().fold(peak, |p, s| p.max(s.abs()));
        }
    }
    assert!(
        (95000..=97000).contains(&total),
        "two seconds at 48 kHz ({total} frames)"
    );
    assert!(
        (peak - 0.5).abs() < 0.01,
        "full scale is 1.0: a half-amplitude sine peaks at 0.5 ({peak})"
    );
    assert!(
        (1800..2000).contains(&last_start),
        "the last buffer starts near the end ({last_start} ms)"
    );
}

#[test]
fn a_file_with_no_audio_track_finishes_with_nothing_decoded() {
    let Some(backend) = backend() else { return };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("silent.mov");
    clip(&backend, &file, false);

    // The file that took the C++ client down (build 218): video only.
    assert_eq!(decode(&backend, &file), vec![AudioDecodeEvent::Finished]);
}
