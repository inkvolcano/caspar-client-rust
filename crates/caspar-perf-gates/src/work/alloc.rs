//! `frame_allocs_idle`, `frame_allocs_osc` and `frame_allocs_scroll`: heap
//! allocations the window makes per frame (work item 344).
//!
//! The real window ([`caspar_ui::CasparApp`], as `caspar-client` builds it)
//! runs headless in a child process (`perf-gates alloc-window`), drawn frame
//! by frame as eframe draws it (logic, ui, then tessellation), at 25 frames a
//! second of real time so the AMCP and OSC threads run as they do in a
//! venue. The process installs [`caspar_perf::counting_alloc`], which counts
//! per thread: only the window thread's allocations are counted, from the
//! start of a frame to its tessellated shapes. The renderer's own (glow's
//! buffers) and the background threads' are not.
//!
//! The show: the 2,000-item perf rundown on three fake servers with 10,000
//! clips each (so the Library panel holds 30,000 rows), and the OSC monitor
//! listener switched on. Three phases, each after the one before:
//!
//! * **idle**: nothing happens. A frame of an unchanged window should not
//!   allocate at all; what it does is laying out text again, building
//!   strings that did not change, rebuilding `Vec`s.
//! * **scroll**: the mouse wheel over the rundown, three lines down every
//!   frame (checked to have moved the rows).
//! * **osc**: 36 layers (4 channels x 9 layers) on each server playing a clip of the rundown
//!   each, their time, name and pause state sent at 50 Hz as a 2.4 server
//!   sends them, with each channel's frame rate and audio levels. Rows whose
//!   clip is playing count down every frame.
//!
//! Allocation counts do not depend on the runner's speed, only on what the
//! code does, so the gates compare them with small margins.

use std::io::Write as _;
use std::net::UdpSocket;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::client::DatabaseSource;
use caspar_osc::outbound::OutboundPacketStream;
use caspar_perf::counting_alloc;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{self, Context, Event, Pos2, RawInput, Rect, Vec2, ViewportId};

use super::fake_amcp::FakeAmcp;

/// The window's size, the C++ client's default on a 1080p screen.
const SIZE: Vec2 = Vec2::new(1600.0, 1000.0);
/// The rundown's first group: on screen at the top before the scroll phase.
const ROW_TEXT: &str = "BLOCK 0";
/// Real time between frames: 25 frames a second.
const FRAME: Duration = Duration::from_millis(40);
/// Frames drawn before counting: connections, the Library load, the first
/// layout of every panel.
const WARM_UP_FRAMES: usize = 250;
/// Frames counted per phase.
pub const FRAMES: usize = 100;
/// Clips each fake server lists.
const CLIPS: usize = 10_000;
/// The servers the perf rundown plays on.
const SERVERS: [&str; 3] = ["Server A", "Server B", "Server C"];

/// Each server's loopback address: the client tells servers (and their
/// OSC) apart by address, so each needs its own (Linux answers on all of
/// 127.0.0.0/8).
fn server_address(index: usize) -> String {
    format!("127.0.0.{}", index + 2)
}

/// What one phase measured: allocations and bytes per frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Phase {
    /// Allocations (and reallocations) per frame, mean.
    pub allocs: f64,
    /// Bytes asked for per frame, mean.
    pub bytes: f64,
    /// The most allocations in one frame.
    pub max: u64,
}

/// All three phases.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Outcome {
    /// Nothing happening.
    pub idle: Phase,
    /// The rundown scrolled by the wheel.
    pub scroll: Phase,
    /// 36 clips playing on each of three servers, OSC at 50 Hz.
    pub osc: Phase,
}

impl Outcome {
    /// The line `alloc-window` prints, read back by [`parse`].
    pub fn line(&self) -> String {
        let p = |p: &Phase| format!("{:.2} {:.0} {}", p.allocs, p.bytes, p.max);
        format!(
            "allocs idle {} scroll {} osc {}",
            p(&self.idle),
            p(&self.scroll),
            p(&self.osc)
        )
    }
}

