//! Item 393: the pictures in the Preview and Live panels against the ones the
//! C++ client drew from the same media.
//!
//! The Preview panel's pictures were Qt Multimedia's (6.5.3 in the shipped
//! builds): `QVideoFrame::toImage()` converts YUV to RGB on the GPU with the
//! 4x4 matrix `qvideotexturehelper.cpp` picks from the frame's tags, its height
//! and its range. Those matrices are copied below as they are in Qt, applied
//! to the decoder's own YUV (`-pix_fmt yuv444p`, no conversion at all), and the
//! result is compared with what the panel's decoder writes. The Live panel's
//! were libVLC's, which picks the matrix by the same rule and also draws the
//! picture at its display aspect ratio.
//!
//! Pictures are compared as 16x9 averages of their pixels, the way the Qt
//! probe in `oracle/preview_video` prints them, so the 960-pixel decode and
//! scaling do not count, but a wrong matrix (5 to 8 levels on average, up to
//! 40 on saturated colour) does.
//!
//! These need `ffmpeg` and `ffprobe` on the machine; without them the tests
//! say so and pass. See docs/visual/video-drawing.md.

use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::media::picture::ColourMatrix;
use caspar_preview::media::{pam, Frame, MediaBackend, StreamOptions};
use std::io::{BufReader, Read};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn backend() -> Option<FfmpegBackend> {
    let backend = FfmpegBackend::locate();
    if backend.is_available() {
        Some(backend)
    } else {
        eprintln!("skipped: no ffmpeg on this machine");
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

// ---- Qt's conversion -----------------------------------------------------------

/// `colorMatrix()` from Qt 6.5.3's `qvideotexturehelper.cpp`, row-major, for
/// (Y, U, V, 1) in 0..1. Video range first, then full range.
fn qt_matrix(matrix: ColourMatrix, full: bool) -> [[f32; 4]; 3] {
    match (matrix, full) {
        (ColourMatrix::Bt709, false) => [
            [1.1644, 0.000, 1.7928, -0.9731],
            [1.1644, -0.2132, -0.5329, 0.3015],
            [1.1644, 2.1124, 0.000, -1.1335],
        ],
        (ColourMatrix::Bt709, true) => [
            [1.0, 0.000, 1.5748, -0.8774],
            [1.0, -0.187324, -0.468124, 0.327724],
            [1.0, 1.8556, 0.000, -0.9278],
        ],
        (ColourMatrix::Bt601, false) => [
            [1.164, 0.000, 1.596, -0.8708],
            [1.164, -0.392, -0.813, 0.5296],
            [1.164, 2.017, 0.000, -1.081],
        ],
        (ColourMatrix::Bt601, true) => [
            [1.0, 0.000, 1.772, -0.886],
            [1.0, -0.1646, -0.57135, 0.36795],
            [1.0, 1.42, 0.000, -0.71],
        ],
        (ColourMatrix::Bt2020, false) => [
            [1.1644, 0.000, 1.6787, -0.9158],
            [1.1644, -0.1874, -0.6511, 0.3478],
            [1.1644, 2.1418, 0.000, -1.1483],
        ],
        (ColourMatrix::Bt2020, true) => [
            [1.0, 0.000, 1.4746, -0.7373],
            [1.0, -0.2801, -0.91666, 0.5984],
            [1.0, 1.8814, 0.000, -0.9407],
        ],
    }
}

/// An RGB picture, 0..255 per channel.
struct Rgb {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 3]>,
}

/// The first picture of a file as Qt's `toImage()` makes it.
fn qt_picture(
    backend: &FfmpegBackend,
    path: &Path,
    width: usize,
    height: usize,
    matrix: ColourMatrix,
    full: bool,
) -> Rgb {
    let output = Command::new(&backend.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            // The decoder's own values: a full-range picture stays full range.
            if full { "yuvj444p" } else { "yuv444p" },
            "pipe:1",
        ])
        .output()
        .expect("ffmpeg runs");
    let plane = width * height;
    assert_eq!(output.stdout.len(), plane * 3, "one yuv444p picture");
    let m = qt_matrix(matrix, full);
    let mut pixels = Vec::with_capacity(plane);
    for i in 0..plane {
        let yuv = [
            output.stdout[i] as f32 / 255.0,
            output.stdout[plane + i] as f32 / 255.0,
            output.stdout[2 * plane + i] as f32 / 255.0,
            1.0,
        ];
        let channel = |row: &[f32; 4]| {
            (row.iter().zip(yuv).map(|(a, b)| a * b).sum::<f32>() * 255.0).clamp(0.0, 255.0)
        };
        pixels.push([channel(&m[0]), channel(&m[1]), channel(&m[2])]);
    }
    Rgb {
        width,
        height,
        pixels,
    }
}

