//! A debug watchdog for frame loops: any frame that takes longer than its
//! budget (50 ms, [`FRAME_BUDGET`]) is logged with the part of the frame that
//! ran long, and a frame that has not finished after [`STALL_AFTER`] is
//! logged while it still runs, so a hang names where it hangs.
//!
//! The window runs it around every frame (`caspar-ui`, `CasparApp::logic`
//! and `ui`), and the soak test around its stand-in frame loop. A frame loop
//! marks where each part ends with [`FrameWatchdog::section`] ("playout",
//! "menu", "dock", ...) and may add finer timings inside a part with
//! [`FrameWatchdog::detail`] (each panel drawn). The C++ client has nothing
//! like it; it is for finding work that blocks the thread the window draws
//! on (file and network I/O, joins, sleeps), see `docs/ui-thread.md`.
//!
//! It is on in debug builds, and in any build when `CASPARCG_FRAME_WATCHDOG`
//! is set to anything but `0` or when `CASPARCG_FRAME_WATCHDOG_FILE` names a
//! file; `CASPARCG_FRAME_WATCHDOG=0` turns it off in a debug build.
//! `CASPARCG_FRAME_WATCHDOG_MS` changes the budget. Long frames go to the
//! log as warnings (at most one line a second, with a count of the frames
//! not logged in between) and, every one of them, to the file, one line
//! each, for the soak and performance tests to read.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// The longest a frame may take before it is logged: three frames at 60 Hz.
pub const FRAME_BUDGET: Duration = Duration::from_millis(50);

/// A frame still running after this long is logged before it ends.
pub const STALL_AFTER: Duration = Duration::from_secs(1);

/// Turns the watchdog on (anything but `0`) or off (`0`).
pub const ENABLE_VAR: &str = "CASPARCG_FRAME_WATCHDOG";
/// The budget in milliseconds, instead of [`FRAME_BUDGET`].
pub const BUDGET_VAR: &str = "CASPARCG_FRAME_WATCHDOG_MS";
/// A file every long and stalled frame is appended to, one line each.
pub const FILE_VAR: &str = "CASPARCG_FRAME_WATCHDOG_FILE";

/// How often the log gets a long-frame line at most.
const LOG_EVERY: Duration = Duration::from_secs(1);

/// What a line in the file starts with for a frame that ended late.
pub const LONG_PREFIX: &str = "long frame:";
/// What a line in the file starts with for a frame still running.
pub const STALL_PREFIX: &str = "stalled frame:";

/// One part of a frame and how long it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// What ran ("playout", "dock", a panel's name).
    pub name: String,
    /// How long it took.
    pub took: Duration,
}

/// A frame that took longer than the budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LongFrame {
    /// The frame loop's name ("window", "soak").
    pub frame_loop: String,
    /// The whole frame.
    pub took: Duration,
    /// The budget it went over.
    pub budget: Duration,
    /// Each part, in the order they ran.
    pub sections: Vec<Section>,
    /// Finer timings inside the parts (the panels drawn).
    pub details: Vec<Section>,
}

impl LongFrame {
    /// The part that took longest.
    pub fn culprit(&self) -> Option<&Section> {
        self.sections.iter().max_by_key(|s| s.took)
    }

    /// The finer timing that took longest.
    pub fn longest_detail(&self) -> Option<&Section> {
        self.details.iter().max_by_key(|s| s.took)
    }
}

fn ms(d: Duration) -> String {
    let ms = d.as_secs_f64() * 1000.0;
    if ms >= 10.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

fn list(sections: &[Section]) -> String {
    sections
        .iter()
        .map(|s| format!("{} {}", s.name, ms(s.took)))
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for LongFrame {
    /// `long frame: window took 73 ms (budget 50 ms), longest in dock 61 ms
    /// (Rundown 58 ms); sections: playout 1.2 ms, dock 61 ms, ...`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{LONG_PREFIX} {} took {} (budget {})",
            self.frame_loop,
            ms(self.took),
            ms(self.budget)
        )?;
        if let Some(culprit) = self.culprit() {
            write!(f, ", longest in {} {}", culprit.name, ms(culprit.took))?;
        }
        if let Some(detail) = self.longest_detail() {
            write!(f, " ({} {})", detail.name, ms(detail.took))?;
        }
        write!(f, "; sections: {}", list(&self.sections))?;
        if !self.details.is_empty() {
            write!(f, "; details: {}", list(&self.details))?;
        }
        Ok(())
    }
}

