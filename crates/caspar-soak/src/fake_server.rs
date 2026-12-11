//! A CasparCG server that plays nothing: it answers AMCP the way a 2.4 server
//! does and reports its layers over OSC at 50 Hz, so the client sees clips
//! start, run and end.
//!
//! It runs in a child process (`caspar-soak fake-server`) so that its memory,
//! threads and sockets are not counted against the client's.
//!
//! What it models, and no more:
//!
//! * `PLAY c-l "NAME"` puts a clip in the foreground; `LOADBG c-l "NAME" AUTO`
//!   in the background, to take over when the foreground clip ends;
//!   `PLAY c-l` brings the background forward; `STOP` and `CLEAR` empty a
//!   layer or a channel. A clip that ends with nothing behind it holds its
//!   last frame, as the server does.
//! * `VERSION`, `INFO`, `CLS`, `TLS`, `DATA LIST`, `THUMBNAIL LIST` and
//!   `THUMBNAIL RETRIEVE` answer with fixed lists. On every `CLS` one filler
//!   clip is swapped for a new one, and on every `THUMBNAIL LIST` two
//!   thumbnails get a new timestamp, so the Library always has something to
//!   change and fetch, while the lists stay the same size.
//! * `PING <tag>` answers `202 PING <tag> OK` at once: the latency probe.
//! * Everything else is `202 <COMMAND> OK`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_osc::outbound::OutboundPacketStream;

/// Frames per second of every channel.
pub const FPS: f32 = 25.0;

/// OSC ticks per second.
pub const OSC_HZ: u64 = 50;

/// The clips the soak rundown plays, with their length in frames.
pub const CLIPS: &[(&str, u32)] = &[
    ("SOAK/OPENER", 75),
    ("SOAK/PACKAGE", 100),
    ("SOAK/CLOSER", 50),
    ("SOAK/BUMPER", 60),
    ("SOAK/LOOP", 90),
    ("SOAK/STING", 40),
];

/// The stills the soak rundown plays.
pub const STILLS: &[&str] = &["SOAK/SLATE", "SOAK/LOWER", "SOAK/BUG", "SOAK/GPI"];

/// Filler media in the Library besides the soak clips.
const FILLER_MEDIA: usize = 400;
const TEMPLATES: usize = 60;
const DATA: usize = 40;
const THUMBNAILS: usize = 40;
const CHANNELS: i32 = 2;

#[derive(Debug, Clone)]
struct Clip {
    name: String,
    /// 0 for a still: it never ends and reports no time.
    frames: u32,
    started: Instant,
}

impl Clip {
    fn new(name: &str) -> Self {
        Clip {
            name: name.to_string(),
            frames: length_of(name),
            started: Instant::now(),
        }
    }

    fn elapsed_seconds(&self, now: Instant) -> f32 {
        let total = self.frames as f32 / FPS;
        now.duration_since(self.started).as_secs_f32().min(total)
    }

    fn has_ended(&self, now: Instant) -> bool {
        self.frames > 0
            && now.duration_since(self.started).as_secs_f32() >= self.frames as f32 / FPS
    }
}

fn length_of(name: &str) -> u32 {
    CLIPS
        .iter()
        .find(|(clip, _)| clip.eq_ignore_ascii_case(name))
        .map_or(0, |&(_, frames)| frames)
}

#[derive(Debug, Default)]
struct Layer {
    foreground: Option<Clip>,
    background: Option<(String, bool)>,
}

#[derive(Debug, Default)]
struct State {
    layers: BTreeMap<(i32, i32), Layer>,
    /// Bumped by every `CLS`: which filler clips are listed.
    media_generation: usize,
    /// Bumped by every `THUMBNAIL LIST`: which thumbnails look new.
    thumbnail_generation: usize,
    /// Every command received, for the summary line on exit.
    commands: u64,
    /// Commands received by verb, for `--stats`.
    verbs: BTreeMap<String, u64>,
}

impl State {
    /// Bring background clips forward where the foreground has ended.
    fn advance(&mut self, now: Instant) {
        for layer in self.layers.values_mut() {
            let ended = layer
                .foreground
                .as_ref()
                .is_some_and(|clip| clip.has_ended(now));
            if ended {
                if let Some((name, true)) = layer.background.clone() {
                    layer.foreground = Some(Clip::new(&name));
                    layer.background = None;
                }
            }
        }
    }
}

