//! The window soak (work item 345): the real `caspar-client` window for
//! hours, under a display (Xvfb in CI), against the fake server, while the
//! process is sampled every minute for anything that grows.
//!
//! ```text
//!   fake server (child)  ── 50 Hz OSC ──>  caspar-client (child, the window)
//!        ^  AMCP: PLAY / LOADBG AUTO ...  <──  rundown: two Auto-Loop groups,
//!        |                                     a time trigger every minute,
//!   --stats file (commands by verb)            a GPI still, autosave each minute
//!                                          <──  GPI box on a pty (socat), this process
//!   this process: /proc/<pid>, the frame record, the log and AutoSave folders
//! ```
//!
//! Nobody is at the window, so everything it plays starts by itself: the
//! client opens the rundown from its command line, `CASPAR_SMOKE_COMMANDS`
//! arms the time triggers (caspar-ui `src/smoke.rs`), the two looping groups
//! fire at a time a minute in and go round for the rest of the run, and a
//! row fires every minute after that. The GPI box raises input 1 (Play) and
//! 0 (Stop) by turns; the client's OSC monitor listener gets the server's
//! 50 Hz bundles; autosave runs every minute. At the end the smoke test's
//! quit file closes the window the normal way.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_db::{ConfigurationModel, DeviceModel};

use crate::args::parse_duration;
use crate::metrics::{read_pid, ProcessReading};
use crate::soak::soak_rundown_xml;
use crate::verdict::{check, median, skipped, slope, Check, Verdict};

/// How a window soak is set up.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    /// How long the window runs.
    pub duration: Duration,
    /// How often it is sampled.
    pub sample_every: Duration,
    /// How often the GPI box raises an input.
    pub gpi_every: Duration,
    /// The client to run.
    pub client: PathBuf,
    /// `<program> fake-server` is the server.
    pub server_program: PathBuf,
    /// Samples, summary, the client's home (logs) and frame record go here.
    pub out: PathBuf,
    /// What may grow.
    pub limits: WindowLimits,
    /// A line per sample.
    pub verbose: bool,
}

/// How much the window may grow.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowLimits {
    /// Samples before this are left out: the Library load, every panel's
    /// first layout, the loops' first round.
    pub warmup_s: f64,
    /// Resident memory may grow this much (KiB, last quarter's median over
    /// the first's) whatever the trend...
    pub rss_growth_kib: f64,
    /// ... and a steady climb steeper than this (KiB/h) fails once the growth
    /// is past `rss_noise_kib`.
    pub rss_slope_kib_per_hour: f64,
    /// See `rss_slope_kib_per_hour`.
    pub rss_noise_kib: f64,
    /// Threads the last quarter may have over the first.
    pub extra_threads: u64,
    /// File descriptors the last quarter may have over the first.
    pub extra_handles: u64,
    /// The last quarter's typical frame p99 may be this many times the
    /// first's...
    pub frame_factor: f64,
    /// ... or this many ms over it, whichever is more.
    pub frame_slack_ms: f64,
    /// No frame may take longer (ms of frame CPU).
    pub frame_ceiling_ms: f64,
    /// Share of frames over 50 ms allowed.
    pub long_frames: f64,
    /// The log may grow this fast (KiB/h) over the run...
    pub log_kib_per_hour: f64,
    /// ... and the last quarter's rate may be this many times the first's
    /// (plus `log_slack_kib_per_hour`): logging that speeds up is a leak too.
    pub log_factor: f64,
    /// See `log_factor`.
    pub log_slack_kib_per_hour: f64,
    /// The AutoSave folder may hold this much at the end (KiB).
    pub autosave_kib: f64,
    /// Growth checks need this many samples after the warm-up.
    pub min_samples: usize,
}

impl Default for WindowLimits {
    fn default() -> Self {
        WindowLimits {
            warmup_s: 600.0,
            rss_growth_kib: 32.0 * 1024.0,
            rss_slope_kib_per_hour: 8.0 * 1024.0,
            rss_noise_kib: 4.0 * 1024.0,
            extra_threads: 2,
            extra_handles: 4,
            frame_factor: 2.0,
            frame_slack_ms: 10.0,
            frame_ceiling_ms: 2000.0,
            long_frames: 0.01,
            log_kib_per_hour: 32.0 * 1024.0,
            log_factor: 2.0,
            log_slack_kib_per_hour: 1024.0,
            autosave_kib: 4.0 * 1024.0,
            min_samples: 8,
        }
    }
}

const USAGE: &str = "\
caspar-soak window --client <caspar-client> [options]

  --duration <d>   how long the window runs (default 6h)
  --warmup <d>     left out of the growth checks (default 10m, at most a quarter)
  --sample <d>     how often to sample (default 1m)
  --gpi <d>        how often the GPI box raises an input (default 10s)
  --out <dir>      samples.csv, summary.md, frames and the client's home (default window-soak)
  --quiet          no line per sample

