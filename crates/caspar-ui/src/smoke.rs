//! The packaged-build smoke test's hook (`tests/smoke`, work item 118).
//!
//! The release workflows start the installed client headless, with a fake
//! AMCP server, and need it to quit the way an operator quits it, then say
//! what it had open. With `CASPAR_SMOKE_QUIT_FILE` set, the window looks for
//! that file a few times a second; once it is there, one log line says which
//! rundown is open, how many items it has and which servers are connected,
//! and the window closes through the normal close path (as the window's
//! close button would). Without the variable this does nothing and costs
//! nothing: the C++ client has no such hook.

use std::path::PathBuf;
use std::time::Duration;

/// The variable naming the file whose appearance closes the window.
pub const QUIT_FILE_VAR: &str = "CASPAR_SMOKE_QUIT_FILE";

/// How often the window looks for the file.
const POLL: Duration = Duration::from_millis(200);

/// The first words of the log line, which `tests/smoke/smoke.py` looks for.
pub const REPORT_PREFIX: &str = "Smoke test: closing";

/// What the window had when it was told to close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The active rundown's path, "New Rundown" when it has none.
    pub rundown: String,
    /// Items in it, at every level.
    pub items: usize,
    /// Each server: name, connected, version it reported.
    pub servers: Vec<(String, bool, String)>,
}

impl Report {
    /// The log line, e.g. `Smoke test: closing; rundown "/tmp/a.xml" with 3
    /// items; server "Localhost" connected 2.4.0 Stable`.
    pub fn line(&self) -> String {
        let mut line = format!(
            "{REPORT_PREFIX}; rundown {:?} with {} items",
            self.rundown, self.items
        );
        for (name, connected, version) in &self.servers {
            let state = if *connected {
                "connected"
            } else {
                "disconnected"
            };
            line.push_str(&format!("; server {name:?} {state} {version}"));
            line.truncate(line.trim_end().len());
        }
        line
    }
}

/// The hook, when the variable is set.
#[derive(Debug)]
pub struct Smoke {
    quit_file: PathBuf,
    closing: bool,
}

impl Smoke {
    /// From the environment; `None` (the normal case) when the variable is
    /// unset or empty.
    pub fn from_env() -> Option<Self> {
        Self::new(std::env::var_os(QUIT_FILE_VAR).map(PathBuf::from))
    }

    fn new(quit_file: Option<PathBuf>) -> Option<Self> {
        let quit_file = quit_file.filter(|p| !p.as_os_str().is_empty())?;
        log::info!("Smoke test: closes when {} appears", quit_file.display());
        Some(Self {
            quit_file,
            closing: false,
        })
    }

    /// Whether the window should close now. True once, the first frame after
    /// the file appears; until then asks for a frame again shortly, so an
    /// idle window keeps looking.
    pub fn due(&mut self, ctx: &eframe::egui::Context) -> bool {
        if self.closing {
            return false;
        }
        if self.quit_file.exists() {
            self.closing = true;
            return true;
        }
        ctx.request_repaint_after(POLL);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/caspar-smoke-quit-file-closes-window
    #[test]
    fn unset_or_empty_is_off() {
        assert!(Smoke::new(None).is_none());
        assert!(Smoke::new(Some(PathBuf::new())).is_none());
    }

    // difference: ui/caspar-smoke-quit-file-closes-window
    #[test]
    fn due_once_after_the_file_appears() {
        let dir = std::env::temp_dir().join(format!("caspar-smoke-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("quit");
        let _ = std::fs::remove_file(&file);
        let mut smoke = Smoke::new(Some(file.clone())).unwrap();
        let ctx = eframe::egui::Context::default();
        assert!(!smoke.due(&ctx));
        std::fs::write(&file, b"").unwrap();
        assert!(smoke.due(&ctx));
        assert!(!smoke.due(&ctx), "only once");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn report_line() {
        let report = Report {
            rundown: "/tmp/smoke.xml".into(),
            items: 3,
            servers: vec![
                ("Localhost".into(), true, "2.4.0 Stable".into()),
                ("Spare".into(), false, String::new()),
            ],
        };
        assert_eq!(
            report.line(),
            "Smoke test: closing; rundown \"/tmp/smoke.xml\" with 3 items; \
             server \"Localhost\" connected 2.4.0 Stable; server \"Spare\" disconnected"
        );
    }
}