/// Reads [`Outcome::line`].
pub fn parse(line: &str) -> Option<Outcome> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() != 13 || words[0] != "allocs" {
        return None;
    }
    let phase = |at: usize, name: &str| -> Option<Phase> {
        (words[at] == name).then_some(())?;
        Some(Phase {
            allocs: words[at + 1].parse().ok()?,
            bytes: words[at + 2].parse().ok()?,
            max: words[at + 3].parse().ok()?,
        })
    };
    Some(Outcome {
        idle: phase(1, "idle")?,
        scroll: phase(5, "scroll")?,
        osc: phase(9, "osc")?,
    })
}

/// `rounds` runs of `program alloc-window`, each in a process of its own.
pub fn run(program: &Path, rounds: usize) -> Result<Vec<Outcome>, String> {
    (0..rounds.max(1))
        .map(|_| {
            let out = std::process::Command::new(program)
                .arg("alloc-window")
                .stderr(std::process::Stdio::inherit())
                .output()
                .map_err(|e| format!("{}: {e}", program.display()))?;
            let text = String::from_utf8_lossy(&out.stdout);
            let line = text
                .lines()
                .find(|l| l.starts_with("allocs "))
                .unwrap_or("");
            match parse(line) {
                Some(outcome) if out.status.success() => Ok(outcome),
                _ => Err(format!(
                    "alloc-window failed ({}): {}",
                    out.status,
                    text.trim()
                )),
            }
        })
        .collect()
}

/// The child: builds the show, draws the phases, prints [`Outcome::line`].
/// Needs `perf-gates`' counting allocator (`main.rs`).
pub fn window_child(sample: u64) -> Result<Outcome, String> {
    let home = tempfile::Builder::new()
        .prefix("perf-alloc-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    std::env::set_var("HOME", home.path());
    std::env::set_var("USERPROFILE", home.path());
    // Windows takes the home folder from the profile, not %USERPROFILE%.
    std::env::set_var("CASPAR_TEST_HOME", home.path());
    for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        std::env::remove_var(var);
    }
    let rundown = super::rundown::write_fixture(home.path()).map_err(|e| e.to_string())?;
    let osc_port = UdpSocket::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    let database = home.path().join("Database.s3db");
    {
        let db = caspar_db::Database::open(&database).map_err(|e| e.to_string())?;
        db.initialize().map_err(|e| e.to_string())?;
        let set = |name: &str, value: &str| {
            db.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
        };
        // What's New would open by itself ten seconds in.
        set("HideWhatsNew", "true");
        set("EnableOscInputMonitor", "true");
        set("OscMonitorPort", &osc_port.to_string());
        for (index, name) in SERVERS.into_iter().enumerate() {
            let address = server_address(index);
            let server = FakeAmcp::listing_on(&address, caspar_perf::cls_reply(CLIPS))
                .map_err(|e| e.to_string())?;
            db.insert_device(&caspar_db::DeviceModel::new(
                0,
                name,
                &address,
                i32::from(server.port),
                "",
                "",
                "",
                "",
                "No",
                4,
                "1080i5000",
                0,
                0,
            ))
            .map_err(|e| e.to_string())?;
        }
    }
    let ctx = Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let app = CasparApp::new(
        &cc,
        Options {
            database: Some(DatabaseSource::File(database)),
            rundown: Some(rundown.to_string_lossy().replace('\\', "/")),
            ..Default::default()
        },
    );
    let mut window = Headless {
        ctx,
        app,
        frame: eframe::Frame::_new_kittest(),
        started: Instant::now(),
        frames: 0,
        sample: 0,
    };

    let playing = playing_layers(&std::fs::read_to_string(&rundown).map_err(|e| e.to_string())?);
    for _ in 0..WARM_UP_FRAMES {
        window.frame(Vec::new(), false);
    }
    let over_rundown = window
        .find_text(ROW_TEXT)
        .ok_or("no rundown row is on screen")?;

    window.sample = sample;
    let idle = window.phase("idle", |_| Vec::new());
    let scroll = window.phase("scroll", |_| {
        vec![
            Event::PointerMoved(over_rundown),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, -3.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ]
    });
    let after = window.find_text(ROW_TEXT);
    if after == Some(over_rundown) {
        return Err("the wheel did not scroll the rundown".into());
    }
    let sending = Arc::new(AtomicBool::new(true));
    let sender = {
        let sending = Arc::clone(&sending);
        std::thread::spawn(move || send_osc(osc_port, &playing, &sending))
    };
    // A second of OSC first, so every playing row has had its first update.
    for _ in 0..25 {
        window.frame(Vec::new(), false);
    }
    let osc = window.phase("osc", |_| Vec::new());
    sending.store(false, Ordering::Relaxed);
    let _ = sender.join();
    window.app.shut_down();
    Ok(Outcome { idle, scroll, osc })
}

