//! What the window costs: the startup line the original writes once per start
//! (`Main.cpp`, PERFORMANCE.md P22b) and, for the shell scenarios in
//! `tools/perf/shell-scenario.py`, a per-frame record.
//!
//! The record is off unless `CASPARCG_FRAME_STATS` names a file. Each frame
//! then appends one line, `<ms since start> <ui µs> <previous frame µs>
//! <causes>`: when the frame began, how long the window's own
//! [`eframe::App::ui`] took, eframe's CPU time for the frame before (ui,
//! tessellation and painting, without the wait for vsync), and what asked for
//! this frame (egui's repaint causes, `file:line` joined by `;`, or `input`).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use eframe::egui;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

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

/// The startup line once, on the first frame, and the per-frame record when
/// asked for.
pub struct FrameStats {
    window_built: Duration,
    logged_startup: bool,
    out: Option<BufWriter<File>>,
    last_flush: Instant,
}

impl FrameStats {
    /// `window_built` is how long building the window took.
    pub fn new(window_built: Duration) -> Self {
        let out = std::env::var_os("CASPARCG_FRAME_STATS")
            .and_then(|path| File::create(path).ok())
            .map(BufWriter::new);
        Self {
            window_built,
            logged_startup: false,
            out,
            last_flush: Instant::now(),
        }
    }

    /// At the end of every frame: `began` is when the frame's `ui` began,
    /// `previous_cpu` eframe's figure for the frame before.
    pub fn frame(&mut self, ctx: &egui::Context, began: Instant, previous_cpu: Option<f32>) {
        let start_offset = since_process_start().saturating_sub(began.elapsed());
        if !self.logged_startup {
            self.logged_startup = true;
            log::debug!("{}", startup_line(start_offset, self.window_built));
        }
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
        let _ = writeln!(
            out,
            "{} {} {} {}",
            start_offset.as_millis(),
            began.elapsed().as_micros(),
            previous_cpu.map_or(0, |s| (f64::from(s) * 1e6) as u64),
            causes.replace(' ', "_")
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