fn from_frame(frame: &Frame) -> Rgb {
    let pixels = frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    Rgb {
        width: frame.width as usize,
        height: frame.height as usize,
        pixels,
    }
}

/// 16x9 averages, as `oracle/preview_video/probe.cpp` prints them.
fn thumbnail(picture: &Rgb) -> Vec<[f32; 3]> {
    let mut cells = Vec::new();
    for ty in 0..9 {
        for tx in 0..16 {
            let (x0, x1) = (tx * picture.width / 16, (tx + 1) * picture.width / 16);
            let (y0, y1) = (ty * picture.height / 9, (ty + 1) * picture.height / 9);
            let mut sum = [0.0f64; 3];
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = picture.pixels[y * picture.width + x];
                    for c in 0..3 {
                        sum[c] += p[c] as f64;
                    }
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            cells.push([
                (sum[0] / n) as f32,
                (sum[1] / n) as f32,
                (sum[2] / n) as f32,
            ]);
        }
    }
    cells
}

/// Mean and largest difference between two thumbnails, in levels.
fn difference(a: &Rgb, b: &Rgb) -> (f32, f32) {
    let (a, b) = (thumbnail(a), thumbnail(b));
    let mut total = 0.0;
    let mut largest: f32 = 0.0;
    for (p, q) in a.iter().zip(&b) {
        for c in 0..3 {
            let d = (p[c] - q[c]).abs();
            total += d;
            largest = largest.max(d);
        }
    }
    (total / (a.len() * 3) as f32, largest)
}

// ---- The Preview panel -----------------------------------------------------------

struct Clip {
    name: &'static str,
    /// Whether the pictures keep the colour tags the bars come with
    /// (BT.709); otherwise they are taken off, as most files have none.
    tagged: bool,
    /// lavfi source size.
    size: &'static str,
    /// Encoder arguments.
    encode: &'static [&'static str],
    /// What Qt does with it.
    matrix: ColourMatrix,
    full: bool,
}

const CLIPS: &[Clip] = &[
    // The fix: FFmpeg on its own converts a picture without tags as BT.601
    // at every size; Qt assumes BT.709 above 576 lines.
    Clip {
        name: "hd-untagged.mpg",
        tagged: false,
        size: "1280x720",
        encode: &["-c:v", "mpeg2video", "-q:v", "2", "-pix_fmt", "yuv420p"],
        matrix: ColourMatrix::Bt709,
        full: false,
    },
    Clip {
        name: "sd-untagged.mpg",
        tagged: false,
        size: "720x576",
        encode: &["-c:v", "mpeg2video", "-q:v", "2", "-pix_fmt", "yuv420p"],
        matrix: ColourMatrix::Bt601,
        full: false,
    },
    Clip {
        name: "hd-601.mpg",
        tagged: true,
        size: "1920x1080",
        encode: &[
            "-c:v",
            "mpeg2video",
            "-q:v",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "smpte170m",
            "-color_primaries",
            "smpte170m",
            "-color_trc",
            "smpte170m",
        ],
        matrix: ColourMatrix::Bt601,
        full: false,
    },
    Clip {
        name: "sd-709.mpg",
        tagged: true,
        size: "720x576",
        encode: &[
            "-c:v",
            "mpeg2video",
            "-q:v",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
        ],
        matrix: ColourMatrix::Bt709,
        full: false,
    },
    // A JPEG picture is full range and BT.601 (Qt: AVCOL_RANGE_JPEG).
    Clip {
        name: "hd-full.mov",
        tagged: false,
        size: "1280x720",
        encode: &["-c:v", "mjpeg", "-q:v", "2", "-pix_fmt", "yuvj420p"],
        matrix: ColourMatrix::Bt601,
        full: true,
    },
];

