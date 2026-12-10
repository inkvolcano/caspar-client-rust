//! What the window costs: the startup line the original writes once per start
//! (`Main.cpp`, PERFORMANCE.md P22b) and, for the shell scenarios in
//! `tools/perf/shell-scenario.py`, a per-frame record.
//!
//! The record is off unless `CASPARCG_FRAME_STATS` names a file (emptied at
//! the start, then appended to, so a reader may cut it back). Each frame
//! then appends one line, `<ms since start> <ui µs> <previous frame µs>
//! <causes>`: when the frame began, how long the window's own
//! [`eframe::App::ui`] took, eframe's CPU time for the frame before (ui,
//! tessellation and painting, without the wait for vsync), and what asked for
//! this frame (egui's repaint causes, `file:line` joined by `;`, or `input`),
//! and each panel drawn with its time in µs (`name=µs` joined by `,`).
//!
//! The same marks feed the frame watchdog ([`caspar_log::watchdog`]): in debug
//! builds, or when `CASPARCG_FRAME_WATCHDOG` asks for it, any frame over 50 ms
//! is logged with the part of the frame (and the panel) that ran long, and a
//! frame still running after a second is logged while it runs.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use caspar_log::watchdog::FrameWatchdog;
use eframe::egui;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Whether the per-frame record is on (`CASPARCG_FRAME_STATS` set).
fn recording() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CASPARCG_FRAME_STATS").is_some())
}

thread_local! {
    /// The panels drawn this frame and how long each took, in µs.
    static PANELS: std::cell::RefCell<Vec<(String, u128)>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    /// The window's frame watchdog, when it is on (made at the first frame).
    static WATCHDOG: std::cell::RefCell<Option<Option<FrameWatchdog>>> = const { std::cell::RefCell::new(None) };
}

fn with_watchdog<R>(f: impl FnOnce(&mut FrameWatchdog) -> R) -> Option<R> {
    WATCHDOG.with(|w| {
        let mut w = w.borrow_mut();
        w.get_or_insert_with(|| FrameWatchdog::from_env("window"))
            .as_mut()
            .map(f)
    })
}

fn watching() -> bool {
    with_watchdog(|_| ()).is_some()
}

/// The window's frame begins, for the watchdog: first thing in
/// `CasparApp::logic`. A frame whose `ui` never came (eframe runs `logic`
/// alone while the window is minimized or hidden) is ended at its last mark
/// first, so each pass is timed on its own.
pub fn watchdog_begin_pass() {
    with_watchdog(FrameWatchdog::begin_new_frame);
}

/// The window's `logic` pass has returned: until `ui` goes on with the
/// frame (it does not while the window is hidden), the watchdog does not
/// count the wait as a stall.
pub fn watchdog_pause() {
    with_watchdog(FrameWatchdog::pause);
}

/// The window's frame begins if `logic` did not begin it: first thing in
/// `CasparApp::ui`. Does nothing when a frame is already running.
pub fn watchdog_begin() {
    with_watchdog(FrameWatchdog::begin_frame);
}

/// The window's frame has ended, for the watchdog: last thing in
/// `CasparApp::ui`.
pub fn watchdog_end() {
    with_watchdog(FrameWatchdog::end_frame);
}

/// The window's watchdog figures so far, when it is on.
pub fn watchdog_totals() -> Option<caspar_log::watchdog::Totals> {
    with_watchdog(|w| w.totals())
}

/// For the watchdog only: the part of the frame since the last mark was
/// `name` (used before [`FrameStats::begin`], in `CasparApp::logic`).
pub fn section(name: &str) {
    with_watchdog(|w| w.section(name));
}