/// The window, drawn by hand.
struct Headless {
    ctx: Context,
    app: CasparApp,
    frame: eframe::Frame,
    started: Instant,
    frames: u64,
    /// Keep the stack of every this-many allocations (0: none) and report
    /// where they came from after each phase.
    sample: u64,
}

impl Headless {
    /// One frame: the input, the app's logic and ui, the shapes tessellated.
    /// Returns the shapes when `keep` (empty otherwise). Waits for the
    /// frame's turn first.
    fn frame(&mut self, events: Vec<Event>, keep: bool) -> Vec<egui::epaint::ClippedShape> {
        let due = self.started + FRAME * (self.frames as u32);
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        self.frames += 1;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            focused: true,
            time: Some(self.started.elapsed().as_secs_f64()),
            ..Default::default()
        };
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(1.0);
        info.monitor_size = Some(Vec2::new(1920.0, 1080.0));
        info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        info.focused = Some(true);
        let app = &mut self.app;
        let frame = &mut self.frame;
        let output = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
        // Only a caller that looks at the shapes (not counted) gets a copy:
        // eframe hands them to the tessellator by value, and a clone in the
        // counted frame would charge the harness's allocations to the window.
        let kept = keep.then(|| output.shapes.clone());
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        std::hint::black_box(&primitives);
        kept.unwrap_or_default()
    }

    /// [`FRAMES`] frames with `events(n)` as input, counted.
    fn phase(&mut self, name: &str, mut events: impl FnMut(usize) -> Vec<Event>) -> Phase {
        let mut total = (0, 0);
        let mut max = 0;
        for n in 0..FRAMES {
            let input = events(n);
            let (calls, bytes) = counting_alloc::this_thread();
            counting_alloc::sample_this_thread(self.sample);
            self.frame(input, false);
            counting_alloc::sample_this_thread(0);
            let (calls_after, bytes_after) = counting_alloc::this_thread();
            let calls = calls_after - calls;
            total.0 += calls;
            total.1 += bytes_after - bytes;
            max = max.max(calls);
        }
        if self.sample > 0 {
            report_samples(name, &counting_alloc::take_samples(), self.sample);
        }
        Phase {
            allocs: total.0 as f64 / FRAMES as f64,
            bytes: total.1 as f64 / FRAMES as f64,
            max,
        }
    }

    /// The middle of the first text on screen that starts with `start`.
    fn find_text(&mut self, start: &str) -> Option<Pos2> {
        fn walk(shape: &egui::Shape, start: &str, clip: Rect) -> Option<Pos2> {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| walk(s, start, clip)),
                egui::Shape::Text(t) if t.galley.text().trim().starts_with(start) => {
                    let middle = t.galley.rect.translate(t.pos.to_vec2()).center();
                    clip.contains(middle).then_some(middle)
                }
                _ => None,
            }
        }
        let screen = Rect::from_min_size(Pos2::ZERO, SIZE);
        let shapes = self.frame(Vec::new(), true);
        shapes
            .iter()
            .find_map(|c| walk(&c.shape, start, c.clip_rect.intersect(screen)))
    }
}

/// One clip playing on a layer: what the server says about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Playing {
    /// The server's name, as the rundown row has it.
    pub device: String,
    /// Channel.
    pub channel: i32,
    /// Layer.
    pub layer: i32,
    /// The clip's name, as the rundown row has it.
    pub name: String,
}