/// `"1-10"` or `"1"` as channel and layer (layer 0 for a whole channel, as
/// the server defaults it).
fn channel_layer(token: &str) -> Option<(i32, i32)> {
    match token.split_once('-') {
        Some((channel, layer)) => Some((channel.parse().ok()?, layer.parse().ok()?)),
        None => Some((token.parse().ok()?, -1)),
    }
}

/// The quoted (or bare) clip name after the channel-layer token.
fn clip_name(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    if let Some(stripped) = rest.strip_prefix('"') {
        stripped.split('"').next().map(str::to_string)
    } else {
        rest.split(' ').next().map(str::to_string)
    }
}

fn split_command(line: &str) -> (String, &str) {
    let mut parts = line.splitn(2, ' ');
    let verb = parts.next().unwrap_or("").to_ascii_uppercase();
    (verb, parts.next().unwrap_or(""))
}

/// The reply to one command line.
fn reply(state: &Mutex<State>, line: &str) -> String {
    let (verb, rest) = split_command(line);
    let mut state = state.lock().unwrap();
    state.commands += 1;
    *state.verbs.entry(verb.clone()).or_default() += 1;
    let now = Instant::now();
    state.advance(now);
    match verb.as_str() {
        "PING" => format!("202 PING {} OK\r\n", rest.trim()),
        "VERSION" => "201 VERSION OK\r\n2.4.0 soak\r\n".to_string(),
        "INFO" if rest.trim().is_empty() => {
            let mut out = String::from("200 INFO OK\r\n");
            for channel in 1..=CHANNELS {
                out.push_str(&format!("{channel} 1080i5000 PLAYING\r\n"));
            }
            out.push_str("\r\n");
            out
        }
        "CLS" => {
            state.media_generation += 1;
            media_list(state.media_generation)
        }
        "TLS" => {
            let mut out = String::from("200 TLS OK\r\n");
            for n in 0..TEMPLATES {
                out.push_str(&format!(
                    "\"SOAK/TEMPLATES/LOWER_{n:03}\"  12345 20260101120000\r\n"
                ));
            }
            out.push_str("\r\n");
            out
        }
        "DATA" => {
            let mut out = String::from("200 DATA LIST OK\r\n");
            for n in 0..DATA {
                out.push_str(&format!("\"SOAK/DATA/ENTRY_{n:03}\"\r\n"));
            }
            out.push_str("\r\n");
            out
        }
        "THUMBNAIL" => {
            let (what, name) = split_command(rest);
            if what == "RETRIEVE" {
                // A 1x1 PNG is plenty: the client stores what it is sent.
                let _ = name;
                "201 THUMBNAIL RETRIEVE OK\r\niVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==\r\n".to_string()
            } else {
                state.thumbnail_generation += 1;
                thumbnail_list(state.thumbnail_generation)
            }
        }
        "PLAY" | "LOADBG" | "LOAD" | "STOP" | "CLEAR" => {
            let (target, rest) = split_command(rest);
            let Some((channel, layer)) = channel_layer(&target) else {
                return format!("400 {verb} FAILED\r\n{line}\r\n");
            };
            let layer = if layer < 0 { 0 } else { layer };
            let name = clip_name(rest);
            match verb.as_str() {
                "PLAY" => {
                    let entry = state.layers.entry((channel, layer)).or_default();
                    match name {
                        Some(name) => {
                            entry.foreground = Some(Clip::new(&name));
                            entry.background = None;
                        }
                        None => {
                            if let Some((name, _)) = entry.background.take() {
                                entry.foreground = Some(Clip::new(&name));
                            }
                        }
                    }
                }
                "LOADBG" | "LOAD" => {
                    let auto = rest.to_ascii_uppercase().split(' ').any(|t| t == "AUTO");
                    if let Some(name) = name {
                        state.layers.entry((channel, layer)).or_default().background =
                            Some((name, auto));
                    }
                }
                "STOP" => {
                    if let Some(entry) = state.layers.get_mut(&(channel, layer)) {
                        entry.foreground = None;
                    }
                }
                _ => {
                    if target.contains('-') {
                        state.layers.remove(&(channel, layer));
                    } else {
                        state.layers.retain(|&(c, _), _| c != channel);
                    }
                }
            }
            format!("202 {verb} OK\r\n")
        }
        "" => String::new(),
        _ => format!("202 {verb} OK\r\n"),
    }
}