Needs a display (xvfb-run) and socat for the GPI box (without it GPI is skipped).
";

/// `caspar-soak window ...`.
pub fn parse_args(arguments: &[String], program: PathBuf) -> Result<WindowConfig, String> {
    let mut config = WindowConfig {
        duration: Duration::from_secs(6 * 3600),
        sample_every: Duration::from_secs(60),
        gpi_every: Duration::from_secs(10),
        client: PathBuf::new(),
        server_program: program,
        out: PathBuf::from("window-soak"),
        limits: WindowLimits::default(),
        verbose: true,
    };
    let mut warmup = None;
    let mut rest = arguments.iter();
    while let Some(flag) = rest.next() {
        let mut value = || rest.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--client" => config.client = PathBuf::from(value()?),
            "--duration" => config.duration = parse_duration(value()?)?,
            "--warmup" => warmup = Some(parse_duration(value()?)?),
            "--sample" => config.sample_every = parse_duration(value()?)?,
            "--gpi" => config.gpi_every = parse_duration(value()?)?,
            "--out" => config.out = PathBuf::from(value()?),
            "--quiet" => config.verbose = false,
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown option {other}\n\n{USAGE}")),
        }
    }
    if config.client.as_os_str().is_empty() {
        return Err(format!("--client is required\n\n{USAGE}"));
    }
    let default_warmup = Duration::from_secs_f64(config.limits.warmup_s);
    config.limits.warmup_s = warmup
        .unwrap_or(default_warmup)
        .min(config.duration / 4)
        .as_secs_f64();
    Ok(config)
}

/// One minute (or `--sample`) of the window. Counters are totals since the
/// start.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WindowSample {
    /// Seconds since the window started.
    pub elapsed_s: f64,
    /// The client process.
    pub process: ProcessReading,
    /// Frames drawn.
    pub frames: u64,
    /// Of this sample's frames: 50th and 99th percentile and largest frame
    /// CPU (ui, tessellation, painting), ms.
    pub frame_ms: Option<(f64, f64, f64)>,
    /// Frames over 50 ms.
    pub long_frames: u64,
    /// Bytes in the log folder.
    pub log_bytes: u64,
    /// Bytes in the AutoSave folder.
    pub autosave_bytes: u64,
    /// AMCP commands the server received.
    pub amcp_commands: u64,
    /// `PLAY` and `LOADBG` commands among them.
    pub plays: u64,
    /// "Time trigger:" lines in the log.
    pub time_triggers: u64,
    /// Frames the GPI box received from the client (keep-alives, counts).
    pub gpi_frames: u64,
    /// Inputs the GPI box raised.
    pub gpi_pulses: u64,
}

impl WindowSample {
    /// The CSV header.
    pub const CSV_HEADER: &'static str = "elapsed_s,rss_kib,threads,handles,frames,frame_p50_ms,frame_p99_ms,frame_max_ms,long_frames,log_bytes,autosave_bytes,amcp_commands,plays,time_triggers,gpi_frames,gpi_pulses";

    /// One CSV row.
    pub fn csv_row(&self) -> String {
        let opt = |v: Option<u64>| v.map(|v| v.to_string()).unwrap_or_default();
        let (p50, p99, max) = match self.frame_ms {
            Some((a, b, c)) => (format!("{a:.2}"), format!("{b:.2}"), format!("{c:.2}")),
            None => Default::default(),
        };
        format!(
            "{:.0},{},{},{},{},{p50},{p99},{max},{},{},{},{},{},{},{},{}",
            self.elapsed_s,
            opt(self.process.rss_kib),
            opt(self.process.threads),
            opt(self.process.handles),
            self.frames,
            self.long_frames,
            self.log_bytes,
            self.autosave_bytes,
            self.amcp_commands,
            self.plays,
            self.time_triggers,
            self.gpi_frames,
            self.gpi_pulses,
        )
    }
}