/// The first movie of the rundown on each server, channel and layer: what
/// the OSC says is playing there.
pub fn playing_layers(xml: &str) -> Vec<Playing> {
    let mut out: Vec<Playing> = Vec::new();
    let field = |item: &str, tag: &str| -> Option<String> {
        let open = format!("<{tag}>");
        let start = item.find(&open)? + open.len();
        let end = item[start..].find(&format!("</{tag}>"))? + start;
        Some(item[start..end].to_string())
    };
    for item in xml.split("<item>").skip(1) {
        if field(item, "type").as_deref() != Some("MOVIE") {
            continue;
        }
        let (Some(device), Some(name), Some(channel), Some(layer)) = (
            field(item, "devicename"),
            field(item, "name"),
            field(item, "channel").and_then(|c| c.parse().ok()),
            field(item, "videolayer").and_then(|l| l.parse().ok()),
        ) else {
            continue;
        };
        if !out
            .iter()
            .any(|p| p.device == device && p.channel == channel && p.layer == layer)
        {
            out.push(Playing {
                device,
                channel,
                layer,
                name,
            });
        }
    }
    out
}

/// One 20 ms tick of a 2.4 server's OSC for these layers, in bundles that fit
/// the listener's receive buffer.
pub fn osc_tick(playing: &[Playing], tick: u64) -> Vec<Vec<u8>> {
    const DATAGRAM: usize = caspar_osc::listener::RECEIVE_BUFFER_SIZE - 98;
    let mut out = Vec::new();
    let mut stream: Option<OutboundPacketStream> = None;
    let mut message = |path: &str, write: &dyn Fn(&mut OutboundPacketStream)| {
        let s = stream.get_or_insert_with(|| {
            let mut s = OutboundPacketStream::new(DATAGRAM + 512);
            let _ = s.begin_bundle(1);
            s
        });
        let _ = s.begin_message(path.as_bytes());
        write(s);
        let _ = s.end_message();
        if s.size() > DATAGRAM - 256 {
            if let Some(mut full) = stream.take() {
                let _ = full.end_bundle();
                out.push(full.data().to_vec());
            }
        }
    };
    let total = 600.0f32;
    let elapsed = (tick as f32 * 0.02) % total;
    for channel in 1..=4 {
        message(&format!("/channel/{channel}/framerate"), &|s| {
            let _ = s.int32(50);
            let _ = s.int32(1);
        });
        for audio in 1..=8u64 {
            let level = -20.0 - ((tick + audio) % 30) as f32;
            message(
                &format!("/channel/{channel}/mixer/audio/{audio}/dBFS"),
                &|s| {
                    let _ = s.float(level);
                },
            );
        }
    }
    for p in playing {
        let base = format!("/channel/{}/stage/layer/{}/foreground", p.channel, p.layer);
        message(&format!("{base}/file/name"), &|s| {
            let _ = s.string(p.name.as_bytes());
        });
        message(&format!("{base}/paused"), &|s| {
            let _ = s.bool(false);
        });
        message(&format!("{base}/file/time"), &|s| {
            let _ = s.float(elapsed);
            let _ = s.float(total);
        });
        message(&format!("{base}/file/clip"), &|s| {
            let _ = s.float(0.0);
            let _ = s.float(total);
        });
        message(&format!("{base}/loop"), &|s| {
            let _ = s.bool(false);
        });
    }
    if let Some(mut last) = stream {
        let _ = last.end_bundle();
        out.push(last.data().to_vec());
    }
    out
}