fn media_list(generation: usize) -> String {
    let mut out = String::from("200 CLS OK\r\n");
    for &(name, frames) in CLIPS {
        out.push_str(&format!(
            "\"{name}\"  MOVIE  6445960 20260101120000 {frames} 1/25\r\n"
        ));
    }
    for name in STILLS {
        out.push_str(&format!(
            "\"{name}\"  STILL  204800 20260101120000 0 0/1\r\n"
        ));
    }
    // A window of FILLER_MEDIA names that slides by one per listing.
    for n in generation..generation + FILLER_MEDIA {
        out.push_str(&format!(
            "\"SOAK/FILLER/CLIP_{n:08}\"  MOVIE  1048576 20260101120000 250 1/25\r\n"
        ));
    }
    out.push_str("\r\n");
    out
}

fn thumbnail_list(generation: usize) -> String {
    let mut out = String::from("200 THUMBNAIL LIST OK\r\n");
    for n in 0..THUMBNAILS {
        // Two thumbnails change per listing.
        let stamp = if n % (THUMBNAILS / 2) == generation % (THUMBNAILS / 2) {
            generation
        } else {
            0
        };
        out.push_str(&format!(
            "\"SOAK/FILLER/THUMB_{n:03}\" 20260101T{:06} 1234\r\n",
            stamp % 1_000_000
        ));
    }
    out.push_str("\r\n");
    out
}

fn serve_connection(stream: TcpStream, state: Arc<Mutex<State>>) {
    let _ = stream.set_nodelay(true);
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.split(b'\n') {
        let Ok(line) = line else { break };
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches('\r');
        let answer = reply(&state, line);
        if !answer.is_empty() && writer.write_all(answer.as_bytes()).is_err() {
            break;
        }
    }
}

/// One OSC bundle with everything the server reports in a tick.
fn osc_bundle(state: &Mutex<State>, tick: u64) -> Vec<u8> {
    let now = Instant::now();
    let mut state = state.lock().unwrap();
    state.advance(now);
    let mut stream = OutboundPacketStream::new(16 * 1024);
    let _ = stream.begin_bundle(1);
    let mut message = |path: &str, write: &mut dyn FnMut(&mut OutboundPacketStream)| {
        let _ = stream.begin_message(path.as_bytes());
        write(&mut stream);
        let _ = stream.end_message();
    };
    for channel in 1..=CHANNELS {
        message(&format!("/channel/{channel}/framerate"), &mut |s| {
            let _ = s.int32(25);
            let _ = s.int32(1);
        });
        for audio in 1..=8 {
            let level = -20.0 - ((tick + audio) % 30) as f32;
            message(
                &format!("/channel/{channel}/mixer/audio/{audio}/dBFS"),
                &mut |s| {
                    let _ = s.float(level);
                },
            );
        }
        message(
            &format!("/channel/{channel}/mixer/audio/volume"),
            &mut |s| {
                for audio in 0..8 {
                    let _ = s.int32(((tick + audio) % 1000) as i32);
                }
            },
        );
    }
    for (&(channel, layer), entry) in &state.layers {
        let Some(clip) = &entry.foreground else {
            continue;
        };
        let base = format!("/channel/{channel}/stage/layer/{layer}/foreground");
        message(&format!("{base}/file/name"), &mut |s| {
            let _ = s.string(clip.name.as_bytes());
        });
        message(&format!("{base}/paused"), &mut |s| {
            let _ = s.bool(false);
        });
        if clip.frames > 0 {
            let total = clip.frames as f32 / FPS;
            let elapsed = clip.elapsed_seconds(now);
            message(&format!("{base}/file/time"), &mut |s| {
                let _ = s.float(elapsed);
                let _ = s.float(total);
            });
            message(&format!("{base}/file/clip"), &mut |s| {
                let _ = s.float(0.0);
                let _ = s.float(total);
            });
            message(&format!("{base}/loop"), &mut |s| {
                let _ = s.bool(false);
            });
        }
    }
    let _ = stream.end_bundle();
    stream.data().to_vec()
}

/// What `--stats` writes: `commands <n>`, then `<VERB> <n>` a line each.
fn stats_text(state: &State) -> String {
    let mut out = format!("commands {}\n", state.commands);
    for (verb, n) in &state.verbs {
        out.push_str(&format!("{verb} {n}\n"));
    }
    out
}