/// Takes the colour tags off: what a picture without them looks like.
const UNTAGGED: &str = "setparams=colorspace=unknown:color_primaries=unknown:color_trc=unknown";

fn make_clip(backend: &FfmpegBackend, dir: &Path, clip: &Clip) -> PathBuf {
    let path = dir.join(clip.name);
    // The bars have colours outside what RGB can hold, which FFmpeg clips
    // before Qt's full-range mix and Qt after it; a JPEG made from RGB has
    // none, so full range is tried on a picture made from RGB.
    let pattern = if clip.full { "testsrc2" } else { "smptehdbars" };
    let source = format!("{pattern}=size={}:rate=25", clip.size);
    let mut arguments = vec!["-f", "lavfi", "-i", &source, "-frames:v", "3"];
    if !clip.tagged {
        arguments.extend_from_slice(&["-vf", UNTAGGED]);
    }
    arguments.extend_from_slice(clip.encode);
    let path_text = path.to_string_lossy().into_owned();
    arguments.push(&path_text);
    ffmpeg(backend, &arguments);
    path
}

/// The first picture the Preview panel's decoder writes for a file.
fn preview_picture(
    backend: &FfmpegBackend,
    path: &Path,
) -> (caspar_preview::media::ffmpeg::Probe, Frame) {
    let probe = backend.probe(path).expect("ffprobe reads it");
    let mut child = backend
        .clip_video_command(path, &probe, 0)
        .spawn()
        .expect("the decoder starts");
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let frame = pam::read_frame(&mut reader)
        .expect("a picture")
        .expect("a picture");
    let _ = child.kill();
    let _ = child.wait();
    (probe, frame)
}

#[test]
fn preview_pictures_have_qts_colours_and_size() {
    let Some(backend) = backend() else { return };
    let dir = tempfile::tempdir().unwrap();
    for clip in CLIPS {
        let path = make_clip(&backend, dir.path(), clip);
        let (probe, frame) = preview_picture(&backend, &path);
        let (w, h) = (probe.width as usize, probe.height as usize);

        // Qt's picture is the coded size, which PreviewContentWidget fits;
        // ours is at most 960 wide with the same shape.
        let expected_width = w.min(960);
        assert_eq!(frame.width as usize, expected_width, "{}", clip.name);
        let shape = |a: f32, b: f32| a / b;
        assert!(
            (shape(frame.width as f32, frame.height as f32) - shape(w as f32, h as f32)).abs()
                < 0.01,
            "{}: same shape",
            clip.name
        );

        let qt = qt_picture(&backend, &path, w, h, clip.matrix, clip.full);
        let ours = from_frame(&frame);
        let (mean, largest) = difference(&qt, &ours);
        eprintln!(
            "{}: {:?} full={} mean {mean:.2} largest {largest:.1}",
            clip.name, clip.matrix, clip.full
        );
        assert!(
            mean < 1.5 && largest < 8.0,
            "{}: Qt's colours (mean {mean:.2}, largest {largest:.1})",
            clip.name
        );

        // The comparison can tell: the other matrix is well off.
        let other = match clip.matrix {
            ColourMatrix::Bt601 => ColourMatrix::Bt709,
            _ => ColourMatrix::Bt601,
        };
        let wrong = qt_picture(&backend, &path, w, h, other, clip.full);
        let (wrong_mean, _) = difference(&wrong, &ours);
        assert!(wrong_mean > 3.0, "{}: {wrong_mean:.2}", clip.name);
    }
}

