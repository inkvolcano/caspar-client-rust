//! The CI performance gates' first-frame hook (work item 189).
//!
//! With `CASPAR_PERF_FIRST_FRAME_FILE` set, the end of the first frame
//! writes `startup_ms window_ms` to that file: the same two numbers as the
//! "Starting the client took N ms, of which the window took N ms" line
//! ([`crate::frame_stats`]), so `perf-gates` (crate `caspar-perf-gates`)
//! sees when the first frame came without reading the log. Without the
//! variable it does nothing: the C++ client has no such hook.

use std::path::PathBuf;
use std::time::Duration;

/// The variable naming the file the first frame's timing is written to.
pub const FIRST_FRAME_FILE_VAR: &str = "CASPAR_PERF_FIRST_FRAME_FILE";

/// Writes the first frame's timing once, when asked for.
#[derive(Debug)]
pub struct FirstFrame {
    window: Duration,
    file: Option<PathBuf>,
}

impl FirstFrame {
    /// `window` is how long building the window took.
    pub fn from_env(window: Duration) -> Self {
        Self {
            window,
            file: std::env::var_os(FIRST_FRAME_FILE_VAR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        }
    }

    /// The end of a frame. Only the first one writes.
    pub fn frame_built(&mut self) {
        let Some(file) = self.file.take() else {
            return;
        };
        let total = crate::frame_stats::since_process_start();
        let text = format!("{} {}\n", total.as_millis(), self.window.as_millis());
        // Written beside the target and renamed, so a reader never sees half
        // a file.
        let partial = file.with_extension("partial");
        if let Err(error) =
            std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &file))
        {
            log::warn!("Unable to write {}: {error}", file.display());
        }
    }
}

/// The variable naming the file the cold-start milestones are written to.
pub const MILESTONES_FILE_VAR: &str = "CASPAR_PERF_MILESTONES_FILE";
/// How many clips the Library must list for `library_listed`.
pub const LIBRARY_CLIPS_VAR: &str = "CASPAR_PERF_LIBRARY_CLIPS";

/// The cold-start gate's milestones (items 287): with
/// `CASPAR_PERF_MILESTONES_FILE` set, the frame at which every server is
/// connected and the frame at which the Library lists
/// `CASPAR_PERF_LIBRARY_CLIPS` clips each add a line `name ms` (time since
/// the process started) to that file. Does nothing without the variable.
#[derive(Debug)]
pub struct Milestones {
    file: Option<PathBuf>,
    clips: usize,
    written: Vec<(&'static str, u128)>,
}

impl Milestones {
    /// From the environment.
    pub fn from_env() -> Self {
        Self {
            file: std::env::var_os(MILESTONES_FILE_VAR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            clips: std::env::var(LIBRARY_CLIPS_VAR)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
            written: Vec::new(),
        }
    }

    /// Whether anything is still to be written: the window's counts need
    /// only be read while this holds.
    pub fn pending(&self) -> bool {
        self.file.is_some() && self.written.len() < 2
    }

    /// The end of a frame: `servers` as (connected, all), `library` as the
    /// clips the Library lists.
    pub fn frame(&mut self, servers: (usize, usize), library: usize) {
        if !self.pending() {
            return;
        }
        let (connected, all) = servers;
        let reached = [
            ("servers_connected", all > 0 && connected == all),
            ("library_listed", library >= self.clips),
        ];
        let mut changed = false;
        for (name, done) in reached {
            if done && !self.written.iter().any(|(n, _)| *n == name) {
                let ms = crate::frame_stats::since_process_start().as_millis();
                self.written.push((name, ms));
                changed = true;
            }
        }
        if !changed {
            return;
        }
        let Some(file) = &self.file else {
            return;
        };
        let text: String = self
            .written
            .iter()
            .map(|(name, ms)| format!("{name} {ms}\n"))
            .collect();
        let partial = file.with_extension("partial");
        if let Err(error) =
            std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, file))
        {
            log::warn!("Unable to write {}: {error}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/caspar-perf-first-frame-file
    #[test]
    fn writes_once() {
        let dir = std::env::temp_dir().join(format!("caspar-perf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("first-frame");
        let mut first = FirstFrame {
            window: Duration::from_millis(3),
            file: Some(file.clone()),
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

    // difference: ui/caspar-perf-milestones-file
    #[test]
    fn milestones_are_written_once_each_in_the_order_reached() {
        let dir = std::env::temp_dir().join(format!("caspar-milestones-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("milestones");
        let mut milestones = Milestones {
            file: Some(file.clone()),
            clips: 10,
            written: Vec::new(),
        };
        milestones.frame((1, 2), 3);
        assert!(!file.exists());
        milestones.frame((2, 2), 3);
        milestones.frame((2, 2), 3);
        milestones.frame((1, 2), 10);
        assert!(!milestones.pending());
        let text = std::fs::read_to_string(&file).unwrap();
        let names: Vec<&str> = text.lines().map(|l| l.split(' ').next().unwrap()).collect();
        assert_eq!(names, ["servers_connected", "library_listed"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