/// Run the server until stdin closes (the soak exits or dies). Prints
/// `AMCP <port>` on stdout once listening. With `stats`, rewrites that file
/// every two seconds with the commands served ([`stats_text`]), for the
/// window soak, which cannot see the client's AMCP from inside.
pub fn run(osc_port: u16, stats: Option<std::path::PathBuf>) -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let state = Arc::new(Mutex::new(State::default()));

    {
        let state = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = Arc::clone(&state);
                std::thread::spawn(move || serve_connection(stream, state));
            }
        });
    }

    {
        let state = Arc::clone(&state);
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        std::thread::spawn(move || {
            let period = Duration::from_micros(1_000_000 / OSC_HZ);
            let start = Instant::now();
            for tick in 0u64..=u64::MAX {
                let packet = osc_bundle(&state, tick);
                let _ = socket.send_to(&packet, ("127.0.0.1", osc_port));
                let next = start + period * (tick as u32 + 1);
                if let Some(wait) = next.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
            }
        });
    }

    if let Some(path) = stats {
        let state = Arc::clone(&state);
        std::thread::spawn(move || loop {
            let text = stats_text(&state.lock().unwrap());
            let partial = path.with_extension("part");
            if std::fs::write(&partial, text).is_ok() {
                let _ = std::fs::rename(&partial, &path);
            }
            std::thread::sleep(Duration::from_secs(2));
        });
    }

    println!("AMCP {port}");
    std::io::stdout().flush()?;

    // The parent holds our stdin: when it goes, so do we.
    let mut sink = String::new();
    while std::io::stdin().read_line(&mut sink)? > 0 {
        sink.clear();
    }
    eprintln!(
        "fake-server: {} commands served",
        state.lock().unwrap().commands
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(state: &Mutex<State>, line: &str) -> String {
        reply(state, line)
    }

    #[test]
    fn play_loadbg_auto_and_end_of_clip() {
        let state = Mutex::new(State::default());
        assert_eq!(ask(&state, "PLAY 1-10 \"SOAK/STING\""), "202 PLAY OK\r\n");
        assert_eq!(
            ask(&state, "LOADBG 1-10 \"SOAK/CLOSER\" AUTO"),
            "202 LOADBG OK\r\n"
        );
        {
            let mut s = state.lock().unwrap();
            let layer = s.layers.get_mut(&(1, 10)).unwrap();
            layer.foreground.as_mut().unwrap().started -= Duration::from_secs(2);
            s.advance(Instant::now());
            let layer = &s.layers[&(1, 10)];
            assert_eq!(layer.foreground.as_ref().unwrap().name, "SOAK/CLOSER");
            assert!(layer.background.is_none());
        }
        ask(&state, "STOP 1-10");
        assert!(state.lock().unwrap().layers[&(1, 10)].foreground.is_none());
    }

    #[test]
    fn a_clip_without_auto_behind_it_holds_its_last_frame() {
        let state = Mutex::new(State::default());
        ask(&state, "PLAY 1-10 \"SOAK/STING\"");
        ask(&state, "LOADBG 1-10 \"SOAK/CLOSER\"");
        let mut s = state.lock().unwrap();
        let layer = s.layers.get_mut(&(1, 10)).unwrap();
        layer.foreground.as_mut().unwrap().started -= Duration::from_secs(5);
        s.advance(Instant::now());
        let clip = s.layers[&(1, 10)].foreground.clone().unwrap();
        assert_eq!(clip.name, "SOAK/STING");
        assert_eq!(clip.elapsed_seconds(Instant::now()), 40.0 / FPS);
    }

    #[test]
    fn listings_change_but_keep_their_size() {
        let state = Mutex::new(State::default());
        let first = ask(&state, "CLS");
        let second = ask(&state, "CLS");
        assert_ne!(first, second);
        assert_eq!(first.lines().count(), second.lines().count());
        let first = ask(&state, "THUMBNAIL LIST");
        let second = ask(&state, "THUMBNAIL LIST");
        assert_ne!(first, second);
        assert_eq!(first.lines().count(), second.lines().count());
        assert_eq!(ask(&state, "PING 7"), "202 PING 7 OK\r\n");
        assert!(ask(&state, "VERSION SERVER").starts_with("201 VERSION OK\r\n"));
        assert!(ask(&state, "INFO").ends_with("\r\n\r\n"));
    }

    #[test]
    fn the_osc_bundle_reports_playing_layers() {
        let state = Mutex::new(State::default());
        ask(&state, "PLAY 1-10 \"SOAK/OPENER\"");
        ask(&state, "PLAY 1-30 \"SOAK/GPI\"");
        let packet = osc_bundle(&state, 0);
        let text = String::from_utf8_lossy(&packet);
        assert!(text.starts_with("#bundle"));
        assert!(text.contains("/channel/1/stage/layer/10/foreground/file/time"));
        assert!(text.contains("/channel/1/stage/layer/30/foreground/file/name"));
        assert!(!text.contains("/channel/1/stage/layer/30/foreground/file/time"));
    }
}