/// The window soak's rundown: the soak rundown (two Auto-Loop groups on two
/// channels, the GPI still first so the box's Play reaches it), the groups
/// set to fire at `loops_at`, and a still on channel 2 layer 40 that fires
/// at each of `ticks` (`HH:MM:SS`).
pub fn window_rundown_xml(loops_at: &str, ticks: &[String]) -> String {
    let base = soak_rundown_xml();
    let start = base.find("<items>").map_or(0, |i| i + "<items>".len());
    let end = base.rfind("</items>").unwrap_or(base.len());
    let mut body = base[start..end].to_string();
    // The GPI still goes first: the rundown's current row when it opens.
    if let Some(at) =
        body.rfind("<item><type>STILL</type><devicename>srv</devicename><label>GPI still")
    {
        let gpi = body.split_off(at);
        body = gpi + &body;
    }
    for label in ["<label>Show</label>", "<label>Filler</label>"] {
        body = body.replacen(label, &format!("{label}<fireat>{loops_at}</fireat>"), 1);
    }
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>");
    out.push_str(&body);
    for (n, at) in ticks.iter().enumerate() {
        let _ = write!(
            out,
            "<item><type>STILL</type><devicename>srv</devicename><label>Tick {n}</label>\
             <name>SOAK/TICK</name><channel>2</channel><videolayer>40</videolayer>\
             <delay>0</delay><duration>10</duration><fireat>{at}</fireat></item>"
        );
    }
    out.push_str("</items>\n");
    out
}

/// `HH:MM:SS` of `seconds` after midnight, wrapping at a day.
fn clock(seconds: u64) -> String {
    let s = seconds % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The fake server child; closing its stdin ends it.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
}