/// How many frames were watched, how many ran long, and the longest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    /// Frames ended.
    pub frames: u64,
    /// Frames over the budget.
    pub long_frames: u64,
    /// The longest frame.
    pub worst: Duration,
    /// The frame ended last.
    pub last: Duration,
}

/// How a watchdog is set up.
#[derive(Debug, Clone)]
pub struct Options {
    /// Frames longer than this are logged.
    pub budget: Duration,
    /// A frame still running after this long is logged before it ends;
    /// `None` starts no thread to look.
    pub stall_after: Option<Duration>,
    /// Where every long frame is appended.
    pub file: Option<PathBuf>,
    /// Whether long frames go to the log as warnings.
    pub log: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            budget: FRAME_BUDGET,
            stall_after: Some(STALL_AFTER),
            file: None,
            log: true,
        }
    }
}

impl Options {
    /// The options the environment asks for, or `None` when the watchdog is
    /// off (see the module).
    pub fn from_env() -> Option<Self> {
        Self::from_vars(|name| std::env::var(name).ok(), cfg!(debug_assertions))
    }

    /// [`Options::from_env`] over any variables (tests).
    pub fn from_vars(var: impl Fn(&str) -> Option<String>, debug_build: bool) -> Option<Self> {
        let file = var(FILE_VAR).filter(|f| !f.is_empty()).map(PathBuf::from);
        let on = match var(ENABLE_VAR).as_deref() {
            Some("0") => false,
            Some("") | None => debug_build || file.is_some(),
            Some(_) => true,
        };
        if !on {
            return None;
        }
        let budget = var(BUDGET_VAR)
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|&ms| ms > 0)
            .map(Duration::from_millis)
            .unwrap_or(FRAME_BUDGET);
        Some(Self {
            budget,
            file,
            ..Self::default()
        })
    }
}

/// What the stall thread sees of the frame loop.
struct Running {
    /// When the frame running now began, `None` between frames.
    began: Option<Instant>,
    /// The last part that ended in it.
    after: String,
    /// Whether this frame has been reported as stalled already.
    reported: bool,
}

struct Shared {
    frame_loop: String,
    running: Mutex<Running>,
    file: Option<Mutex<File>>,
}

impl Shared {
    fn running(&self) -> std::sync::MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn append(&self, line: &str) {
        if let Some(file) = &self.file {
            let mut file = file.lock().unwrap_or_else(|p| p.into_inner());
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }
}

/// Times the frames of one frame loop (see the module).
pub struct FrameWatchdog {
    budget: Duration,
    log: bool,
    shared: Arc<Shared>,
    frame_began: Option<Instant>,
    last_mark: Instant,
    sections: Vec<Section>,
    details: Vec<Section>,
    totals: Totals,
    last_log: Option<Instant>,
    unlogged: u64,
}

impl FrameWatchdog {
    /// A watchdog for the frame loop called `frame_loop`.
    pub fn new(frame_loop: &str, options: Options) -> Self {
        let file = options.file.as_ref().and_then(|path| {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| log::warn!("Frame watchdog file {}: {e}", path.display()))
                .ok()
        });
        let shared = Arc::new(Shared {
            frame_loop: frame_loop.to_string(),
            running: Mutex::new(Running {
                began: None,
                after: String::new(),
                reported: false,
            }),
            file: file.map(Mutex::new),
        });
        if let Some(after) = options.stall_after {
            start_stall_thread(Arc::downgrade(&shared), after);
        }
        Self {
            budget: options.budget,
            log: options.log,
            shared,
            frame_began: None,
            last_mark: Instant::now(),
            sections: Vec::new(),
            details: Vec::new(),
            totals: Totals::default(),
            last_log: None,
            unlogged: 0,
        }
    }

    /// The watchdog the environment asks for, or `None` when it is off.
    pub fn from_env(frame_loop: &str) -> Option<Self> {
        Options::from_env().map(|options| Self::new(frame_loop, options))
    }

    /// The budget frames are held to.
    pub fn budget(&self) -> Duration {
        self.budget
    }

