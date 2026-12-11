//! The media backend the client ships with: FFmpeg, run as a child process.
//!
//! `ffmpeg` decodes; this process reads pictures from its standard output (as
//! PAM images) and samples as raw PCM. `ffprobe` says what a file holds before
//! anything is opened on it. Nothing of FFmpeg is linked into the client, so a
//! file that crashes a decoder costs one child process and a message in the
//! panel - not the client, which is what a clip with no audio track did to the
//! C++ client through Qt's FFmpeg plugin (build 218, build 222).
//!
//! For the Live panel this process receives the server's UDP datagrams itself
//! and feeds them to the decoder, which is what keeps the port, the list of
//! audio tracks and the decision whether to decode audio in the client's hands.

use super::audio_out::{self, AudioSink};
use super::picture::{self, ColourMatrix};
use super::ts::ProgramScanner;
use super::{
    pam, AudioDecode, AudioDecodeEvent, AudioTrack, FilePlayer, Frame, MediaBackend, MediaStatus,
    PlaybackState, PlayerEvent, StreamOptions, StreamPlayer,
};
use caspar_common::child_process::TrackedChild;
use std::io::{BufReader, Read, Write};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the two programs are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegBackend {
    /// The `ffmpeg` executable.
    pub ffmpeg: PathBuf,
    /// The `ffprobe` executable.
    pub ffprobe: PathBuf,
}

impl FfmpegBackend {
    /// `CASPARCG_FFMPEG` and `CASPARCG_FFPROBE` when set; otherwise the copies
    /// the packages ship (the deb's in `/usr/lib/casparcg-client`, the others
    /// beside the client's executable, see [`bundled_candidates`]); otherwise
    /// whatever the PATH has.
    pub fn locate() -> Self {
        Self {
            ffmpeg: locate_tool("ffmpeg", "CASPARCG_FFMPEG"),
            ffprobe: locate_tool("ffprobe", "CASPARCG_FFPROBE"),
        }
    }

    /// Whether `ffmpeg` can be started at all.
    pub fn is_available(&self) -> bool {
        command(&self.ffmpeg)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// What `ffprobe` says a file holds.
    pub fn probe(&self, path: &Path) -> Result<Probe, String> {
        let output = command(&self.ffprobe)
            .args([
                "-v",
                "error",
                "-show_streams",
                "-show_format",
                "-of",
                "json",
            ])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| {
                format!(
                    "ffprobe could not be started ({}): {e}",
                    self.ffprobe.display()
                )
            })?;
        if !output.status.success() {
            let said = String::from_utf8_lossy(&output.stderr);
            let said = said.trim();
            return Err(if said.is_empty() {
                "The file could not be read.".to_string()
            } else {
                last_line(said)
            });
        }
        Probe::from_json(&String::from_utf8_lossy(&output.stdout))
    }
}

impl FfmpegBackend {
    /// The decoder of a previewed clip's pictures from `from_ms` on: PAM
    /// images on its standard output, at most 960 wide, converted with Qt's
    /// colour matrix ([`Probe::clip_filter`]) and one every 1/frame rate
    /// seconds (`-fps_mode cfr`), which is how the reader times them; a file
    /// with gaps or uneven timestamps has its pictures held or skipped by
    /// ffmpeg, as Qt shows the picture whose time it is.
    pub fn clip_video_command(&self, path: &Path, probe: &Probe, from_ms: i64) -> Command {
        let seconds = format!("{:.3}", from_ms.max(0) as f64 / 1000.0);
        let mut c = command(&self.ffmpeg);
        c.args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-ss",
            &seconds,
        ])
        .arg("-i")
        .arg(path);
        c.args(["-map", "0:v:0", "-an", "-sn"]);
        c.args(["-vf", &probe.clip_filter()]);
        c.args([
            "-fps_mode",
            "cfr",
            "-r",
            &format!("{:.6}", probe.pacing_rate()),
        ]);
        c.args([
            "-f",
            "image2pipe",
            "-c:v",
            "pam",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ]);
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        c
    }
}

impl MediaBackend for FfmpegBackend {
    fn open_stream(&self, options: &StreamOptions) -> Box<dyn StreamPlayer> {
        Box::new(FfmpegStreamPlayer::start(self.clone(), options.clone()))
    }

    fn open_file(&self, path: &Path) -> Box<dyn FilePlayer> {
        Box::new(FfmpegFilePlayer::open(self.clone(), path))
    }

    fn decode_audio(&self, path: &Path) -> Box<dyn AudioDecode> {
        Box::new(FfmpegAudioDecode::start(self.clone(), path))
    }
}

fn locate_tool(name: &str, variable: &str) -> PathBuf {
    if let Some(path) = std::env::var_os(variable).filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        if let Some(found) = bundled_candidates(&dir, &file)
            .into_iter()
            .find(|p| p.is_file())
        {
            return found;
        }
    }
    PathBuf::from(file)
}

/// Where the packages put their own copies of `file`, given the folder the
/// client's executable is in, first choice first:
///
/// - on Linux, `../lib/casparcg-client/`: the deb, whose executable is
///   `/usr/bin/casparcg-client` and which keeps its FFmpeg in
///   `/usr/lib/casparcg-client`. First, because `/usr/bin` beside the deb's
///   executable is the distribution's own `ffmpeg` package's, which may be
///   too old for the options the client passes; only the deb owns this folder.
///   Not on Windows or macOS, where that folder lies outside the client's own
///   and anyone may have put an `ffmpeg` there.
/// - beside the executable: the Windows zip, the macOS app bundle
///   (`Contents/MacOS`) and the AppImage (`usr/bin`).
fn bundled_candidates(exe_dir: &Path, file: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::with_capacity(2);
    if cfg!(target_os = "linux") {
        candidates.push(
            exe_dir
                .join("..")
                .join("lib")
                .join("casparcg-client")
                .join(file),
        );
    }
    candidates.push(exe_dir.join(file));
    candidates
}

fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashing up behind the client.
        command.creation_flags(0x0800_0000);
    }
    command
}

fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// VLC's `--verbose` level as an FFmpeg log level. At 0 only what stops the
/// decoder is said: a stream joined part-way always has a second of "missing
/// reference" complaints before its first key frame, and those are not news.
fn log_level(vlc_verbose: &str) -> &'static str {
    match vlc_verbose.trim() {
        "1" => "error",
        "2" => "info",
        _ => "fatal",
    }
}

// ---- ffprobe -----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Default)]
/// What `ffprobe` says about a file.
pub struct Probe {
    /// Length in milliseconds.
    pub duration_ms: i64,
    /// Whether it has a video stream.
    pub has_video: bool,
    /// The picture's width.
    pub width: u32,
    /// The picture's height.
    pub height: u32,
    /// Pictures a second, 0 when unknown.
    pub frame_rate: f64,
    /// Its first audio stream, if any.
    pub audio: Option<AudioStream>,
    /// The container's own start time: the first timestamp is not always zero.
    pub start_ms: i64,
    /// The picture's `color_space` tag, empty when it has none.
    pub color_space: String,
    /// The picture's `color_range` tag, empty when it has none.
    pub color_range: String,
    /// The picture's pixel format (`yuv420p`, `rgba`, ...).
    pub pix_fmt: String,
}

impl Probe {
    /// Pictures a second as the Preview panel shows them: the file's rate,
    /// 25 when it does not say.
    pub fn pacing_rate(&self) -> f64 {
        if self.frame_rate > 0.0 {
            self.frame_rate
        } else {
            25.0
        }
    }

