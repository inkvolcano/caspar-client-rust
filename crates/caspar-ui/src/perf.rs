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
}