    /// A frame begins. Does nothing while one is already running.
    pub fn begin_frame(&mut self) {
        self.begin_frame_at(Instant::now());
    }

    /// [`FrameWatchdog::begin_frame`] at `now`.
    pub fn begin_frame_at(&mut self, now: Instant) {
        if let Some(began) = self.frame_began {
            self.shared.running().began.get_or_insert(began);
            return;
        }
        self.frame_began = Some(now);
        self.last_mark = now;
        self.sections.clear();
        self.details.clear();
        let mut running = self.shared.running();
        running.began = Some(now);
        running.after = "the start".to_string();
        running.reported = false;
    }

    /// A frame begins, and one still open is ended first, as at its last
    /// mark. For a pass that may run without the rest of the frame: eframe
    /// runs `App::logic` alone while the window is minimized or hidden, so
    /// the window's `ui` (which ends the frame) does not come; each such
    /// pass is then timed on its own instead of one frame spanning the whole
    /// time the window was hidden.
    pub fn begin_new_frame(&mut self) {
        self.begin_new_frame_at(Instant::now());
    }

    /// [`FrameWatchdog::begin_new_frame`] at `now`.
    pub fn begin_new_frame_at(&mut self, now: Instant) {
        if self.frame_began.is_some() {
            let last = self.last_mark;
            self.end_frame_at(last);
        }
        self.begin_frame_at(now);
    }

    /// The part of the frame since the last mark (or the frame's start) was
    /// `name`.
    pub fn section(&mut self, name: &str) {
        self.section_at(name, Instant::now());
    }

    /// [`FrameWatchdog::section`] at `now`.
    pub fn section_at(&mut self, name: &str, now: Instant) {
        if self.frame_began.is_none() {
            return;
        }
        let took = now.saturating_duration_since(self.last_mark);
        self.last_mark = now;
        match self.sections.iter_mut().find(|s| s.name == name) {
            Some(section) => section.took += took,
            None => self.sections.push(Section {
                name: name.to_string(),
                took,
            }),
        }
        let began = self.frame_began;
        let mut running = self.shared.running();
        running.after.clear();
        running.after.push_str(name);
        if running.began.is_none() {
            running.began = began;
        }
    }

    /// The frame is open but nothing of it runs now (the window's `logic`
    /// pass has returned and its `ui` may not come while the window is
    /// hidden): the stall thread stops looking until the frame goes on.
    pub fn pause(&mut self) {
        self.shared.running().began = None;
    }

    /// A finer timing inside the part running now (one panel drawn).
    pub fn detail(&mut self, name: &str, took: Duration) {
        if self.frame_began.is_none() {
            return;
        }
        match self.details.iter_mut().find(|s| s.name == name) {
            Some(detail) => detail.took += took,
            None => self.details.push(Section {
                name: name.to_string(),
                took,
            }),
        }
    }

    /// The frame has ended: what it was, when it ran over the budget. It is
    /// logged and written to the file already.
    pub fn end_frame(&mut self) -> Option<LongFrame> {
        self.end_frame_at(Instant::now())
    }

    /// [`FrameWatchdog::end_frame`] at `now`.
    pub fn end_frame_at(&mut self, now: Instant) -> Option<LongFrame> {
        let began = self.frame_began.take()?;
        {
            let mut running = self.shared.running();
            running.began = None;
        }
        let took = now.saturating_duration_since(began);
        self.totals.frames += 1;
        self.totals.worst = self.totals.worst.max(took);
        self.totals.last = took;
        if took <= self.budget {
            return None;
        }
        self.totals.long_frames += 1;
        let rest = now.saturating_duration_since(self.last_mark);
        let mut sections = std::mem::take(&mut self.sections);
        if !rest.is_zero() {
            let after = sections
                .last()
                .map(|s| format!("after {}", s.name))
                .unwrap_or_else(|| "unmarked".to_string());
            sections.push(Section {
                name: after,
                took: rest,
            });
        }
        let long = LongFrame {
            frame_loop: self.shared.frame_loop.clone(),
            took,
            budget: self.budget,
            sections,
            details: std::mem::take(&mut self.details),
        };
        let line = long.to_string();
        self.shared.append(&line);
        if self.log {
            if self
                .last_log
                .is_some_and(|at| now.duration_since(at) < LOG_EVERY)
            {
                self.unlogged += 1;
            } else {
                if self.unlogged > 0 {
                    log::warn!("{line} ({} more long frames before it)", self.unlogged);
                } else {
                    log::warn!("{line}");
                }
                self.unlogged = 0;
                self.last_log = Some(now);
            }
        }
        Some(long)
    }