    /// The filter a clip's pictures go through for the Preview panel: Qt's
    /// colour matrix and range for this picture ([`picture::clip_filter`]).
    pub fn clip_filter(&self) -> String {
        let matrix = (!picture::is_rgb(&self.pix_fmt, &self.color_space))
            .then(|| ColourMatrix::of(&self.color_space, self.height));
        picture::clip_filter(matrix, picture::ffmpeg_range(&self.color_range))
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
/// An audio stream.
pub struct AudioStream {
    /// Sample rate.
    pub sample_rate: u32,
    /// Channels.
    pub channels: u16,
    /// Where it starts, in milliseconds.
    pub start_ms: i64,
}

impl Probe {
    /// Reads `ffprobe -print_format json` output.
    ///
    /// serde_json, not `caspar_common::qt_json`: the C++ client never parses
    /// ffprobe's JSON (its preview decodes through Qt Multimedia), so there is
    /// no Qt behaviour to match, and ffprobe writes strict JSON.
    pub fn from_json(json: &str) -> Result<Probe, String> {
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|e| format!("ffprobe's answer could not be read: {e}"))?;
        let seconds = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
        let ms = |v: &serde_json::Value| seconds(v).map(|s| (s * 1000.0).round() as i64);

        let mut probe = Probe::default();
        let format = &value["format"];
        probe.duration_ms = ms(&format["duration"]).unwrap_or(0).max(0);
        probe.start_ms = ms(&format["start_time"]).unwrap_or(0);

        for stream in value["streams"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            match stream["codec_type"].as_str() {
                // A cover picture in an audio file is a "video" stream too.
                Some("video")
                    if !probe.has_video
                        && stream["disposition"]["attached_pic"].as_i64() != Some(1) =>
                {
                    probe.has_video = true;
                    probe.width = stream["width"].as_u64().unwrap_or(0) as u32;
                    probe.height = stream["height"].as_u64().unwrap_or(0) as u32;
                    let tag = |key: &str| stream[key].as_str().unwrap_or("").to_string();
                    probe.color_space = tag("color_space");
                    probe.color_range = tag("color_range");
                    probe.pix_fmt = tag("pix_fmt");
                    probe.frame_rate = [&stream["avg_frame_rate"], &stream["r_frame_rate"]]
                        .iter()
                        .filter_map(|v| v.as_str().and_then(rational))
                        .find(|r| *r > 0.0)
                        .unwrap_or(0.0);
                    if probe.duration_ms == 0 {
                        probe.duration_ms = ms(&stream["duration"]).unwrap_or(0).max(0);
                    }
                }
                Some("audio") if probe.audio.is_none() => {
                    let sample_rate = stream["sample_rate"]
                        .as_str()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let channels = stream["channels"].as_u64().unwrap_or(0) as u16;
                    if sample_rate > 0 && channels > 0 {
                        probe.audio = Some(AudioStream {
                            sample_rate,
                            channels,
                            start_ms: (ms(&stream["start_time"]).unwrap_or(probe.start_ms)
                                - probe.start_ms)
                                .max(0),
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(probe)
    }
}

fn rational(text: &str) -> Option<f64> {
    let (n, d) = text.split_once('/')?;
    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
    (d != 0.0).then_some(n / d)
}

// ---- A child process that is killed when it is let go ------------------------

/// A decoder program. It is killed and waited for when let go, and also by
/// the client's shutdown ([`caspar_common::child_process::kill_all`]) when a
/// reader thread still holds it as the client quits.
struct Process {
    child: TrackedChild,
}

impl Process {
    fn spawn(mut command: Command) -> std::io::Result<Self> {
        Ok(Self {
            child: TrackedChild::spawn(&mut command, false)?,
        })
    }
}

/// The newest picture a reader thread has, and whether its stream has ended.
#[derive(Default)]
struct Pictures {
    latest: Mutex<Option<Arc<Frame>>>,
    serial: AtomicU64,
    ended: AtomicBool,
    cancelled: AtomicBool,
}

impl Pictures {
    fn publish(&self, frame: Frame) {
        *self.latest.lock().unwrap() = Some(Arc::new(frame));
        self.serial.fetch_add(1, Ordering::Release);
    }
}

// ---- The Live stream -----------------------------------------------------------

struct StreamShared {
    pictures: Pictures,
    stop: AtomicBool,
    muted: AtomicBool,
    /// The audio track wanted: an index into `tracks`, -1 for none.
    track: AtomicI32,
    tracks: Mutex<Vec<AudioTrack>>,
    error: Mutex<Option<String>>,
    last_picture: Mutex<Option<Instant>>,
    /// The height of the newest picture, 0 before the first.
    picture_height: std::sync::atomic::AtomicU32,
    /// Which video decoder's pictures are shown. A decoder started to put
    /// the colour matrix right takes over with its first picture; until then
    /// the one before it goes on showing the stream.
    generation: std::sync::atomic::AtomicU32,
}

/// A stream played through `ffmpeg`.
pub struct FfmpegStreamPlayer {
    shared: Arc<StreamShared>,
    seen: u64,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FfmpegStreamPlayer {
    fn start(backend: FfmpegBackend, options: StreamOptions) -> Self {
        let shared = Arc::new(StreamShared {
            pictures: Pictures::default(),
            stop: AtomicBool::new(false),
            muted: AtomicBool::new(options.muted),
            track: AtomicI32::new(0),
            tracks: Mutex::new(Vec::new()),
            error: Mutex::new(None),
            last_picture: Mutex::new(None),
            picture_height: std::sync::atomic::AtomicU32::new(0),
            generation: std::sync::atomic::AtomicU32::new(0),
        });

        let for_thread = shared.clone();
        let thread = std::thread::Builder::new()
            .name("LiveStream".to_string())
            .spawn(move || {
                if let Err(problem) = receive(&backend, &options, &for_thread) {
                    *for_thread.error.lock().unwrap() = Some(problem);
                }
            })
            .ok();
        if thread.is_none() {
            *shared.error.lock().unwrap() =
                Some("The stream's thread could not be started.".to_string());
        }

        Self {
            shared,
            seen: 0,
            thread,
        }
    }
}

impl StreamPlayer for FfmpegStreamPlayer {
    fn take_frame(&mut self) -> Option<Arc<Frame>> {
        let serial = self.shared.pictures.serial.load(Ordering::Acquire);
        if serial == self.seen {
            return None;
        }
        self.seen = serial;
        self.shared.pictures.latest.lock().unwrap().clone()
    }

    fn is_playing(&self) -> bool {
        // As libvlc_media_player_is_playing: pictures are coming, not merely asked for.
        self.shared
            .last_picture
            .lock()
            .unwrap()
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
    }

    fn audio_tracks(&self) -> Vec<AudioTrack> {
        self.shared.tracks.lock().unwrap().clone()
    }

    fn audio_track(&self) -> i32 {
        self.shared.track.load(Ordering::Relaxed)
    }

    fn set_audio_track(&mut self, id: i32) {
        self.shared.track.store(id, Ordering::Relaxed);
    }

    fn set_mute(&mut self, mute: bool) {
        self.shared.muted.store(mute, Ordering::Relaxed);
    }

    fn error(&self) -> Option<String> {
        self.shared.error.lock().unwrap().clone()
    }

    fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared
            .pictures
            .cancelled
            .store(true, Ordering::Relaxed);
        // The reader looks at `stop` every 100 ms (its socket's read
        // timeout); the window does not wait for that.
        if let Some(thread) = self.thread.take() {
            caspar_common::join_later::join_later(thread, "LiveStream");
        }
    }
}

impl Drop for FfmpegStreamPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A decoder fed the transport stream on its standard input. Datagrams go
/// through a bounded queue: a decoder that falls behind loses stream rather
/// than making the picture later and later.
struct Fed {
    _process: Process,
    feed: mpsc::SyncSender<Arc<[u8]>>,
}

impl Fed {
    fn start(command: Command) -> std::io::Result<(Self, std::process::ChildStdout)> {
        let mut process = Process::spawn(command)?;
        let stdin = process.child.take_stdin().expect("stdin was piped");
        let stdout = process.child.take_stdout().expect("stdout was piped");
        let (feed, queue) = mpsc::sync_channel::<Arc<[u8]>>(512);
        std::thread::Builder::new()
            .name("LiveStreamFeed".to_string())
            .spawn(move || feed_stdin(stdin, queue))?;
        Ok((
            Self {
                _process: process,
                feed,
            },
            stdout,
        ))
    }

    fn send(&self, data: &Arc<[u8]>) {
        let _ = self.feed.try_send(data.clone());
    }
}

fn feed_stdin(mut stdin: ChildStdin, queue: mpsc::Receiver<Arc<[u8]>>) {
    for data in queue {
        if stdin.write_all(&data).is_err() {
            break;
        }
    }
}

/// How long a new stream waits for its port to come free: the player it
/// replaces (a channel switch, the Live window opened or closed) is let go
/// without waiting for its reader (item 268), which closes the port within
/// one read timeout (100 ms) and its decoders' ends.
const PORT_FREE_WAIT: Duration = Duration::from_secs(1);

/// Binds the stream's port, trying again while it is in use for up to
/// [`PORT_FREE_WAIT`] (unless the new player is stopped meanwhile).
fn bind_stream_port(port: u16, stop: &AtomicBool) -> std::io::Result<UdpSocket> {
    let until = Instant::now() + PORT_FREE_WAIT;
    loop {
        match UdpSocket::bind(("0.0.0.0", port)) {
            Err(e)
                if e.kind() == std::io::ErrorKind::AddrInUse
                    && Instant::now() < until
                    && !stop.load(Ordering::Relaxed) =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            other => return other,
        }
    }
}

fn receive(
    backend: &FfmpegBackend,
    options: &StreamOptions,
    shared: &Arc<StreamShared>,
) -> Result<(), String> {
    let port = u16::try_from(options.port)
        .map_err(|_| format!("{} is not a port a stream can arrive on.", options.port))?;
    let socket = bind_stream_port(port, &shared.stop)
        .map_err(|e| format!("Port {port} could not be opened for the stream: {e}. Another program, or another client, may be using it."))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|e| e.to_string())?;

    let wants_audio = !options.no_audio && audio_out::available();
    let mut scanner = ProgramScanner::new();
    // What arrived before the program map did: the decoder gets it too.
    let mut held: Vec<Arc<[u8]>> = Vec::new();
    let mut video: Option<Fed> = None;
    let mut matrix = picture::stream_matrix_guess(options.height_hint);
    // A decoder started with the right matrix, not yet showing pictures.
    let mut pending: Option<(Fed, u32, Instant)> = None;
    let mut next_generation = 0u32;
    let mut gave_up = false;
    let mut audio: Option<(Fed, i32)> = None;
    let mut buffer = vec![0u8; 65536];

    while !shared.stop.load(Ordering::Relaxed) {
        let length = match socket.recv(&mut buffer) {
            Ok(length) => length,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                0
            }
            // Windows reports an ICMP "port unreachable" for an earlier send here.
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => 0,
            Err(e) => return Err(format!("The stream could not be read: {e}")),
        };

        if length > 0 {
            let data: Arc<[u8]> = Arc::from(&buffer[..length]);

            if video.is_none() {
                scanner.feed(&data);
                held.push(data.clone());
                // A stream whose program map never comes is still handed over,
                // after about a megabyte: the decoder may know better.
                let waited_enough = held.len() > 800;
                if scanner.tracks().is_some() || waited_enough {
                    let tracks: Vec<AudioTrack> = scanner
                        .tracks()
                        .unwrap_or(&[])
                        .iter()
                        .filter(|t| t.is_audio())
                        .enumerate()
                        .map(|(i, t)| AudioTrack {
                            id: i as i32,
                            name: format!("Track {} - {}", i + 1, t.codec_name()),
                        })
                        .collect();
                    *shared.tracks.lock().unwrap() = tracks;

                    let fed = start_stream_video(backend, options, matrix, 0, shared)?;
                    for earlier in &held {
                        fed.send(earlier);
                    }
                    video = Some(fed);
                }
            } else {
                // The first picture says how tall the stream is. A matrix
                // guessed wrong is put right by a second decoder, which takes
                // over with its first picture; the first one goes on showing
                // the stream until then, because a stream whose key frames
                // or parameter sets are rare (the "Original" preset: x264's
                // 250-frame interval, headers sent once) may give the second
                // one nothing to decode for a long time, or ever. libVLC
                // chose inside its one decoder and never stopped.
                if let Some((_, generation, since)) = &pending {
                    if shared.generation.load(Ordering::Acquire) == *generation {
                        video = pending.take().map(|(fed, _, _)| fed);
                    } else if since.elapsed() > PENDING_DECODER_LIMIT {
                        // Nothing decodable came: the picture stays as it is.
                        pending = None;
                        gave_up = true;
                    }
                } else if !gave_up {
                    let height = shared.picture_height.load(Ordering::Relaxed);
                    if height > 0 && ColourMatrix::of("", height) != matrix {
                        matrix = ColourMatrix::of("", height);
                        next_generation += 1;
                        let fed =
                            start_stream_video(backend, options, matrix, next_generation, shared)?;
                        pending = Some((fed, next_generation, Instant::now()));
                    }
                }
                if let Some(fed) = &video {
                    fed.send(&data);
                }
                if let Some((fed, _, _)) = &pending {
                    fed.send(&data);
                }
            }

            if let Some((fed, _)) = &audio {
                fed.send(&data);
            }
        }

        // The audio decoder follows the track chosen; none when there is no
        // such track, or sound is off for the stream.
        if video.is_some() && wants_audio {
            let wanted = shared.track.load(Ordering::Relaxed);
            let exists = wanted >= 0 && (wanted as usize) < shared.tracks.lock().unwrap().len();
            let running = audio.as_ref().map(|(_, track)| *track);
            if exists && running != Some(wanted) {
                audio = start_stream_audio(backend, options, wanted, shared);
            } else if !exists && running.is_some() {
                audio = None;
            }
        }
    }
    Ok(())
}

fn stream_video_command(
    backend: &FfmpegBackend,
    options: &StreamOptions,
    matrix: ColourMatrix,
) -> Command {
    let mut c = command(&backend.ffmpeg);
    c.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        log_level(&options.log_level),
    ]);
    // As little waiting as a decoder can do: this is a monitor, and a second
    // behind the output is a second too late to be one.
    // No `-fflags nobuffer`: it throws away the packets read while the
    // stream is being probed, which is the first key frame. With the
    // built-in parameters the next one is a second later; with x264's
    // default interval ("Original" preset) ten, and with parameter sets sent
    // once, never. libVLC kept them. The probe is 32 KB, so keeping it costs
    // no noticeable delay.
    c.args([
        "-flags",
        "low_delay",
        "-probesize",
        "32768",
        "-analyzeduration",
        "0",
    ]);
    if let Some(cache_ms) = qtcompat::to_int(&options.network_cache_ms).filter(|ms| *ms >= 0) {
        // The nearest thing to VLC's --network-caching: how long the demuxer
        // may hold packets to put them in order.
        c.args(["-max_delay", &(cache_ms as i64 * 1000).to_string()]);
    }
    c.args(["-f", "mpegts", "-i", "pipe:0", "-map", "0:v:0"]);
    c.args([
        "-vf",
        &picture::stream_filter(matrix),
        "-fps_mode",
        "passthrough",
    ]);
    c.args([
        "-f",
        "image2pipe",
        "-c:v",
        "pam",
        "-pix_fmt",
        "rgba",
        "pipe:1",
    ]);
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    c
}

/// How long a decoder started to correct the colour matrix may take to show
/// its first picture before it is given up and the stream stays as it is.
const PENDING_DECODER_LIMIT: Duration = Duration::from_secs(30);

fn start_stream_video(
    backend: &FfmpegBackend,
    options: &StreamOptions,
    matrix: ColourMatrix,
    generation: u32,
    shared: &Arc<StreamShared>,
) -> Result<Fed, String> {
    let (fed, stdout) =
        Fed::start(stream_video_command(backend, options, matrix)).map_err(|e| {
            format!(
                "ffmpeg could not be started ({}): {e}",
                backend.ffmpeg.display()
            )
        })?;
    let for_reader = shared.clone();
    std::thread::Builder::new()
        .name("LiveStreamVideo".to_string())
        .spawn(move || read_stream_pictures(stdout, &for_reader, generation))
        .map_err(|e| e.to_string())?;
    Ok(fed)
}

fn read_stream_pictures(stdout: std::process::ChildStdout, shared: &StreamShared, generation: u32) {
    let mut reader = BufReader::with_capacity(1 << 20, stdout);
    while !shared.pictures.cancelled.load(Ordering::Relaxed) {
        match pam::read_frame(&mut reader) {
            Ok(Some(frame)) => {
                // A newer decoder takes over with its first picture; an
                // older one's pictures are no longer shown.
                let current = shared.generation.fetch_max(generation, Ordering::AcqRel);
                if generation < current {
                    continue;
                }
                shared.picture_height.store(frame.height, Ordering::Relaxed);
                shared.pictures.publish(frame);
                *shared.last_picture.lock().unwrap() = Some(Instant::now());
            }
            _ => break,
        }
    }
    if shared.generation.load(Ordering::Acquire) == generation {
        shared.pictures.ended.store(true, Ordering::Relaxed);
    }
}

fn start_stream_audio(
    backend: &FfmpegBackend,
    options: &StreamOptions,
    track: i32,
    shared: &Arc<StreamShared>,
) -> Option<(Fed, i32)> {
    let mut sink = audio_out::open_default()?;
    let mut c = command(&backend.ffmpeg);
    c.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        log_level(&options.log_level),
    ]);
    c.args([
        "-fflags",
        "nobuffer",
        "-probesize",
        "32768",
        "-analyzeduration",
        "0",
    ]);
    c.args([
        "-f",
        "mpegts",
        "-i",
        "pipe:0",
        "-vn",
        "-map",
        &format!("0:a:{track}"),
    ]);
    pcm_output(&mut c);
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());