/// Each server's OSC from that server's own address, every 20 ms.
fn send_osc(port: u16, playing: &[Playing], sending: &AtomicBool) {
    let mut servers = Vec::new();
    for (index, name) in SERVERS.into_iter().enumerate() {
        let Ok(socket) = UdpSocket::bind((server_address(index).as_str(), 0)) else {
            return;
        };
        let layers: Vec<Playing> = playing
            .iter()
            .filter(|p| p.device == name)
            .cloned()
            .collect();
        servers.push((socket, layers));
    }
    let start = Instant::now();
    let mut tick = 0u64;
    while sending.load(Ordering::Relaxed) {
        for (socket, layers) in &servers {
            for datagram in osc_tick(layers, tick) {
                let _ = socket.send_to(&datagram, ("127.0.0.1", port));
            }
        }
        tick += 1;
        let due = start + Duration::from_millis(20 * tick);
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}

/// Where the sampled allocations of a phase came from, on stderr: the first
/// frame outside the allocator and `alloc`/`core`/`std`, and the first frame
/// in the client's own crates, each with its share.
fn report_samples(phase: &str, stacks: &[std::backtrace::Backtrace], every: u64) {
    use std::collections::HashMap;
    let mut sites: HashMap<String, u64> = HashMap::new();
    let mut ours: HashMap<String, u64> = HashMap::new();
    for stack in stacks {
        let text = stack.to_string();
        let frames: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter_map(|l| l.split_once(": ").map(|(_, f)| f))
            .filter(|f| !f.starts_with("std::backtrace") && !f.contains("counting_alloc"))
            .collect();
        let machinery = |f: &str| {
            [
                "alloc::",
                "core::",
                "std::",
                "<alloc::",
                "<core::",
                "<std::",
                "__rust",
                "hashbrown::",
                "<hashbrown::",
                "<T as ",
                "<[",
                "<str",
                "smallvec",
                "<smallvec",
            ]
            .iter()
            .any(|p| f.starts_with(p))
        };
        if let Some(site) = frames.iter().find(|f| !machinery(f)) {
            *sites.entry(strip_hash(site)).or_default() += 1;
        }
        // The first three frames in the client's crates, innermost first:
        // the site and who asked for it.
        let chain: Vec<String> = frames
            .iter()
            .filter(|f| f.contains("caspar") && !f.contains("work::alloc"))
            .take(3)
            .map(|f| strip_hash(f))
            .collect();
        if !chain.is_empty() {
            *ours.entry(chain.join("\n           < ")).or_default() += 1;
        }
    }
    // `PERF_ALLOC_SITE=<text>`: a few whole stacks through that frame.
    if let Ok(site) = std::env::var("PERF_ALLOC_SITE") {
        for stack in stacks
            .iter()
            .map(ToString::to_string)
            .filter(|t| t.contains(&site))
            .take(3)
        {
            let frames: Vec<&str> = stack
                .lines()
                .map(str::trim)
                .filter_map(|l| l.split_once(": ").map(|(_, f)| f))
                .take(30)
                .collect();
            eprintln!(
                "--- {phase}: a stack through {site}:\n  {}",
                frames.join("\n  ")
            );
        }
    }
    let total = stacks.len().max(1) as f64;
    for (title, map) in [
        ("first frame outside std", sites),
        ("the first three frames in caspar crates", ours),
    ] {
        let mut list: Vec<(String, u64)> = map.into_iter().collect();
        list.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        eprintln!(
            "--- {phase}: {} samples (1 in {every}), by {title}",
            stacks.len()
        );
        for (site, n) in list.iter().take(40) {
            eprintln!("{:6.1}%  {site}", *n as f64 * 100.0 / total);
        }
    }
}

/// A symbol without its `::h0123...` hash.
fn strip_hash(symbol: &str) -> String {
    match symbol.rfind("::h") {
        Some(at) if symbol[at + 3..].chars().all(|c| c.is_ascii_hexdigit()) => {
            symbol[..at].to_string()
        }
        _ => symbol.to_string(),
    }
}

/// `perf-gates alloc-window [--sample N]`: [`window_child`], its line on
/// stdout.
pub fn child_main(sample: u64) -> Result<(), String> {
    let outcome = window_child(sample)?;
    let mut out = std::io::stdout();
    writeln!(out, "{}", outcome.line()).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_reads_back() {
        let o = Outcome {
            idle: Phase {
                allocs: 1.5,
                bytes: 200.0,
                max: 4,
            },
            scroll: Phase {
                allocs: 10.0,
                bytes: 3000.0,
                max: 30,
            },
            osc: Phase {
                allocs: 0.0,
                bytes: 0.0,
                max: 0,
            },
        };
        assert_eq!(parse(&o.line()), Some(o));
        assert_eq!(parse("allocs idle 1"), None);
    }

    #[test]
    fn thirty_six_layers_play_and_fit_the_buffer() {
        let xml = caspar_perf::rundown_xml(2_000, 0);
        let playing = playing_layers(&xml);
        // 36 layers (4 channels x 9) on each of the three servers.
        assert_eq!(playing.len(), 108);
        let datagrams = osc_tick(&playing, 7);
        assert!(datagrams
            .iter()
            .all(|d| d.len() <= caspar_osc::listener::RECEIVE_BUFFER_SIZE));
        let all: Vec<u8> = datagrams.concat();
        let text = String::from_utf8_lossy(&all);
        assert!(text.contains(playing[0].name.as_str()));
    }
}