    /// The frames so far.
    pub fn totals(&self) -> Totals {
        self.totals
    }
}

/// The line for a frame still running after `running_for`.
pub fn stall_line(frame_loop: &str, running_for: Duration, after: &str) -> String {
    format!(
        "{STALL_PREFIX} {frame_loop} has been running for {}, after {after}",
        ms(running_for)
    )
}

fn start_stall_thread(shared: Weak<Shared>, after: Duration) {
    let look_every = (after / 4).max(Duration::from_millis(10));
    let _ = std::thread::Builder::new()
        .name("frame-watchdog".into())
        .spawn(move || loop {
            std::thread::sleep(look_every);
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let line = {
                let mut running = shared.running();
                match running.began {
                    Some(began) if !running.reported && began.elapsed() >= after => {
                        running.reported = true;
                        Some(stall_line(
                            &shared.frame_loop,
                            began.elapsed(),
                            &running.after,
                        ))
                    }
                    _ => None,
                }
            };
            if let Some(line) = line {
                log::warn!("{line}");
                shared.append(&line);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet(budget_ms: u64) -> Options {
        Options {
            budget: Duration::from_millis(budget_ms),
            stall_after: None,
            file: None,
            log: false,
        }
    }

    #[test]
    fn a_frame_within_the_budget_is_not_reported() {
        let mut w = FrameWatchdog::new("window", quiet(50));
        let t = Instant::now();
        w.begin_frame_at(t);
        w.section_at("playout", t + Duration::from_millis(10));
        assert_eq!(w.end_frame_at(t + Duration::from_millis(50)), None);
        let totals = w.totals();
        assert_eq!((totals.frames, totals.long_frames), (1, 0));
        assert_eq!(totals.worst, Duration::from_millis(50));
    }

    #[test]
    fn a_long_frame_names_the_part_that_ran_long() {
        let mut w = FrameWatchdog::new("window", quiet(50));
        let t = Instant::now();
        w.begin_frame_at(t);
        w.section_at("playout", t + Duration::from_millis(2));
        w.detail("Rundown", Duration::from_millis(58));
        w.detail("Library", Duration::from_millis(1));
        w.section_at("dock", t + Duration::from_millis(63));
        let long = w.end_frame_at(t + Duration::from_millis(73)).unwrap();
        assert_eq!(long.culprit().unwrap().name, "dock");
        assert_eq!(long.longest_detail().unwrap().name, "Rundown");
        assert_eq!(long.sections.last().unwrap().name, "after dock");
        assert_eq!(
            long.to_string(),
            "long frame: window took 73 ms (budget 50 ms), longest in dock 61 ms \
             (Rundown 58 ms); sections: playout 2.0 ms, dock 61 ms, after dock 10 ms; \
             details: Rundown 58 ms, Library 1.0 ms"
        );
        assert_eq!(w.totals().long_frames, 1);
    }

    #[test]
    fn a_part_marked_twice_adds_up_and_a_second_begin_is_ignored() {
        let mut w = FrameWatchdog::new("soak", quiet(5));
        let t = Instant::now();
        w.begin_frame_at(t);
        w.begin_frame_at(t + Duration::from_millis(3));
        w.section_at("osc", t + Duration::from_millis(4));
        w.section_at("gpi", t + Duration::from_millis(5));
        w.section_at("osc", t + Duration::from_millis(9));
        let long = w.end_frame_at(t + Duration::from_millis(9)).unwrap();
        assert_eq!(long.took, Duration::from_millis(9));
        assert_eq!(
            long.sections,
            vec![
                Section {
                    name: "osc".into(),
                    took: Duration::from_millis(8)
                },
                Section {
                    name: "gpi".into(),
                    took: Duration::from_millis(1)
                },
            ]
        );
    }

    #[test]
    fn marks_outside_a_frame_count_for_nothing() {
        let mut w = FrameWatchdog::new("window", quiet(1));
        w.section("dock");
        w.detail("Rundown", Duration::from_secs(1));
        assert_eq!(w.end_frame(), None);
        assert_eq!(w.totals().frames, 0);
    }

    #[test]
    fn every_long_frame_goes_to_the_file_and_a_hang_is_reported_while_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-made-yet").join("watchdog.txt");
        let mut w = FrameWatchdog::new(
            "window",
            Options {
                budget: Duration::from_millis(5),
                stall_after: Some(Duration::from_millis(40)),
                file: Some(file.clone()),
                log: false,
            },
        );
        w.begin_frame();
        w.section("menu");
        std::thread::sleep(Duration::from_millis(200));
        w.section("dock");
        assert!(w.end_frame().is_some());
        let t = Instant::now();
        w.begin_frame_at(t);
        assert!(w.end_frame_at(t + Duration::from_millis(6)).is_some());
        let text = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(
            lines[0].starts_with("stalled frame: window has been running for"),
            "{text}"
        );
        assert!(lines[0].ends_with(", after menu"), "{text}");
        assert!(lines[1].starts_with("long frame: window took"), "{text}");
        assert!(lines[1].contains("longest in dock"), "{text}");
        assert!(lines[2].contains("longest in unmarked"), "{text}");
    }

    // difference: ui/frame-watchdog
    #[test]
    fn the_environment_turns_it_on_and_off() {
        let vars = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert!(Options::from_vars(vars(&[]), true).is_some(), "debug: on");
        assert!(
            Options::from_vars(vars(&[]), false).is_none(),
            "release: off"
        );
        assert!(Options::from_vars(vars(&[(ENABLE_VAR, "0")]), true).is_none());
        assert!(Options::from_vars(vars(&[(ENABLE_VAR, "1")]), false).is_some());
        let with_file = Options::from_vars(vars(&[(FILE_VAR, "/tmp/w")]), false).unwrap();
        assert_eq!(with_file.file, Some(PathBuf::from("/tmp/w")));
        assert_eq!(with_file.budget, FRAME_BUDGET);
        let budget = Options::from_vars(vars(&[(ENABLE_VAR, "1"), (BUDGET_VAR, "20")]), false);
        assert_eq!(budget.unwrap().budget, Duration::from_millis(20));
        let bad = Options::from_vars(vars(&[(ENABLE_VAR, "1"), (BUDGET_VAR, "x")]), false);
        assert_eq!(bad.unwrap().budget, FRAME_BUDGET);
    }

    #[test]
    fn passes_without_the_rest_of_the_frame_are_timed_one_by_one() {
        let mut w = FrameWatchdog::new("window", quiet(50));
        let t = Instant::now();
        let ms = Duration::from_millis;
        // Minimized: `logic` alone, a second apart; one of them blocks.
        w.begin_new_frame_at(t);
        w.section_at("on-air", t + ms(2));
        w.begin_new_frame_at(t + ms(1000));
        w.section_at("on-air", t + ms(1080));
        w.begin_new_frame_at(t + ms(2000));
        w.section_at("on-air", t + ms(2001));
        // Restored: the whole frame.
        w.begin_new_frame_at(t + ms(3000));
        w.section_at("on-air", t + ms(3001));
        w.begin_frame_at(t + ms(3001));
        w.section_at("dock", t + ms(3010));
        assert_eq!(w.end_frame_at(t + ms(3010)), None);
        let totals = w.totals();
        assert_eq!(totals.frames, 4);
        assert_eq!(totals.long_frames, 1, "only the pass that blocked");
        assert_eq!(totals.worst, ms(80));
    }

    #[test]
    fn a_paused_frame_is_not_a_stall() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w.txt");
        let mut w = FrameWatchdog::new(
            "window",
            Options {
                budget: Duration::from_secs(60),
                stall_after: Some(Duration::from_millis(30)),
                file: Some(file.clone()),
                log: false,
            },
        );
        w.begin_new_frame();
        w.section("on-air");
        w.pause();
        std::thread::sleep(Duration::from_millis(150));
        w.begin_new_frame();
        w.section("on-air");
        w.pause();
        assert_eq!(std::fs::read_to_string(&file).unwrap_or_default(), "");
    }
}