    let (fed, mut stdout) = Fed::start(c).ok()?;
    let for_reader = shared.clone();
    std::thread::Builder::new()
        .name("LiveStreamAudio".to_string())
        .spawn(move || {
            let mut bytes = [0u8; 4096];
            let mut carry: Vec<u8> = Vec::new();
            while !for_reader.stop.load(Ordering::Relaxed) {
                let read = match stdout.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => read,
                };
                carry.extend_from_slice(&bytes[..read]);
                let whole = carry.len() / 2 * 2;
                let samples: Vec<i16> = carry[..whole]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes([b[0], b[1]]))
                    .collect();
                carry.drain(..whole);
                sink.set_muted(for_reader.muted.load(Ordering::Relaxed));
                // Live: what does not fit is dropped, never waited for.
                sink.write(&samples);
            }
        })
        .ok()?;
    Some((fed, track))
}

fn pcm_output(c: &mut Command) {
    c.args(["-f", "s16le", "-acodec", "pcm_s16le"]);
    c.args([
        "-ac",
        &audio_out::CHANNELS.to_string(),
        "-ar",
        &audio_out::SAMPLE_RATE.to_string(),
        "pipe:1",
    ]);
}

// ---- A previewed file ------------------------------------------------------------

/// Where playback is: a position that moves with the wall clock while playing.
struct Clock {
    base_ms: i64,
    running_since: Option<Instant>,
}

