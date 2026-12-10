//! Startup timing (work item 189), and the hook the CI performance gates
//! read it through.
//!
//! The C++ client logs "Starting the client took N ms, of which the window
//! took N ms" (`Main.cpp`, PERFORMANCE.md P22b, build 271), timed from the
//! start of `main` to the window being shown. The port logs the same line
//! once the first frame has been built, which is when an egui window first
//! has something on screen: `main` to the first frame, of which building the
//! window (`CasparApp::new`) took the second figure.
//!
//! With `CASPAR_PERF_FIRST_FRAME_FILE` set, the same two numbers are also
//! written to that file as `startup_ms window_ms`, so `perf-gates` (in
//! `caspar-perf`) can see when the first frame came without reading the
//! log. Without the variable it writes nothing: the C++ client has no such
//! hook.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The variable naming the file the first frame's timing is written to.
pub const FIRST_FRAME_FILE_VAR: &str = "CASPAR_PERF_FIRST_FRAME_FILE";

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// `QElapsedTimer startClock; startClock.start();` at the top of `main`.
/// Later calls keep the first time.
pub fn mark_process_start() {
    PROCESS_START.get_or_init(Instant::now);
}

/// When `main` started, or the first call here when `main` did not mark it
/// (the examples, tests).
pub fn process_start() -> Instant {
    *PROCESS_START.get_or_init(Instant::now)
}

/// Logs (and, for the gates, writes) the startup time once, at the first
/// frame.
#[derive(Debug)]
pub struct FirstFrame {
    window: Duration,
    file: Option<PathBuf>,
    done: bool,
}

impl FirstFrame {
    /// `window_started` is when `CasparApp::new` began; call this at its end.
    pub fn new(window_started: Instant) -> Self {
        Self {
            window: window_started.elapsed(),
            file: std::env::var_os(FIRST_FRAME_FILE_VAR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            done: false,
        }
    }

    /// The end of a frame. Only the first one does anything.
    pub fn frame_built(&mut self) {
        if std::mem::replace(&mut self.done, true) {
            return;
        }
        let total = process_start().elapsed();
        log::debug!(
            "Starting the client took {} ms, of which the window took {} ms",
            total.as_millis(),
            self.window.as_millis()
        );
        if let Some(file) = &self.file {
            let text = format!("{} {}\n", total.as_millis(), self.window.as_millis());
            // Written beside the target and renamed, so a reader never sees
            // half a file.
            let partial = file.with_extension("partial");
            if let Err(error) =
                std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, file))
            {
                log::warn!("Unable to write {}: {error}", file.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_once() {
        let dir = std::env::temp_dir().join(format!("caspar-perf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("first-frame");
        let mut first = FirstFrame {
            window: Duration::from_millis(3),
            file: Some(file.clone()),
            done: false,
        };
        first.frame_built();
        let text = std::fs::read_to_string(&file).unwrap();
        let fields: Vec<u128> = text
            .split_whitespace()
            .map(|f| f.parse().unwrap())
            .collect();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[1], 3);
        std::fs::remove_file(&file).unwrap();
        first.frame_built();
        assert!(!file.exists(), "only the first frame writes");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