impl Server {
    fn start(program: &Path, osc_port: u16, stats: &Path) -> Result<Self, String> {
        let mut child = Command::new(program)
            .args(["fake-server", "--osc-port", &osc_port.to_string()])
            .arg("--stats")
            .arg(stats)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("cannot start the fake server: {e}"))?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().ok_or("no stdout")?)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let port = line
            .trim()
            .strip_prefix("AMCP ")
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| format!("the fake server said {line:?}"))?;
        Ok(Server {
            stdin: child.stdin.take(),
            child,
            port,
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A child killed (and waited for) when dropped.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The GPI box: a pty pair from socat, the client on one end, this process
/// answering on the other as `crate::gpi_box` does in memory.
struct GpiPty {
    _socat: Killed,
    client_end: PathBuf,
    frames: Arc<AtomicU64>,
    writer: Arc<Mutex<std::fs::File>>,
}

impl GpiPty {
    fn start(dir: &Path) -> Result<Self, String> {
        let client_end = dir.join("gpi-client");
        let box_end = dir.join("gpi-box");
        let socat = Command::new("socat")
            .arg(format!("pty,raw,echo=0,link={}", client_end.display()))
            .arg(format!("pty,raw,echo=0,link={}", box_end.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("socat: {e}"))?;
        let socat = Killed(socat);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !(client_end.exists() && box_end.exists()) {
            if Instant::now() > deadline {
                return Err("socat made no pty pair".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&box_end)
            .map_err(|e| format!("{}: {e}", box_end.display()))?;
        let reader = file.try_clone().map_err(|e| e.to_string())?;
        let writer = Arc::new(Mutex::new(file));
        let frames = Arc::new(AtomicU64::new(0));
        {
            let writer = Arc::clone(&writer);
            let frames = Arc::clone(&frames);
            std::thread::spawn(move || answer_box(reader, &writer, &frames));
        }
        Ok(GpiPty {
            _socat: socat,
            client_end,
            frames,
            writer,
        })
    }

    /// Input `port` low and back high: one rising edge.
    fn toggle(&self, port: u8) -> bool {
        let digit = b'0' + port;
        let edge = [digit, b'0', b'\r', b'\n', digit, b'1', b'\r', b'\n'];
        self.writer.lock().unwrap().write_all(&edge).is_ok()
    }
}

/// Answers the client's keep-alives and count questions until the pty goes.
fn answer_box(mut reader: std::fs::File, writer: &Mutex<std::fs::File>, frames: &AtomicU64) {
    let mut frame = [0u8; 4];
    while reader.read_exact(&mut frame).is_ok() {
        frames.fetch_add(1, Ordering::Relaxed);
        let ports = b'0' + crate::gpi_box::PORTS;
        let answer: Option<[u8; 4]> = match &frame[..2] {
            b"a?" => Some(*b"a!\r\n"),
            b"i?" => Some([b'i', ports, b'\r', b'\n']),
            b"o?" => Some([b'o', ports, b'\r', b'\n']),
            _ => None,
        };
        if let Some(answer) = answer {
            if writer.lock().unwrap().write_all(&answer).is_err() {
                return;
            }
        }
    }
}

fn free_udp_port() -> Result<u16, String> {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

fn folder_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        // Not the entry's own: Windows' folder listing gives a file still being
        // written its length when opened.
        .map(|e| match std::fs::metadata(e.path()) {
            Ok(m) if m.is_dir() => folder_bytes(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// "Time trigger:" lines in every log in `dir`.
fn time_trigger_lines(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| std::fs::read(e.path()).ok())
        .map(|bytes| {
            String::from_utf8_lossy(&bytes)
                .lines()
                .filter(|l| l.contains("Time trigger: "))
                .count() as u64
        })
        .sum()
}

/// The server's `--stats` file: all commands, and `PLAY` + `LOADBG`.
fn server_stats(path: &Path) -> (u64, u64) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut commands = 0;
    let mut plays = 0;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(name), Some(n)) = (words.next(), words.next().and_then(|n| n.parse().ok()))
        else {
            continue;
        };
        match name {
            "commands" => commands = n,
            "PLAY" | "LOADBG" => plays += n,
            _ => {}
        }
    }
    (commands, plays)
}

/// Reads the frame record's new lines and empties it (caspar-ui
/// `frame_stats` appends, so the window carries on at the start). Returns
/// each frame's CPU, ms.
fn take_frames(path: &Path) -> Vec<f64> {
    let Ok(mut file) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
    else {
        return Vec::new();
    };
    let mut text = String::new();
    let _ = file.read_to_string(&mut text);
    let _ = file.set_len(0);
    let _ = file.rewind();
    // A line the window was writing as the file was read is cut: dropped.
    let whole = text.rfind('\n').map_or("", |end| &text[..end]);
    frame_cpu_ms(whole)
}

/// Frame CPU (ms) out of frame record lines, `<ms> <ui µs> <cpu µs> ...`.
/// The CPU is eframe's figure for the frame before; a frame with none (0)
/// counts its ui time.
pub fn frame_cpu_ms(text: &str) -> Vec<f64> {
    text.lines()
        .filter_map(|line| {
            let mut w = line.split_whitespace().skip(1);
            let ui: f64 = w.next()?.parse().ok()?;
            let cpu: f64 = w.next()?.parse().ok()?;
            Some(if cpu > 0.0 { cpu } else { ui } / 1000.0)
        })
        .collect()
}

fn percentiles(values: &mut [f64]) -> Option<(f64, f64, f64)> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let rank = |p: f64| {
        let i = ((p * values.len() as f64).ceil() as usize).clamp(1, values.len());
        values[i - 1]
    };
    Some((rank(0.5), rank(0.99), values[values.len() - 1]))
}

/// What a window soak measured.
pub struct WindowReport {
    /// Every sample.
    pub samples: Vec<WindowSample>,
    /// The checks.
    pub verdict: Verdict,
}

/// Runs the window soak.
pub fn run(config: &WindowConfig) -> Result<WindowReport, String> {
    let out = &config.out;
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let out = out.canonicalize().map_err(|e| e.to_string())?;
    let home = out.join("home");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let frames_file = out.join("frames.txt");
    let stats_file = out.join("server-stats.txt");
    let quit_file = out.join("quit");
    let _ = std::fs::remove_file(&quit_file);

    let osc_port = free_udp_port()?;
    let server = Server::start(&config.server_program, osc_port, &stats_file)?;
    let gpi = match GpiPty::start(&out) {
        Ok(gpi) => Some(gpi),
        Err(error) => {
            eprintln!("window soak: no GPI box ({error}); GPI is not part of this run");
            None
        }
    };

    // The client's database, made before it starts, as Settings would leave it.
    let db_dir = home.join(".CasparCG").join("Client");
    std::fs::create_dir_all(&db_dir).map_err(|e| e.to_string())?;
    {
        let db = caspar_db::Database::open(db_dir.join("Database.s3db"))
            .map_err(|e| format!("{e:?}"))?;
        db.initialize().map_err(|e| format!("{e:?}"))?;
        db.insert_device(&DeviceModel::new(
            0,
            "srv",
            "127.0.0.1",
            i32::from(server.port),
            "",
            "",
            "",
            "",
            "No",
            2,
            "1080i5000",
            0,
            0,
        ))
        .map_err(|e| format!("{e:?}"))?;
        let set = |name: &str, value: &str| {
            db.update_configuration(&ConfigurationModel::new(0, name, value));
        };
        set("HideWhatsNew", "true");
        set("EnableOscInputMonitor", "true");
        set("OscMonitorPort", &osc_port.to_string());
        set("AutoSaveEnabled", "true");
        set("AutoSaveMinutes", "1");
        if let Some(gpi) = &gpi {
            set("GpiSerialPort", &gpi.client_end.to_string_lossy());
            set("GpiBaudRate", "115200");
        }
    }

    // Times of day in UTC (the client runs with TZ=UTC): the loops a minute
    // in, then a row every minute.
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let first = now_s - now_s % 60 + 120;
    let minutes = config.duration.as_secs() / 60 + 1;
    let ticks: Vec<String> = (1..=minutes.min(1439))
        .map(|m| clock(first + 60 * m))
        .collect();
    let rundown = out.join("window-soak.xml");
    std::fs::write(&rundown, window_rundown_xml(&clock(first), &ticks))
        .map_err(|e| e.to_string())?;

    let client_err =
        std::fs::File::create(out.join("client-stderr.log")).map_err(|e| e.to_string())?;
    let client = Command::new(&config.client)
        .arg("--rundown")
        .arg(&rundown)
        .env("HOME", &home)
        .env("TZ", "UTC")
        .env("CASPAR_SMOKE_COMMANDS", "ArmTimeTriggers")
        .env("CASPAR_SMOKE_QUIT_FILE", &quit_file)
        .env("CASPARCG_FRAME_STATS", &frames_file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(client_err)
        .spawn()
        .map_err(|e| format!("{}: {e}", config.client.display()))?;
    let pid = client.id();
    let mut client = Killed(client);
    let started = Instant::now();
    eprintln!(
        "window soak: client {pid}, {} with {} samples; out {}",
        humanize(config.duration),
        config.duration.as_secs() / config.sample_every.as_secs().max(1),
        out.display()
    );

    let stop = Arc::new(AtomicBool::new(false));
    let gpi_pulses = Arc::new(AtomicU64::new(0));
    let gpi = gpi.map(Arc::new);
    let toggler = gpi.as_ref().map(|gpi| {
        let (gpi, stop, pulses, every) = (
            Arc::clone(gpi),
            Arc::clone(&stop),
            Arc::clone(&gpi_pulses),
            config.gpi_every,
        );
        std::thread::spawn(move || {
            let mut n = 0u64;
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(every);
                // Input 1 is Play, 0 is Stop (the GPI table's defaults).
                if gpi.toggle(if n.is_multiple_of(2) { 1 } else { 0 }) {
                    pulses.fetch_add(1, Ordering::Relaxed);
                }
                n += 1;
            }
        })
    });

    let logs = home.join(".CasparCG").join("Client").join("Logs");
    let autosave = home.join(".CasparCG").join("Client").join("AutoSave");
    let csv_path = out.join("samples.csv");
    let mut csv = std::fs::File::create(&csv_path).map_err(|e| e.to_string())?;
    let _ = writeln!(csv, "{}", WindowSample::CSV_HEADER);
    let mut samples = Vec::new();
    let mut frames = 0u64;
    let mut long = 0u64;
    let mut exited = None;
    let mut recent: VecDeque<f64> = VecDeque::new();
    while started.elapsed() < config.duration {
        let due = config.sample_every * (samples.len() as u32 + 1);
        while started.elapsed() < due {
            std::thread::sleep(Duration::from_millis(500));
            if let Ok(Some(status)) = client.0.try_wait() {
                exited = Some(status);
                break;
            }
        }
        if exited.is_some() {
            break;
        }
        let mut cpu = take_frames(&frames_file);
        frames += cpu.len() as u64;
        long += cpu.iter().filter(|ms| **ms > 50.0).count() as u64;
        recent.extend(cpu.iter().copied());
        while recent.len() > 100_000 {
            recent.pop_front();
        }
        let (amcp_commands, plays) = server_stats(&stats_file);
        let sample = WindowSample {
            elapsed_s: started.elapsed().as_secs_f64(),
            process: read_pid(pid),
            frames,
            frame_ms: percentiles(&mut cpu),
            long_frames: long,
            log_bytes: folder_bytes(&logs),
            autosave_bytes: folder_bytes(&autosave),
            amcp_commands,
            plays,
            time_triggers: time_trigger_lines(&logs),
            gpi_frames: gpi.as_ref().map_or(0, |g| g.frames.load(Ordering::Relaxed)),
            gpi_pulses: gpi_pulses.load(Ordering::Relaxed),
        };
        let _ = writeln!(csv, "{}", sample.csv_row());
        let _ = csv.flush();
        if config.verbose {
            eprintln!("window soak: {}", sample.csv_row());
        }
        samples.push(sample);
    }
    stop.store(true, Ordering::Relaxed);

    // Close the window the normal way (the smoke test's quit file).
    let mut clean_quit = false;
    if exited.is_none() {
        // Saved first, as an operator would: playing marks the rundown
        // changed, and the unsaved-changes question would hold the close.
        // Written whole under another name first: the client acts on the
        // quit file as soon as it exists and reads it once.
        let partial = quit_file.with_extension("partial");
        if std::fs::write(&partial, b"Save\n").is_ok() {
            let _ = std::fs::rename(&partial, &quit_file);
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if let Ok(Some(status)) = client.0.try_wait() {
                clean_quit = status.success();
                exited = Some(status);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    drop(client);
    if let Some(toggler) = toggler {
        let _ = toggler.join();
    }
    drop(gpi);
    drop(server);

    let mut verdict = judge_window(
        &samples,
        &config.limits,
        gpi_pulses.load(Ordering::Relaxed) > 0,
    );
    verdict.checks.push(check(
        "Clean quit",
        clean_quit,
        match exited {
            Some(status) if clean_quit => format!("closed through the quit file ({status})"),
            Some(status) => format!("the window ended by itself or badly: {status}"),
            None => "did not close within 60 s of the quit file".into(),
        },
    ));
    let summary = window_summary(config, &samples, &verdict);
    let _ = std::fs::write(out.join("summary.md"), &summary);
    Ok(WindowReport { samples, verdict })
}

fn humanize(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 && s.is_multiple_of(3600) {
        format!("{} h", s / 3600)
    } else if s >= 60 {
        format!("{} min", s / 60)
    } else {
        format!("{s} s")
    }
}

/// Judges a window soak; `gpi` says whether the box ran.
pub fn judge_window(samples: &[WindowSample], limits: &WindowLimits, gpi: bool) -> Verdict {
    let steady: Vec<&WindowSample> = samples
        .iter()
        .filter(|s| s.elapsed_s >= limits.warmup_s)
        .collect();
    let mut checks: Vec<Check> = Vec::new();
    let short = steady.len() < limits.min_samples;
    let too_short = format!(
        "{} samples after the warm-up, {} needed",
        steady.len(),
        limits.min_samples
    );
    if short {
        for name in [
            "Memory (RSS)",
            "Threads",
            "Handles",
            "Frame time",
            "Log size",
            "AutoSave folder",
        ] {
            checks.push(skipped(name, &too_short));
        }
        return Verdict { checks };
    }
    let quarter = (steady.len() / 4).max(1);
    let first = &steady[..quarter];
    let last = &steady[steady.len() - quarter..];
    let hours =
        |a: &WindowSample, b: &WindowSample| ((b.elapsed_s - a.elapsed_s) / 3600.0).max(1e-9);

    // Memory.
    let rss: Vec<(f64, f64)> = steady
        .iter()
        .filter_map(|s| Some((s.elapsed_s, s.process.rss_kib? as f64)))
        .collect();
    if rss.len() != steady.len() {
        checks.push(skipped("Memory (RSS)", "not measurable on this system"));
    } else {
        let mut a: Vec<f64> = rss[..quarter].iter().map(|p| p.1).collect();
        let mut b: Vec<f64> = rss[rss.len() - quarter..].iter().map(|p| p.1).collect();
        let (a, b) = (median(&mut a), median(&mut b));
        let growth = b - a;
        let per_hour = slope(&rss) * 3600.0;
        let ok = growth <= limits.rss_growth_kib
            && !(per_hour > limits.rss_slope_kib_per_hour && growth > limits.rss_noise_kib);
        checks.push(check(
            "Memory (RSS)",
            ok,
            format!(
                "{:.1} MiB -> {:.1} MiB ({:+.0} KiB), trend {:+.0} KiB/h; allowed {:.0} KiB, or {:.0} KiB/h past {:.0} KiB",
                a / 1024.0,
                b / 1024.0,
                growth,
                per_hour,
                limits.rss_growth_kib,
                limits.rss_slope_kib_per_hour,
                limits.rss_noise_kib
            ),
        ));
    }

    // Threads and handles.
    type Get = fn(&WindowSample) -> Option<u64>;
    let counts: [(&'static str, Get, u64); 2] = [
        ("Threads", |s| s.process.threads, limits.extra_threads),
        ("Handles", |s| s.process.handles, limits.extra_handles),
    ];
    for (name, get, extra) in counts {
        let max = |part: &[&WindowSample]| part.iter().filter_map(|s| get(s)).max();
        match (max(first), max(last)) {
            (Some(a), Some(b)) => checks.push(check(
                name,
                b <= a + extra,
                format!("at most {a} early, {b} late; allowed {extra} more"),
            )),
            _ => checks.push(skipped(name, "not measurable on this system")),
        }
    }

    // Frame time.
    let p99 = |part: &[&WindowSample]| {
        let mut v: Vec<f64> = part
            .iter()
            .filter_map(|s| s.frame_ms.map(|f| f.1))
            .collect();
        (!v.is_empty()).then(|| median(&mut v))
    };
    match (p99(first), p99(last)) {
        (Some(a), Some(b)) => {
            let allowed = (a * limits.frame_factor).max(a + limits.frame_slack_ms);
            checks.push(check(
                "Frame time",
                b <= allowed,
                format!("typical p99 {a:.1} ms early, {b:.1} ms late; allowed {allowed:.1} ms"),
            ));
        }
        _ => checks.push(check("Frame time", false, "no frames recorded".into())),
    }
    let worst = steady
        .iter()
        .filter_map(|s| s.frame_ms.map(|f| f.2))
        .fold(0.0f64, f64::max);
    checks.push(check(
        "Worst frame",
        worst <= limits.frame_ceiling_ms,
        format!(
            "slowest {worst:.1} ms; allowed {:.0} ms",
            limits.frame_ceiling_ms
        ),
    ));
    let (a, b) = (steady[0], steady[steady.len() - 1]);
    let frames = b.frames.saturating_sub(a.frames);
    let long = b.long_frames.saturating_sub(a.long_frames);
    let share = if frames > 0 {
        long as f64 / frames as f64
    } else {
        0.0
    };
    checks.push(check(
        "Long frames",
        share <= limits.long_frames,
        format!(
            "{long} of {frames} frames over 50 ms ({:.2}%); allowed {:.1}%",
            share * 100.0,
            limits.long_frames * 100.0
        ),
    ));

    // Log size.
    let rate = |part: &[&WindowSample]| {
        let (a, b) = (part[0], part[part.len() - 1]);
        b.log_bytes.saturating_sub(a.log_bytes) as f64 / 1024.0 / hours(a, b)
    };
    let span = |part: &[&WindowSample], at_start: bool| -> Vec<&WindowSample> {
        let n = (part.len() + 1).min(steady.len());
        if at_start {
            steady[..n].to_vec()
        } else {
            steady[steady.len() - n..].to_vec()
        }
    };
    let (overall, early, late) = (
        rate(&steady),
        rate(&span(first, true)),
        rate(&span(last, false)),
    );
    let allowed_late = early * limits.log_factor + limits.log_slack_kib_per_hour;
    checks.push(check(
        "Log size",
        overall <= limits.log_kib_per_hour && late <= allowed_late,
        format!(
            "{:.1} MiB in all, {overall:.0} KiB/h ({early:.0} early, {late:.0} late); allowed {:.0} KiB/h, late at most {allowed_late:.0}",
            b.log_bytes as f64 / 1048576.0,
            limits.log_kib_per_hour
        ),
    ));
    let held = b.autosave_bytes as f64 / 1024.0;
    checks.push(check(
        "AutoSave folder",
        held <= limits.autosave_kib,
        format!(
            "{held:.0} KiB at the end; allowed {:.0} KiB",
            limits.autosave_kib
        ),
    ));

    // Still running.
    type Counter = fn(&WindowSample) -> u64;
    let mut activity: Vec<(&'static str, Counter)> = vec![
        ("Frames drawn", |s| s.frames),
        ("AMCP commands", |s| s.amcp_commands),
        ("Plays (Auto-Loops, triggers)", |s| s.plays),
        ("Time triggers fired", |s| s.time_triggers),
    ];
    if gpi {
        activity.push(("GPI box traffic", |s| s.gpi_frames));
    }
    for (name, get) in activity {
        let rate = |part: &[&WindowSample]| {
            let (a, b) = (part[0], part[part.len() - 1]);
            let count = get(b).saturating_sub(get(a)) as f64;
            (count, count / hours(a, b) / 3600.0)
        };
        let (early_count, early) = rate(&span(first, true));
        let last_span = span(last, false);
        let (count, late) = rate(&last_span);
        let (total, overall) = rate(&steady);
        let late_s = last_span[last_span.len() - 1].elapsed_s - last_span[0].elapsed_s;
        let slowed = early_count >= 10.0 && late < early * 0.5;
        let silent = count == 0.0 && overall * late_s >= 3.0;
        checks.push(check(
            name,
            total > 0.0 && !slowed && !silent,
            format!("{:.1}/min early, {:.1}/min late; {count:.0} in the last quarter, {total:.0} in all", early * 60.0, late * 60.0),
        ));
    }
    Verdict { checks }
}

/// The Markdown summary: the verdict, then the samples every so often.
pub fn window_summary(
    config: &WindowConfig,
    samples: &[WindowSample],
    verdict: &Verdict,
) -> String {
    let mut out = format!(
        "## Window soak: {}\n\n{} for {}, sampled every {}; warm-up {} left out.\n\n",
        if verdict.passed() { "passed" } else { "FAILED" },
        config.client.display(),
        humanize(config.duration),
        humanize(config.sample_every),
        humanize(Duration::from_secs_f64(config.limits.warmup_s)),
    );
    out.push_str(&verdict.markdown());
    out.push_str("\n| min | RSS MiB | threads | fds | frames | p50 ms | p99 ms | max ms | log KiB | AMCP | plays | triggers | GPI |\n|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    let step = (samples.len() / 24).max(1);
    for (i, s) in samples.iter().enumerate() {
        if i % step != 0 && i + 1 != samples.len() {
            continue;
        }
        let (p50, p99, max) = s.frame_ms.unwrap_or_default();
        let _ = writeln!(
            out,
            "| {:.0} | {:.1} | {} | {} | {} | {p50:.1} | {p99:.1} | {max:.1} | {:.0} | {} | {} | {} | {} |",
            s.elapsed_s / 60.0,
            s.process.rss_kib.unwrap_or(0) as f64 / 1024.0,
            s.process.threads.unwrap_or(0),
            s.process.handles.unwrap_or(0),
            s.frames,
            s.log_bytes as f64 / 1024.0,
            s.amcp_commands,
            s.plays,
            s.time_triggers,
            s.gpi_pulses,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::Outcome;

    fn run(minutes: u64, rss: impl Fn(f64) -> u64, log: impl Fn(f64) -> u64) -> Vec<WindowSample> {
        (0..=minutes)
            .map(|n| {
                let t = n as f64 * 60.0;
                WindowSample {
                    elapsed_s: t,
                    process: ProcessReading {
                        rss_kib: Some(rss(t)),
                        threads: Some(30),
                        handles: Some(60),
                    },
                    frames: n * 1500,
                    frame_ms: Some((4.0, 9.0 + (n % 3) as f64, 14.0)),
                    long_frames: 0,
                    log_bytes: log(t),
                    autosave_bytes: 3000,
                    amcp_commands: n * 40,
                    plays: n * 12,
                    time_triggers: n,
                    gpi_frames: n * 30,
                    gpi_pulses: n * 6,
                }
            })
            .collect()
    }

    fn outcome(verdict: &Verdict, name: &str) -> Outcome {
        verdict
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no check {name}"))
            .outcome
    }

    #[test]
    fn a_flat_window_passes() {
        let samples = run(
            360,
            |t| 300_000 + (t as u64 % 7) * 500,
            |t| (t * 100.0) as u64,
        );
        let verdict = judge_window(&samples, &WindowLimits::default(), true);
        assert!(verdict.passed(), "{}", verdict.markdown());
    }

    #[test]
    fn a_leak_of_10_mib_an_hour_fails() {
        let samples = run(
            360,
            |t| 300_000 + (t / 3600.0 * 10_240.0) as u64,
            |t| (t * 100.0) as u64,
        );
        let verdict = judge_window(&samples, &WindowLimits::default(), true);
        assert_eq!(outcome(&verdict, "Memory (RSS)"), Outcome::Fail);
    }

    #[test]
    fn logging_that_speeds_up_fails() {
        // 360 KiB/h early, then the rate grows with the run.
        let samples = run(360, |_| 300_000, |t| (t * 100.0 + t * t / 50.0) as u64);
        let verdict = judge_window(&samples, &WindowLimits::default(), true);
        assert_eq!(
            outcome(&verdict, "Log size"),
            Outcome::Fail,
            "{}",
            verdict.markdown()
        );
    }

    #[test]
    fn triggers_that_stop_firing_fail() {
        let mut samples = run(360, |_| 300_000, |t| (t * 100.0) as u64);
        for s in samples.iter_mut().skip(200) {
            s.time_triggers = 200;
        }
        let verdict = judge_window(&samples, &WindowLimits::default(), true);
        assert_eq!(outcome(&verdict, "Time triggers fired"), Outcome::Fail);
        assert_eq!(outcome(&verdict, "AMCP commands"), Outcome::Pass);
    }

    #[test]
    fn the_rundown_fires_the_loops_and_a_row_a_minute() {
        let ticks = vec!["10:01:00".to_string(), "10:02:00".to_string()];
        let xml = window_rundown_xml("10:00:00", &ticks);
        let mut rundown =
            caspar_rundown::CommandRundown::new(caspar_rundown::TriggerBanks::default());
        rundown.open_xml(&xml).unwrap();
        assert!(xml.find("GPI still").unwrap() < xml.find("<label>Show</label>").unwrap());
        assert!(xml.contains("<label>Show</label><fireat>10:00:00</fireat>"));
        assert!(xml.contains("<label>Filler</label><fireat>10:00:00</fireat>"));
        assert_eq!(xml.matches("<label>Tick ").count(), 2);
        assert_eq!(clock(86_400 + 3_661), "01:01:01");
    }

    #[test]
    fn frame_lines_read_cpu_or_ui() {
        let text = "100 2000 5000 input -\n140 3000 0 a.rs:1 Rundown=10\n180";
        assert_eq!(frame_cpu_ms(text), vec![5.0, 3.0]);
    }

    #[test]
    fn arguments() {
        let args: Vec<String> = ["--client", "c", "--duration", "1h"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let config = parse_args(&args, "p".into()).unwrap();
        assert_eq!(config.duration, Duration::from_secs(3600));
        assert_eq!(config.limits.warmup_s, 600.0);
        assert!(parse_args(&[], "p".into()).is_err());
    }
}