thread_local! {
    static LAST_MARK: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// For the per-frame record: the time since the previous mark (or since
/// [`FrameStats::begin`]) is put down as `@name`. Does nothing when the record
/// is off.
pub fn mark(name: &str) {
    section(name);
    if !recording() {
        return;
    }
    let now = Instant::now();
    if let Some(last) = LAST_MARK.with(|l| l.replace(Some(now))) {
        let took = now.duration_since(last).as_micros();
        PANELS.with(|p| p.borrow_mut().push((format!("@{name}"), took)));
    }
}

/// Times one panel's drawing for the per-frame record; does nothing when the
/// record is off.
pub struct PanelTimer {
    started: Option<(String, Instant)>,
}

impl PanelTimer {
    /// Starts timing `panel`; the time is put down when this is dropped.
    pub fn start(panel: &str) -> Self {
        Self {
            started: (recording() || watching()).then(|| (panel.to_string(), Instant::now())),
        }
    }
}

impl Drop for PanelTimer {
    fn drop(&mut self) {
        if let Some((panel, began)) = self.started.take() {
            let took = began.elapsed();
            with_watchdog(|w| w.detail(&panel, took));
            if recording() {
                PANELS.with(|p| p.borrow_mut().push((panel, took.as_micros())));
            }
        }
    }
}

/// Call first thing in `main`: the start the startup line counts from. Later
/// calls keep the first.
pub fn mark_process_start() {
    PROCESS_START.get_or_init(Instant::now);
}

/// Since [`mark_process_start`], or since the first call of anything here
/// when `main` never marked it (examples).
pub fn since_process_start() -> Duration {
    PROCESS_START.get_or_init(Instant::now).elapsed()
}

/// `Main.cpp`'s line, word for word: the whole start, and the part the window
/// took to build (every panel, and the services behind them).
pub fn startup_line(total: Duration, window: Duration) -> String {
    format!(
        "Starting the client took {} ms, of which the window took {} ms",
        total.as_millis(),
        window.as_millis()
    )
}

/// The per-frame record when asked for. The startup line is written by the
/// window once it is built ([`startup_line`]), as `Main.cpp` writes it after
/// `window.show()`, not on the first frame.
pub struct FrameStats {
    out: Option<BufWriter<File>>,
    last_flush: Instant,
}

impl Default for FrameStats {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameStats {
<<<<<<< HEAD
    /// `window_built` is how long building the window took.
    pub fn new(window_built: Duration) -> Self {
        // Appended to, from empty: a reader (the window soak) may read the
        // lines and cut the file back to nothing while the window runs.
=======
    /// Records to `CASPARCG_FRAME_STATS` when it is set.
    pub fn new() -> Self {
>>>>>>> origin/main
        let out = std::env::var_os("CASPARCG_FRAME_STATS")
            .and_then(|path| {
                let _ = std::fs::remove_file(&path);
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .ok()
            })
            .map(BufWriter::new);
        Self {
            out,
            last_flush: Instant::now(),
        }
    }

    /// At the start of every frame, for [`mark`].
    pub fn begin(&self) {
        if recording() {
            LAST_MARK.with(|l| l.set(Some(Instant::now())));
        }
    }

    /// At the end of every frame: `began` is when the frame's `ui` began,
    /// `previous_cpu` eframe's figure for the frame before.
    pub fn frame(&mut self, ctx: &egui::Context, began: Instant, previous_cpu: Option<f32>) {
        let start_offset = since_process_start().saturating_sub(began.elapsed());
        let Some(out) = self.out.as_mut() else {
            return;
        };
        let causes = ctx.repaint_causes();
        let causes = if causes.is_empty() {
            "input".to_string()
        } else {
            causes
                .iter()
                .map(|c| format!("{}:{}", c.file, c.line))
                .collect::<Vec<_>>()
                .join(";")
        };
        let panels = PANELS.with(|p| std::mem::take(&mut *p.borrow_mut()));
        let panels = panels
            .iter()
            .map(|(name, us)| format!("{}={us}", name.replace(' ', "_")))
            .collect::<Vec<_>>()
            .join(",");
        let _ = writeln!(
            out,
            "{} {} {} {} {}",
            start_offset.as_millis(),
            began.elapsed().as_micros(),
            previous_cpu.map_or(0, |s| (f64::from(s) * 1e6) as u64),
            causes.replace(' ', "_"),
            if panels.is_empty() { "-" } else { &panels }
        );
        if self.last_flush.elapsed() >= Duration::from_secs(1) {
            let _ = out.flush();
            self.last_flush = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_line_reads_as_the_original_s() {
        assert_eq!(
            startup_line(Duration::from_millis(7061), Duration::from_millis(812)),
            "Starting the client took 7061 ms, of which the window took 812 ms"
        );
    }

    #[test]
    fn the_process_start_is_kept_from_the_first_mark() {
        mark_process_start();
        let first = since_process_start();
        std::thread::sleep(Duration::from_millis(5));
        mark_process_start();
        assert!(since_process_start() >= first + Duration::from_millis(5));
    }
}