impl Clock {
    fn position(&self) -> i64 {
        self.base_ms
            + self
                .running_since
                .map_or(0, |since| since.elapsed().as_millis() as i64)
    }
}

struct Decode {
    _video: Option<Process>,
    _audio: Option<Process>,
    pictures: Arc<Pictures>,
    seen: u64,
}

impl Drop for Decode {
    fn drop(&mut self) {
        self.pictures.cancelled.store(true, Ordering::Relaxed);
    }
}

/// A file played through `ffmpeg`.
pub struct FfmpegFilePlayer {
    backend: FfmpegBackend,
    path: PathBuf,
    probing: Option<mpsc::Receiver<Result<Probe, String>>>,
    probe: Option<Probe>,
    state: PlaybackState,
    clock: Arc<Mutex<Clock>>,
    decode: Option<Decode>,
    events: Vec<PlayerEvent>,
    reported_position: i64,
    failed: bool,
}

impl FfmpegFilePlayer {
    fn open(backend: FfmpegBackend, path: &Path) -> Self {
        let (answer, probing) = mpsc::channel();
        let for_thread = backend.clone();
        let file = path.to_path_buf();
        // ffprobe takes a moment on a large file; the panel is not kept waiting.
        let spawned = std::thread::Builder::new()
            .name("PreviewProbe".to_string())
            .spawn(move || {
                let _ = answer.send(for_thread.probe(&file));
            });

        let mut player = Self {
            backend,
            path: path.to_path_buf(),
            probing: Some(probing),
            probe: None,
            state: PlaybackState::Stopped,
            clock: Arc::new(Mutex::new(Clock {
                base_ms: 0,
                running_since: None,
            })),
            decode: None,
            events: vec![PlayerEvent::Status(MediaStatus::LoadingMedia)],
            reported_position: 0,
            failed: false,
        };
        if spawned.is_err() {
            player.fail("The file could not be examined.".to_string());
        }
        player
    }

    fn fail(&mut self, text: String) {
        self.failed = true;
        self.probing = None;
        self.decode = None;
        self.state = PlaybackState::Stopped;
        self.events.push(PlayerEvent::Error(text));
        self.events
            .push(PlayerEvent::Status(MediaStatus::InvalidMedia));
    }

    fn set_clock(&self, base_ms: i64, running: bool) {
        let mut clock = self.clock.lock().unwrap();
        clock.base_ms = base_ms;
        clock.running_since = running.then(Instant::now);
    }