#[test]
fn an_rgb_clip_is_shown_as_it_is() {
    let Some(backend) = backend() else { return };
    // A small PNG-in-QuickTime graphic, the usual CasparCG logo bug: FFmpeg
    // says `rgba(pc, gbr)`. Qt draws an RGBA frame with no YUV matrix, so the
    // C++ Preview shows its colours unchanged.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bug.mov");
    ffmpeg(
        &backend,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x2040e0:size=400x300:rate=25",
            "-frames:v",
            "3",
            "-c:v",
            "png",
            "-pix_fmt",
            "rgba",
            path.to_str().unwrap(),
        ],
    );
    let (probe, frame) = preview_picture(&backend, &path);
    assert_eq!(probe.pix_fmt, "rgba");
    // The file's own pixels, decoded with no filter at all.
    let own = Command::new(&backend.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&path)
        .args([
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .output()
        .expect("ffmpeg runs")
        .stdout;
    let middle = ((150 * 400 + 200) * 4) as usize;
    assert_eq!(
        &frame.rgba[middle..middle + 4],
        &own[middle..middle + 4],
        "no YUV matrix and no full-range mix on an RGB picture"
    );
}

#[test]
fn preview_pictures_come_one_per_frame_at_the_files_rate() {
    let Some(backend) = backend() else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vfr.mkv");
    // 25 pictures a second with one picture missing: Qt shows the picture
    // whose time it is, so the one before is held. One picture a frame
    // keeps the panel's clock and the pictures together.
    ffmpeg(
        &backend,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=25",
            "-frames:v",
            "25",
            "-vf",
            "select='not(eq(n,10))'",
            "-fps_mode",
            "vfr",
            "-c:v",
            "mpeg2video",
            path.to_str().unwrap(),
        ],
    );
    let probe = backend.probe(&path).unwrap();
    let mut child = backend
        .clip_video_command(&path, &probe, 0)
        .spawn()
        .unwrap();
    let mut bytes = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    let _ = child.wait();
    let mut reader = BufReader::new(&bytes[..]);
    let mut count = 0;
    while let Ok(Some(_)) = pam::read_frame(&mut reader) {
        count += 1;
    }
    // 24 pictures in the file; passed through as they are, the reader's
    // clock would run a picture ahead after the gap.
    assert!(
        count >= 25,
        "one picture for every 1/25 s of the file, the gap filled by the picture before ({count})"
    );
}

// ---- The Live panel ----------------------------------------------------------------

fn free_udp_port() -> i32 {
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port() as i32
}