    /// Start decoding from a position. The first picture is shown at once;
    /// the rest follow the clock.
    fn start_decode(&mut self, from_ms: i64) {
        self.decode = None;
        let Some(probe) = self.probe.clone() else {
            return;
        };
        if self.failed {
            return;
        }

        let seconds = format!("{:.3}", from_ms.max(0) as f64 / 1000.0);
        let pictures = Arc::new(Pictures::default());
        let mut video = None;

        let rate = probe.pacing_rate();
        if probe.has_video {
            let c = self.backend.clip_video_command(&self.path, &probe, from_ms);
            match Process::spawn(c) {
                Ok(mut process) => {
                    let stdout = process.child.take_stdout().expect("stdout was piped");
                    let (for_reader, clock) = (pictures.clone(), self.clock.clone());
                    let _ = std::thread::Builder::new()
                        .name("PreviewVideo".to_string())
                        .spawn(move || {
                            read_file_pictures(stdout, &for_reader, &clock, from_ms, rate)
                        });
                    video = Some(process);
                }
                Err(e) => {
                    self.fail(format!(
                        "ffmpeg could not be started ({}): {e}",
                        self.backend.ffmpeg.display()
                    ));
                    return;
                }
            }
        } else {
            pictures.ended.store(true, Ordering::Relaxed);
        }

        let audio = if probe.audio.is_some() {
            self.start_audio(&seconds, &pictures)
        } else {
            None
        };
        self.decode = Some(Decode {
            _video: video,
            _audio: audio,
            pictures,
            seen: 0,
        });
    }

    fn start_audio(&self, seconds: &str, pictures: &Arc<Pictures>) -> Option<Process> {
        if !audio_out::available() {
            return None;
        }
        let mut c = command(&self.backend.ffmpeg);
        c.args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-ss",
            seconds,
        ])
        .arg("-i")
        .arg(&self.path);
        c.args(["-vn", "-sn", "-map", "0:a:0"]);
        pcm_output(&mut c);
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut process = Process::spawn(c).ok()?;
        let stdout = process.child.take_stdout().expect("stdout was piped");
        let (cancel, clock) = (pictures.clone(), self.clock.clone());
        std::thread::Builder::new()
            .name("PreviewAudio".to_string())
            .spawn(move || {
                // Opening the sound device can take a few hundred
                // milliseconds; it is done here, not on the window's thread.
                // With no device the decoder's output is let go and it ends.
                if let Some(sink) = audio_out::open_default() {
                    play_file_audio(stdout, sink, &cancel, &clock);
                }
            })
            .ok()?;
        Some(process)
    }

    fn loaded(&mut self, probe: Probe) {
        if !probe.has_video && probe.audio.is_none() {
            self.fail("The file holds no picture and no sound that can be played.".to_string());
            return;
        }
        self.events.push(PlayerEvent::Duration(probe.duration_ms));
        self.probe = Some(probe);
        self.events
            .push(PlayerEvent::Status(MediaStatus::LoadedMedia));

        // play() or pause() asked for while the file was still loading.
        match self.state {
            PlaybackState::Playing => {
                self.set_clock(0, true);
                self.start_decode(0);
            }
            PlaybackState::Paused => {
                self.set_clock(0, false);
                self.start_decode(0);
            }
            PlaybackState::Stopped => {}
        }
    }
}

impl FilePlayer for FfmpegFilePlayer {
    fn play(&mut self) {
        if self.failed || self.state == PlaybackState::Playing {
            return;
        }
        let was = self.state;
        self.state = PlaybackState::Playing;
        if self.probe.is_none() {
            return;
        }
        let at_end = self.duration() > 0 && self.position() >= self.duration();
        let from = if was == PlaybackState::Stopped || at_end {
            0
        } else {
            self.position()
        };
        self.set_clock(from, true);
        if self.decode.is_none() || was == PlaybackState::Stopped || at_end {
            self.start_decode(from);
        }
    }

    fn pause(&mut self) {
        if self.failed || self.state == PlaybackState::Paused {
            return;
        }
        let was = self.state;
        self.state = PlaybackState::Paused;
        if self.probe.is_none() {
            return;
        }
        let position = if was == PlaybackState::Stopped {
            0
        } else {
            self.position()
        };
        self.set_clock(position, false);
        if self.decode.is_none() {
            self.start_decode(position);
        }
    }

    fn stop(&mut self) {
        self.state = PlaybackState::Stopped;
        self.decode = None;
        self.set_clock(0, false);
    }

    fn set_position(&mut self, position_ms: i64) {
        if self.probe.is_none() || self.failed {
            return;
        }
        let position = position_ms.clamp(0, self.duration().max(0));
        self.set_clock(position, self.state == PlaybackState::Playing);
        if self.state != PlaybackState::Stopped {
            self.start_decode(position);
        }
    }

    fn position(&self) -> i64 {
        let position = self.clock.lock().unwrap().position();
        let duration = self.duration();
        if duration > 0 {
            position.clamp(0, duration)
        } else {
            position.max(0)
        }
    }

    fn duration(&self) -> i64 {
        self.probe.as_ref().map_or(0, |p| p.duration_ms)
    }

    fn state(&self) -> PlaybackState {
        self.state
    }

    fn has_audio(&self) -> bool {
        self.probe.as_ref().is_some_and(|p| p.audio.is_some())
    }

    fn poll(&mut self) -> Vec<PlayerEvent> {
        if let Some(probing) = &self.probing {
            match probing.try_recv() {
                Ok(Ok(probe)) => {
                    self.probing = None;
                    self.loaded(probe);
                }
                Ok(Err(problem)) => self.fail(problem),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.fail("The file could not be examined.".to_string())
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        let mut ended = false;
        if let Some(decode) = &mut self.decode {
            let serial = decode.pictures.serial.load(Ordering::Acquire);
            if serial != decode.seen {
                decode.seen = serial;
                if let Some(frame) = decode.pictures.latest.lock().unwrap().clone() {
                    self.events.push(PlayerEvent::Frame(frame));
                }
            }
            ended = decode.pictures.ended.load(Ordering::Relaxed);
        }

        // The end: the last picture has been shown, or a file with only sound
        // has run its length.
        if self.state == PlaybackState::Playing && self.probe.is_some() {
            let duration = self.duration();
            let past_end = duration > 0 && self.clock.lock().unwrap().position() >= duration;
            let has_video = self.probe.as_ref().is_some_and(|p| p.has_video);
            if (has_video && ended) || (!has_video && past_end) || (duration == 0 && ended) {
                let end = if duration > 0 {
                    duration
                } else {
                    self.position()
                };
                self.state = PlaybackState::Stopped;
                self.set_clock(end, false);
                self.decode = None;
                self.events
                    .push(PlayerEvent::Status(MediaStatus::EndOfMedia));
            }
        }

        let position = self.position();
        if position != self.reported_position {
            self.reported_position = position;
            self.events.push(PlayerEvent::Position(position));
        }

        std::mem::take(&mut self.events)
    }
}

fn read_file_pictures(
    stdout: std::process::ChildStdout,
    pictures: &Pictures,
    clock: &Mutex<Clock>,
    from_ms: i64,
    rate: f64,
) {
    let mut reader = BufReader::with_capacity(1 << 20, stdout);
    let mut index = 0u64;
    while let Ok(Some(frame)) = pam::read_frame(&mut reader) {
        let due = from_ms + (index as f64 * 1000.0 / rate) as i64;
        // The first picture is shown whether playing or not: it is what a
        // paused clip, or a seek, shows. The rest wait their turn; not reading
        // is what holds the decoder back.
        while index > 0 && clock.lock().unwrap().position() < due {
            if pictures.cancelled.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if pictures.cancelled.load(Ordering::Relaxed) {
            return;
        }
        pictures.publish(frame);
        index += 1;
    }
    pictures.ended.store(true, Ordering::Relaxed);
}

fn play_file_audio(
    mut stdout: std::process::ChildStdout,
    mut sink: Box<dyn AudioSink>,
    cancel: &Pictures,
    clock: &Mutex<Clock>,
) {
    let mut bytes = [0u8; 8192];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let read = match stdout.read(&mut bytes) {
            Ok(0) | Err(_) => return,
            Ok(read) => read,
        };
        carry.extend_from_slice(&bytes[..read]);
        let whole = carry.len() / 2 * 2;
        let samples: Vec<i16> = carry[..whole]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        carry.drain(..whole);

        let mut written = 0;
        while written < samples.len() {
            if cancel.cancelled.load(Ordering::Relaxed) {
                return;
            }
            // Paused: nothing more is queued, so the device runs dry and is silent.
            if clock.lock().unwrap().running_since.is_some() {
                written += sink.write(&samples[written..]);
            }
            if written < samples.len() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

// ---- A file's audio, for the meters ---------------------------------------------

/// A file's audio decoded through `ffmpeg`, for the meters.
pub struct FfmpegAudioDecode {
    events: mpsc::Receiver<AudioDecodeEvent>,
    cancel: Arc<AtomicBool>,
}

impl FfmpegAudioDecode {
    fn start(backend: FfmpegBackend, path: &Path) -> Self {
        let (send, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (for_thread, file) = (cancel.clone(), path.to_path_buf());
        let on_failure = send.clone();
        let spawned = std::thread::Builder::new()
            .name("PreviewLevels".to_string())
            .spawn(move || decode_levels(&backend, &file, &for_thread, &send));
        if spawned.is_err() {
            let _ = on_failure.send(AudioDecodeEvent::Error(
                "The decode could not be started.".to_string(),
            ));
        }
        Self { events, cancel }
    }
}

impl AudioDecode for FfmpegAudioDecode {
    fn poll(&mut self) -> Vec<AudioDecodeEvent> {
        if self.cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        self.events.try_iter().collect()
    }

    fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for FfmpegAudioDecode {
    fn drop(&mut self) {
        self.stop();
    }
}

fn decode_levels(
    backend: &FfmpegBackend,
    path: &Path,
    cancel: &AtomicBool,
    send: &mpsc::Sender<AudioDecodeEvent>,
) {
    let stream = match backend.probe(path) {
        Ok(Probe {
            audio: Some(stream),
            ..
        }) => stream,
        // No audio track: finished with nothing decoded, which the analyser
        // reports as "no audio". No decoder is ever started on such a file.
        Ok(_) => {
            let _ = send.send(AudioDecodeEvent::Finished);
            return;
        }
        Err(problem) => {
            let _ = send.send(AudioDecodeEvent::Error(problem));
            return;
        }
    };

    let mut c = command(&backend.ffmpeg);
    c.args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .arg("-i")
        .arg(path);
    c.args([
        "-vn",
        "-sn",
        "-map",
        "0:a:0",
        "-f",
        "f32le",
        "-acodec",
        "pcm_f32le",
        "pipe:1",
    ]);
    c.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut process = match Process::spawn(c) {
        Ok(process) => process,
        Err(e) => {
            let _ = send.send(AudioDecodeEvent::Error(format!(
                "ffmpeg could not be started: {e}"
            )));
            return;
        }
    };
    let mut stdout = process.child.take_stdout().expect("stdout was piped");

    let frame_bytes = stream.channels as usize * 4;
    // A tenth of a second a buffer.
    let mut bytes = vec![0u8; (stream.sample_rate as usize / 10).max(1) * frame_bytes];
    let mut frames_done: u64 = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let filled = read_full(&mut stdout, &mut bytes);
        let whole = filled / frame_bytes * frame_bytes;
        if whole > 0 {
            let samples = bytes[..whole]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            let start_ms =
                stream.start_ms + (frames_done as f64 * 1000.0 / stream.sample_rate as f64) as i64;
            frames_done += (whole / frame_bytes) as u64;
            if send
                .send(AudioDecodeEvent::Buffer {
                    start_ms,
                    sample_rate: stream.sample_rate,
                    channels: stream.channels,
                    samples,
                })
                .is_err()
            {
                return;
            }
        }
        if filled < bytes.len() {
            break;
        }
    }
    let _ = send.send(AudioDecodeEvent::Finished);
}

fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> usize {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) | Err(_) => break,
            Ok(read) => filled += read,
        }
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_copies_the_debs_lib_folder_first_on_linux_then_beside_the_exe() {
        let dir = std::env::temp_dir().join(format!("caspar-ffmpeg-locate-{}", std::process::id()));
        let bin = dir.join("usr").join("bin");
        let lib = dir.join("usr").join("lib").join("casparcg-client");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&lib).unwrap();
        let first = |exe_dir: &Path| {
            bundled_candidates(exe_dir, "ffprobe")
                .into_iter()
                .find(|p| p.is_file())
        };

        // Only beside the exe (the zip, the bundle, the AppImage).
        std::fs::write(bin.join("ffprobe"), b"").unwrap();
        assert_eq!(first(&bin), Some(bin.join("ffprobe")));

        // The deb's own copy as well: on Linux it wins over /usr/bin, which is
        // the distribution's ffmpeg package's. Elsewhere it is never looked at.
        std::fs::write(lib.join("ffprobe"), b"").unwrap();
        let found = first(&bin).unwrap();
        if cfg!(target_os = "linux") {
            assert!(
                found.ends_with("lib/casparcg-client/ffprobe"),
                "{}",
                found.display()
            );
        } else {
            assert_eq!(found, bin.join("ffprobe"));
            assert_eq!(bundled_candidates(&bin, "ffprobe").len(), 1);
        }

        // The deb with no distribution ffmpeg beside it.
        std::fs::remove_file(bin.join("ffprobe")).unwrap();
        let found = first(&bin);
        if cfg!(target_os = "linux") {
            assert!(found.is_some());
        } else {
            assert_eq!(found, None);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ffprobes_answer_is_read() {
        let json = r#"{"streams":[
            {"codec_type":"video","width":1920,"height":1080,"avg_frame_rate":"0/0","r_frame_rate":"50/1","disposition":{"attached_pic":0}},
            {"codec_type":"audio","sample_rate":"48000","channels":2,"start_time":"1.434000"},
            {"codec_type":"audio","sample_rate":"44100","channels":6}],
            "format":{"duration":"12.480000","start_time":"1.400000"}}"#;
        let probe = Probe::from_json(json).unwrap();
        assert!(probe.has_video && probe.width == 1920 && probe.height == 1080);
        assert_eq!(
            probe.frame_rate, 50.0,
            "the average rate when it is known, otherwise the nominal one"
        );
        assert_eq!(probe.duration_ms, 12480);
        let audio = probe.audio.expect("the first audio stream");
        assert_eq!(
            (audio.sample_rate, audio.channels, audio.start_ms),
            (48000, 2, 34)
        );
    }

    #[test]
    fn a_file_with_no_audio_says_so() {
        let probe = Probe::from_json(r#"{"streams":[{"codec_type":"video","width":64,"height":64,"avg_frame_rate":"25/1"}],"format":{"duration":"2.0"}}"#).unwrap();
        assert!(
            probe.audio.is_none(),
            "the one thing a decoder must not be asked about a file that has none"
        );

        let cover = Probe::from_json(r#"{"streams":[{"codec_type":"video","width":64,"height":64,"disposition":{"attached_pic":1}},{"codec_type":"audio","sample_rate":"44100","channels":2}],"format":{"duration":"2.0"}}"#).unwrap();
        assert!(
            !cover.has_video && cover.audio.is_some(),
            "a cover picture is not a video"
        );
    }

    fn args(c: &Command) -> Vec<String> {
        c.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).map(String::as_str)
    }

    fn stream(log_level: &str, cache: &str) -> Vec<String> {
        let backend = FfmpegBackend {
            ffmpeg: "ffmpeg".into(),
            ffprobe: "ffprobe".into(),
        };
        args(&stream_video_command(
            &backend,
            &StreamOptions {
                port: 5004,
                log_level: log_level.into(),
                network_cache_ms: cache.into(),
                no_audio: false,
                muted: false,
                height_hint: 0,
            },
            ColourMatrix::Bt709,
        ))
    }

    // difference: preview/ffmpeg-child-process
    // difference: preview/networkcache
    #[test]
    fn network_cache_becomes_ffmpegs_max_delay() {
        let with = stream("0", "300");
        assert_eq!(
            after(&with, "-max_delay"),
            Some("300000"),
            "milliseconds to microseconds"
        );
        assert_eq!(
            after(&with, "-i"),
            Some("pipe:0"),
            "the stream is fed to an ffmpeg child"
        );
        assert_eq!(after(&stream("0", ""), "-max_delay"), None);
        assert_eq!(after(&stream("0", "-1"), "-max_delay"), None);
    }

    // difference: preview/loglevel
    #[test]
    fn the_log_level_setting_reaches_ffmpeg() {
        assert_eq!(after(&stream("2", ""), "-loglevel"), Some("info"));
        assert_eq!(after(&stream("1", ""), "-loglevel"), Some("error"));
        assert_eq!(after(&stream("0", ""), "-loglevel"), Some("fatal"));
    }

    // difference: preview/loglevel
    #[test]
    fn vlcs_verbosity_becomes_a_log_level() {
        assert_eq!(
            (
                log_level("0"),
                log_level("1"),
                log_level("2"),
                log_level("")
            ),
            ("fatal", "error", "info", "fatal")
        );
    }

    #[test]
    fn a_new_stream_waits_for_the_port_the_old_one_is_letting_go() {
        let held = UdpSocket::bind(("0.0.0.0", 0)).unwrap();
        let port = held.local_addr().unwrap().port();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(held);
        });
        let stop = AtomicBool::new(false);
        let socket = bind_stream_port(port, &stop).expect("bound once the old reader let go");
        assert_eq!(socket.local_addr().unwrap().port(), port);
        release.join().unwrap();
    }
}