fn send_bars(
    backend: &FfmpegBackend,
    port: i32,
    size: &str,
    sar: &str,
    gop: &str,
) -> std::process::Child {
    Command::new(&backend.ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-re",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!("smptehdbars=size={size}:rate=25"))
        // The server's stream carries no colour tags.
        .args(["-t", "8", "-vf", &format!("setsar={sar},{UNTAGGED}")])
        .args([
            "-c:v",
            "mpeg2video",
            "-q:v",
            "2",
            "-g",
            gop,
            "-pix_fmt",
            "yuv420p",
        ])
        .args(["-f", "mpegts"])
        .arg(format!("udp://127.0.0.1:{port}?pkt_size=1316"))
        .stdin(Stdio::null())
        .spawn()
        .expect("the sender starts")
}

/// Pictures from the Live decoder for a few seconds; the last one.
fn live_picture(backend: &FfmpegBackend, size: &str, sar: &str, height_hint: u32) -> Frame {
    live_pictures(backend, size, sar, "25", height_hint).0
}

/// Pictures from the Live decoder for a few seconds: the last one, and the
/// longest wait between two pictures after the first.
fn live_pictures(
    backend: &FfmpegBackend,
    size: &str,
    sar: &str,
    gop: &str,
    height_hint: u32,
) -> (Frame, Duration) {
    let port = free_udp_port();
    let mut player = backend.open_stream(&StreamOptions {
        port,
        log_level: "0".into(),
        network_cache_ms: "300".into(),
        no_audio: true,
        muted: false,
        height_hint,
    });
    // The port is bound before the server starts sending, as when the panel
    // asks for the stream: with rare key frames, a lost first one would mean
    // seconds of nothing.
    std::thread::sleep(Duration::from_millis(500));
    let mut sender = send_bars(backend, port, size, sar, gop);
    let started = Instant::now();
    let mut last = None;
    let mut last_at: Option<Instant> = None;
    let mut longest = Duration::ZERO;
    while started.elapsed() < Duration::from_secs(6) {
        if let Some(frame) = player.take_frame() {
            if let Some(at) = last_at {
                longest = longest.max(at.elapsed());
            }
            last_at = Some(Instant::now());
            last = Some(frame);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    player.stop();
    let _ = sender.kill();
    let _ = sender.wait();
    assert_eq!(player.error(), None);
    (Frame::clone(&last.expect("pictures arrived")), longest)
}

#[test]
fn the_live_window_draws_a_pal_channel_at_16_9_in_bt601() {
    let Some(backend) = backend() else { return };
    // The Live window asks for the server's own size; a PAL channel's stream
    // is 720x576 with 64:45 pixels, which libVLC drew at 16:9. It is made
    // 16:9 here by drawing it shorter (720x404), not wider, so the window
    // converts no more pixels than were sent. The window guesses HD
    // (BT.709) and the first picture puts that right.
    let frame = live_picture(&backend, "720x576", "64/45", 0);
    assert_eq!((frame.width, frame.height), (720, 404));

    let dir = tempfile::tempdir().unwrap();
    let reference = make_clip(
        &backend,
        dir.path(),
        &Clip {
            name: "pal.mpg",
            tagged: false,
            size: "720x576",
            encode: &["-c:v", "mpeg2video", "-q:v", "2", "-pix_fmt", "yuv420p"],
            matrix: ColourMatrix::Bt601,
            full: false,
        },
    );
    // Qt's picture of the same 720x576 pixels; the 16x9 averages do not
    // care that ours is shorter.
    let qt = qt_picture(&backend, &reference, 720, 576, ColourMatrix::Bt601, false);
    let (mean, largest) = difference(&qt, &from_frame(&frame));
    eprintln!("live PAL: mean {mean:.2} largest {largest:.1}");
    assert!(
        mean < 2.0 && largest < 10.0,
        "mean {mean:.2}, largest {largest:.1}"
    );
}

#[test]
fn the_picture_keeps_moving_while_the_matrix_is_put_right() {
    let Some(backend) = backend() else { return };
    // A key frame only every 10 s (x264's default interval, as the
    // "Original" preset sends it): the decoder started with the right matrix
    // has nothing to decode for the whole test, so the first one goes on
    // showing the stream. libVLC never stopped either.
    let (frame, longest) = live_pictures(&backend, "720x576", "64/45", "250", 0);
    assert_eq!((frame.width, frame.height), (720, 404));
    assert!(
        longest < Duration::from_millis(600),
        "pictures kept coming (longest wait {longest:?})"
    );
}

#[test]
fn the_live_window_draws_an_hd_stream_in_bt709() {
    let Some(backend) = backend() else { return };
    let frame = live_picture(&backend, "1280x720", "1/1", 0);
    assert_eq!((frame.width, frame.height), (1280, 720));

    let dir = tempfile::tempdir().unwrap();
    let reference = make_clip(&backend, dir.path(), &CLIPS[0]);
    let qt = qt_picture(&backend, &reference, 1280, 720, ColourMatrix::Bt709, false);
    let (mean, largest) = difference(&qt, &from_frame(&frame));
    eprintln!("live HD: mean {mean:.2} largest {largest:.1}");
    assert!(
        mean < 2.0 && largest < 10.0,
        "mean {mean:.2}, largest {largest:.1}"
    );
}

#[test]
fn the_compact_stream_is_drawn_in_bt601() {
    let Some(backend) = backend() else { return };
    let frame = live_picture(&backend, "288x162", "1/1", 162);
    assert_eq!((frame.width, frame.height), (288, 162));

    let dir = tempfile::tempdir().unwrap();
    let reference = make_clip(
        &backend,
        dir.path(),
        &Clip {
            name: "compact.mpg",
            tagged: false,
            size: "288x162",
            encode: &["-c:v", "mpeg2video", "-q:v", "2", "-pix_fmt", "yuv420p"],
            matrix: ColourMatrix::Bt601,
            full: false,
        },
    );
    let qt = qt_picture(&backend, &reference, 288, 162, ColourMatrix::Bt601, false);
    let (mean, largest) = difference(&qt, &from_frame(&frame));
    eprintln!("live compact: mean {mean:.2} largest {largest:.1}");
    assert!(
        mean < 2.0 && largest < 10.0,
        "mean {mean:.2}, largest {largest:.1}"
    );
}
